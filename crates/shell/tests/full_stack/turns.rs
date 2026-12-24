// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A Chat turn as Chat takes one: Chat's grant, a session of the `chat`
//! preset on a chosen model, the person's words, and the events read
//! until the turn ends. Approvals are decided as the person would, with
//! a user-action token.

use std::time::{Duration, Instant};

use isonomic_client::{AppClient, Client, SessionStream, SessionUpdate};
use isonomic_proto::agents::{CreateSession, DecisionInput, PresetId, SessionId};
use isonomic_proto::manifest::{AgentsAccess, ModelAccess, Schema, SqlAccess};
use isonomic_proto::{Capabilities, Manifest};
use serde_json::Value;

/// Chat's id, so the engine treats these turns as Chat's.
pub const CHAT: &str = "com.isonomic.chat";

/// Chat's manifest, as Chat declares it.
pub fn chat_manifest() -> Manifest {
    Manifest {
        id: CHAT.into(),
        name: "Chat".into(),
        version: "0.1.0".into(),
        icon: "chat".into(),
        capabilities: Capabilities {
            agents: Some(AgentsAccess::default()),
            models: Some(ModelAccess {
                any: true,
                ..Default::default()
            }),
            sql: Some(SqlAccess::default()),
            ..Default::default()
        },
        schemas: vec![Schema {
            name: "chat".into(),
        }],
    }
}

pub async fn chat(shell: &Client) -> AppClient {
    let token = shell.grant(chat_manifest()).await.expect("Chat is granted");
    shell.scoped(token)
}

/// What one turn did.
#[derive(Debug, Default)]
pub struct Turn {
    /// The reply's text, reasoning left out.
    pub text: String,
    /// Every event's type, in order.
    pub kinds: Vec<String>,
    /// The names of the tools the model called.
    pub tools: Vec<String>,
    /// The `turn.end` event, or why there was none.
    pub end: Value,
    pub secs: f64,
    /// Seconds to the first streamed text.
    pub first: Option<f64>,
    pub approvals: usize,
}

impl Turn {
    pub fn ended(&self) -> bool {
        self.kinds.iter().any(|k| k == "turn.end")
    }

    /// One line for the results file.
    pub fn says(&self) -> String {
        let text: String = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let cut: String = text.chars().take(160).collect();
        format!(
            "{:.1} s (first text {}), tools {:?}, reply \"{cut}\"",
            self.secs,
            self.first.map_or("none".into(), |s| format!("{s:.1} s")),
            self.tools
        )
    }
}

pub struct Session {
    pub id: SessionId,
    stream: SessionStream,
}

pub async fn open(app: &AppClient, model: Option<&str>) -> Result<Session, String> {
    let id = app
        .agents()
        .create_with(CreateSession {
            preset: PresetId::new("chat"),
            title: None,
            location_opt_in: false,
            model: model.map(str::to_owned),
            project: None,
            components: None,
            batch: false,
        })
        .await
        .map_err(|e| format!("sessions.create: {e}"))?;
    let stream = app
        .agents()
        .subscribe(&id, 0)
        .await
        .map_err(|e| format!("sessions.subscribe: {e}"))?;
    Ok(Session { id, stream })
}

/// Reopen a session a previous engine kept, reading it from the start.
pub async fn reopen(app: &AppClient, id: SessionId) -> Result<(Session, Vec<Value>), String> {
    app.agents()
        .open(&id)
        .await
        .map_err(|e| format!("sessions.open: {e}"))?;
    let mut stream = app
        .agents()
        .subscribe(&id, 0)
        .await
        .map_err(|e| format!("sessions.subscribe: {e}"))?;
    let mut events = Vec::new();
    // The kept events arrive at once; a quiet second means all are in.
    while let Ok(Some(update)) = tokio::time::timeout(Duration::from_secs(2), stream.next()).await {
        if let SessionUpdate::Event(event) = update {
            events.push(serde_json::to_value(&*event).unwrap_or_default());
        }
    }
    Ok((Session { id, stream }, events))
}

/// Say `words` and read until the turn ends or `limit` passes. With the
/// window's client in `allow`, an approval is granted as the person
/// grants it: the window mints the user-action token. Without, none is
/// expected and any is left to time out.
pub async fn say(
    app: &AppClient,
    session: &mut Session,
    words: &str,
    limit: Duration,
    allow: Option<&Client>,
) -> Turn {
    let begun = Instant::now();
    let mut turn = Turn::default();
    if let Err(e) = app.agents().send_text(&session.id, words).await {
        turn.end = Value::String(format!("sessions.send: {e}"));
        return turn;
    }
    loop {
        let left = limit.saturating_sub(begun.elapsed());
        let next = tokio::time::timeout(left, session.stream.next()).await;
        let update = match next {
            Err(_) => {
                turn.end = Value::String(format!("no turn end within {} s", limit.as_secs()));
                break;
            }
            Ok(None) => {
                turn.end = Value::String("the stream stopped".into());
                break;
            }
            Ok(Some(update)) => update,
        };
        match update {
            SessionUpdate::Delta(_) => {
                turn.first.get_or_insert(begun.elapsed().as_secs_f64());
            }
            SessionUpdate::Event(event) => {
                let event = serde_json::to_value(&*event).unwrap_or_default();
                let kind = event["type"].as_str().unwrap_or_default().to_owned();
                match kind.as_str() {
                    "assistant" => turn.text.push_str(&texts(&event)),
                    "tool.call" => turn.tools.push(tool_name(&event)),
                    "approval.request" => {
                        turn.approvals += 1;
                        if let Some(window) = allow {
                            allow_all(window, app, &session.id).await;
                        }
                    }
                    _ => {}
                }
                let end = kind == "turn.end";
                turn.kinds.push(kind);
                if end {
                    turn.end = event;
                    break;
                }
            }
            SessionUpdate::Ended(reason) => {
                turn.end = Value::String(format!("session ended: {reason:?}"));
                break;
            }
            SessionUpdate::Gap { after, next } => turn.kinds.push(format!("gap {after}..{next}")),
            SessionUpdate::Behind { after } => {
                turn.end = Value::String(format!("the stream fell behind after {after}"));
                break;
            }
            _ => turn.kinds.push("update from a newer engine".into()),
        }
    }
    turn.secs = begun.elapsed().as_secs_f64();
    turn
}

/// Allow every approval pending in `session`, as the person does in the
/// window: the window mints the token, the app decides with it.
async fn allow_all(window: &Client, app: &AppClient, session: &SessionId) {
    let Ok(pending) = app.agents().approvals(Some(CHAT)).await else {
        return;
    };
    for approval in pending.into_iter().filter(|p| &p.session == session) {
        let id = approval.request.approval.clone();
        let token = match window.agents().user_action(session, &id, Some(CHAT)).await {
            Ok(token) => token,
            Err(e) => {
                eprintln!("approvals.user_action: {e}");
                continue;
            }
        };
        let decided = app
            .agents()
            .decide(session, &id, DecisionInput::Allow, Some(&token))
            .await;
        if let Err(e) = decided {
            eprintln!("approvals.decide: {e}");
        }
    }
}

/// The text blocks of an `assistant` event.
pub fn texts(event: &Value) -> String {
    event["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect()
}

fn tool_name(event: &Value) -> String {
    ["tool", "name"]
        .iter()
        .find_map(|key| event[*key].as_str())
        .unwrap_or("?")
        .to_owned()
}
