// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps a story mounts in the window: Chat, and the SDK's smallest app,
//! against an engine in memory that grants their tokens and answers them.
//! What it holds outlives the window, so a story can close and open it.

use std::sync::Arc;

use hello_app::Hello;
use isonomic_app::{register, MemorySettings};
use isonomic_chat::Chat;
use isonomic_proto::models::ModelInfo;
use isonomic_proto::{ErrorCode, WireError};
use isonomic_testkit::{DownloadStep, TestEngine};
use serde_json::Value;
use shell::apps::AppHost;
use shell::Shell;
use ui::Context;

use crate::story::only;

pub struct Tabs {
    runtime: tokio::runtime::Runtime,
    engine: TestEngine,
    settings: Arc<MemorySettings>,
    names: Vec<String>,
}

impl Tabs {
    /// The apps `names` lists, in the plus menu's order.
    pub fn new(names: &Value) -> Result<Self, String> {
        let names: Vec<String> =
            serde_json::from_value(names.clone()).map_err(|e| format!("tabs: {e}"))?;
        if let Some(odd) = names
            .iter()
            .find(|name| !["chat", "hello"].contains(&name.as_str()))
        {
            return Err(format!("there is no app {odd:?} to mount"));
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let engine = runtime.block_on(async { TestEngine::new() });
        Ok(Self {
            runtime,
            engine,
            settings: Arc::default(),
            names,
        })
    }

    pub fn mount(&self, shell: &mut Shell, cx: &mut Context<Shell>) {
        let (requests, queued) = shell::requests::requests();
        for name in &self.names {
            let client = self.engine.client_on(self.runtime.handle());
            let host =
                AppHost::for_fixture(client, self.settings.clone()).with_requests(requests.clone());
            let app = match name.as_str() {
                "chat" => register::<Chat>(),
                _ => register::<Hello>(),
            };
            shell.mount(app, host, cx);
        }
        let source = self.engine.client_on(self.runtime.handle());
        shell.serve_requests(queued, Arc::new(source), cx);
    }

    /// What the model does when it is next asked, after all it was told
    /// before: `{says: words}`, or `{hangs: true}` to answer nothing until
    /// it is stopped. A chat's title is asked of it too, after the chat's
    /// first reply. `{missing: id}` takes a model off the computer, to be
    /// downloaded again; with `refuses`, its download fails and says that.
    pub fn model(&self, with: &Value) -> Result<(), String> {
        only(with, "model", &["says", "hangs", "missing", "refuses"])?;
        let (agents, models) = (self.engine.agents(), self.engine.models());
        // The names Chat's presets give a model by. The real engine takes
        // them as its own choice of one; this one looks for models so called.
        // They count as installed, so `missing` comes before any `says`.
        let own_choice = ["local:default", "local:smallest"];
        if with["missing"].is_null() {
            for id in own_choice {
                models.add(ModelInfo {
                    id: id.into(),
                    name: id.into(),
                    context_length: Some(8_192),
                    capabilities: vec!["chat".into()],
                    remote: false,
                    recommended: false,
                });
            }
        }
        match (&with["says"], &with["hangs"], &with["missing"]) {
            (Value::String(words), Value::Null, Value::Null) => agents.reply(words),
            (Value::Null, Value::Bool(true), Value::Null) => {
                agents.with(|host| host.model.hang(Vec::new()));
            }
            (Value::Null, Value::Null, Value::String(id)) => {
                models.uninstall(id);
                let refusal = with["refuses"].as_str().map(|words| {
                    let error = WireError::new(ErrorCode::Internal, words.to_string());
                    DownloadStep::Fail(error)
                });
                models.script_download(id, refusal.into_iter().collect());
            }
            _ => return Err("model has `says`, `hangs: true`, or `missing`, an id".into()),
        }
        Ok(())
    }
}
