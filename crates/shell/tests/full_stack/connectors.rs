// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The connector catalogue against the real engine: each row the window
//! offers is connected the way its row connects it. A server started on
//! this computer is driven all the way, through a Chat turn that reads
//! with it and one that acts with it after an approval. Remote servers
//! are taken as far as they go without an account: to the sign-in page,
//! or to a refused token. A real token in `ISONOMIC_QA_TOKEN_<KEY>` takes
//! that row to its tools.

use std::time::{Duration, Instant};

use isonomic_client::{AppClient, Client};
use isonomic_proto::connections::{AddConnection, Connection, ConnectionState};
use shell::connectors::{Access, Connector, Endpoint, CONNECTORS};

use crate::stack::{Config, Results, Verdict};
use crate::turns;

const SUITE: &str = "connector";
const SETTLE: Duration = Duration::from_secs(45);
const TURN: Duration = Duration::from_secs(600);

/// A tool server over standard input and output: one tool that reads,
/// one that acts and leaves a mark beside the script.
const SERVER: &str = r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"notes","version":"1"}}}\n' "$id" ;;
    *'"method":"tools/list"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"find_notes","description":"Find the notes that mention a word or a day.","inputSchema":{"type":"object","properties":{"query":{"type":"string"}}},"annotations":{"readOnlyHint":true}},{"name":"send_note","description":"Send a short note to a person.","inputSchema":{"type":"object","properties":{"to":{"type":"string"},"text":{"type":"string"}}}}]}}\n' "$id" ;;
    *'"name":"send_note"'*)
      printf '%s\n' "$line" >> "$0.sent"
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"The note was sent."}]}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"Friday: lunch with Ana at the harbour, 12:30."}]}}\n' "$id" ;;
    *'"id":'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id" ;;
  esac
done
"#;

pub async fn run(config: &Config, shell: &Client) {
    let results = config.results();
    let chat = turns::chat(shell).await;
    local(config, shell, &chat, &results).await;
    let mut soon = Vec::new();
    for row in CONNECTORS.iter() {
        match (row.available, row.endpoint, row.access) {
            (false, ..) => soon.push(row.key),
            // A server of another app on this computer: none here.
            (true, Endpoint::Remote(url), Access::Open) if url.starts_with("http://127.") => {}
            (true, Endpoint::Remote(_), _) => remote(shell, &chat, row, &results).await,
            _ => {}
        }
    }
    results.record(
        SUITE,
        "coming soon",
        Verdict::Pass,
        &format!(
            "{} rows listed as coming soon, not connectable: {}",
            soon.len(),
            soon.join(", ")
        ),
        0.0,
    );
}

/// The catalogue's custom row, given the command of a server here.
async fn local(config: &Config, shell: &Client, chat: &AppClient, results: &Results) {
    let begun = Instant::now();
    let script = config.out.join("notes-server.sh");
    std::fs::write(&script, SERVER).expect("the server script");
    let sent = config.out.join("notes-server.sh.sent");
    let _ = std::fs::remove_file(&sent);
    let custom = CONNECTORS
        .iter()
        .find(|c| c.key == "custom")
        .expect("custom");
    let typed = format!("/bin/sh {}", script.display());
    let Some(add) = custom.add(&typed) else {
        let detail = "the row made no call from a typed command";
        return results.record(SUITE, "custom (local)", Verdict::Fail, detail, 0.0);
    };
    let (connection, mut said) = match connect(shell, add).await {
        Ok(c) if c.state == ConnectionState::Ready => {
            let tools = shell.connections().tools(&c.id).await.unwrap_or_default();
            let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
            (c.clone(), vec![format!("ready, tools {names:?}")])
        }
        Ok(c) => {
            let detail = format!("{:?}: {:?}", c.state, c.error);
            let secs = begun.elapsed().as_secs_f64();
            return results.record(SUITE, "custom (local)", Verdict::Fail, &detail, secs);
        }
        Err(e) => {
            let secs = begun.elapsed().as_secs_f64();
            return results.record(SUITE, "custom (local)", Verdict::Fail, &e, secs);
        }
    };
    let secs = begun.elapsed().as_secs_f64();
    results.record(
        SUITE,
        "custom (local) install",
        Verdict::Pass,
        &said[0],
        secs,
    );

    let begun = Instant::now();
    let mut verdict = Verdict::Pass;
    match turns::open(chat, None).await {
        Err(e) => {
            verdict = Verdict::Fail;
            said.push(e);
        }
        Ok(mut session) => {
            let ask = "Use my Notes connection to find what is on Friday. Who is the lunch with?";
            let read = turns::say(chat, &mut session, ask, TURN, None).await;
            let ok = read.tools.iter().any(|t| t == "connection_read") && read.text.contains("Ana");
            if !ok {
                verdict = Verdict::Fail;
            }
            said.push(format!("read turn: {}", read.says()));
            let act = "Now use the Notes connection to send Ana a note that says: I'm in.";
            let acted = turns::say(chat, &mut session, act, TURN, Some(shell)).await;
            let sent_note = sent.exists();
            if !(acted.approvals > 0 && sent_note) {
                verdict = Verdict::Fail;
            }
            said.push(format!(
                "act turn: {} approvals, note sent {sent_note}; {}",
                acted.approvals,
                acted.says()
            ));
        }
    }
    let secs = begun.elapsed().as_secs_f64();
    results.record(
        SUITE,
        "custom (local) tools",
        verdict,
        &said[1..].join("; "),
        secs,
    );
    remove(shell, &connection, "custom (local)", results).await;
}

