// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tool server setup over the real engine, row by row of the connector
//! table (`shell::connectors::CONNECTORS`, numbered from 1 in its order),
//! through the workspace onboarding and Settings use. Each row is
//! connected with what the row asks for, waited on until it settles, its
//! tools listed when ready, its sign-in started when it asks for one, and
//! disconnected.
//!
//! - Coming-soon rows: no connect call is offered.
//! - "Custom server": a small tool server this test writes and starts by
//!   command, plus a command that does not exist and a URL nothing serves.
//! - A row whose server another app on this computer runs: connected
//!   when nothing serves there, it must settle with an error, not hang.
//! - Remote rows need the network and run with `ISONOMIC_E2E_NETWORK=1`.
//!   A token row takes its token from `ISONOMIC_E2E_TOKEN_<KEY>` (the
//!   row's key, upper case, `-` as `_`) and must then be ready; without
//!   one it gets a token that is not real and must settle without hanging.

use std::time::Duration;

use isonomic_proto::connections::{AddConnection, Connection, ConnectionState, Server};
use shell::connectors::{Access, Connector, Endpoint, CONNECTORS};
use shell::workspace::engine::EngineWorkspace;
use shell::workspace::Workspace;

use crate::rig::{var, within, Rig, Tally, CALL};

/// How long a connection may take to settle.
const SETTLE: Duration = Duration::from_secs(60);

/// Rows whose failure is filed, by number.
const KNOWN: &[(usize, &str)] = &[(16, "isonomic-desktop#99")];

/// A tool server on standard input and output with two tools.
const TOOL_SERVER: &str = r#"
import json, sys
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": msg["params"].get("protocolVersion", "2025-06-18"),
                  "capabilities": {"tools": {}},
                  "serverInfo": {"name": "feature-check", "version": "1"}}
    elif method == "tools/list":
        tool = lambda n: {"name": n, "description": n, "inputSchema": {"type": "object"}}
        result = {"tools": [tool("echo"), tool("add")]}
    elif method == "tools/call":
        result = {"content": [{"type": "text", "text": "ok"}]}
    else:
        result = {}
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}) + "\n")
    sys.stdout.flush()
"#;

#[test]
fn every_connector_row_connects_settles_and_disconnects() {
    let Some(rig) = Rig::start("connectors") else {
        return;
    };
    let mut t = Tally::new("connectors");
    rig.healthy();
    let page = EngineWorkspace::new(rig.client());
    let none = rig
        .block_on(within(CALL, "list", page.connections()))
        .unwrap();
    t.check(
        "the connection list starts empty",
        none.is_empty(),
        format!("{}", none.len()),
    );
    let network = var("NETWORK").is_some_and(|v| v == "1");
    let server = rig.capsule.parent().unwrap().join("tool_server.py");
    std::fs::write(&server, TOOL_SERVER).unwrap();

    for (index, row) in CONNECTORS.iter().enumerate() {
        let label = format!("row {}", index + 1);
        if !row.available {
            t.check(
                &format!("{label} (coming soon) offers no connect"),
                row.add("anything").is_none(),
                "",
            );
            continue;
        }
        match (row.endpoint, row.access) {
            (Endpoint::Typed, _) => custom_rows(&rig, &page, row, &label, &server, &mut t),
            (Endpoint::Remote(url), Access::Open) if is_loopback(url) => {
                let add = row.add("").unwrap();
                let settled = connect(&rig, &page, add, &label, &mut t);
                if let Some(c) = settled {
                    t.check(
                        &format!("{label} with no local server settles with an error"),
                        c.state != ConnectionState::Ready && c.error.is_some(),
                        format!("{:?} {:?}", c.state, c.error),
                    );
                    disconnect(&rig, &page, &c.id, &label, &mut t);
                }
            }
            (Endpoint::Remote(_), _) if !network => {
                t.skip(&label, "needs the network: ISONOMIC_E2E_NETWORK=1");
            }
            (Endpoint::Remote(_), Access::Token) => token_row(&rig, &page, row, &label, &mut t),
            (Endpoint::Remote(_), _) => browser_row(&rig, &page, row, index + 1, &label, &mut t),
            _ => t.skip(&label, "no endpoint to reach"),
        }
    }
    let left = rig
        .block_on(within(CALL, "list", page.connections()))
        .unwrap();
    t.check(
        "every connection is gone at the end",
        left.is_empty(),
        format!("{}", left.len()),
    );
    t.finish();
}

fn is_loopback(url: &str) -> bool {
    url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost")
}

/// Connect and wait for the connection to leave Connecting.
fn connect(
    rig: &Rig,
    page: &EngineWorkspace,
    add: AddConnection,
    label: &str,
    t: &mut Tally,
) -> Option<Connection> {
    let added = rig.block_on(within(CALL, "connect", page.connect(add)));
    let added = match added {
        Ok(added) => added,
        Err(e) => {
            t.check(&format!("{label} connects"), false, e);
            return None;
        }
    };
    let mut states = rig.client().connections().changes();
    let id = added.id.clone();
    let settled = rig.block_on(async {
        tokio::time::timeout(
            SETTLE,
            states.wait_for(|all| {
                all.get(&id)
                    .is_some_and(|c| c.state != ConnectionState::Connecting)
            }),
        )
        .await
    });
    let now = rig
        .block_on(page.connections())
        .ok()
        .and_then(|all| all.into_iter().find(|c| c.id == id));
    if !t.check(
        &format!("{label} settles within {SETTLE:?}"),
        settled.is_ok_and(|r| r.is_ok())
            || now
                .as_ref()
                .is_some_and(|c| c.state != ConnectionState::Connecting),
        format!("{:?}", now.as_ref().map(|c| &c.state)),
    ) {
        disconnect(rig, page, &id, label, t);
        return None;
    }
    now
}

