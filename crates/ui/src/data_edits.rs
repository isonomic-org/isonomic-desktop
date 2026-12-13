// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an edit in a [`DataTable`](crate::data_table::DataTable) asks a
//! store to keep, in plain terms: rows by an ID that stays the row's for
//! the table's life, columns by position, and cells as the text the table
//! reads back. A store needs nothing of the grid to keep them.

use std::collections::HashSet;

use grid_core::{Change, RowId, Table, Value};
use grid_formats::format_value;

/// One change for a store to keep.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum RowEdit {
    /// A cell's new text; `None` is an empty cell.
    Cell {
        row: u64,
        column: usize,
        text: Option<String>,
    },
    /// A row added, put back or moved: all its cells now, placed after the
    /// row `after` and before the row `before` (`None`: the start, the
    /// end). Both are rows the store holds by the time it reaches this
    /// edit.
    Placed {
        row: u64,
        cells: Vec<Option<String>>,
        after: Option<u64>,
        before: Option<u64>,
    },
    /// A row removed.
    Removed { row: u64 },
}

/// A table as a store first keeps it: the columns' titles, and every row's
/// ID and cells in the table's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub columns: Vec<String>,
    pub rows: Vec<(u64, Vec<Option<String>>)>,
}

impl Snapshot {
    /// Every row of `table`. Takes as long as the table is large: made off
    /// the foreground thread.
    pub fn of(table: &Table) -> Snapshot {
        let columns = table.specs().iter().map(|s| s.title.clone()).collect();
        let rows = (0..table.len())
            .filter_map(|row| Some((table.row_id(row)?.0, cells(table, row))))
            .collect();
        Snapshot { columns, rows }
    }
}

/// The text of a value in a column, as the table reads it back.
fn text(table: &Table, column: usize, value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        value => Some(format_value(value, table.specs().get(column)?)),
    }
}

/// Every cell of the row at `row`, in column order.
fn cells(table: &Table, row: usize) -> Vec<Option<String>> {
    (0..table.specs().len())
        .map(|column| text(table, column, &table.get(row, column)))
        .collect()
}

