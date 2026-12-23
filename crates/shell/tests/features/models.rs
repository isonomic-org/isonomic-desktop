// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Model install and Chat over the real engine, through the Models page's
//! own workspace (`shell::workspace::engine::EngineWorkspace`): the
//! catalogue as its rows, a download cancelled and one refused, then each
//! chosen catalogue entry downloaded, asked a question, given a Chat turn
//! (a session on that model), and removed.
//!
//! Which entries: `ISONOMIC_E2E_MODELS` is `smallest` (the smallest chat
//! and embeddings entries that fit), `fits` (every entry that fits), or a
//! comma list of catalogue numbers (1 is the first) or model ids. Unset,
//! only the catalogue and the refusals run. Entries run one at a time and
//! are removed after, so the disk holds one model at once.

use std::time::{Duration, Instant};

use futures::StreamExt as _;
use isonomic_client::{AppClient, SessionUpdate};
use isonomic_proto::agents::{CreateSession, PresetId};
use isonomic_proto::models::{DownloadOutcome, Message, StreamRequest};
use shell::workspace::engine::EngineWorkspace;
use shell::workspace::{Model, Workspace};

use crate::apps::chat_like;
use crate::rig::{var, within, Rig, Tally, CALL};

/// Entries known to fail, by model id (catalogue numbers move when the
/// catalogue changes), with the issue or the reason.
const KNOWN: &[(&str, &str)] = &[(
    "qwen3.5-0.8b",
    "the smallest chat model answers the Chat turn's sum wrongly",
)];
/// Entries whose stopped turn cannot be continued, filed, by model id.
const KNOWN_CONTINUE: &[(&str, &str)] = &[];

/// The model's reasoning leaking into the reply shows as its closing tag.
fn leaks_reasoning(text: &str) -> bool {
    text.contains("</think>")
}

/// One large model's download, on a slow line.
const DOWNLOAD: Duration = Duration::from_secs(3600);
/// One answer, the model's load included, on a machine with no GPU.
const ANSWER: Duration = Duration::from_secs(900);

#[test]
fn models_page_install_and_chat_on_every_chosen_entry() {
    let Some(rig) = Rig::start("models") else {
        return;
    };
    let mut t = Tally::new("models");
    rig.healthy();
    let page = EngineWorkspace::new(rig.client());
    let catalog = rig
        .block_on(within(CALL, "catalogue", page.catalogue()))
        .unwrap();
    let rows = catalog.models.clone();
    let fitting = rows.iter().filter(|m| m.fits).count();
    t.check(
        "the catalogue lists the library",
        !rows.is_empty(),
        format!("{} entries, {fitting} fit this machine", rows.len()),
    );
    t.check(
        "its tabs are the kinds it has",
        !catalog.tabs().is_empty(),
        catalog.tabs().join(", "),
    );
    t.check(
        "a row that does not fit says why",
        rows.iter()
            .filter(|m| !m.fits)
            .all(|m| !m.reason().is_empty()),
        "",
    );
    t.check(
        "exactly one entry is recommended first",
        rows.iter().filter(|m| m.first).count() == 1,
        format!("{}", rows.iter().filter(|m| m.first).count()),
    );
    let refused: Vec<_> = rig.call(page.download("no-such-model").collect());
    let installed = refused
        .iter()
        .any(|step| matches!(step, Ok(p) if p.outcome == Some(DownloadOutcome::Installed)));
    let ended_refused = match refused.last() {
        Some(Err(_)) => true,
        Some(Ok(p)) => p.outcome == Some(DownloadOutcome::Failed),
        None => false,
    };
    t.check(
        "downloading a model not in the catalogue is refused",
        !installed && ended_refused,
        format!("{:?}", refused.last()),
    );
    let removed = rig.block_on(within(CALL, "remove", page.remove_model("no-such-model")));
    t.check(
        "removing a model not installed is refused",
        removed.is_err(),
        "",
    );

    let client = rig.client();
    let app = client.scoped(
        rig.call(client.grant(chat_like("com.isonomic.features.chat")))
            .unwrap(),
    );
    let chosen = chosen(&rows);
    if chosen.is_empty() {
        t.skip(
            "model downloads, answers and Chat turns",
            "ISONOMIC_E2E_MODELS is not set",
        );
    }
    if let Some(first) = chosen.iter().find(|(_, m)| m.fits) {
        cancelled_download(&rig, &page, first, &mut t);
    }
    for (number, model) in chosen {
        let label = format!("#{number} {}", model.id);
        if !model.fits {
            t.skip(&label, &format!("does not fit: {}", model.reason()));
            continue;
        }
        let started = Instant::now();
        let outcome = rig.block_on(within(DOWNLOAD, "download", async {
            let mut steps = page.download(&model.id);
            let mut last = None;
            while let Some(step) = steps.next().await {
                last = Some(step.clone());
                if step.is_err() {
                    break;
                }
            }
            last
        }));
        let installed =
            matches!(&outcome, Some(Ok(p)) if p.outcome == Some(DownloadOutcome::Installed));
        if !t.check(
            &format!("{label} downloads"),
            installed,
            format!("{:?} {outcome:?}", started.elapsed()),
        ) {
            continue;
        }
        let is_listed = listed(&rig, &page, &model.id);
        t.check(
            &format!("{label} is listed installed"),
            is_listed == Some(true),
            "",
        );
        if model.kind == "Embeddings" {
            let vectors = rig.block_on(within(
                ANSWER,
                "embed",
                app.models()
                    .embed(Some(&model.id), vec!["one".into(), "two".into()]),
            ));
            let ok = vectors
                .as_ref()
                .is_ok_and(|v| v.len() == 2 && !v[0].is_empty() && v[0].len() == v[1].len());
            let dims = vectors
                .as_ref()
                .map_or(0, |v| v.first().map_or(0, Vec::len));
            t.check(
                &format!("{label} embeds"),
                ok,
                format!("{dims} dimensions {:?}", vectors.err()),
            );
        } else {
            let known = KNOWN
                .iter()
                .find(|(known, _)| *known == model.id)
                .map(|(_, issue)| *issue);
            let answered = answer(&rig, &app, &model.id, &label, known, &mut t);
            chat_turn(&rig, &app, &model.id, &label, answered, known, &mut t);
        }
        let gone = rig.block_on(within(CALL, "remove", page.remove_model(&model.id)));
        let listed = listed(&rig, &page, &model.id);
        t.check(
            &format!("{label} is removed"),
            gone.is_ok() && listed == Some(false),
            format!("{gone:?}"),
        );
    }
    t.finish();
}

