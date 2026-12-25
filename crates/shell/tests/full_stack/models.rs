// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every model in the engine's catalogue, one at a time: fetched through
//! the window's download path, asked a question straight through the
//! model gateway and as a Chat turn (or asked for embeddings), then
//! removed, so a disk smaller than the catalogue still sees each one.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use isonomic_client::{AppClient, Client};
use isonomic_proto::models::{CatalogueEntry, DownloadOutcome, Message, StreamRequest};
use shell::workspace::Workspace;

use crate::stack::{free_bytes, Config, Results, Verdict};
use crate::turns;

const SUITE: &str = "model";
/// A large model on a CPU reads its prompt slowly; this is per turn.
const TURN: Duration = Duration::from_secs(900);
/// Kept installed after its check: by default the default chat model,
/// which the other suites use; `ISONOMIC_QA_KEEP` lists others, or is
/// `none` to free the disk for the largest models.
fn kept(config_default: &str, id: &str) -> bool {
    let keep = std::env::var("ISONOMIC_QA_KEEP").unwrap_or_default();
    (id == config_default && keep != "none") || keep.split(',').any(|k| k.trim() == id)
}

/// The catalogue entries this run is asked for, smallest first, less the
/// ones an earlier run already gave a verdict.
pub fn chosen(catalogue: &[CatalogueEntry], results: &Results) -> Vec<CatalogueEntry> {
    let wanted = std::env::var("ISONOMIC_QA_MODELS").unwrap_or_else(|_| "all".into());
    let redo = std::env::var_os("ISONOMIC_QA_REDO").is_some();
    let done = results.done(SUITE);
    let mut chosen: Vec<CatalogueEntry> = catalogue
        .iter()
        .filter(|e| wanted == "all" || wanted.split(',').any(|w| w.trim() == e.detail.info.id))
        .filter(|e| redo || !done.contains(&e.detail.info.id))
        .cloned()
        .collect();
    chosen.sort_by_key(|e| e.detail.size_bytes.unwrap_or(0));
    chosen
}

pub async fn run(
    config: &Config,
    shell: &Client,
    workspace: Arc<dyn Workspace>,
    default_chat: &str,
) {
    let results = config.results();
    let begun = Instant::now();
    let catalogue = shell.models().catalogue().await.expect("models.catalogue");
    let chat = turns::chat(shell).await;
    let ids: Vec<_> = catalogue
        .iter()
        .map(|e| e.detail.info.id.as_str())
        .collect();
    std::fs::write(config.out.join("catalogue.txt"), ids.join("\n")).expect("catalogue.txt");
    // A model the last run started and never finished (its time ran out)
    // is given that verdict, not tried for ever.
    let started = config.out.join("model-started.txt");
    if let Ok(id) = std::fs::read_to_string(&started) {
        if !id.is_empty() && !results.done(SUITE).contains(&id) {
            let detail = "the previous run reached its time limit during this model";
            results.record(SUITE, &id, Verdict::Fail, detail, 0.0);
            let _ = workspace.remove_model(&id).await;
        }
    }
    for entry in chosen(&catalogue, &results) {
        if begun.elapsed() > config.budget {
            eprintln!("budget spent: the rest wait for the next run");
            break;
        }
        let id = entry.detail.info.id.clone();
        std::fs::write(&started, &id).expect("model-started.txt");
        let begun_model = Instant::now();
        let (verdict, detail) = one(config, shell, &chat, &*workspace, &entry).await;
        let fetched = !matches!(verdict, Verdict::Blocked) || detail.contains("fetched");
        let removed = match kept(default_chat, &id) || !fetched {
            true => String::new(),
            false => match workspace.remove_model(&id).await {
                Ok(()) => String::new(),
                Err(e) if verdict == Verdict::Blocked => format!("; remove: {e}"),
                Err(e) => format!("; FAILED to remove: {e}"),
            },
        };
        let secs = begun_model.elapsed().as_secs_f64();
        results.record(SUITE, &id, verdict, &format!("{detail}{removed}"), secs);
        std::fs::write(&started, "").expect("model-started.txt");
    }
}