/// The edits that keep `changes`, given the table after them. Rows that
/// are gone are removed first, then cells are set, then rows that were
/// added, put back or moved are placed, in the table's order, so each is
/// placed next to rows the store holds already. A row placed carries its
/// cells, so its cell changes are not listed again.
pub fn edits_for(changes: &[Change], table: &Table) -> Vec<RowEdit> {
    let present = |row: RowId| table.row_of(row).is_some();
    let mut placed = HashSet::new();
    let mut removed = Vec::new();
    for change in changes {
        match change {
            Change::Inserted { row } | Change::Moved { row, .. } => {
                placed.insert(*row);
            }
            Change::Deleted { row, .. } if !removed.contains(row) => removed.push(*row),
            _ => {}
        }
    }
    let mut edits: Vec<RowEdit> = removed
        .iter()
        .filter(|row| !present(**row))
        .map(|row| RowEdit::Removed { row: row.0 })
        .collect();
    // A row deleted and put back in one batch is placed again.
    placed.extend(removed.iter().copied().filter(|row| present(*row)));
    for change in changes {
        let Change::Cell {
            row, column, new, ..
        } = change
        else {
            continue;
        };
        let (Some(_), Some(index)) = (table.row_of(*row), table.column_index(column)) else {
            continue;
        };
        if !placed.contains(row) {
            edits.push(RowEdit::Cell {
                row: row.0,
                column: index,
                text: text(table, index, new),
            });
        }
    }
    if placed.is_empty() {
        return edits;
    }
    let order = table.row_ids();
    let mut after = None;
    for (at, id) in order.iter().enumerate() {
        if placed.contains(id) {
            let before = order[at + 1..].iter().find(|next| !placed.contains(next));
            edits.push(RowEdit::Placed {
                row: id.0,
                cells: cells(table, at),
                after,
                before: before.map(|b| b.0),
            });
        }
        after = Some(id.0);
    }
    edits
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_core::{ColumnSpec, ColumnType};

    fn table(rows: &[(&str, i64)]) -> Table {
        let specs = vec![
            ColumnSpec::new("name", "Name", ColumnType::Text),
            ColumnSpec::new("score", "Score", ColumnType::Int),
        ];
        let mut table = Table::new(specs);
        for (name, score) in rows {
            table
                .push(&[Value::text(name), Value::Int(*score)])
                .unwrap();
        }
        table
    }

    fn id(table: &Table, row: usize) -> RowId {
        table.row_id(row).unwrap()
    }

    #[test]
    fn a_snapshot_has_every_row_as_text() {
        let mut t = table(&[("Ada", 9), ("Grace", 7)]);
        t.set(id(&t, 1), 1, &Value::Null).unwrap();
        let snapshot = Snapshot::of(&t);
        assert_eq!(snapshot.columns, ["Name", "Score"]);
        assert_eq!(
            snapshot.rows,
            [
                (id(&t, 0).0, vec![Some("Ada".into()), Some("9".into())]),
                (id(&t, 1).0, vec![Some("Grace".into()), None]),
            ]
        );
    }

    #[test]
    fn a_cell_change_is_its_column_and_text() {
        let t = table(&[("Ada", 9), ("Grace", 7)]);
        let row = id(&t, 1);
        let changes = [Change::Cell {
            row,
            column: t.specs()[1].id.clone(),
            old: Value::Int(7),
            new: Value::Int(12),
        }];
        assert_eq!(
            edits_for(&changes, &t),
            [RowEdit::Cell {
                row: row.0,
                column: 1,
                text: Some("12".into())
            }]
        );
    }

    #[test]
    fn rows_gone_are_removed_and_rows_added_are_placed_with_their_cells() {
        let mut t = table(&[("Ada", 9), ("Grace", 7), ("Alan", 5)]);
        let (first, gone) = (id(&t, 0), id(&t, 1));
        let values = t.remove(gone).unwrap();
        let added = t.push(&[Value::text("Edsger"), Value::Null]).unwrap();
        let changes = [
            Change::Deleted {
                row: gone,
                values,
                before: None,
            },
            Change::Inserted { row: added },
            Change::Cell {
                row: added,
                column: t.specs()[0].id.clone(),
                old: Value::Null,
                new: Value::text("Edsger"),
            },
            Change::Cell {
                row: first,
                column: t.specs()[0].id.clone(),
                old: Value::text("Ada"),
                new: Value::text("Ada L."),
            },
        ];
        t.set(first, 0, &Value::text("Ada L.")).unwrap();
        let last = id(&t, 1);
        assert_eq!(
            edits_for(&changes, &t),
            [
                RowEdit::Removed { row: gone.0 },
                RowEdit::Cell {
                    row: first.0,
                    column: 0,
                    text: Some("Ada L.".into())
                },
                RowEdit::Placed {
                    row: added.0,
                    cells: vec![Some("Edsger".into()), None],
                    after: Some(last.0),
                    before: None,
                },
            ]
        );
    }

    #[test]
    fn rows_placed_side_by_side_sit_before_the_next_row_kept() {
        let t = table(&[("Ada", 9), ("Grace", 7), ("Alan", 5), ("Edsger", 3)]);
        let ids: Vec<RowId> = (0..4).map(|row| id(&t, row)).collect();
        let changes = [
            Change::Inserted { row: ids[1] },
            Change::Moved {
                row: ids[2],
                from: None,
                to: Some(ids[3]),
            },
        ];
        let edits = edits_for(&changes, &t);
        let places: Vec<_> = edits
            .iter()
            .map(|edit| match edit {
                RowEdit::Placed {
                    row, after, before, ..
                } => (*row, *after, *before),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            places,
            [
                (ids[1].0, Some(ids[0].0), Some(ids[3].0)),
                (ids[2].0, Some(ids[1].0), Some(ids[3].0)),
            ]
        );
    }

    #[test]
    fn a_row_added_and_removed_in_one_batch_is_only_removed() {
        let mut t = table(&[("Ada", 9)]);
        let added = t.push(&[Value::text("Grace"), Value::Int(7)]).unwrap();
        let values = t.remove(added).unwrap();
        let changes = [
            Change::Inserted { row: added },
            Change::Deleted {
                row: added,
                values,
                before: None,
            },
        ];
        assert_eq!(edits_for(&changes, &t), [RowEdit::Removed { row: added.0 }]);
    }
}
