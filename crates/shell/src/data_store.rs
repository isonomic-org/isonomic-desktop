// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the Data tab's edits are kept.
//!
//! The tab hands a [`TableStore`] the table's rows on the first edit and
//! every edit after, in order, as plain [`RowEdit`]s; it knows nothing of
//! how they are kept. [`EngineTables`] keeps them in the engine, in a
//! schema of the window's own, through the SDK's `sql` interface: the
//! window is granted the Data manifest ([`manifest`]) once, the first time
//! a table is kept, and each table shown and edited becomes a stored
//! table there.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use isonomic_client::{Client, Sql};
use isonomic_proto::manifest::{Schema, SqlAccess};
use isonomic_proto::sql::Statement;
use isonomic_proto::{Capabilities, Manifest, SqlValue};
use serde_json::json;
use ui::data_edits::{RowEdit, Snapshot};

/// Keeps tables the person edits.
pub trait TableStore: Send + Sync + 'static {
    /// Keep a table of these rows under `title`, as it was shown.
    fn keep(
        &self,
        title: String,
        rows: Snapshot,
    ) -> BoxFuture<'static, Result<Arc<dyn KeptTable>, String>>;
}

/// One table a store keeps.
pub trait KeptTable: Send + Sync + 'static {
    /// Keep these edits, all or none where the store can. Called once at a
    /// time, in the order the edits were made.
    fn save(&self, edits: Vec<RowEdit>) -> BoxFuture<'static, Result<(), String>>;
}

/// The identifier the engine knows the Data tab's store by.
pub const DATA_APP: &str = "com.isonomic.data";

/// The schema its tables are kept in.
pub const DATA_SCHEMA: &str = "data_tables";

/// The Data manifest: a schema of its own, and nothing else.
pub fn manifest() -> Manifest {
    Manifest {
        id: DATA_APP.into(),
        name: "Data".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        icon: "layout-dashboard".into(),
        capabilities: Capabilities {
            sql: Some(SqlAccess::default()),
            ..Default::default()
        },
        schemas: vec![Schema {
            name: DATA_SCHEMA.into(),
        }],
    }
}

/// Made once, after the grant: a table's title and columns, and its rows
/// with their place and cells (a JSON array of text or null).
pub const SETUP: [&str; 2] = [
    "CREATE TABLE IF NOT EXISTS kept_tables (id TEXT PRIMARY KEY, title TEXT NOT NULL, \
     columns JSONB NOT NULL, kept_at TIMESTAMPTZ NOT NULL DEFAULT now())",
    "CREATE TABLE IF NOT EXISTS kept_rows (table_id TEXT NOT NULL REFERENCES kept_tables (id) \
     ON DELETE CASCADE, row_id BIGINT NOT NULL, position DOUBLE PRECISION NOT NULL, \
     cells JSONB NOT NULL, PRIMARY KEY (table_id, row_id))",
];

pub const ADD_TABLE: &str =
    "INSERT INTO kept_tables (id, title, columns) VALUES ($1, $2, $3::jsonb)";

/// Rows in bulk: `$2` is a JSON array of `{row_id, position, cells}`.
pub const ADD_ROWS: &str = "INSERT INTO kept_rows (table_id, row_id, position, cells) \
     SELECT $1, r.row_id, r.position, r.cells FROM jsonb_to_recordset($2::jsonb) \
     AS r (row_id BIGINT, position DOUBLE PRECISION, cells JSONB)";

pub const DROP_TABLE: &str = "DELETE FROM kept_tables WHERE id = $1";

pub const SET_CELL: &str = "UPDATE kept_rows SET cells = jsonb_set(cells, ARRAY[$3::text], \
     COALESCE(to_jsonb($4::text), 'null'::jsonb)) WHERE table_id = $1 AND row_id = $2";

pub const PLACE_ROW: &str = "INSERT INTO kept_rows (table_id, row_id, position, cells) \
     VALUES ($1, $2, $3, $4::jsonb) ON CONFLICT (table_id, row_id) \
     DO UPDATE SET position = EXCLUDED.position, cells = EXCLUDED.cells";

pub const REMOVE_ROW: &str = "DELETE FROM kept_rows WHERE table_id = $1 AND row_id = $2";

/// The most parameter bytes sent in one call, well inside a message.
const CALL_BYTES: usize = 512 << 10;

/// The most row bytes in one bulk statement.
const CHUNK_BYTES: usize = 128 << 10;