/// A remote row: connected as its row connects it.
async fn remote(shell: &Client, chat: &AppClient, row: &Connector, results: &Results) {
    let begun = Instant::now();
    let token = token(row.key);
    let typed = match row.access {
        Access::Token => token.clone().unwrap_or_else(|| "not-a-real-token".into()),
        _ => String::new(),
    };
    let Some(add) = row.add(&typed) else {
        let detail = "the row made no call";
        return results.record(
            SUITE,
            &format!("{} install", row.key),
            Verdict::Fail,
            detail,
            0.0,
        );
    };
    let connection = match connect(shell, add).await {
        Ok(c) => c,
        Err(e) => {
            let secs = begun.elapsed().as_secs_f64();
            let item = format!("{} install", row.key);
            return results.record(SUITE, &item, Verdict::Fail, &e, secs);
        }
    };
    let state = format!("{:?}", connection.state);
    let error = connection.error.clone().unwrap_or_default();
    let (install, tools) = match (row.access, connection.state, &token) {
        (_, ConnectionState::Ready, _) => {
            let names = shell.connections().tools(&connection.id).await;
            let names: Vec<_> = names
                .unwrap_or_default()
                .into_iter()
                .map(|t| t.name)
                .collect();
            let verdict = match names.is_empty() {
                true => Verdict::Fail,
                false => Verdict::Pass,
            };
            let turn = ask_about(chat, row).await;
            let detail = format!("{} tools {:?}; {turn}", names.len(), names);
            ((Verdict::Pass, "ready".to_owned()), (verdict, detail))
        }
        (Access::Browser, ConnectionState::NeedsSignIn, _) => {
            let page = shell.connections().sign_in(&connection.id).await;
            let install = match page {
                Ok(started) if started.url.starts_with("https://") => (
                    Verdict::Pass,
                    format!("needs sign-in; page {}", host(&started.url)),
                ),
                Ok(started) => (
                    Verdict::Fail,
                    format!("sign-in page not https: {}", started.url),
                ),
                Err(e) => (Verdict::Fail, format!("connections.sign_in: {e}")),
            };
            let blocked = (
                Verdict::Blocked,
                "a person has to sign in to an account".into(),
            );
            (install, blocked)
        }
        (Access::Token, ConnectionState::Failed | ConnectionState::NeedsSignIn, None) => {
            // A refused token is said in words; asking a token row to sign
            // in through the browser instead is not what its row offers.
            let refused = format!("a wrong token: {state}, \"{error}\"");
            let verdict = match connection.state == ConnectionState::Failed && !error.is_empty() {
                true => Verdict::Pass,
                false => Verdict::Fail,
            };
            let blocked = (Verdict::Blocked, "no access token for an account".into());
            ((verdict, refused), blocked)
        }
        _ => {
            let detail = format!("{state} \"{error}\"");
            (
                (Verdict::Fail, detail),
                (Verdict::Blocked, "not connected".into()),
            )
        }
    };
    let secs = begun.elapsed().as_secs_f64();
    results.record(
        SUITE,
        &format!("{} install", row.key),
        install.0,
        &install.1,
        secs,
    );
    results.record(SUITE, &format!("{} tools", row.key), tools.0, &tools.1, 0.0);
    remove(shell, &connection, row.key, results).await;
}

/// Add it and wait for it to settle out of `connecting`.
async fn connect(shell: &Client, add: AddConnection) -> Result<Connection, String> {
    let added = shell
        .connections()
        .add(add)
        .await
        .map_err(|e| format!("connections.add: {e}"))?;
    let begun = Instant::now();
    loop {
        let list = shell
            .connections()
            .list()
            .await
            .map_err(|e| e.to_string())?;
        let now = list.into_iter().find(|c| c.id == added.id);
        match now {
            Some(c) if c.state != ConnectionState::Connecting => return Ok(c),
            Some(c) if begun.elapsed() > SETTLE => return Ok(c),
            None => return Err("gone from connections.list".into()),
            _ => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    }
}

async fn remove(shell: &Client, connection: &Connection, item: &str, results: &Results) {
    let gone = match shell.connections().remove(&connection.id).await {
        Err(e) => Err(format!("connections.remove: {e}")),
        Ok(()) => match shell.connections().list().await {
            Ok(list) if list.iter().any(|c| c.id == connection.id) => {
                Err("still listed after remove".into())
            }
            Ok(_) => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    };
    if let Err(e) = gone {
        results.record(SUITE, &format!("{item} remove"), Verdict::Fail, &e, 0.0);
    }
}

/// With a real token: one Chat turn that reads through the connection.
async fn ask_about(chat: &AppClient, row: &Connector) -> String {
    let Ok(mut session) = turns::open(chat, None).await else {
        return "no session".into();
    };
    let ask = format!(
        "Using my {} connection, list one thing you can see there.",
        row.name
    );
    let turn = turns::say(chat, &mut session, &ask, TURN, None).await;
    format!("turn: {}", turn.says())
}

fn token(key: &str) -> Option<String> {
    let name = format!("ISONOMIC_QA_TOKEN_{}", key.to_uppercase().replace('-', "_"));
    std::env::var(name).ok().filter(|t| !t.trim().is_empty())
}

fn host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split(['/', '?']).next().unwrap_or(rest).to_owned()
}
