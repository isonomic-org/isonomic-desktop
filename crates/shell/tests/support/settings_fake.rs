// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! An engine that answers Settings at once with fixed lists, for tests
//! that draw Models, Connectors and Privacy & permissions: every list
//! filled, every list empty, or an engine too old to answer them at all.
//! Also what the window hands Settings: an app, its keys, a kept report.

use futures::future::BoxFuture;
use isonomic_client::Live;
use isonomic_proto::connections::{Connection, ConnectionTool};
use isonomic_proto::identity::{Identity, KitStatus};
use isonomic_proto::models::CatalogueEntry;
use isonomic_proto::permissions::Permissions;
use isonomic_proto::providers::ModelProvider;
use isonomic_proto::usage::ModelUsage;
use isonomic_proto::HardwareProfile;
use serde_json::json;
use shell::logs::LogSource;
use shell::settings::app_pages::InstalledApp;
use shell::settings::data_privacy::Shortcut;
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::Settings;
use tokio::sync::watch;
use ui::{AnyWindowHandle, Context, Entity, TestAppContext};

/// The app in the fake window.
pub const APP: &str = "com.isonomic.chat";

/// What the fake engine holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lists {
    /// One of each: an installed model, one to download, a provider, a
    /// connection that needs a sign-in, a tool.
    Filled,
    /// Nothing anywhere.
    Empty,
    /// It answers none of these calls.
    Old,
    /// As filled, from an engine that cannot yet test a provider or count
    /// what was sent to one.
    Partial,
}

pub struct Fake {
    pub live: watch::Receiver<Live>,
    pub lists: Lists,
}

/// A connected engine's watch: kept alive by the sender it returns.
pub fn connected() -> (watch::Sender<Live>, watch::Receiver<Live>) {
    watch::channel(Live {
        connected: true,
        ..Live::default()
    })
}

pub fn entry(id: &str, installed: bool, fits: bool) -> CatalogueEntry {
    serde_json::from_value(json!({
        "id": id, "name": format!("Model {id}"), "capabilities": ["chat"], "remote": false,
        "recommended": fits, "size_bytes": 2_000_000_000u64, "license": "Open",
        "state": if installed { "ready" } else { "not_installed" },
        "about": "A small model.",
        "fits": fits,
        "fit_reason": if fits { "Fits this computer." } else { "Needs more memory than this computer has." },
    }))
    .expect("a catalogue entry")
}

pub fn provider() -> ModelProvider {
    serde_json::from_value(json!({
        "id": "lab", "name": "Lab", "format": "chat", "url": "https://lab.example/v1",
        "state": "ready", "models": 2,
    }))
    .expect("a provider")
}

pub fn connection(state: &str) -> Connection {
    serde_json::from_value(json!({
        "id": "tracker", "name": "Tracker", "key": "tracker",
        "server": {"kind": "remote", "url": "https://tools.example/mcp"},
        "state": state, "tools": 1,
    }))
    .expect("a connection")
}

fn answer<T: Send + 'static>(lists: Lists, filled: impl FnOnce() -> T, empty: T) -> Answer<T> {
    let answer = match lists {
        Lists::Filled | Lists::Partial => Ok(filled()),
        Lists::Empty => Ok(empty),
        Lists::Old => Err("This needs an engine update.".to_string()),
    };
    Box::pin(async move { answer })
}

impl SettingsEngine for Fake {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        Box::pin(async { Ok(KitStatus::default()) })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn identity(&self) -> Answer<Identity> {
        let made = || Identity {
            id: "test-id-0001".into(),
            created: false,
        };
        answer(self.lists, made, made())
    }

    fn catalogue(&self) -> Answer<Vec<CatalogueEntry>> {
        answer(
            self.lists,
            || vec![entry("small", true, true), entry("large", false, false)],
            Vec::new(),
        )
    }

    fn profile(&self) -> Answer<HardwareProfile> {
        let profile: HardwareProfile = serde_json::from_value(json!({
            "profile": "standard", "total_memory_bytes": 16u64 << 30,
            "available_memory_bytes": 9u64 << 30,
        }))
        .expect("a profile");
        answer(self.lists, || profile.clone(), profile.clone())
    }

