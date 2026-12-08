// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine's services, onboarding through the window's own backend to
//! a first Chat answer, and what the Capsule keeps: a conversation, an
//! app's rows and files, across an engine restart.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use isonomic_client::Client;
use isonomic_proto::models::DownloadOutcome;
use isonomic_proto::sql::SqlValue;
use isonomic_proto::ServiceState;
use shell::onboarding::backend::{Backend, Choices};
use shell::workspace::Workspace;

use crate::stack::{Config, Results, Stack, Verdict};
use crate::turns;

const TURN: Duration = Duration::from_secs(600);

fn secs(begun: Instant) -> f64 {
    begun.elapsed().as_secs_f64()
}

/// Each service the engine reports, its profile, the ID, and Quit.
pub fn services(config: &Config) {
    let results = config.results();
    let stack = Stack::start(config);
    let started = format!(
        "connected and database healthy in {:.1} s",
        stack.started.as_secs_f64()
    );
    results.record(
        "service",
        "engine start",
        Verdict::Pass,
        &started,
        stack.started.as_secs_f64(),
    );
    let shell = stack.client();
    stack.runtime.block_on(async {
        // Services that start on their own get a moment to come up.
        tokio::time::sleep(Duration::from_secs(5)).await;
        match shell.status().await {
            Ok(status) => {
                for service in &status.services {
                    let verdict = match service.state {
                        ServiceState::Healthy => Verdict::Pass,
                        _ => Verdict::Fail,
                    };
                    let detail = format!("{:?}", service.state);
                    results.record("service", &service.name, verdict, &detail, 0.0);
                }
                let names: Vec<_> = status.services.iter().map(|s| s.name.clone()).collect();
                for wanted in ["postgres", "cache"] {
                    if !names.iter().any(|n| n == wanted) {
                        let detail = format!("not reported; reported: {names:?}");
                        results.record("service", wanted, Verdict::Fail, &detail, 0.0);
                    }
                }
            }
            Err(e) => results.record(
                "service",
                "system.status",
                Verdict::Fail,
                &e.to_string(),
                0.0,
            ),
        }
        let (verdict, detail) = match shell.profile().await {
            Ok(p) if p.total_memory_bytes > 0 => (
                Verdict::Pass,
                format!("{} ({} GB)", p.profile, p.total_memory_bytes >> 30),
            ),
            Ok(p) => (Verdict::Fail, format!("{p:?}")),
            Err(e) => (Verdict::Fail, e.to_string()),
        };
        results.record("service", "hardware profile", verdict, &detail, 0.0);
        let (verdict, detail) = match shell.models().recommended(None).await {
            Ok(r) => (
                Verdict::Pass,
                format!("{} for profile {}", r.model, r.profile),
            ),
            Err(e) => (Verdict::Fail, e.to_string()),
        };
        results.record("service", "recommended model", verdict, &detail, 0.0);
    });
    let begun = Instant::now();
    stack.stop();
    let left = leftovers(config);
    let verdict = match left.is_empty() {
        true => Verdict::Pass,
        false => Verdict::Fail,
    };
    let detail = match left.is_empty() {
        true => "the engine and its services stopped; nothing left running".to_owned(),
        false => format!("still running: {left:?}"),
    };
    results.record("service", "quit", verdict, &detail, secs(begun));
}

/// Processes still running from this Capsule, a moment after Quit.
pub fn leftovers(config: &Config) -> Vec<String> {
    std::thread::sleep(Duration::from_secs(2));
    // The path, then a separator or the end, so that a Capsule whose name
    // only starts the same (the memory suite's) is not counted.
    let pattern = format!("{}(/|[[:space:]]|$)", config.capsule.to_string_lossy());
    let output = std::process::Command::new("pgrep")
        .args(["-a", "-f"])
        .arg(pattern)
        .output();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let me = std::process::id().to_string();
    text.unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with(&format!("{me} ")) && !line.contains("pgrep"))
        .map(str::to_owned)
        .collect()
}

