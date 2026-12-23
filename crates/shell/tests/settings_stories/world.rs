// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window a story runs in: Settings on its own, or the whole window
//! where the story needs the rail, over the stand-ins its fixture fills.
//! Everything a story does to it goes through the automation port, the way
//! a test of the running app does it.

use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use isonomic_app::SettingsStore;
use reports::kept::Kept;
use serde_json::{json, Value};
use shell::logs::LogSource;
use shell::menubar::LoginToggle;
use shell::settings::account_port::{AccountPort, Unavailable};
use shell::settings::data_privacy::{InstalledApp, Shortcut};
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::about::AboutInputs;
use shell::settings::{model, nav, Settings};
use shell::updates::{UpdateStage, UpdateStatus};
use shell::Shell;
use ui::automation::Port;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, AsyncApp, Bounds, Entity, KeyDownEvent, KeyUpEvent,
    Keystroke, PlatformInput, Point, WindowBounds, WindowOptions,
};

use crate::engine::Engine;
use crate::host::Host;
use crate::in_app::Real;
use crate::stand_ins::{Account, Login, Store};
use crate::tree::Tree;

/// Tall enough that a whole page is drawn without scrolling, unless a
/// story sets a size of its own.
const TALL: (f32, f32) = (1376., 4000.);

/// One frame, for waits that follow frames.
const FRAME: Duration = Duration::from_millis(50);

pub struct World {
    pub host: Host,
    /// The app, when the story runs in it and not in a window opened here.
    pub real: Option<Real>,
    cx: Option<AsyncApp>,
    pub engine: Option<Arc<Engine>>,
    pub account: Option<Arc<Account>>,
    pub store: Arc<Store>,
    pub login: Option<Arc<Login>>,
    pub capsule: tempfile::TempDir,
    /// How often something the window hands Settings was pressed.
    pub pressed: Arc<AtomicUsize>,
    pub relaunched: Arc<AtomicUsize>,
    fixture: Value,
    open: Option<Open>,
}

struct Open {
    window: AnyWindowHandle,
    view: View,
    port: Port,
}

enum View {
    Settings(Entity<Settings>),
    Window(Entity<Shell>),
}