    fn providers(&self) -> Answer<Vec<ModelProvider>> {
        answer(self.lists, || vec![provider()], Vec::new())
    }

    /// A test that is still running, so its spinner is drawn; an older
    /// engine refuses it, so the row says it failed.
    fn test_provider(&self, _: &str) -> Answer<ModelProvider> {
        match self.lists {
            Lists::Partial => answer(Lists::Old, provider, provider()),
            _ => Box::pin(futures::future::pending()),
        }
    }

    fn usage(&self) -> Answer<Vec<ModelUsage>> {
        if self.lists == Lists::Partial {
            return answer(Lists::Old, Vec::new, Vec::new());
        }
        let row = || ModelUsage {
            model: "lab/chat".into(),
            replies: 3,
            input_tokens: 12_345,
            ..ModelUsage::default()
        };
        answer(self.lists, || vec![row()], Vec::new())
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        answer(self.lists, || vec![connection("needs_sign_in")], Vec::new())
    }

    fn app_permissions(&self, app: &str) -> Answer<Permissions> {
        let held = |filled: bool| -> Permissions {
            let value = if filled {
                json!({
                    "app": app,
                    "folders": [{"id": "f1", "name": "Design", "path": "/Users/me/Design",
                                 "access": "read_write", "reachable": false}],
                    "kits": [{"kit": "web", "state": "not_asked"}],
                    "approvals": [{"id": "a1", "remember": "always",
                                   "effect": "modifies_data",
                                   "scope": {"kind": "folder", "id": "f1", "label": "Design"}}],
                })
            } else {
                json!({"app": app})
            };
            serde_json::from_value(value).expect("permissions")
        };
        answer(self.lists, || held(true), held(false))
    }

    fn tools(&self, _: &str) -> Answer<Vec<ConnectionTool>> {
        let tool = ConnectionTool {
            name: "list_issues".into(),
            description: "Lists issues.".into(),
        };
        answer(self.lists, || vec![tool], Vec::new())
    }

    fn can_delete_all_data(&self) -> bool {
        self.lists == Lists::Filled
    }

    fn delete_all_data(&self) -> Answer<()> {
        Box::pin(async { Ok(()) })
    }
}

