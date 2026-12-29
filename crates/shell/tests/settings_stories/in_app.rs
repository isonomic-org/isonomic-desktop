// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The other place a story runs: the running app, its real window over its
//! real engine. The check build that `ISONOMIC_APP` names is started in a
//! Capsule of its own, and the story's steps go to it over its automation
//! port. What stands behind the window is the app's own: what it keeps is
//! read from its files, and what only a stand-in could say is not checked.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use app_driver::{App, Home};
use serde_json::{json, Value};
use shell::apps::LINEUP;
use shell::settings::{nav, pages, APP as SETTINGS_APP, KEY};

use crate::own_engine::OwnEngine;
use crate::story::Story;
use crate::tree::{Node, Target, Tree};

/// Names the check build's window program.
pub const PROGRAM: &str = "ISONOMIC_APP";
/// The gear in the window's bar.
const GEAR: &str = "Settings";
/// How far one turn of the wheel goes, and how many it takes at most to
/// bring a control into view.
const TURN: f64 = 240.;
const TURNS: usize = 60;
/// The steps that tell a stand-in what to do.
const STANDS_IN: &[&str] = &["engine", "fake", "pick"];
/// How long what the window changed may take to be on the disk.
const KEPT_IN: Duration = Duration::from_secs(5);

pub struct Real {
    program: PathBuf,
    app: Option<App>,
    engine: OwnEngine,
    home: Home,
}

fn file(home: &Home) -> PathBuf {
    let name = format!("settings/apps/{SETTINGS_APP}.json");
    home.capsule().join(name)
}

impl Real {
    pub fn capsule(&self) -> PathBuf {
        self.home.capsule()
    }

