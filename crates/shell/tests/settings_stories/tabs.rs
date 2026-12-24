// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps a story mounts beside Home: the SDK's smallest app, against an
//! engine in memory that grants its token and answers it.

use std::sync::Arc;

use hello_app::Hello;
use isonomic_app::{register, MemorySettings};
use isonomic_testkit::TestEngine;
use serde_json::Value;
use shell::apps::AppHost;
use shell::Shell;
use ui::Context;

pub struct Tabs {
    runtime: tokio::runtime::Runtime,
    engine: TestEngine,
    names: Vec<String>,
}

impl Tabs {
    /// The apps `names` lists, in the rail's order.
    pub fn new(names: &Value) -> Result<Self, String> {
        let names: Vec<String> =
            serde_json::from_value(names.clone()).map_err(|e| format!("tabs: {e}"))?;
        if let Some(odd) = names.iter().find(|name| *name != "hello") {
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
            names,
        })
    }

    pub fn mount(&self, shell: &mut Shell, cx: &mut Context<Shell>) {
        for _ in &self.names {
            let client = self.engine.client_on(self.runtime.handle());
            let host = AppHost::new(client, Arc::new(MemorySettings::default()));
            shell.mount(register::<Hello>(), host, cx);
        }
    }
}