/// Onboarding as the window runs it, then Chat's first answer.
pub fn onboarding(config: &Config, stack: &Stack, backend: Arc<dyn Backend>) -> Option<String> {
    let results = config.results();
    let suite = "onboarding";
    let record = |item: &str, outcome: Result<String, String>, begun: Instant| match outcome {
        Ok(detail) => results.record(suite, item, Verdict::Pass, &detail, secs(begun)),
        Err(detail) => results.record(suite, item, Verdict::Fail, &detail, secs(begun)),
    };
    stack.runtime.block_on(async {
        let begun = Instant::now();
        record(
            "terms",
            backend.accept_terms().await.map(|()| "kept".into()),
            begun,
        );
        let begun = Instant::now();
        let account = backend.create_account().await;
        record(
            "isonomic id",
            account.map(|a| format!("{} (made now: {})", a.id, a.created)),
            begun,
        );
        let begun = Instant::now();
        let kit = backend.recovery_kit().await;
        record(
            "recovery kit",
            kit.map(|k| format!("a {} byte document for {}", k.document.len(), k.id)),
            begun,
        );
        let begun = Instant::now();
        record(
            "kit saved",
            backend.kit_saved().await.map(|()| "kept".into()),
            begun,
        );
        let begun = Instant::now();
        let catalog = backend.catalogue().await;
        let first = catalog
            .as_ref()
            .ok()
            .and_then(|c| c.models.iter().find(|m| m.first).map(|m| m.id.clone()));
        record(
            "models listed",
            catalog.map(|c| {
                let fit = c.models.iter().filter(|m| m.fits).count();
                format!("{} models, {fit} fit; first {first:?}", c.models.len())
            }),
            begun,
        );
        let first = first?;
        let begun = Instant::now();
        let choices = Choices {
            models: vec![first.clone()],
            integrations: vec![],
            start_at_login: false,
            web_access: false,
            snapshots: true,
        };
        record(
            "finish",
            backend.finish(choices).await.map(|()| "kept".into()),
            begun,
        );
        let begun = Instant::now();
        record("first model", fetch(&*backend, &first).await, begun);
        let begun = Instant::now();
        let shell = stack.client();
        let chat = turns::chat(&shell).await;
        let answer = match turns::open(&chat, None).await {
            Err(e) => Err(e),
            Ok(mut session) => {
                let ask = "What is 7 times 6? Answer with the number.";
                let turn = turns::say(&chat, &mut session, ask, TURN, None).await;
                match turn.ended() && turn.text.contains("42") {
                    true => Ok(turn.says()),
                    false => Err(format!("{}; end {}", turn.says(), turn.end)),
                }
            }
        };
        record("chat answers", answer, begun);
        Some(first)
    })
}

/// A model fetched through the window's path, if it is not there yet.
pub async fn fetch(workspace: &dyn Workspace, id: &str) -> Result<String, String> {
    let mut stream = workspace.download(id);
    while let Some(progress) = stream.next().await {
        let progress = progress?;
        match progress.outcome {
            Some(DownloadOutcome::Installed) => {
                return Ok(format!("{id}: {} bytes in place", progress.received_bytes))
            }
            Some(outcome) => return Err(format!("{outcome:?}: {:?}", progress.error)),
            None => {}
        }
    }
    Err("the download stream ended".into())
}

/// A plain fact, nothing a model would hold back.
const CODE: &str = "Biscuit";