    /// An app that starts out keeping `store`, the fixture's settings.
    pub fn new(store: &Value) -> Result<Self, String> {
        let program = std::env::var_os(PROGRAM).ok_or(format!("{PROGRAM} names no program"))?;
        let home = Home::new().map_err(|e| e.to_string())?;
        let home = home.with("ISONOMIC_SETTINGS_LEFT_OUT", "1");
        if !store.is_null() {
            let file = file(&home);
            let kept = json!({KEY: store}).to_string();
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new("/")))
                .and_then(|()| std::fs::write(&file, kept))
                .map_err(|e| e.to_string())?;
        }
        Ok(Self {
            program: program.into(),
            app: None,
            engine: OwnEngine::of(&home.capsule())?,
            home,
        })
    }

    fn app(&mut self) -> Result<&mut App, String> {
        if self.app.is_none() {
            self.app = Some(App::start(&self.program, &self.home)?);
            self.engine.answers()?;
        }
        self.app.as_mut().ok_or_else(|| "no app".to_string())
    }

    /// Quit the way a person does, and start again on the same Capsule.
    pub fn restart(&mut self) -> Result<(), String> {
        if let Some(app) = self.app.take() {
            let status = app.quit()?;
            if !status.success() {
                return Err(format!("the app did not quit cleanly: {status}"));
            }
            self.engine.ends()?;
        }
        self.app().map(drop)
    }

    pub fn call(&mut self, request: &Value) -> Result<Value, String> {
        if request["call"] == "act" && request["action"] != "focus" {
            if let Some(path) = request["target"]["path"].as_str() {
                self.bring_in_view(path)?;
            }
        }
        self.app()?.call(request)
    }

    pub fn tree(&mut self) -> Result<Tree, String> {
        let answer = self.app()?.call(&json!({"call": "tree", "texts": true}))?;
        Ok(Tree::new(&answer, None))
    }

    /// Turn the wheel until the control at `path` is in view, as a person
    /// does before pressing it: the window is no taller than its screen.
    fn bring_in_view(&mut self, path: &str) -> Result<(), String> {
        for _ in 0..TURNS {
            let tree = self.tree()?;
            let Some(node) = tree.nodes.iter().find(|node| node.path == path) else {
                // The port says what is wrong with it.
                return Ok(());
            };
            let (_, height) = self.size()?;
            let middle = node.bounds[1] + node.bounds[3] / 2.;
            let shown = |node: &Node| node.is("visible") == Some(true);
            if shown(node) && (0. ..height).contains(&middle) {
                return Ok(());
            }
            // What is in view and nearest to it in the tree scrolls with it.
            let shared = |other: &Node| {
                let ids = other.path.split('/').zip(path.split('/'));
                ids.take_while(|(a, b)| a == b).count()
            };
            let near = tree.nodes.iter().filter(|other| {
                let middle = other.bounds[1] + other.bounds[3] / 2.;
                shown(other) && (0. ..height).contains(&middle)
            });
            let near = near
                .max_by_key(|other| shared(other))
                .ok_or("nothing is in view")?;
            let turn = if middle < height / 2. { TURN } else { -TURN };
            let request = json!({
                "call": "act", "action": "scroll",
                "target": {"path": near.path}, "delta": [0, turn],
            });
            let app = self.app()?;
            app.call(&request)?;
            app.call(&json!({"call": "wait", "until": "idle"}))?;
        }
        Err(format!("{path} never came into view"))
    }

    /// Scroll what is in the middle of the window until `target` is on show:
    /// a long list draws only the part of it that is in view. Leaves it at
    /// its end when the target is nowhere in it.
    pub fn seek(&mut self, target: &Target) -> Result<(), String> {
        // A page's own row is in the sidebar, which scrolls by itself.
        let aside = target.role.as_deref() == Some("TreeItem");
        self.seek_in(target, |node| !aside || node.role == "TreeItem")
    }

    /// [`Self::seek`], with the wheel over one of the things `over` names.
    fn seek_in(&mut self, target: &Target, over: impl Fn(&Node) -> bool) -> Result<(), String> {
        let mut tree = self.tree()?;
        if tree.present(target) {
            return Ok(());
        }
        let (width, height) = self.size()?;
        let middle = |tree: &Tree| {
            let away = |node: &Node| {
                let [x, y, w, h] = node.bounds;
                (x + w / 2. - width / 2.).hypot(y + h / 2. - height / 2.)
            };
            let shown = tree.nodes.iter();
            let shown = shown.filter(|node| node.is("visible") == Some(true) && over(node));
            let nearest = shown.min_by(|a, b| away(a).total_cmp(&away(b)));
            nearest.map(|node| node.path.clone())
        };
        let mut turn = f64::from(u16::MAX);
        for _ in 0..TURNS {
            // What was scrolled may have left the window.
            let at = middle(&tree).ok_or("nothing is in view")?;
            let request = json!({
                "call": "act", "action": "scroll",
                "target": {"path": at}, "delta": [0, turn],
            });
            let app = self.app()?;
            app.call(&request)?;
            app.call(&json!({"call": "wait", "until": "idle"}))?;
            let next = self.tree()?;
            let still = turn < 0. && next.nodes == tree.nodes;
            tree = next;
            if tree.present(target) || still {
                break;
            }
            turn = -height / 2.;
        }
        Ok(())
    }

    fn size(&mut self) -> Result<(f64, f64), String> {
        let window = self.app()?.call(&json!({"call": "window"}))?;
        let side = |key: &str| window["content"][key].as_f64().unwrap_or_default();
        Ok((side("w"), side("h")))
    }

    pub fn press(&mut self, keys: &[&str]) -> Result<(), String> {
        for key in keys {
            // The stories name the Mac's command key; elsewhere it is control.
            let key = match cfg!(target_os = "macos") {
                true => key.to_string(),
                false => key.replace("cmd-", "ctrl-"),
            };
            self.app()?.call(&json!({"call": "key", "keys": key}))?;
        }
        Ok(())
    }

    pub fn write(&mut self, text: &str) -> Result<(), String> {
        self.app()?
            .call(&json!({"call": "type", "text": text}))
            .map(drop)
    }

    /// Go to `route` by the gear, the sidebar and the page's tabs.
    pub fn go(&mut self, route: &str) -> Result<(), String> {
        let parts: Vec<&str> = route.split('/').collect();
        let (page, tab) = match parts[..] {
            ["settings", page] => (page, None),
            ["settings", "app", id] => return self.go_to_app_page(id),
            ["settings", page, tab] => (page, Some(tab)),
            _ => return Err(format!("no route {route:?}")),
        };
        let page = nav::find(page).ok_or(format!("Settings has no page {page:?}"))?;
        self.go_to_page(page.title)?;
        if let Some(wanted) = tab {
            let tab = page.tabs.iter().find(|tab| pages::slug(tab) == wanted);
            let tab = tab.ok_or(format!("{route}: only a page or a tab opens in the app"))?;
            self.press_named("Tab", tab)?;
        }
        Ok(())
    }

    /// An app's page has the app's name in the sidebar.
    fn go_to_app_page(&mut self, id: &str) -> Result<(), String> {
        let place = LINEUP.iter().find(|place| place.id == id);
        self.go_to_page(place.ok_or(format!("no app {id:?}"))?.name)
    }

    fn go_to_page(&mut self, title: &str) -> Result<(), String> {
        let tree = self.tree()?;
        let pages = json!({"role": "TreeItem"});
        if !tree.present(&Target::parse(&pages)?) {
            self.press_named("Button", GEAR)?;
            let ready =
                json!({"call": "wait", "until": "present", "target": pages, "limit": 15000});
            self.app()?.call(&ready)?;
        }
        // On a small screen the sidebar draws only the pages in view.
        let item = Target::parse(&json!({"role": "TreeItem", "name": title}))?;
        self.seek(&item)?;
        self.press_named("TreeItem", title)
    }

    fn press_named(&mut self, role: &str, name: &str) -> Result<(), String> {
        let target = json!({"role": role, "name": name});
        let ready = json!({"call": "wait", "until": "present", "target": target, "limit": 15000});
        self.app()?.call(&ready)?;
        let tree = self.tree()?;
        let path = tree.control_or_node(&Target::parse(&target)?)?.path.clone();
        self.call(&json!({"call": "act", "action": "click", "target": {"path": path}}))?;
        let idle = json!({"call": "wait", "until": "idle", "limit": 15000});
        self.app()?.call(&idle).map(drop)
    }

    /// What the app keeps, once `met` holds of it: it is written a moment
    /// after the window changes it.
    pub fn kept(&self, met: impl Fn(&Value) -> Result<(), String>) -> Result<(), String> {
        let asked = Instant::now();
        loop {
            let text = std::fs::read_to_string(file(&self.home)).unwrap_or_default();
            let mut kept: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            match met(&kept[KEY].take()) {
                Ok(()) => return Ok(()),
                Err(why) if asked.elapsed() > KEPT_IN => return Err(why),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// Keep what tells why a story failed in `folder`: the app's logs, the
    /// port's, and a picture where the system gives one.
    pub fn keep(&mut self, folder: &Path) {
        let _ = std::fs::create_dir_all(folder);
        if let Some(app) = &mut self.app {
            let shot = json!({"call": "shot", "path": folder.join("window.png")});
            if let Err(why) = app.call(&shot) {
                eprintln!("no picture of the window: {why}");
            }
        }
        // In the run's own log too: a problem notice covers the window and
        // takes the next press.
        let pending = reports::store::Store::in_capsule(&self.home.capsule()).pending();
        for report in pending {
            eprintln!(
                "the app kept a problem report: {}: {}",
                report.document["kind"], report.document["message"]
            );
        }
        if let Err(e) = self.home.keep_logs(folder) {
            eprintln!("{}: {e}", folder.display());
        }
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        // The app first, then its engine, and only then their folder.
        drop(self.app.take());
        if let Err(why) = self.engine.ends() {
            eprintln!("{}: {why}", self.home.capsule().display());
        }
    }
}

/// Why `story` can't be played in the app: it asks something of a stand-in.
pub fn needs_a_stand_in(story: &Story) -> Option<String> {
    let given = story.given.as_object().into_iter().flatten();
    let given = given
        .map(|(key, _)| key.as_str())
        .find(|key| *key != "store");
    let steps = story.steps.iter().filter_map(Value::as_object);
    let step = steps
        .flat_map(|step| step.keys())
        .find(|verb| STANDS_IN.contains(&verb.as_str()));
    let what = given.or(step.map(String::as_str))?;
    Some(format!("`{what}` is for a stand-in, and the app has none"))
}