/// Keeps tables in the engine, under the Data manifest's grant.
#[derive(Clone)]
pub struct EngineTables {
    inner: Arc<Inner>,
}

struct Inner {
    client: Client,
    /// The Data schema's calls, once granted and set up.
    sql: futures::lock::Mutex<Option<Sql>>,
}

impl EngineTables {
    pub fn new(client: Client) -> Self {
        Self {
            inner: Arc::new(Inner {
                client,
                sql: futures::lock::Mutex::new(None),
            }),
        }
    }
}

impl Inner {
    /// Grant the Data manifest and make its tables, the first time.
    async fn sql(&self) -> Result<Sql, String> {
        let mut sql = self.sql.lock().await;
        if let Some(sql) = sql.as_ref() {
            return Ok(sql.clone());
        }
        let token = self.client.grant(manifest()).await.map_err(said)?;
        let granted = self.client.scoped(token).sql();
        let setup = SETUP.iter().map(|s| statement(s, Vec::new())).collect();
        granted.batch(setup).await.map_err(said)?;
        *sql = Some(granted.clone());
        Ok(granted)
    }
}

fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn statement(sql: &str, params: Vec<SqlValue>) -> Statement {
    Statement {
        sql: sql.into(),
        params,
    }
}

fn size(statement: &Statement) -> usize {
    statement
        .params
        .iter()
        .map(|p| match p {
            SqlValue::Text(text) => text.len(),
            _ => 8,
        })
        .sum::<usize>()
        + statement.sql.len()
}

/// Statements in calls of at most [`CALL_BYTES`], in order.
fn calls(statements: Vec<Statement>) -> Vec<Vec<Statement>> {
    let mut calls: Vec<Vec<Statement>> = Vec::new();
    let mut bytes = 0;
    for statement in statements {
        let next = size(&statement);
        match calls.last_mut() {
            Some(call) if bytes + next <= CALL_BYTES => call.push(statement),
            _ => {
                bytes = 0;
                calls.push(vec![statement]);
            }
        }
        bytes += next;
    }
    calls
}

/// A new table's ID: the time it was kept, and a count in case of a tie.
fn new_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{nanos:x}-{:x}", COUNT.fetch_add(1, Ordering::Relaxed))
}

/// The statements that add `rows` to table `id`, in bulk.
fn add_rows(id: &str, rows: &[(u64, Vec<Option<String>>)]) -> Vec<Statement> {
    let mut out = Vec::new();
    let mut chunk = Vec::new();
    let mut bytes = 0;
    let flush = |chunk: &mut Vec<serde_json::Value>, out: &mut Vec<Statement>| {
        if !chunk.is_empty() {
            let rows = serde_json::Value::Array(std::mem::take(chunk)).to_string();
            out.push(statement(ADD_ROWS, vec![id.into(), rows.into()]));
        }
    };
    for (position, (row, cells)) in rows.iter().enumerate() {
        let one = json!({"row_id": row, "position": position as f64, "cells": cells});
        let next = one.to_string().len();
        if bytes + next > CHUNK_BYTES {
            flush(&mut chunk, &mut out);
            bytes = 0;
        }
        bytes += next;
        chunk.push(one);
    }
    flush(&mut chunk, &mut out);
    out
}

impl TableStore for EngineTables {
    fn keep(
        &self,
        title: String,
        rows: Snapshot,
    ) -> BoxFuture<'static, Result<Arc<dyn KeptTable>, String>> {
        let inner = Arc::clone(&self.inner);
        Box::pin(async move {
            let sql = inner.sql().await?;
            let id = new_id();
            let columns = serde_json::to_string(&rows.columns).map_err(said)?;
            let mut statements = vec![statement(
                ADD_TABLE,
                vec![id.as_str().into(), title.into(), columns.into()],
            )];
            statements.extend(add_rows(&id, &rows.rows));
            for call in calls(statements) {
                if let Err(error) = sql.batch(call).await {
                    // What was kept of it goes with it.
                    let _ = sql.execute(DROP_TABLE, vec![id.as_str().into()]).await;
                    return Err(said(error));
                }
            }
            let positions = rows
                .rows
                .iter()
                .enumerate()
                .map(|(at, (row, _))| (*row, at as f64))
                .collect();
            let kept: Arc<dyn KeptTable> = Arc::new(EngineTable {
                sql,
                id,
                positions: Arc::new(Mutex::new(positions)),
            });
            Ok(kept)
        })
    }
}

