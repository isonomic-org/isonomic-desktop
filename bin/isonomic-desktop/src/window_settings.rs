// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window does with its own settings: Settings offered in the bar with the
//! engine, the login item and the acknowledgements; the look applied and
//! following the system; closing the window and quitting as General says;
//! the menu bar icon as General says, from the next start.
//!
//! The Capsule's settings are read into memory before the event loop, so
//! reading a field here never touches a file.

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine_link::agent::LoginAgent;
use engine_link::settings::WriteFailed;
use futures::channel::mpsc::UnboundedReceiver;
use futures::future::{self, select, Either};
use futures::StreamExt as _;
use isonomic_app::SettingsStore;
use isonomic_client::Client;
use shell::lifecycle::SAVE_WAIT;
use shell::menubar::LoginToggle;
use shell::settings::dialogs::confirm;
use shell::settings::model::{SaveFailed, SettingsModel};
use shell::settings::pages::connectors::DEVELOPER_TABS;
use shell::settings::pages::general::{
    CONFIRM_QUIT, CONFIRM_QUIT_DEFAULT, KEEP_RUNNING, KEEP_RUNNING_DEFAULT, MENU_BAR,
    MENU_BAR_DEFAULT,
};
use shell::settings::{APP, KEY};
use shell::Shell;
use ui::{Action, AnyWindowHandle, App, Context, Entity, Task, WeakEntity, Window};

use crate::parts::{AtLogin, CapsuleSettings};

/// The switch `field` as kept, or `default`.
pub fn flag(store: &dyn SettingsStore, field: &str, default: bool) -> bool {
    store
        .get(APP, KEY)
        .and_then(|kept| kept.get(field).and_then(serde_json::Value::as_bool))
        .unwrap_or(default)
}

/// Whether the menu bar icon is put up at start.
pub fn menu_bar(store: &dyn SettingsStore) -> bool {
    flag(store, MENU_BAR, MENU_BAR_DEFAULT)
}

/// Whether the Preview and Data tabs open with their samples at start
/// (Advanced, "Show developer tabs"), as their environment variables do.
pub fn developer_tabs(store: &dyn SettingsStore) -> bool {
    flag(store, DEVELOPER_TABS, false)
}

/// Offer Settings on `shell`, with what it needs from the window.
pub fn offer(
    shell: &mut Shell,
    store: &Arc<dyn SettingsStore>,
    client: Client,
    agent: Option<Arc<LoginAgent>>,
    kept: Option<Arc<reports::kept::Kept>>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    shell.offer_settings(Arc::clone(store), cx);
    shell.offer_settings_engine(Arc::new(client));
    shell.offer_settings_shortcuts(crate::commands::shortcuts());
    if let Some(kept) = kept {
        shell.offer_settings_reports(kept);
    }
    if let Some(agent) = agent {
        shell.offer_settings_login(Arc::new(AtLogin(agent)) as Arc<dyn LoginToggle>);
    }
    shell.offer_acknowledgements(|_, cx| dispatch(&crate::Acknowledgements, cx));
    // "Match system" follows the system's mode for the life of the window.
    ui::appearance::follow_system(window).detach();
}

/// The window Quit asks in, once it is open.
pub type QuitWindow = Rc<RefCell<Option<AnyWindowHandle>>>;

/// Quit, asking first where General says to. `quit` stops the engine in
/// order and quits.
pub fn quit(
    store: &dyn SettingsStore,
    window: &QuitWindow,
    quit: impl Fn(&mut App) + 'static,
    cx: &mut App,
) {
    let target = *window.borrow();
    let Some(target) = target.filter(|_| flag(store, CONFIRM_QUIT, CONFIRM_QUIT_DEFAULT)) else {
        quit(cx);
        return;
    };
    ask_to_quit(target, quit, cx);
}