/// Part one: a fact said and recalled in one conversation, and rows and a
/// file stored, all noted for part two.
pub async fn remember(shell: &Client, results: &Results) -> serde_json::Value {
    let suite = "memory";
    let chat = turns::chat(shell).await;
    let mut kept = serde_json::json!({});
    let begun = Instant::now();
    match turns::open(&chat, None).await {
        Err(e) => results.record(suite, "within a conversation", Verdict::Fail, &e, 0.0),
        Ok(mut session) => {
            let tell = format!("My cat is called {CODE}. Just say OK.");
            let told = turns::say(&chat, &mut session, &tell, TURN, None).await;
            eprintln!("told: {}", told.says());
            let ask = "What is my cat called? Reply with the name only.";
            let turn = turns::say(&chat, &mut session, ask, TURN, None).await;
            let verdict = match turn.text.contains(CODE) {
                true => Verdict::Pass,
                false => Verdict::Fail,
            };
            results.record(
                suite,
                "within a conversation",
                verdict,
                &turn.says(),
                secs(begun),
            );
            kept["session"] = serde_json::to_value(&session.id).unwrap_or_default();
        }
    }
    let sql = chat.sql();
    let stored = async {
        sql.execute(
            "CREATE TABLE IF NOT EXISTS qa_notes (id BIGINT, body TEXT)",
            vec![],
        )
        .await?;
        sql.execute("DELETE FROM qa_notes", vec![]).await?;
        sql.execute(
            "INSERT INTO qa_notes (id, body) VALUES ($1, $2)",
            vec![
                SqlValue::Int(1),
                SqlValue::Text("kept across a restart".into()),
            ],
        )
        .await
    };
    match stored.await {
        Ok(_) => kept["row"] = true.into(),
        Err(e) => results.record(suite, "app rows", Verdict::Fail, &e.to_string(), 0.0),
    }
    // Chat stores no files, so an app that asks for them does.
    let put = async {
        let files = files_app(shell).await?;
        let info = files
            .blobs()
            .put("text/plain", b"a file kept in the Capsule")
            .await;
        info.map_err(|e| e.to_string())
    };
    match put.await {
        Ok(info) => kept["blob"] = serde_json::to_value(&info.handle).unwrap_or_default(),
        Err(e) => results.record(suite, "app files", Verdict::Fail, &e, 0.0),
    }
    if let Ok(id) = shell.identity().await {
        kept["identity"] = serde_json::to_value(format!("{id:?}")).unwrap_or_default();
    }
    kept
}

/// Part two, on a restarted engine: each kept thing is still there.
pub async fn recall(shell: &Client, kept: &serde_json::Value, results: &Results) {
    let suite = "memory";
    let chat = turns::chat(shell).await;
    let begun = Instant::now();
    if let Ok(id) = serde_json::from_value(kept["session"].clone()) {
        match turns::reopen(&chat, id).await {
            Err(e) => results.record(suite, "conversation after restart", Verdict::Fail, &e, 0.0),
            Ok((mut session, events)) => {
                let said_before = events.iter().any(|e| e.to_string().contains(CODE));
                let ask = "Remind me: what is my cat called? Reply with the name only.";
                let turn = turns::say(&chat, &mut session, ask, TURN, None).await;
                let verdict = match said_before && turn.text.contains(CODE) {
                    true => Verdict::Pass,
                    false => Verdict::Fail,
                };
                let detail = format!(
                    "{} events kept, the fact among them: {said_before}; {}",
                    events.len(),
                    turn.says()
                );
                results.record(
                    suite,
                    "conversation after restart",
                    verdict,
                    &detail,
                    secs(begun),
                );
            }
        }
    }
    if kept["row"] == true {
        let rows = chat
            .sql()
            .query("SELECT body FROM qa_notes WHERE id = 1", vec![])
            .await;
        let (verdict, detail) = match rows {
            Ok(r) if r.get(0, "body") == Some(&SqlValue::Text("kept across a restart".into())) => {
                (Verdict::Pass, "the row is there".to_owned())
            }
            Ok(r) => (
                Verdict::Fail,
                format!("{} rows, not the one kept", r.rows.len()),
            ),
            Err(e) => (Verdict::Fail, e.to_string()),
        };
        results.record(suite, "app rows after restart", verdict, &detail, 0.0);
    }
    if let Some(handle) = kept["blob"].as_str() {
        let got = async {
            let files = files_app(shell).await?;
            files.blobs().get(handle).await.map_err(|e| e.to_string())
        };
        let (verdict, detail) = match got.await {
            Ok((_, bytes)) if bytes == b"a file kept in the Capsule" => {
                (Verdict::Pass, "the same bytes".to_owned())
            }
            Ok((_, bytes)) => (Verdict::Fail, format!("{} other bytes", bytes.len())),
            Err(e) => (Verdict::Fail, e),
        };
        results.record(suite, "app files after restart", verdict, &detail, 0.0);
    }
    let now = shell.identity().await.map(|id| format!("{id:?}"));
    let (verdict, detail) = match (now, kept["identity"].as_str()) {
        (Ok(now), Some(before)) if now == before => (Verdict::Pass, "the same ID".to_owned()),
        (Ok(_), Some(_)) if !cfg!(target_os = "macos") => (
            Verdict::Blocked,
            "another ID: off macOS a test Capsule's keys are kept in memory only".to_owned(),
        ),
        (now, before) => (Verdict::Fail, format!("before {before:?}, now {now:?}")),
    };
    results.record(suite, "isonomic id after restart", verdict, &detail, 0.0);
}

