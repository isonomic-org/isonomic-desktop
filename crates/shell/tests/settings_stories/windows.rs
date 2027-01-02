// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The windows a story opens, each over the stand-ins its fixture fills:
//! Settings on its own, the main window, and the first-use window; and how
//! a route takes one to a page.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use isonomic_app::SettingsStore;
use reports::kept::Kept;
use serde_json::{json, Value};
use shell::menubar::LoginToggle;
use shell::onboarding::{self, Chosen, Onboarding};
use shell::settings::account_port::{AccountPort, Unavailable};
use shell::settings::engine::SettingsEngine;
use shell::settings::{app_pages, model, nav, Settings};
use shell::Shell;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, WindowBounds, WindowOptions,
};

use crate::first_use;
use crate::given::status;
use crate::story::only;
use crate::tree::Target;
use crate::world::{Open, World};

/// Tall enough that a whole page is drawn without scrolling, unless a
/// story sets a size of its own.
const TALL: (f32, f32) = (1376., 4000.);

/// The steps of first use, and what is pressed on the one before to come to
/// each.
const WAY: [(&str, &str); 6] = [
    ("terms", "onboarding-new-account"),
    ("sign-in", "onboarding-accept"),
    ("id", "onboarding-local"),
    ("models", "onboarding-next"),
    ("integrations", "onboarding-next"),
    ("finish", "onboarding-next"),
];

pub enum View {
    Settings(Entity<Settings>),
    Window(Entity<Shell>),
    /// First use, and whether the person has been through it.
    FirstUse(Entity<Onboarding>, Rc<Cell<bool>>),
}