/// The entries `ISONOMIC_E2E_MODELS` names, with their catalogue numbers.
fn chosen(rows: &[Model]) -> Vec<(usize, Model)> {
    let numbered = rows.iter().cloned().enumerate().map(|(i, m)| (i + 1, m));
    let Some(choice) = var("MODELS") else {
        return Vec::new();
    };
    match choice.trim() {
        "fits" => numbered.filter(|(_, m)| m.fits).collect(),
        "smallest" => {
            let mut picked = Vec::new();
            for embeddings in [false, true] {
                let smallest = numbered
                    .clone()
                    .filter(|(_, m)| m.fits && (m.kind == "Embeddings") == embeddings)
                    .min_by_key(|(_, m)| m.size_bytes.unwrap_or(u64::MAX));
                picked.extend(smallest);
            }
            picked
        }
        list => {
            let wanted: Vec<&str> = list.split(',').map(str::trim).collect();
            numbered
                .filter(|(n, m)| wanted.iter().any(|w| *w == n.to_string() || *w == m.id))
                .collect()
        }
    }
}

fn listed(rig: &Rig, page: &EngineWorkspace, id: &str) -> Option<bool> {
    let catalog = rig
        .block_on(within(CALL, "catalogue", page.catalogue()))
        .ok()?;
    catalog
        .models
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.installed)
}

/// Install the smallest embeddings model that fits this machine, for
/// checks that embed without naming a model. Says whether it did.
pub fn install_smallest_embeddings(rig: &Rig, t: &mut Tally) -> bool {
    let page = EngineWorkspace::new(rig.client());
    let catalog = rig.block_on(within(CALL, "catalogue", page.catalogue()));
    let smallest = catalog.ok().and_then(|catalog| {
        catalog
            .models
            .into_iter()
            .filter(|m| m.fits && m.kind == "Embeddings")
            .min_by_key(|m| m.size_bytes.unwrap_or(u64::MAX))
    });
    let Some(model) = smallest else {
        t.check("an embeddings model fits this machine", false, "");
        return false;
    };
    let outcome = rig.block_on(within(DOWNLOAD, "download", async {
        let mut steps = page.download(&model.id);
        let mut last = None;
        while let Some(step) = steps.next().await {
            let failed = step.is_err();
            last = Some(step);
            if failed {
                break;
            }
        }
        last
    }));
    let installed =
        matches!(&outcome, Some(Ok(p)) if p.outcome == Some(DownloadOutcome::Installed));
    t.check(
        &format!("{} installs for the checks", model.id),
        installed,
        format!("{outcome:?}"),
    );
    installed
}

