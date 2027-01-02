// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window a story runs in ([`crate::windows`]), over the stand-ins its
//! fixture fills.
//! Everything a story does to it goes through the automation port, the way
//! a test of the running app does it.

use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use serde_json::{json, Value};
use shell::settings::Settings;
use ui::automation::Port;
use ui::{
    AnyWindowHandle, AppContext as _, AsyncApp, Entity, KeyDownEvent, KeyUpEvent, Keystroke,
    PlatformInput,
};

use crate::engine::Engine;
use crate::first_use::FirstUse;
use crate::given::text;
use crate::host::Host;
use crate::in_app::Real;
use crate::stand_ins::{Account, Login, Store};
use crate::tabs::Tabs;
use crate::tree::{Target, Tree};
use crate::windows::View;

/// One frame, for waits that follow frames.
const FRAME: Duration = Duration::from_millis(50);

pub struct World {
    pub host: Host,
    /// The app, when the story runs in it and not in a window opened here.
    pub real: Option<Real>,
    cx: Option<AsyncApp>,
    pub engine: Option<Arc<Engine>>,
    pub account: Option<Arc<Account>>,
    /// What answers the first-use window.
    pub first_use: Option<Arc<FirstUse>>,
    /// The apps mounted in the window.
    pub tabs: Option<Tabs>,
    pub store: Arc<Store>,
    pub login: Option<Arc<Login>>,
    pub capsule: tempfile::TempDir,
    /// How often something the window hands Settings was pressed.
    pub pressed: Arc<AtomicUsize>,
    /// How often of those it was Report a problem.
    pub reported: Arc<AtomicUsize>,
    pub relaunched: Arc<AtomicUsize>,
    pub fixture: Value,
    pub open: Option<Open>,
}

pub struct Open {
    pub window: AnyWindowHandle,
    pub view: View,
    port: Port,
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
        let first_use = match &fixture["first_use"] {
            Value::Null => None,
            has => Some(FirstUse::new(has, account.clone())?),
        };
        let tabs = match &fixture["tabs"] {
            Value::Null => None,
            names => Some(Tabs::new(names)?),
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
            first_use,
            tabs,
            store: Store::holding(&fixture["store"]),
            login,
            capsule,
            pressed: Arc::default(),
            reported: Arc::default(),
            relaunched: Arc::default(),
            fixture,
            open: None,
        })
    }

    /// The context of the window opened here.
    pub fn here(&self) -> Result<AsyncApp, String> {
        self.cx
            .clone()
            .ok_or_else(|| "the window is the app's own".into())
    }

    /// Open the window, if it is not open yet.
    pub fn opened(&mut self) -> Result<&mut Open, String> {
        if self.open.is_none() {
            let (window, view) = match self.fixture["window"].as_str() {
                None if !self.fixture["window"].is_null() => {
                    return Err("`window` is a word".into());
                }
                Some("whole") => self.whole_window()?,
                Some("first-use") => self.first_use_window()?,
                None => self.settings_window()?,
                Some(odd) => return Err(format!("there is no window {odd:?}")),
            };
            self.show(window, view)?;
        }
        self.open.as_mut().ok_or_else(|| "no window".to_string())
    }

    /// From now on the story works `window`.
    pub fn show(&mut self, window: AnyWindowHandle, view: View) -> Result<(), String> {
        let log = self.capsule.path().join("port.jsonl");
        let port = Port::new(window, &log)?;
        self.open = Some(Open { window, view, port });
        self.settle();
        Ok(())
    }

    /// Let everything that can happen now happen.
    pub fn settle(&mut self) {
        self.host.park();
    }

    /// Let `time` pass on the window's own clock.
    pub fn pass(&mut self, time: Duration) {
        let mut left = time;
        // The apps' engine answers from threads of its own, so what asks it
        // every second is given each of its seconds.
        while self.tabs.is_some() {
            std::thread::sleep(Duration::from_millis(5));
            if left <= Duration::from_secs(1) {
                break;
            }
            left -= Duration::from_secs(1);
            self.host.advance(Duration::from_secs(1));
            self.settle();
        }
        self.host.advance(left);
        self.settle();
    }

    /// Close the window and open it again over what was kept: the main
    /// window, once first use has been gone through.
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
            if matches!(&open.view, View::Window(_)) {
                let (window, view) = self.whole_window()?;
                return self.show(window, view);
            }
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
            View::FirstUse(..) => Err("first use has no Settings".into()),
        }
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

    /// What the window shows once `target` is brought into view, where the
    /// window is not tall enough to draw all of a page.
    pub fn tree_with(&mut self, target: &Target) -> Result<Tree, String> {
        if let Some(real) = &mut self.real {
            real.seek(target)?;
        }
        self.tree()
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
        let first_use = self.first_use.iter().flat_map(|f| f.script.calls());
        let lines = engine
            .chain(account)
            .chain(first_use)
            .map(|call| format!("{} {}\n", call.name, call.with));
        let calls: String = lines.collect();
        format!("{calls}\nstore: {}", self.store.values())
    }

    /// The page on show and its tab, as a route writes them.
    pub fn route(&mut self) -> Result<String, String> {
        let view = self.view()?;
        Ok(view.read_with(&self.here()?, |view, cx| {
            let page = view.page_key(cx);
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