/// Show the window and ask in it, and `quit` on yes.
pub fn ask_to_quit(target: AnyWindowHandle, quit: impl Fn(&mut App) + 'static, cx: &mut App) {
    shell::lifecycle::show(cx);
    let quit = Rc::new(quit);
    // A key or a command still holds the window while it is served.
    cx.defer(move |cx| {
        let _ = target.update(cx, |_, window, cx| {
            confirm::open(
                "quit-confirm".into(),
                "Quit Isonomic?",
                "Apps and tasks stop until you open Isonomic again.",
                "Quit",
                Rc::new(move |_, cx| quit(cx)),
                window,
                cx,
            )
        });
    });
}

/// Closing the window hides it while General keeps Isonomic running, and
/// quits otherwise.
pub fn on_close(store: Arc<dyn SettingsStore>, window: &mut Window, cx: &mut App) {
    window.on_window_should_close(cx, move |_, cx| {
        closed(flag(store.as_ref(), KEEP_RUNNING, KEEP_RUNNING_DEFAULT), cx);
        false
    });
}

/// The window's close button was pressed.
pub fn closed(keep_running: bool, cx: &mut App) {
    if keep_running {
        // Release the closing window before hide updates every window.
        cx.defer(shell::lifecycle::hide);
    } else {
        dispatch(&crate::Quit, cx);
    }
}

/// Dispatch `action` once this update is over: an action goes through the
/// window, which a click or a close in it still holds.
fn dispatch(action: &dyn Action, cx: &mut App) {
    let action = action.boxed_clone();
    cx.defer(move |cx| cx.dispatch_action(action.as_ref()));
}

/// The window's own settings once Settings is offered: every quit waits
/// for them to be saved.
pub type Saves = Rc<RefCell<Option<(Entity<SettingsModel>, WeakEntity<Shell>)>>>;

/// Let every quit wait for `shell`'s settings, and show in Settings the
/// saves of them that `failures` says did not reach the disk, unless a
/// newer change in `file` has overtaken the failure.
pub fn watch_saves(
    shell: &mut Shell,
    failures: Option<UnboundedReceiver<WriteFailed>>,
    file: Arc<CapsuleSettings>,
    saves: &Saves,
    cx: &mut Context<Shell>,
) {
    let model = shell.settings_model().cloned();
    *saves.borrow_mut() = model.map(|model| (model, cx.weak_entity()));
    let Some(failures) = failures else {
        return;
    };
    shell.follow_save_failures(ours(failures, file), cx);
}

/// The failed saves of the window's own settings among `failures`, each
/// current while `file` has had no newer change.
fn ours(
    failures: UnboundedReceiver<WriteFailed>,
    file: Arc<CapsuleSettings>,
) -> impl futures::Stream<Item = SaveFailed> {
    failures.filter_map(move |failed| {
        let file = Arc::clone(&file);
        future::ready((failed.app == APP).then(|| SaveFailed {
            restored: failed.restored.get(KEY).cloned(),
            reason: failed.reason,
            still_current: Box::new(move || file.changes(APP, KEY) == failed.changes),
        }))
    })
}

/// Done once the window's own changes so far are `flushed` to the store
/// and the store has `written` them, or once [`SAVE_WAIT`] has passed,
/// whichever comes first. `written` waits at most the time left; it runs
/// off the foreground thread, and goes on there until then even when the
/// wait is over first.
pub fn saved(
    flushed: Option<impl Future<Output = ()> + 'static>,
    written: impl FnOnce(Duration) -> bool + Send + 'static,
    cx: &mut App,
) -> Task<()> {
    let timer = cx.background_executor().timer(SAVE_WAIT);
    let background = cx.background_executor().clone();
    let started = Instant::now();
    cx.spawn(async move |_| {
        let saving = Box::pin(async {
            if let Some(flushed) = flushed {
                flushed.await;
            }
            let left = SAVE_WAIT.saturating_sub(started.elapsed());
            background.spawn(async move { written(left) }).await
        });
        if !matches!(select(saving, timer).await, Either::Left((true, _))) {
            background
                .spawn(async { reports::log::line("quit before every settings change was saved") })
                .await;
        }
    })
}