fn strings(value: &Value) -> Vec<String> {
    let list = value.as_array().into_iter().flatten();
    list.filter_map(|one| one.as_str().map(str::to_string))
        .collect()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

impl World {
    pub fn new(fixture: Value, in_the_app: bool) -> Result<Self, String> {
        let engine = match &fixture["engine"] {
            Value::Null => None,
            has => Some(Engine::new(has.clone())?),
        };
        let account = match &fixture["account"] {
            Value::Null => None,
            has => Some(Account::new(has)?),
        };
        let login = match &fixture["login"] {
            Value::Null => None,
            has => Some(Login::new(has)),
        };
        let capsule = tempfile::tempdir().map_err(|e| e.to_string())?;
        let kept = reports::store::Store::in_capsule(capsule.path());
        for (n, report) in fixture["reports"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = report["at"].as_u64().unwrap_or(1_796_000_000) as u128 * 1000 + n as u128;
            kept.save(report, at).map_err(|e| e.to_string())?;
        }
        for (name, content) in fixture["files"].as_object().into_iter().flatten() {
            std::fs::write(capsule.path().join(name), text(content)).map_err(|e| e.to_string())?;
        }
        let real = in_the_app.then(|| Real::new(&fixture["store"]));
        let real = real.transpose()?;
        let mut host = match &real {
            Some(_) => Host::in_the_app(),
            None => Host::new(fixture["system"] == true),
        };
        Ok(Self {
            cx: host.app(),
            host,
            real,
            engine,
            account,
            store: Store::holding(&fixture["store"]),
            login,
            capsule,
            pressed: Arc::default(),
            relaunched: Arc::default(),
            fixture,
            open: None,
        })
    }

    /// The context of the window opened here.
    fn here(&self) -> Result<AsyncApp, String> {
        self.cx
            .clone()
            .ok_or_else(|| "the window is the app's own".into())
    }

    fn apps(&self) -> Vec<InstalledApp> {
        let list = self.fixture["apps"].as_array().into_iter().flatten();
        list.map(|app| InstalledApp {
            id: text(&app["id"]),
            name: text(&app["name"]),
            version: text(&app["version"]),
            kits: strings(&app["kits"]),
        })
        .collect()
    }

    fn shortcuts(&self) -> Vec<Shortcut> {
        let list = self.fixture["shortcuts"].as_object().into_iter().flatten();
        list.map(|(name, keys)| Shortcut {
            name: name.clone(),
            keys: text(keys),
        })
        .collect()
    }

    fn about(&self) -> AboutInputs {
        let has = &self.fixture["updates"];
        let stage = match has["stage"].as_str() {
            Some("available") => UpdateStage::Available,
            Some("ready") => UpdateStage::Ready,
            Some("relaunching") => UpdateStage::Relaunching,
            _ => UpdateStage::None,
        };
        let (pressed, relaunched) = (Arc::clone(&self.pressed), Arc::clone(&self.relaunched));
        AboutInputs {
            updates_on: has.is_object(),
            status: UpdateStatus {
                stage,
                version: text(&has["version"]),
                problem: has["problem"].as_str().map(str::to_string),
                ..UpdateStatus::default()
            },
            relaunch: Some(Rc::new(move |_, _| {
                relaunched.fetch_add(1, Ordering::Relaxed);
            })),
            acknowledgements: Some(Rc::new(move |_, _| {
                pressed.fetch_add(1, Ordering::Relaxed);
            })),
        }
    }

    /// Open the window, if it is not open yet.
    fn opened(&mut self) -> Result<&mut Open, String> {
        if self.open.is_none() {
            let whole = self.fixture["window"] == "whole";
            let (window, view) = if whole {
                self.whole_window()?
            } else {
                self.settings_window()?
            };
            let log = self.capsule.path().join("port.jsonl");
            let port = Port::new(window, &log)?;
            self.open = Some(Open { window, view, port });
            self.settle();
        }
        self.open.as_mut().ok_or_else(|| "no window".to_string())
    }

    fn options() -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(TALL.0), px(TALL.1)),
            })),
            ..Default::default()
        }
    }

    fn settings_window(&mut self) -> Result<(AnyWindowHandle, View), String> {
        let engine = self
            .engine
            .clone()
            .map(|engine| engine as Arc<dyn SettingsEngine>);
        let store: Arc<dyn SettingsStore> = self.store.clone();
        let account: Arc<dyn AccountPort> = match &self.account {
            Some(account) => account.clone(),
            None => Arc::new(Unavailable),
        };
        let login = self
            .login
            .clone()
            .map(|login| login as Arc<dyn LoginToggle>);
        let (apps, shortcuts, about) = (self.apps(), self.shortcuts(), self.about());
        let kept = Arc::new(Kept::in_capsule(self.capsule.path()));
        let capsule = self.capsule.path().to_path_buf();
        let failures = self.store.failures();
        let (window, view) = self
            .here()?
            .update(|cx| {
                ui::init(cx);
                ui::open_window(Self::options(), cx, |_, cx| {
                    cx.new(|cx| {
                        let mut view = Settings::new(store, engine, cx);
                        view.set_account_port(account, cx);
                        if let Some(login) = login {
                            view.use_login(login, cx);
                        }
                        view.set_shortcuts(shortcuts, cx);
                        view.use_reports(kept, cx);
                        view.set_capsule(capsule, cx);
                        view.set_about(about, cx);
                        view.set_apps(apps, cx);
                        view.refresh(cx);
                        model::follow_failures(view.model().clone(), failures, cx);
                        view
                    })
                })
            })
            .map_err(|e| e.to_string())?;
        Ok((window, View::Settings(view)))
    }

    fn whole_window(&mut self) -> Result<(AnyWindowHandle, View), String> {
        let engine = self
            .engine
            .clone()
            .ok_or("the whole window needs an engine")?;
        let store: Arc<dyn SettingsStore> = self.store.clone();
        let shortcuts = self.shortcuts();
        let failures = self.store.failures();
        let capsule = self.capsule.path().to_path_buf();
        let (window, shell) = self
            .here()?
            .update(|cx| {
                ui::init(cx);
                ui::open_window(Self::options(), cx, |_, cx| {
                    cx.new(|cx| {
                        let logs: Arc<dyn LogSource> = engine.clone();
                        let mut shell = Shell::new(engine.live(), logs, cx);
                        shell.offer_settings(store, cx);
                        shell.offer_settings_engine(engine);
                        shell.offer_settings_shortcuts(shortcuts);
                        shell.offer_settings_capsule(capsule);
                        shell.follow_save_failures(failures, cx);
                        shell
                    })
                })
            })
            .map_err(|e| e.to_string())?;
        Ok((window, View::Window(shell)))
    }

    /// Let everything that can happen now happen.
    pub fn settle(&mut self) {
        self.host.park();
    }

    /// Let `time` pass on the window's own clock.
    pub fn pass(&mut self, time: Duration) {
        self.host.advance(time);
        self.settle();
    }

    /// Close the window and open it again over what was kept.
    pub fn restart(&mut self) -> Result<(), String> {
        if let Some(real) = &mut self.real {
            return real.restart();
        }
        if let Some(open) = self.open.take() {
            let closed = self
                .here()?
                .update_window(open.window, |_, window, _| window.remove_window());
            closed.map_err(|e| e.to_string())?;
            self.settle();
        }
        self.opened().map(drop)
    }

    /// The Settings view, wherever it is.
    pub fn view(&mut self) -> Result<Entity<Settings>, String> {
        match &self.opened()?.view {
            View::Settings(view) => Ok(view.clone()),
            View::Window(shell) => {
                let shell = shell.clone();
                let found = shell.read_with(&self.here()?, |shell, _| shell.settings().cloned());
                found.ok_or_else(|| "Settings is not on show".to_string())
            }
        }
    }

    /// Go to `route`: `settings/<page>`, with a tab or a sub-page after it.
    /// `of` names the connection or app a sub-page is about.
    pub fn go(&mut self, route: &str, of: Option<&str>) -> Result<(), String> {
        if let Some(real) = &mut self.real {
            return real.go(route);
        }
        let mut parts = route.split('/');
        if parts.next() != Some("settings") {
            return Err(format!("no route {route:?}"));
        }
        let page = parts.next().ok_or("a route names a page")?.to_string();
        let more = parts.next().map(str::to_string);
        self.opened()?;
        if let Some(Open {
            window,
            view: View::Window(shell),
            ..
        }) = &self.open
        {
            let (window, shell) = (*window, shell.clone());
            self.here()?
                .update_window(window, |_, window, cx| {
                    shell.update(cx, |shell, cx| {
                        // The app starts with the focus on the rail.
                        shell.focus_rail(window, cx);
                        shell.show_settings(window, cx)
                    })
                })
                .map_err(|e| e.to_string())?;
            self.settle();
        }
        let view = self.view()?;
        if !view.update(&mut self.here()?, |view, cx| view.open(&page, cx)) {
            return Err(format!("Settings has no page {page:?}"));
        }
        self.settle();
        let Some(more) = more else {
            return Ok(());
        };
        let place = nav::pages().position(|p| p.key == page).unwrap_or_default();
        let tabs = nav::find(&page).map(|page| page.tabs).unwrap_or_default();
        let tab = tabs
            .iter()
            .position(|tab| shell::settings::pages::slug(tab) == more);
        if let Some(tab) = tab {
            view.update(&mut self.here()?, |view, cx| {
                let selection = view.selection().clone();
                selection.update(cx, |selection, cx| selection.select_tab(place, tab, cx))
            });
            self.settle();
            return Ok(());
        }
        // A sub-page opens over its page, once that is drawn.
        self.tree()?;
        let of = of.map(str::to_string);
        view.update(&mut self.here()?, |view, cx| {
            match (page.as_str(), more.as_str(), of) {
                ("connectors", "connection", Some(id)) => view.open_connection(id, cx),
                ("privacy", "app", Some(id)) => view.open_app_permissions(id, cx),
                ("apps", "app", Some(id)) => view.open_installed_app(id, cx),
                (page, "app" | "connection", None) => {
                    return Err(format!("{page}/{more} needs `of`"));
                }
                (page, more, _) => {
                    let key = match (page, more) {
                        ("storage", "unused-models") => {
                            view.open_unused_models(cx);
                            return Ok(());
                        }
                        _ => format!("{page}/{more}"),
                    };
                    let selection = view.selection().clone();
                    selection.update(cx, |selection, cx| {
                        selection.open_sub_page(ui::SharedString::from(key), cx)
                    });
                }
            }
            Ok(())
        })?;
        self.settle();
        Ok(())
    }

    /// One call to the automation port, by its own names.
    pub fn call(&mut self, request: Value) -> Result<Value, String> {
        if let Some(real) = &mut self.real {
            return real.call(&request);
        }
        self.opened()?;
        let mut cx = self.here()?;
        let open = self.open.as_mut().ok_or("no window")?;
        let answer = open
            .port
            .call(&request.to_string(), &mut cx)
            .now_or_never()
            .ok_or("the port did not answer at once")?;
        if !request["size"].is_null() {
            self.host.resized(open.window)?;
        }
        self.settle();
        let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        if answer["ok"] == true {
            Ok(answer["result"].clone())
        } else {
            Err(answer["error"].as_str().unwrap_or("refused").to_string())
        }
    }

    /// Press `keys` one after another, as the system sends them: each is
    /// handled before the next comes. The port draws a frame before what a
    /// key changed has reached the settings behind a field, which then
    /// puts the old text back; a person's keys never meet that.
    pub fn press(&mut self, keys: &[&str]) -> Result<(), String> {
        if let Some(real) = &mut self.real {
            return real.press(keys);
        }
        for key in keys {
            let os = self.here()?.update(|cx| cx.platform_info().os);
            // The stories name the Mac's command key; elsewhere it is control.
            let key = key.replace("cmd-", "secondary-");
            let pressed = Keystroke::parse_with_os(&key, os).map_err(|e| e.to_string())?;
            self.send(pressed)?;
        }
        Ok(())
    }

    /// Type `text`, a character at a time.
    pub fn write(&mut self, text: &str) -> Result<(), String> {
        if let Some(real) = &mut self.real {
            return real.write(text);
        }
        for c in text.chars() {
            if c == '\n' {
                self.press(&["enter"])?;
                continue;
            }
            self.send(Keystroke {
                key: c.to_lowercase().to_string(),
                key_char: Some(c.to_string()),
                ..Keystroke::default()
            })?;
        }
        Ok(())
    }

    fn send(&mut self, key: Keystroke) -> Result<(), String> {
        let window = self.opened()?.window;
        let up = KeyUpEvent {
            keystroke: key.clone(),
        };
        let down = self.here()?.update_window(window, |_, window, cx| {
            // Enter and Tab bring no text.
            if matches!(key.key.as_str(), "enter" | "tab") {
                let down = KeyDownEvent {
                    keystroke: key,
                    is_held: false,
                    prefer_character_input: false,
                };
                window.dispatch_event(PlatformInput::KeyDown(down), cx);
            } else {
                window.dispatch_keystroke(key, cx);
            }
        });
        down.map_err(|e| e.to_string())?;
        // A button acts on the way up; the key may have closed the window.
        let _ = self.here()?.update_window(window, |_, window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(up), cx);
        });
        self.settle();
        Ok(())
    }

    /// What the window shows now.
    pub fn tree(&mut self) -> Result<Tree, String> {
        if let Some(real) = &mut self.real {
            return real.tree();
        }
        let answer = self.call(json!({"call": "tree", "texts": true}))?;
        let window = self.opened()?.window;
        Ok(Tree::new(&answer, self.host.painted(window)?))
    }

    /// All that the window draws now, in words.
    pub fn look(&mut self) -> Result<String, String> {
        self.tree()?;
        let window = self.opened()?.window;
        self.host.look(window)
    }

    /// Wait until `met` holds, frame by frame on the window's own clock.
    pub fn wait(
        &mut self,
        limit: Duration,
        mut met: impl FnMut(&Tree) -> Result<(), String>,
    ) -> Result<Tree, String> {
        let mut waited = Duration::ZERO;
        loop {
            let tree = self.tree()?;
            match met(&tree) {
                Ok(()) => return Ok(tree),
                Err(why) if waited >= limit => {
                    return Err(format!("waited {} ms: {why}", limit.as_millis()));
                }
                Err(_) => {}
            }
            waited += FRAME;
            self.pass(FRAME);
        }
    }

    /// Wait until three frames in a row show the same.
    pub fn idle(&mut self, limit: Duration) -> Result<Tree, String> {
        let mut last: Option<Tree> = None;
        let mut same = 1;
        self.wait(limit, |tree| {
            if last.as_ref() == Some(tree) {
                same += 1;
            } else {
                same = 1;
                last = Some(tree.clone());
            }
            (same >= 3)
                .then_some(())
                .ok_or_else(|| "the window keeps changing".to_string())
        })
    }

    /// The text on the clipboard.
    pub fn clipboard(&mut self) -> Result<String, String> {
        let held = self.here()?.update(|cx| cx.read_from_clipboard());
        Ok(held.and_then(|item| item.text()).unwrap_or_default())
    }

    /// Every call that was made, one a line.
    pub fn calls(&self) -> String {
        let engine = self.engine.iter().flat_map(|e| e.script.calls());
        let account = self.account.iter().flat_map(|a| a.script.calls());
        let lines = engine
            .chain(account)
            .map(|call| format!("{} {}\n", call.name, call.with));
        let calls: String = lines.collect();
        format!("{calls}\nstore: {}", self.store.values())
    }

    /// The page on show and its tab, as a route writes them.
    pub fn route(&mut self) -> Result<String, String> {
        let view = self.view()?;
        Ok(view.read_with(&self.here()?, |view, cx| {
            let page = view.page(cx);
            if let Some(sub) = view.selection().read(cx).sub_pages().last() {
                return format!("settings/{sub}");
            }
            match view.tab(cx) {
                Some(tab) => format!("settings/{page}/{tab}"),
                None => format!("settings/{page}"),
            }
        }))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.open = None;
        self.host.quit();
    }
}