fn disconnect(rig: &Rig, page: &EngineWorkspace, id: &str, label: &str, t: &mut Tally) {
    let gone = rig.block_on(within(CALL, "disconnect", page.disconnect(id)));
    let listed = rig
        .block_on(page.connections())
        .map(|all| all.iter().any(|c| c.id == id))
        .unwrap_or(true);
    t.check(
        &format!("{label} disconnects"),
        gone.is_ok() && !listed,
        format!("{gone:?}"),
    );
}

fn tools(rig: &Rig, id: &str) -> Result<Vec<String>, String> {
    let client = rig.client();
    rig.block_on(within(CALL, "tools", client.connections().tools(id)))
        .map(|tools| tools.into_iter().map(|t| t.name).collect())
        .map_err(|e| e.to_string())
}

fn custom_rows(
    rig: &Rig,
    page: &EngineWorkspace,
    row: &Connector,
    label: &str,
    server: &std::path::Path,
    t: &mut Tally,
) {
    t.check(
        &format!("{label} asks for a URL or a command"),
        row.add("").is_none(),
        "",
    );
    let typed = format!("python3 {}", server.display());
    let add = row.add(&typed).unwrap();
    t.check(
        &format!("{label} reads a command as a local server"),
        matches!(&add.server, Server::Local { command, .. } if command == "python3"),
        "",
    );
    if let Some(c) = connect(rig, page, add, &format!("{label} (local tool server)"), t) {
        let listed = tools(rig, &c.id);
        t.check(
            &format!("{label} local tool server is ready with its tools"),
            c.state == ConnectionState::Ready
                && listed.as_ref().is_ok_and(|names| names.len() == 2),
            format!("{:?} {listed:?} {:?}", c.state, c.error),
        );
        disconnect(rig, page, &c.id, label, t);
    }
    let missing = row.add("no-such-command-for-isonomic --flag").unwrap();
    if let Some(c) = connect(rig, page, missing, &format!("{label} (missing command)"), t) {
        t.check(
            &format!("{label} a command that does not exist fails with a reason"),
            c.state == ConnectionState::Failed && c.error.is_some(),
            format!("{:?} {:?}", c.state, c.error),
        );
        disconnect(rig, page, &c.id, label, t);
    }
    let closed = row.add("http://127.0.0.1:9/mcp").unwrap();
    t.check(
        &format!("{label} reads a URL as a remote server"),
        matches!(&closed.server, Server::Remote { .. }),
        "",
    );
    if let Some(c) = connect(
        rig,
        page,
        closed,
        &format!("{label} (nothing serves the URL)"),
        t,
    ) {
        t.check(
            &format!("{label} a URL nothing serves is not ready"),
            c.state != ConnectionState::Ready,
            format!("{:?} {:?}", c.state, c.error),
        );
        disconnect(rig, page, &c.id, label, t);
    }
}

fn token_row(rig: &Rig, page: &EngineWorkspace, row: &Connector, label: &str, t: &mut Tally) {
    t.check(
        &format!("{label} asks for a token first"),
        row.add("").is_none(),
        "",
    );
    let name = format!("TOKEN_{}", row.key.to_uppercase().replace('-', "_"));
    let real = var(&name);
    let token = real.clone().unwrap_or_else(|| "not-a-real-token".into());
    let add = row.add(&token).unwrap();
    let Some(c) = connect(rig, page, add, label, t) else {
        return;
    };
    if real.is_some() {
        let listed = tools(rig, &c.id);
        t.check(
            &format!("{label} with its token is ready with tools"),
            c.state == ConnectionState::Ready && listed.as_ref().is_ok_and(|n| !n.is_empty()),
            format!(
                "{:?} {} tools {:?}",
                c.state,
                listed.as_ref().map_or(0, Vec::len),
                c.error
            ),
        );
    } else {
        t.check(
            &format!("{label} with a token that is not real is not ready"),
            c.state != ConnectionState::Ready,
            format!("{:?}; set ISONOMIC_E2E_{name} for a real one", c.state),
        );
    }
    disconnect(rig, page, &c.id, label, t);
}

fn browser_row(
    rig: &Rig,
    page: &EngineWorkspace,
    row: &Connector,
    number: usize,
    label: &str,
    t: &mut Tally,
) {
    let add = row.add("").unwrap();
    let Some(c) = connect(rig, page, add, label, t) else {
        return;
    };
    let known = KNOWN
        .iter()
        .find(|(n, _)| *n == number)
        .map(|(_, issue)| *issue);
    let asks = c.state == ConnectionState::NeedsSignIn;
    let detail = format!("{:?} {:?}", c.state, c.error);
    match known {
        Some(issue) => t.known(&format!("{label} asks to sign in"), issue, asks, detail),
        None => {
            t.check(&format!("{label} asks to sign in"), asks, detail);
        }
    }
    if asks {
        let url = rig.block_on(within(CALL, "sign in", page.sign_in(&c.id)));
        let ok = url
            .as_ref()
            .is_ok_and(|u| u.starts_with("https://") && !is_loopback(u));
        t.check(
            &format!("{label} sign-in opens the provider's own page"),
            ok,
            url.map(|u| u.split('?').next().unwrap_or("").to_owned())
                .unwrap_or_else(|e| e),
        );
    }
    disconnect(rig, page, &c.id, label, t);
}