async fn one(
    config: &Config,
    shell: &Client,
    chat: &AppClient,
    workspace: &dyn Workspace,
    entry: &CatalogueEntry,
) -> (Verdict, String) {
    let id = &entry.detail.info.id;
    let size = entry.detail.size_bytes.unwrap_or(0);
    let fits = match entry.fits {
        true => "fits",
        false => "does not fit",
    };
    let free = free_bytes(&config.capsule);
    let installed = !matches!(
        entry.detail.state,
        isonomic_proto::models::ModelState::NotInstalled
    );
    if !installed && size + (1 << 30) > free {
        let gb = |b: u64| b as f64 / 1e9;
        return (
            Verdict::Blocked,
            format!(
                "disk: {:.1} GB model, {:.1} GB free ({fits})",
                gb(size),
                gb(free)
            ),
        );
    }
    let mut said = vec![format!("{:.2} GB, {fits}", size as f64 / 1e9)];
    if !installed {
        match fetch(workspace, id).await {
            Ok(note) => said.push(note),
            // The engine's own free-space check refusing is a disk too small.
            Err(e) if e.contains("free disk space") => {
                return (Verdict::Blocked, format!("disk: {e}"))
            }
            Err(e) => return (Verdict::Fail, format!("download: {e}")),
        }
    }
    let info = &entry.detail.info;
    let mut verdict = Verdict::Pass;
    if info.supports("embeddings") {
        match shell
            .models()
            .embed(Some(id), vec!["a cat".into(), "a dog".into()])
            .await
        {
            Ok(v) if v.len() == 2 && !v[0].is_empty() && v[0].len() == v[1].len() => {
                said.push(format!("embeddings 2 x {}", v[0].len()))
            }
            Ok(v) => {
                verdict = Verdict::Fail;
                said.push(format!("embeddings malformed: {} vectors", v.len()));
            }
            Err(e) => {
                verdict = refused(&e.to_string(), entry.fits);
                said.push(format!("models.embed: {e}"));
            }
        }
    }
    if info.supports("chat") {
        match direct(shell, id).await {
            Ok(text) => said.push(format!("gateway answered \"{}\"", cut(&text))),
            Err(e) => {
                verdict = worse(verdict, refused(&e, entry.fits));
                said.push(format!("gateway: {e}"));
            }
        }
        let (v, note) = chat_turn(chat, id).await;
        verdict = worse(verdict, v);
        said.push(note);
    }
    (verdict, said.join("; "))
}

/// Through the window's download path, to the end.
async fn fetch(workspace: &dyn Workspace, id: &str) -> Result<String, String> {
    let begun = Instant::now();
    let mut stream = workspace.download(id);
    let mut last = None;
    while let Some(progress) = stream.next().await {
        let progress = progress?;
        match progress.outcome {
            Some(DownloadOutcome::Installed) => {
                let secs = begun.elapsed().as_secs_f64();
                let mb = progress.received_bytes as f64 / 1e6;
                return Ok(format!("fetched in {secs:.0} s ({:.0} MB/s)", mb / secs));
            }
            Some(DownloadOutcome::Failed) => {
                return Err(progress
                    .error
                    .map_or("failed".into(), |e| format!("{:?}: {}", e.code, e.message)))
            }
            Some(other) => return Err(format!("{other:?}")),
            None => last = Some(progress.received_bytes),
        }
    }
    Err(format!("the stream ended at {last:?} bytes"))
}

/// One message straight to the model gateway, as Inference serves it,
/// with reasoning off. A model that always reasons refuses that, rightly,
/// so it is asked again with reasoning on and room to reason.
async fn direct(shell: &Client, id: &str) -> Result<String, String> {
    match ask(shell, id, false).await {
        // Only the engine's refusal is asked about again, never an answer
        // that was wrong: that is the model's own failure.
        Err(Failed::Refused(e)) if e.to_lowercase().contains("reason") => ask(shell, id, true)
            .await
            .map_err(|again| format!("{e}; with reasoning on: {}", again.said())),
        answer => answer.map_err(|e| e.said()),
    }
}