/// A download stopped at its first progress leaves the model not installed.
fn cancelled_download(
    rig: &Rig,
    page: &EngineWorkspace,
    (_, model): &(usize, Model),
    t: &mut Tally,
) {
    let client = rig.client();
    let result = rig.block_on(within(DOWNLOAD, "cancel", async {
        let mut steps = page.download(&model.id);
        let first = steps.next().await;
        let cancelled = shell::downloads::cancel(&client, &model.id).await;
        let mut last = first;
        while let Some(step) = steps.next().await {
            last = Some(step);
        }
        (cancelled, last)
    }));
    let ended = matches!(&result.1, Some(Ok(p)) if p.outcome == Some(DownloadOutcome::Cancelled));
    t.check(
        "a download stopped part way ends cancelled",
        result.0.is_ok() && ended,
        format!("{:?}", result.1),
    );
    t.check(
        "a cancelled model is not installed",
        listed(rig, page, &model.id) == Some(false),
        "",
    );
}

/// One question straight to the model, as an app asks it.
fn answer(
    rig: &Rig,
    app: &AppClient,
    id: &str,
    label: &str,
    known: Option<&str>,
    t: &mut Tally,
) -> bool {
    let started = Instant::now();
    let request = StreamRequest {
        model: Some(id.to_owned()),
        messages: vec![Message::user(
            "What is the capital of France? Answer in one word.",
        )],
        max_tokens: Some(512),
        ..Default::default()
    };
    let text = rig.block_on(within(ANSWER, "models.stream", async {
        app.models().stream(request).await?.text().await
    }));
    let ok = text
        .as_ref()
        .is_ok_and(|text| text.to_lowercase().contains("paris"));
    let detail = format!(
        "{:?}: {:?}",
        started.elapsed(),
        text.map(|s| s.chars().take(80).collect::<String>())
    );
    verdict(t, &format!("{label} answers"), known, ok, detail);
    ok
}

/// A check, or a known failure when the entry has an open issue.
fn verdict(t: &mut Tally, check: &str, known: Option<&str>, ok: bool, detail: String) {
    match known {
        Some(issue) => t.known(check, issue, ok, detail),
        None => {
            t.check(check, ok, detail);
        }
    }
}

/// A Chat turn on this model; then, when the model answers, a second turn
/// stopped at its first text and continued, as Chat's Stop and Continue do.
fn chat_turn(
    rig: &Rig,
    app: &AppClient,
    id: &str,
    label: &str,
    stop: bool,
    known: Option<&str>,
    t: &mut Tally,
) {
    let agents = app.agents();
    let request = CreateSession {
        preset: PresetId::new("chat"),
        title: None,
        location_opt_in: false,
        model: Some(id.to_owned()),
        project: None,
        components: None,
        batch: false,
    };
    let session = match rig.block_on(within(CALL, "sessions.create", agents.create_with(request))) {
        Ok(session) => session,
        Err(e) => {
            t.check(&format!("{label} Chat session"), false, e.to_string());
            return;
        }
    };
    let mut stream = rig.call(agents.subscribe(&session, 0)).unwrap();
    let started = Instant::now();
    rig.call(agents.send_text(&session, PROMPT)).unwrap();
    let (text, end, why, _) = rig.block_on(turn(app, &session, &mut stream, false));
    let ok = end.as_deref() == Some("done") && text.contains('5') && !leaks_reasoning(&text);
    let detail = format!(
        "{:?} {end:?}: {:?}{why}",
        started.elapsed(),
        text.chars().take(80).collect::<String>()
    );
    verdict(t, &format!("{label} Chat turn"), known, ok, detail);
    if !stop || !ok {
        return;
    }
    // A second turn in the same session, asking for a reply far too long
    // to finish before Stop arrives, stopped at its first text, then
    // continued. A turn that still ends `done` ignored Stop.
    rig.call(agents.send_text(&session, LONG_PROMPT)).unwrap();
    let (text, end, why, cancelled) = rig.block_on(turn(app, &session, &mut stream, true));
    let stop_label = format!("{label} Stop ends a Chat turn at its first text");
    let sent = match &cancelled {
        Ok(sent) => format!("Stop sent: {sent}"),
        Err(e) => format!("Stop refused: {e}"),
    };
    t.check(
        &stop_label,
        cancelled == Ok(true) && end.as_deref() == Some("cancelled"),
        format!("{sent}, {end:?}{why}"),
    );
    if end.as_deref() != Some("cancelled") {
        return;
    }
    rig.call(agents.continue_reply(&session)).unwrap();
    let (more, end, why, _) = rig.block_on(turn(app, &session, &mut stream, false));
    let continued = KNOWN_CONTINUE
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, issue)| *issue);
    let whole = text.clone() + &more;
    let tail: String = {
        let chars: Vec<char> = more.chars().collect();
        chars[chars.len().saturating_sub(80)..].iter().collect()
    };
    verdict(
        t,
        &format!("{label} Continue finishes the stopped turn"),
        continued,
        end.as_deref() == Some("done") && reached_last(&whole) && !leaks_reasoning(&more),
        format!(
            "{end:?}{why}: kept {text:?}, then {:?} ... {tail:?}",
            more.chars().take(80).collect::<String>()
        ),
    );
}