impl LogSource for Fake {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// Hand `view` what the window would: one app, its keys, and a kept
/// report.
pub fn window_parts(view: &mut Settings, cx: &mut Context<Settings>) {
    let app = InstalledApp {
        id: APP.into(),
        name: "Chat".into(),
        version: "1.0.0".into(),
        icon: "chat".into(),
        kits: vec!["files".into(), "web".into()],
    };
    view.set_apps(vec![app], cx);
    let keys = [("Open Settings", "cmd-,"), ("Quit Isonomic", "cmd-q")];
    view.set_shortcuts(
        keys.iter()
            .map(|(name, keys)| Shortcut {
                name: (*name).into(),
                keys: (*keys).into(),
            })
            .collect(),
        cx,
    );
    // Kept for the whole test run.
    let capsule = Box::leak(Box::new(tempfile::tempdir().expect("a folder")));
    reports::store::Store::in_capsule(capsule.path())
        .save(&json!({"kind": "panic", "message": "x"}), 1_700_000_000_000)
        .expect("a kept report");
    let kept = reports::kept::Kept::in_capsule(capsule.path());
    view.use_reports(std::sync::Arc::new(kept), cx);
    view.set_capsule(capsule.path().to_path_buf(), cx);
    // Dictionary with two words, one removed so Undo shows.
    for word in ["Isonomic", "Capsule", "sandbox"] {
        let entry = shell::settings::dictionary::Entry::new(word, "");
        view.put_word(None, entry, cx).expect("a new word");
    }
    view.remove_word("sandbox", cx);
    // Test connection on the provider's row: running, or refused.
    view.test_provider("lab".into(), cx);
}

/// What Capsule & storage's sub-page and dialog, and Dictionary's
/// dialogs, draw over `view`, as `drawn_now` finds it.
pub fn data_pages(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    view: &Entity<Settings>,
    drawn_now: fn(&mut TestAppContext, AnyWindowHandle) -> std::collections::BTreeSet<String>,
) -> std::collections::BTreeSet<String> {
    use shell::settings::dialogs::{delete_all, dictionary};
    use ui::component::WindowExt as _;
    use ui::AppContext as _;
    let mut found = std::collections::BTreeSet::new();
    view.update(cx, |view, cx| view.open("storage", cx));
    cx.run_until_parked();
    drawn_now(cx, window);
    view.update(cx, |view, cx| view.open_unused_models(cx));
    cx.run_until_parked();
    found.extend(drawn_now(cx, window));
    type Open = fn(ui::WeakEntity<Settings>, &mut ui::Window, &mut ui::App);
    let opens: [Open; 3] = [
        |view, window, cx| {
            delete_all::open(view, window, cx);
        },
        |view, window, cx| dictionary::open_entry(view, None, window, cx),
        dictionary::open_paste,
    ];
    for open in opens {
        let weak = view.downgrade();
        cx.update_window(window, |_, window, cx| open(weak, window, cx))
            .unwrap();
        cx.run_until_parked();
        found.extend(drawn_now(cx, window));
        cx.update_window(window, |_, window, cx| window.close_dialog(cx))
            .unwrap();
        cx.run_until_parked();
    }
    found
}

/// What an app's page and the sub-pages of Privacy & permissions draw, as
/// `drawn_now` finds it.
pub fn sub_pages(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    view: &Entity<Settings>,
    drawn_now: fn(&mut TestAppContext, AnyWindowHandle) -> std::collections::BTreeSet<String>,
) -> std::collections::BTreeSet<String> {
    use shell::settings::pages::privacy_reports::{REPORTS_PAGE, SENT_PAGE};
    let mut found = std::collections::BTreeSet::new();
    let open = |cx: &mut TestAppContext, sub: Option<&'static str>| {
        view.update(cx, |view, cx| match sub {
            Some(sub) => {
                view.open("privacy", cx);
                view.selection()
                    .update(cx, |selection, cx| selection.open_sub_page(sub, cx));
            }
            None => assert!(view.open_app_page(APP, cx)),
        });
        cx.run_until_parked();
    };
    for sub in [None, Some(REPORTS_PAGE), Some(SENT_PAGE)] {
        view.update(cx, |view, cx| view.open("privacy", cx));
        drawn_now(cx, window);
        open(cx, sub);
        found.extend(drawn_now(cx, window));
    }
    found
}

/// Account signed in through the scripted port: to an account made on a
/// computer with a fork found on the chain, to a wallet account, and
/// signed out with sign-in on offer.
pub fn signed_in() -> Vec<std::sync::Arc<dyn shell::settings::account_port::AccountPort>> {
    use shell::settings::account_fake::Scripted;
    use shell::settings::account_port::{AccountKind, ChainStatus};
    vec![
        std::sync::Arc::new(Scripted::signed_in_with(
            AccountKind::Device,
            ChainStatus::ForkFound,
        )),
        std::sync::Arc::new(Scripted::signed_in_with(
            AccountKind::Wallet,
            ChainStatus::OnChain,
        )),
        std::sync::Arc::new(Scripted::signed_in_with(
            AccountKind::BuiltIn,
            ChainStatus::NotOnChainYet,
        )),
        std::sync::Arc::new(Scripted::default()),
    ]
}

/// Every id drawn with each of Account's dialogs open over `view`.
pub fn account_dialogs(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    view: &Entity<Settings>,
    drawn_now: fn(&mut TestAppContext, AnyWindowHandle) -> std::collections::BTreeSet<String>,
) -> std::collections::BTreeSet<String> {
    use shell::settings::dialogs::account::{open, Which};
    use ui::component::WindowExt as _;
    use ui::AppContext as _;
    let mut found = std::collections::BTreeSet::new();
    for which in [
        Which::Kit,
        Which::Restore,
        Which::Email,
        Which::Wallet,
        Which::SignOut,
        Which::Close,
        Which::Remove("test-computer-1".into()),
    ] {
        let weak = view.downgrade();
        cx.update_window(window, |_, window, cx| open(weak, which, window, cx))
            .unwrap();
        cx.run_until_parked();
        found.extend(drawn_now(cx, window));
        cx.update_window(window, |_, window, cx| window.close_dialog(cx))
            .unwrap();
        cx.run_until_parked();
    }
    found
}