/// [`saved`] for the window's own settings in `saves` and the Capsule's
/// app settings in `file`.
pub fn saved_in(saves: &Saves, file: &Arc<CapsuleSettings>, cx: &mut App) -> Task<()> {
    let flushed = saves.borrow().clone().map(|(model, shell)| {
        // In a task: the quit may come from the shell itself.
        let search = cx.spawn(async move |cx| {
            let _ = shell.update(cx, |shell, _| shell.flush_search());
        });
        let model = model.read(cx).flushed();
        async move {
            search.await;
            model.await
        }
    });
    let file = Arc::clone(file);
    saved(flushed, move |left| file.wait_written(left), cx)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use engine_link::settings::FileSettings;
    use isonomic_app::MemorySettings;
    use serde_json::json;
    use ui::{AppContext as _, TestAppContext};

    use super::*;

    fn done(cx: &mut TestAppContext, task: Task<()>) -> Arc<AtomicBool> {
        let finished = Arc::new(AtomicBool::new(false));
        let marks = Arc::clone(&finished);
        cx.update(|cx| {
            cx.spawn(async move |_| {
                task.await;
                marks.store(true, Ordering::SeqCst);
            })
            .detach()
        });
        finished
    }

    #[ui::test]
    fn quitting_waits_for_the_window_and_the_capsule_settings(cx: &mut TestAppContext) {
        let capsule = tempfile::tempdir().unwrap();
        let file = Arc::new(CapsuleSettings(FileSettings::open(capsule.path()).unwrap()));
        file.set("com.isonomic.chat", "model", json!("kept"));
        let store = Arc::new(MemorySettings::default());
        let model = cx.update(|cx| {
            let store: Arc<dyn SettingsStore> = store.clone();
            cx.new(|cx| SettingsModel::new(store, cx))
        });
        cx.run_until_parked();
        model.update(cx, |model, cx| model.set(CONFIRM_QUIT, json!(true), cx));
        let saves = Saves::new(RefCell::new(Some((model, WeakEntity::new_invalid()))));
        let task = cx.update(|cx| saved_in(&saves, &file, cx));
        let finished = done(cx, task);
        cx.run_until_parked();
        assert!(finished.load(Ordering::SeqCst));
        assert_eq!(store.get(APP, KEY), Some(json!({ CONFIRM_QUIT: true })));
        let again = FileSettings::open(capsule.path()).unwrap();
        assert_eq!(again.get("com.isonomic.chat", "model"), Some(json!("kept")));
    }

    #[test]
    fn a_failed_save_of_the_window_s_settings_is_passed_on_while_current() {
        let capsule = tempfile::tempdir().unwrap();
        let file = Arc::new(CapsuleSettings(FileSettings::open(capsule.path()).unwrap()));
        let failures = file.0.failures(APP, KEY).expect("the failures");
        file.set(APP, KEY, json!({ CONFIRM_QUIT: true }));
        assert!(file.wait_written(Duration::from_secs(5)));
        let dir = capsule.path().join(engine_link::settings::APPS_DIR);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::write(&dir, "in the way").unwrap();
        file.set(APP, KEY, json!({ CONFIRM_QUIT: false }));
        assert!(file.wait_written(Duration::from_secs(5)));

        let mut ours = Box::pin(ours(failures, Arc::clone(&file)));
        let failed = futures::executor::block_on(ours.next()).expect("a failure");
        assert_eq!(failed.restored, Some(json!({ CONFIRM_QUIT: true })));
        assert!((failed.still_current)());
        // A newer change overtakes it.
        file.set(APP, KEY, json!({ CONFIRM_QUIT: false }));
        assert!(!(failed.still_current)());
    }

    #[ui::test]
    fn quitting_goes_on_when_saving_takes_too_long(cx: &mut TestAppContext) {
        let never = Some(future::pending::<()>());
        let task = cx.update(|cx| saved(never, |_| true, cx));
        let finished = done(cx, task);
        cx.run_until_parked();
        assert!(!finished.load(Ordering::SeqCst));
        cx.executor().advance_clock(SAVE_WAIT);
        cx.run_until_parked();
        assert!(finished.load(Ordering::SeqCst));
    }
}