/// Whether the long reply reached 100: as a word, as asked, or as digits,
/// which small models write even when asked for words. In digits it must
/// count through 99 to 100, so echoing the prompt's "120" is not enough.
fn reached_last(reply: &str) -> bool {
    let numbers: Vec<u32> = reply
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect();
    reply.to_lowercase().contains(LONG_LAST) || (numbers.contains(&99) && numbers.contains(&100))
}

const PROMPT: &str = "What is 2 + 3? Answer with the number only.";
/// A reply of a few hundred tokens: seconds on any model, while Stop
/// reaches the engine within milliseconds of the first text.
const LONG_PROMPT: &str =
    "Count from 1 to 120, writing each number as a word, separated by commas. Nothing else.";
/// A word the long reply holds only once it has reached 100 (or, written
/// in digits, a number of 100 or more: `reached_last`).
const LONG_LAST: &str = "hundred";

/// The turn's text, how it ended (`turn.end`'s `stop`), when it did not
/// end `done` the end event as written, and whether Stop was sent: sent
/// once, at the first text, and its error kept if the engine refused it.
async fn turn(
    app: &AppClient,
    session: &isonomic_proto::agents::SessionId,
    stream: &mut isonomic_client::SessionStream,
    stop_at_first: bool,
) -> (String, Option<String>, String, Result<bool, String>) {
    let mut text = String::new();
    let mut stopped: Result<bool, String> = Ok(false);
    let mut asked = false;
    loop {
        let Ok(Some(next)) = tokio::time::timeout(ANSWER, stream.next()).await else {
            return (text, None, " (no update)".into(), stopped);
        };
        match next {
            SessionUpdate::Delta(_) if stop_at_first && !asked => {
                asked = true;
                stopped = app
                    .agents()
                    .cancel(session)
                    .await
                    .map(|_| true)
                    .map_err(|e| e.to_string());
            }
            SessionUpdate::Event(event) => {
                let value = serde_json::to_value(&*event).unwrap_or_default();
                match value["type"].as_str() {
                    Some("assistant") => {
                        // The reply's own text; reasoning parts are not the reply.
                        for part in value["content"].as_array().into_iter().flatten() {
                            if std::env::var_os("ISONOMIC_E2E_SHOW_PARTS").is_some() {
                                eprintln!("part {}", part["type"]);
                            }
                            if part["type"] == "text" {
                                text.push_str(part["text"].as_str().unwrap_or(""));
                            }
                        }
                    }
                    Some("turn.end") => {
                        let stop = value["stop"].as_str().map(str::to_owned);
                        let why = match stop.as_deref() {
                            Some("done") | Some("cancelled") => String::new(),
                            _ => format!(" {value}"),
                        };
                        return (text, stop, why, stopped);
                    }
                    _ => {}
                }
            }
            SessionUpdate::Ended(why) => return (text, None, format!(" ended: {why:?}"), stopped),
            _ => {}
        }
    }
}