/// A table kept in the engine.
struct EngineTable {
    sql: Sql,
    id: String,
    /// Each row's place, as kept: rows are kept in this order.
    positions: Arc<Mutex<HashMap<u64, f64>>>,
}

/// The place between the rows `after` and `before`, by their places.
fn place(positions: &HashMap<u64, f64>, after: Option<u64>, before: Option<u64>) -> f64 {
    let at = |row: Option<u64>| row.and_then(|row| positions.get(&row).copied());
    match (at(after), at(before)) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        (Some(a), None) => a + 1.0,
        (None, Some(b)) => b - 1.0,
        (None, None) => 0.0,
    }
}

/// The statements that keep `edits` in table `id`, and the rows' places
/// once they are kept.
fn save_statements(
    id: &str,
    edits: Vec<RowEdit>,
    mut positions: HashMap<u64, f64>,
) -> Result<(Vec<Statement>, HashMap<u64, f64>), String> {
    let row_value = |row: u64| i64::try_from(row).map(SqlValue::Int).map_err(said);
    let mut statements = Vec::new();
    for edit in edits {
        match edit {
            RowEdit::Cell { row, column, text } => statements.push(statement(
                SET_CELL,
                vec![
                    id.into(),
                    row_value(row)?,
                    column.to_string().into(),
                    text.into(),
                ],
            )),
            RowEdit::Placed {
                row,
                cells,
                after,
                before,
            } => {
                let at = place(&positions, after, before);
                positions.insert(row, at);
                let cells = serde_json::to_string(&cells).map_err(said)?;
                statements.push(statement(
                    PLACE_ROW,
                    vec![id.into(), row_value(row)?, at.into(), cells.into()],
                ));
            }
            RowEdit::Removed { row } => {
                positions.remove(&row);
                statements.push(statement(REMOVE_ROW, vec![id.into(), row_value(row)?]));
            }
            _ => {}
        }
    }
    Ok((statements, positions))
}

impl KeptTable for EngineTable {
    fn save(&self, edits: Vec<RowEdit>) -> BoxFuture<'static, Result<(), String>> {
        let (sql, id, positions) = (self.sql.clone(), self.id.clone(), self.positions.clone());
        Box::pin(async move {
            let now = positions.lock().map_err(said)?.clone();
            let (statements, after) = save_statements(&id, edits, now)?;
            for call in calls(statements) {
                sql.batch(call).await.map_err(said)?;
            }
            *positions.lock().map_err(said)? = after;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_placed_between_others_take_the_middle() {
        let positions = HashMap::from([(1, 0.0), (2, 1.0)]);
        assert_eq!(place(&positions, Some(1), Some(2)), 0.5);
        assert_eq!(place(&positions, Some(2), None), 2.0);
        assert_eq!(place(&positions, None, Some(1)), -1.0);
        assert_eq!(place(&HashMap::new(), None, None), 0.0);
    }

    #[test]
    fn many_rows_go_in_several_statements_and_calls() {
        let cells = vec![Some("x".repeat(1_000))];
        let rows: Vec<_> = (0..2_000).map(|row| (row, cells.clone())).collect();
        let statements = add_rows("t", &rows);
        assert!(statements.len() > 10, "{}", statements.len());
        assert!(statements.iter().all(|s| size(s) <= CHUNK_BYTES + 1_024));
        let calls = calls(statements);
        assert!(calls.len() > 2);
        let total: usize = calls.iter().map(Vec::len).sum();
        assert!(calls
            .iter()
            .all(|c| c.iter().map(size).sum::<usize>() <= CALL_BYTES));
        assert!(total > 10);
    }

    #[test]
    fn a_moved_row_takes_its_new_place_once_kept() {
        let positions = HashMap::from([(1, 0.0), (2, 1.0), (3, 2.0)]);
        let edits = vec![
            RowEdit::Removed { row: 2 },
            RowEdit::Placed {
                row: 3,
                cells: vec![None],
                after: None,
                before: Some(1),
            },
        ];
        let (statements, after) = save_statements("t", edits, positions).unwrap();
        assert_eq!(statements.len(), 2);
        assert_eq!(statements[1].params[2], SqlValue::Float(-1.0));
        assert_eq!(after, HashMap::from([(1, 0.0), (3, -1.0)]));
    }
}
