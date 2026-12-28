// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The account port over the SDK's in-memory engine, for the account tests.

use std::time::Duration;

use isonomic_testkit::{FakeAccount, TestEngine};
use shell::settings::account_engine::EngineAccounts;
use shell::settings::account_port::{AccountPort as _, WalletStatus};
use shell::settings::wallet_pairing::PairFor;
use tokio::runtime::Runtime;

pub struct Rig {
    pub runtime: Runtime,
    pub engine: TestEngine,
    pub accounts: EngineAccounts,
}

// Each test file that takes the rig uses some of it.
#[allow(dead_code)]
impl Rig {
    /// An engine where "Only this device" is off.
    pub fn new() -> Rig {
        let rig = Self::only_here();
        rig.engine.models().set_remote_enabled(true);
        rig
    }

    /// An engine as it first starts: "Only this device" is on.
    pub fn only_here() -> Rig {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let engine = runtime.block_on(async { TestEngine::new() });
        let client = engine.client_on(runtime.handle());
        let accounts = EngineAccounts::new(client);
        Rig {
            runtime,
            engine,
            accounts,
        }
    }

    pub fn wait<T>(&self, answer: impl std::future::Future<Output = T>) -> T {
        let limit = Duration::from_secs(10);
        let answer = async { tokio::time::timeout(limit, answer).await };
        self.runtime.block_on(answer).expect("answered in time")
    }

    pub fn service(&self) -> FakeAccount {
        self.engine.account()
    }

    /// Pair the phone wallet for `purpose`, through to the end.
    pub fn pair(&self, purpose: PairFor) -> WalletStatus {
        let pairing = self.wait(self.accounts.wallet_begin(purpose)).unwrap();
        let mut after = None;
        loop {
            let now = self.wait(self.accounts.wallet_status(pairing.id.clone(), after));
            let now = now.unwrap();
            if now.status.ended() {
                return now.status;
            }
            after = Some(now.step);
        }
    }
}