/// How a direct call failed: the engine refused it, or what came back was
/// not the answer asked for.
enum Failed {
    Refused(String),
    Answer(String),
}

impl Failed {
    fn said(self) -> String {
        match self {
            Failed::Refused(e) | Failed::Answer(e) => e,
        }
    }
}

async fn ask(shell: &Client, id: &str, reasoning: bool) -> Result<String, Failed> {
    let request = StreamRequest {
        model: Some(id.to_owned()),
        messages: vec![Message::user("Reply with the one word: pong")],
        tools: vec![],
        temperature: Some(0.0),
        max_tokens: Some(if reasoning { 4096 } else { 512 }),
        reasoning: Some(reasoning),
        project: None,
    };
    let refused = |e: String| Failed::Refused(e);
    let mut stream = shell
        .models()
        .stream(request)
        .await
        .map_err(|e| refused(e.to_string()))?;
    let (mut text, mut stop, mut reasoning) = (String::new(), None, 0);
    let read = async {
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| refused(e.to_string()))?;
            text.push_str(&chunk.text);
            reasoning += chunk.reasoning.as_deref().map_or(0, str::len);
            if let Some(e) = chunk.error {
                return Err(refused(format!("{:?}: {}", e.code, e.message)));
            }
            if chunk.stop.is_some() {
                stop = chunk.stop;
            }
        }
        Ok(())
    };
    tokio::time::timeout(TURN, read)
        .await
        .map_err(|_| Failed::Answer(format!("no answer within {} s", TURN.as_secs())))??;
    let stop = format!("{stop:?}, {reasoning} bytes of reasoning");
    match text.trim().is_empty() {
        true => Err(Failed::Answer(format!("an empty answer, stop {stop}"))),
        false if !text.to_lowercase().contains("pong") => Err(Failed::Answer(format!(
            "not the word asked for: \"{}\"",
            cut(&text)
        ))),
        false => Ok(text),
    }
}

/// A Chat turn on this model: the answer has to be right.
async fn chat_turn(chat: &AppClient, id: &str) -> (Verdict, String) {
    let mut session = match turns::open(chat, Some(id)).await {
        Ok(session) => session,
        Err(e) => return (Verdict::Fail, format!("chat: {e}")),
    };
    let question = "What is the capital of France? Answer in one word.";
    let turn = turns::say(chat, &mut session, question, TURN, None).await;
    // One word was asked for: a long ramble that happens to name it is a
    // model not following the conversation.
    let right = turn.text.to_lowercase().contains("paris") && turn.text.chars().count() <= 200;
    let verdict = match (turn.ended(), right) {
        (true, true) => Verdict::Pass,
        _ => Verdict::Fail,
    };
    let end = match turn.ended() {
        true => format!("stop {}", turn.end["stop"]),
        false => turn.end.to_string(),
    };
    let reason = turn.end["reason"].as_str().unwrap_or_default();
    (verdict, format!("chat {end} {reason}: {}", turn.says()))
}

/// A refusal by the memory gate for a model the catalogue says does not
/// fit is the engine doing its job; any other error is a failure.
fn refused(error: &str, fits: bool) -> Verdict {
    match !fits && error.contains("memory") {
        true => Verdict::Blocked,
        false => Verdict::Fail,
    }
}

fn worse(a: Verdict, b: Verdict) -> Verdict {
    match (a, b) {
        (Verdict::Fail, _) | (_, Verdict::Fail) => Verdict::Fail,
        (Verdict::Blocked, _) | (_, Verdict::Blocked) => Verdict::Blocked,
        _ => Verdict::Pass,
    }
}

fn cut(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(80).collect()
}
