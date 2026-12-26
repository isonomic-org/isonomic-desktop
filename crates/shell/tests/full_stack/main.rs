// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window against the whole real stack: the engine and its services,
//! the model gateway on every catalogue model, Chat's turns, what the
//! Capsule keeps, and the connector catalogue. Each suite is one test,
//! run on its own (`--exact`), under a time limit, on a Capsule they
//! share, so onboarding's work is there for the suites after it.
//!
//! Skipped unless `ISONOMIC_QA_ENGINE` names the engine binary and
//! `ISONOMIC_QA_BUNDLE` its services. `qa/full-stack/run.sh` runs them
//! in order (README, "Test against the real engine").
//! Every verdict is a line in `$ISONOMIC_QA_OUT/results.jsonl`; a suite
//! fails if it recorded a failure.

#![cfg(unix)]

mod connectors;
mod models;
mod stack;
mod suites;
mod turns;

use std::sync::{Arc, Mutex};

use isonomic_app::{MemorySettings, SettingsStore};
use shell::onboarding::backend::Backend;
use shell::onboarding::engine::EngineBackend;
use shell::workspace::Workspace;

use stack::{Config, Stack};

fn backend(stack: &Stack) -> Arc<EngineBackend> {
    let settings: Arc<dyn SettingsStore> = Arc::new(MemorySettings::default());
    Arc::new(EngineBackend::new(stack.client(), settings, None))
}

/// One suite at a time: they share the Capsule, the results file and the
/// process's environment, which the engine they start inherits.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Run `suite`, then fail if it recorded a failure.
fn suite(name: &str, body: impl FnOnce(&Config)) {
    let Some(config) = Config::from_env() else {
        eprintln!("skipped: ISONOMIC_QA_ENGINE and ISONOMIC_QA_BUNDLE are not set");
        return;
    };
    // A suite that panicked has stopped its work; the next may go on.
    let _turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let since = config.results().len();
    body(&config);
    let failed = config.results().failed(name, since);
    assert!(failed.is_empty(), "{name}: {failed:#?}");
}

/// The default chat model, as the engine recommends it here.
fn default_chat(stack: &Stack) -> String {
    let shell = stack.client();
    stack
        .runtime
        .block_on(shell.models().recommended(None))
        .map(|r| r.model)
        .expect("models.recommended")
}

#[test]
fn services() {
    suite("service", suites::services);
}

#[test]
fn onboarding() {
    suite("onboarding", |config| {
        let stack = Stack::start(config);
        let backend = backend(&stack);
        suites::onboarding(config, &stack, backend as Arc<dyn Backend>);
        stack.stop();
    });
}

#[test]
fn models() {
    suite("model", |config| {
        let stack = Stack::start(config);
        let default = default_chat(&stack);
        let workspace = backend(&stack) as Arc<dyn Workspace>;
        let shell = stack.client();
        stack
            .runtime
            .block_on(models::run(config, &shell, workspace, &default));
        stack.stop();
    });
}

#[test]
fn memory() {
    suite("memory", |shared| {
        let config = &suites::own_capsule(shared, "memory");
        let results = config.results();
        let stack = Stack::start(config);
        let shell = stack.client();
        let workspace = backend(&stack);
        let default = default_chat(&stack);
        let kept = stack.runtime.block_on(async {
            if let Err(e) = workspace.create_account().await {
                results.record("memory", "isonomic id", stack::Verdict::Fail, &e, 0.0);
            }
            if let Err(e) = suites::fetch(&*workspace, &default).await {
                results.record("memory", "default model", stack::Verdict::Fail, &e, 0.0);
            }
            suites::embeddings(&shell, &*workspace, &results).await;
            suites::remember(&shell, &results).await
        });
        stack.stop();
        let stack = Stack::start(config);
        let shell = stack.client();
        stack
            .runtime
            .block_on(suites::recall(&shell, &kept, &results));
        results.record(
            "memory",
            "long-term memory store",
            stack::Verdict::Blocked,
            "not in this engine yet: no call stores or recalls a memory outside a conversation",
            0.0,
        );
        stack.stop();
        // Its links to the shared model files would keep them on disk.
        let _ = std::fs::remove_dir_all(&config.capsule);
    });
}

#[test]
fn connectors() {
    suite("connector", |shared| {
        // Its own Capsule: Chat is approved here, which off macOS fails in
        // a Capsule whose ID an earlier suite's engine made.
        let config = &suites::own_capsule(shared, "connectors");
        let stack = Stack::start(config);
        let shell = stack.client();
        // Its Chat turns need the default model, which a Capsule of its
        // own may not have listed yet.
        let workspace = backend(&stack);
        let default = default_chat(&stack);
        if let Err(e) = stack.runtime.block_on(suites::fetch(&*workspace, &default)) {
            let results = config.results();
            results.record("connector", "default model", stack::Verdict::Fail, &e, 0.0);
        }
        stack.runtime.block_on(connectors::run(config, &shell));
        stack.stop();
        let _ = std::fs::remove_dir_all(&config.capsule);
    });
}