impl World {
    fn options() -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(TALL.0), px(TALL.1)),
            })),
            ..Default::default()
        }
    }

    pub fn settings_window(&mut self) -> Result<(AnyWindowHandle, View), String> {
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
                        view.show_left_out(cx);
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

    pub fn whole_window(&mut self) -> Result<(AnyWindowHandle, View), String> {
        let engine = self
            .engine
            .clone()
            .ok_or("the whole window needs an engine")?;
        let store: Arc<dyn SettingsStore> = self.store.clone();
        let shortcuts = self.shortcuts();
        let failures = self.store.failures();
        let capsule = self.capsule.path().to_path_buf();
        let updates = status(&self.fixture["updates"])?;
        let relaunched = Arc::clone(&self.relaunched);
        let cx = self.here()?;
        let tabs = self.tabs.as_ref();
        let (window, shell) = cx
            .update(|cx| {
                ui::init(cx);
                ui::open_window(Self::options(), cx, |_, cx| {
                    cx.new(|cx| {
                        let mut shell = Shell::new(engine.live(), cx);
                        shell.offer_settings(store, cx);
                        shell.offer_settings_engine(engine);
                        shell.offer_settings_shortcuts(shortcuts);
                        shell.offer_settings_capsule(capsule);
                        shell.follow_save_failures(failures, cx);
                        shell.on_relaunch(move |_| {
                            relaunched.fetch_add(1, Ordering::Relaxed);
                        });
                        shell.set_update(updates, cx);
                        if let Some(tabs) = tabs {
                            tabs.mount(&mut shell, cx);
                        }
                        shell
                    })
                })
            })
            .map_err(|e| e.to_string())?;
        Ok((window, View::Window(shell)))
    }

    pub fn first_use_window(&mut self) -> Result<(AnyWindowHandle, View), String> {
        let backend = self
            .first_use
            .clone()
            .ok_or("the first-use window needs `first_use`")?;
        let done = Rc::new(Cell::new(false));
        let heard = Rc::clone(&done);
        let (window, view) = self
            .here()?
            .update(|cx| {
                ui::init(cx);
                let options = onboarding::window_options(cx);
                ui::open_window(options, cx, |_, cx| {
                    let view = cx.new(|cx| Onboarding::over(backend, cx));
                    cx.subscribe(&view, move |_, chosen: &Chosen, _| {
                        heard.set(*chosen == Chosen::NewAccount);
                    })
                    .detach();
                    view
                })
            })
            .map_err(|e| e.to_string())?;
        Ok((window, View::FirstUse(view, done)))
    }

    /// Let the motion under way end, or the wait for another code.
    pub fn play_out(&mut self, what: &Value) -> Result<(), String> {
        let View::FirstUse(view, _) = &self.opened()?.view else {
            return Err("only the first-use window is played out".into());
        };
        let view = view.clone();
        // It starts its clock when it is first drawn.
        self.tree()?;
        let mut cx = self.here()?;
        match what.as_str() {
            None => view.update(&mut cx, first_use::play_out),
            Some("resend-wait") => view.update(&mut cx, |view, cx| view.skip_resend_wait(cx)),
            Some(other) => return Err(format!("nothing is called {other:?} to play out")),
        }
        self.settle();
        Ok(())
    }

    /// Has the first-use window said that the main one is to take over?
    pub fn first_use_over(&mut self) -> Result<bool, String> {
        match &self.opened()?.view {
            View::FirstUse(_, done) => Ok(done.get()),
            _ => Err("only the first-use window hands over".into()),
        }
    }

    /// Set the state of updates, as the updater does: `click_failed` says
    /// that the problem answers a click.
    pub fn update_status(&mut self, with: &Value) -> Result<(), String> {
        only(
            with,
            "updates",
            &["stage", "version", "problem", "click_failed", "unchecked"],
        )?;
        let View::Window(shell) = &self.opened()?.view else {
            return Err("only the whole window shows updates".into());
        };
        let (shell, mut next) = (shell.clone(), status(with)?);
        shell.update(&mut self.here()?, |shell, cx| {
            let now = shell.update_status();
            let failed = with["click_failed"] == true;
            next.problems = now.problems + u64::from(next.problem.is_some());
            next.failed_clicks = now.failed_clicks + u64::from(failed);
            next.click_answer = next.problem.clone().filter(|_| failed);
            shell.set_update(next, cx);
        });
        self.settle();
        Ok(())
    }

    /// Open the first-use window, or the main one with no tab open. After first use
    /// the main window takes over, on the same store.
    fn go_outside_settings(&mut self, route: &str) -> Result<(), String> {
        let (first_use, done) = match &self.opened()?.view {
            View::FirstUse(_, done) => (true, done.get()),
            _ => (false, false),
        };
        match route {
            "first-use" if first_use => self.play_out(&Value::Null),
            _ if first_use && route.starts_with("first-use/") => {
                let step = route.trim_start_matches("first-use/");
                let ends = WAY.iter().position(|(name, _)| *name == step);
                let ends = ends.ok_or_else(|| format!("first use has no step {step:?}"))?;
                self.play_out(&Value::Null)?;
                for (_, press) in &WAY[..=ends] {
                    let path = {
                        let tree = self.tree()?;
                        tree.control(&Target::id(press))?.path.clone()
                    };
                    let target = json!({"path": path});
                    self.call(json!({"call": "act", "action": "click", "target": target}))?;
                    self.play_out(&Value::Null)?;
                }
                Ok(())
            }
            "window" if first_use && !done => Err("first use is not over".into()),
            "window" if first_use => {
                let (window, view) = self.whole_window()?;
                self.show(window, view)
            }
            // The main window shows what it shows; only a tab puts Settings
            // away.
            "window" => match &self.opened()?.view {
                View::Window(shell) => {
                    let shell = shell.clone();
                    let settings = shell.read_with(&self.here()?, |s, _| s.settings().is_some());
                    match settings {
                        true => Err("Settings is on show: a tab puts it away".into()),
                        false => Ok(()),
                    }
                }
                _ => Err("the fixture's window is not the main window".into()),
            },
            _ => Err(format!("the fixture's window has no {route:?}")),
        }
    }

    /// Go to `route`: `window`, `first-use/<step>`, or `settings/<page>` with a tab or a sub-page after it.
    /// `of` names the connection a sub-page is about.
    pub fn go(&mut self, route: &str, of: Option<&str>) -> Result<(), String> {
        if let Some(real) = &mut self.real {
            return real.go(route);
        }
        if !route.starts_with("settings") {
            return self.go_outside_settings(route);
        }
        let mut parts = route.split('/');
        if parts.next() != Some("settings") {
            return Err(format!("no route {route:?}"));
        }
        let page = parts.next().ok_or("a route names a page")?.to_string();
        let more = parts.next().map(str::to_string);
        // An app's page has its app in its key.
        let (page, more) = match (page.as_str(), more) {
            ("app", Some(id)) => (app_pages::key(&id), None),
            (_, more) => (page, more),
        };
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
                        // The app starts with the focus on the tab on show.
                        shell.focus_start(window, cx);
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
                (page, "connection", None) => {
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
}