/// Search by meaning: the default embedding model ranks a near word
/// above an unrelated one.
pub async fn embeddings(shell: &Client, backend: &dyn Workspace, results: &Results) {
    let begun = Instant::now();
    let model = "nomic-embed-text-v1.5-q4";
    let outcome = async {
        fetch(backend, model).await?;
        let input = vec!["a cat".into(), "a kitten".into(), "a tax invoice".into()];
        let v = shell
            .models()
            .embed(Some(model), input)
            .await
            .map_err(|e| e.to_string())?;
        let cos = |a: &[f32], b: &[f32]| {
            let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
            let norm = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>().sqrt();
            dot / (norm(a) * norm(b))
        };
        let (near, far) = (cos(&v[0], &v[1]), cos(&v[0], &v[2]));
        let detail = format!("cat~kitten {near:.2}, cat~invoice {far:.2}");
        match near > far {
            true => Ok(detail),
            false => Err(detail),
        }
    };
    let (verdict, detail) = match outcome.await {
        Ok(d) => (Verdict::Pass, d),
        Err(d) => (Verdict::Fail, d),
    };
    results.record(
        "memory",
        "embeddings rank by meaning",
        verdict,
        &detail,
        secs(begun),
    );
}

/// An app granted file storage, for the files the Capsule keeps.
async fn files_app(shell: &Client) -> Result<isonomic_client::AppClient, String> {
    let manifest = isonomic_proto::Manifest {
        id: "com.isonomic.qa-files".into(),
        name: "Files check".into(),
        version: "0.1.0".into(),
        icon: "dot".into(),
        capabilities: isonomic_proto::Capabilities {
            blobs: Some(Default::default()),
            ..Default::default()
        },
        schemas: vec![],
    };
    let token = shell
        .grant(manifest)
        .await
        .map_err(|e| format!("apps.grant: {e}"))?;
    Ok(shell.scoped(token))
}

/// A Capsule of its own for the memory suite, made and approved before
/// its restart: off macOS a test Capsule's keys live only as long as one
/// engine, so nothing new can be approved after a restart. The shared
/// Capsule's model files are linked in, not fetched again.
pub fn own_capsule(config: &Config) -> Config {
    let capsule = config.out.join("Capsule-memory");
    let _ = std::fs::remove_dir_all(&capsule);
    let (from, to) = (config.capsule.join("models"), capsule.join("models"));
    std::fs::create_dir_all(&to).expect("the models folder");
    for entry in std::fs::read_dir(&from).into_iter().flatten().flatten() {
        let _ = std::fs::hard_link(entry.path(), to.join(entry.file_name()));
    }
    Config {
        engine: config.engine.clone(),
        bundle: config.bundle.clone(),
        capsule,
        out: config.out.clone(),
        budget: config.budget,
    }
}
