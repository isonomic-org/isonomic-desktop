// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The steps of a story, each one verb with its arguments. The verbs that
//! work the window go to the automation port by the port's own names; the
//! rest speak for what is around the window: the engine, the account
//! service, the system's file picker, time.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::engine::{holds, OPTIONAL};
use crate::script::{known, Script, TOO_OLD};
use crate::story::only;
use crate::tree::{Node, Target, Tree, CONTROLS};
use crate::world::World;
use crate::{break_it, expect, looks};

/// How long a wait lasts unless it says otherwise.
const LIMIT: Duration = Duration::from_secs(5);

/// A story while it runs.
pub struct Run {
    pub world: World,
    /// What was on show when the story last looked for a change.
    pub before: Option<Tree>,
    /// Checks this layer has no means for, by name.
    pub unchecked: Vec<String>,
}

/// Every verb a step can use.
pub const VERBS: &[&str] = &[
    "open",
    "act",
    "key",
    "type",
    "wait",
    "window",
    "expect",
    "shot",
    "engine",
    "fake",
    "pick",
    "double_every",
    "paste",
    "pass",
    "play_out",
    "resize_through",
    "restart",
    "tab_through",
    "scroll_through",
    "forget_url",
    "model",
    "updates",
];

/// The verbs only a story for a Mac may use: they need the real app, the
/// real engine, or the system around them. The runner there gives them
/// their meaning; here they are only known by name.
pub const MAC_VERBS: &[&str] = &[
    "change_every",
    "chat",
    "disk",
    "fake_signin",
    "first_frame",
    "for_each_catalogue_model",
    "fs",
    "network",
    "process",
    "proxy",
    "snapshot_values",
    "system",
    "system_key",
    "tree_equal",
    "update_feed",
    "wait_relaunch",
];

/// The call `fake: {fail: ...}` names to refuse saving the window's own
/// settings.
const SAVE: &str = "settings.save";

/// The one verb of `with`, beside the arguments in `extra`.
fn verb<'a>(
    with: &'a Value,
    what: &str,
    extra: &[&str],
) -> Result<(&'a Map<String, Value>, &'a str, &'a Value), String> {
    let map = with.as_object().ok_or(format!("{what} is a map"))?;
    let verbs: Vec<_> = map
        .iter()
        .filter(|(key, _)| !extra.contains(&key.as_str()))
        .collect();
    match verbs[..] {
        [(verb, target)] => Ok((map, verb, target)),
        _ => Err(format!("{what} takes one verb, with {extra:?}: {with}")),
    }
}

fn one<'a>(value: &'a Value, what: &str) -> Result<(&'a str, &'a Value), String> {
    let map = value
        .as_object()
        .ok_or_else(|| format!("{what}: {value}"))?;
    let (key, value) = map
        .iter()
        .next()
        .ok_or_else(|| format!("an empty {what}"))?;
    Ok((key, value))
}

fn words(value: &Value, what: &str) -> Result<String, String> {
    let text = value.as_str().ok_or_else(|| format!("{what}: {value}"))?;
    Ok(text.to_string())
}

fn list(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(list) => list.clone(),
        one => vec![one.clone()],
    }
}

impl Run {
    pub fn step(&mut self, step: &Value) -> Result<(), String> {
        let (verb, with) = one(step, "step")?;
        match verb {
            "open" => self.open(with),
            "act" => self.act(with),
            "key" => {
                let keys = list(with);
                let keys: Vec<&str> = keys.iter().filter_map(Value::as_str).collect();
                self.world.press(&keys)
            }
            "type" => {
                let text = words(with, "text")?;
                self.world.write(&text)
            }
            "window" => {
                let known = ["size", "theme", "text_size", "reduce_motion"];
                only(with, "window", &known)?;
                let mut call = with.clone();
                call["call"] = json!("window");
                self.world.call(call)?;
                self.sized(&with["size"])
            }
            "wait" => self.wait(with),
            "expect" => expect::all(self, with),
            // Headless, nothing is painted: the picture is taken where
            // the story runs on a Mac.
            "shot" => {
                self.unchecked.push("picture".into());
                Ok(())
            }
            "engine" => self.engine(with),
            "fake" => list(with).iter().try_for_each(|one| self.fake(one)),
            "pick" => self.pick(with),
            "double_every" => break_it::double_every(self, with),
            "paste" => break_it::paste(self, with),
            "pass" => {
                let seconds = with.as_f64().ok_or("pass takes seconds")?;
                self.world.pass(Duration::from_secs_f64(seconds));
                Ok(())
            }
            "model" => match &self.world.tabs {
                Some(tabs) => tabs.model(with),
                None => Err("no app is mounted to ask a model".into()),
            },
            "forget_url" => self.world.host.forget_url(),
            "play_out" => self.world.play_out(with),
            "updates" => self.world.update_status(with),
            "resize_through" => self.resize_through(with),
            "restart" => self.world.restart(),
            "tab_through" => looks::tab_through(self, with),
            "scroll_through" => self.scroll_through(with),
            other => Err(format!("no step {other:?}; a step is one of {VERBS:?}")),
        }
    }

    fn open(&mut self, with: &Value) -> Result<(), String> {
        only(with, "open", &["route", "of"])?;
        let route = with["route"].as_str().or(with.as_str());
        let route = route.ok_or("open names a route")?.to_string();
        self.world.go(&route, with["of"].as_str())?;
        self.before = Some(self.world.tree()?);
        Ok(())
    }

    /// `{click: target}` and the port's other actions, and `{drag, to}`.
    fn act(&mut self, with: &Value) -> Result<(), String> {
        let extra = ["to", "delta", "offset", "button"];
        let (map, action, target) = verb(with, "act", &extra)?;
        let target = Target::parse(target)?;
        let mut call = json!({
            "call": "act",
            "action": action,
            "target": self.aim(&target, action == "focus")?,
        });
        for key in ["delta", "offset", "button"] {
            if let Some(value) = map.get(key) {
                call[key] = value.clone();
            }
        }
        if let Some(to) = map.get("to") {
            call["to"] = self.aim(&Target::parse(to)?, false)?;
        }
        self.world.call(call).map(drop)
    }

    /// Where the port puts the pointer for `target`: the control it names,
    /// or, for a row that holds none, what the row draws.
    fn aim(&mut self, target: &Target, control_only: bool) -> Result<Value, String> {
        let tree = self.world.tree_with(target)?;
        let refused = match tree.control(target) {
            Ok(node) => return Ok(json!({"path": node.path})),
            Err(words) => words,
        };
        let nodes = tree.nodes(target);
        let holds_controls = refused.contains(" controls:");
        if control_only || holds_controls {
            return Err(refused);
        }
        let node = nodes
            .iter()
            .find(|node| target.id.as_deref().is_some_and(|id| node.ends_with(id)))
            .or(nodes.first());
        if let Some(node) = node {
            return Ok(json!({"path": node.path}));
        }
        match tree.texts(target)[..] {
            [] => Err(format!("{} is not on show", target.words())),
            [text, ..] => Ok(json!({"text": text.text})),
        }
    }

    fn wait(&mut self, with: &Value) -> Result<(), String> {
        only(with, "wait", &["until", "target", "value", "limit"])?;
        let limit = match with["limit"].as_u64() {
            Some(ms) => Duration::from_millis(ms),
            None => LIMIT,
        };
        let until = with["until"].as_str().ok_or("wait names what for")?;
        if until == "idle" {
            return self.world.idle(limit).map(drop);
        }
        let target = Target::parse(&with["target"])?;
        let named = target.words();
        if until == "absent" && target.text.is_some() && self.world.real.is_some() {
            self.unchecked.push(format!("that {named} is nowhere"));
        }
        let value = with["value"].as_str().map(str::to_string);
        let met = move |tree: &Tree| match until {
            "present" if tree.present(&target) => Ok(()),
            "present" => Err(format!("{named} is not on show")),
            "absent" if !tree.present(&target) => Ok(()),
            "absent" => Err(format!("{named} is still on show")),
            "focused" => {
                let nodes = tree.nodes(&target);
                let focused = nodes.iter().any(|node| node.is("focused") == Some(true));
                focused.then_some(()).ok_or(format!("{named} has no focus"))
            }
            "value" => {
                let node = tree.control(&target)?;
                let met = node.value == value;
                met.then_some(())
                    .ok_or(format!("{named} says {:?}", node.value))
            }
            other => Err(format!("wait has no {other:?}")),
        };
        if let Err(why) = self.world.wait(limit, met) {
            // It may have come in where the window has to be scrolled to.
            let looked = Target::parse(&with["target"])?;
            if until != "present" || !self.world.tree_with(&looked)?.present(&looked) {
                return Err(why);
            }
        }
        if until == "present" {
            // What comes in fades in.
            self.world.pass(Duration::from_millis(300));
        }
        Ok(())
    }

    /// `stop`, `start`, or `{services: [...]}` as the engine says them.
    fn engine(&mut self, with: &Value) -> Result<(), String> {
        let engine = self
            .world
            .engine
            .clone()
            .ok_or("the fixture has no engine")?;
        match with.as_str() {
            Some("stop") => engine.connect(false)?,
            Some("start") => engine.connect(true)?,
            Some(other) => return Err(format!("the engine can't {other:?}")),
            None => {
                holds(with)?;
                for (key, value) in with.as_object().into_iter().flatten() {
                    engine.set(key, value.clone());
                }
                engine.connect(true)?;
            }
        }
        self.world.settle();
        Ok(())
    }

    /// What answers the call named `call`: the account service for
    /// `account.*`, the engine for the rest.
    fn script<T>(&self, call: &str, act: impl FnOnce(&Script) -> T) -> Result<T, String> {
        known(call)?;
        if call.starts_with("account.") {
            let account = self.world.account.as_ref();
            Ok(act(&account
                .ok_or("the fixture has no account service")?
                .script))
        } else if call.starts_with("setup.") {
            let first_use = self.world.first_use.as_ref();
            Ok(act(&first_use
                .ok_or("the fixture has no `first_use`")?
                .script))
        } else {
            let engine = self.world.engine.as_ref();
            Ok(act(&engine.ok_or("the fixture has no engine")?.script))
        }
    }

    fn fake(&mut self, with: &Value) -> Result<(), String> {
        let (_, verb, what) = verb(with, "fake", &["with", "once", "to"])?;
        match verb {
            "hold" => {
                let call = words(what, "hold")?;
                self.script(&call, |script| script.hold(&call))?;
            }
            "release" => {
                let call = words(what, "release")?;
                self.script(&call, |script| script.release(&call))??;
            }
            "release_newest" => {
                let call = words(what, "release_newest")?;
                self.script(&call, |script| script.release_newest(&call))??;
            }
            "fail" => {
                let call = words(what, "fail")?;
                let said = words(&with["with"], "fail's `with`")?;
                let once = with["once"].as_bool().unwrap_or(false);
                if call == SAVE {
                    self.world.store.refuse(&said, once);
                } else {
                    self.script(&call, |script| script.refuse(&call, &said, once))?;
                }
            }
            "answer" => {
                let call = words(what, "answer")?;
                self.script(&call, |script| script.accept(&call))?;
            }
            "too_old" => {
                for call in OPTIONAL {
                    self.script(call, |script| script.refuse(call, TOO_OLD, false))?;
                }
            }
            "download" => {
                let model = words(what, "download")?;
                let engine = self.world.engine.clone().ok_or("no engine")?;
                engine.download_event(&model, with["to"].clone())?;
            }
            "connection" => {
                let id = words(what, "connection")?;
                let engine = self.world.engine.clone().ok_or("no engine")?;
                engine.connection_event(&id, &with["to"])?;
            }
            other => return Err(format!("fake has no {other:?}")),
        }
        self.world.settle();
        Ok(())
    }

    /// Answer the system's file picker: `cancel`, or a file's name in the
    /// story's own folder (`{file}` to open, `{save}` to write).
    fn pick(&mut self, with: &Value) -> Result<(), String> {
        let folder = self.world.capsule.path().to_path_buf();
        let place = |name: &Value| -> Result<PathBuf, String> {
            Ok(folder.join(words(name, "a file's name")?))
        };
        let place = match with.as_str() {
            Some("cancel") => None,
            _ if with["save"].is_string() => Some(place(&with["save"])?),
            _ => Some(place(&with["file"])?),
        };
        self.world.host.pick(place)?;
        self.world.settle();
        Ok(())
    }

    /// Whether the window is as large as it was told to be.
    fn sized(&mut self, wanted: &Value) -> Result<(), String> {
        if wanted.is_null() {
            return Ok(());
        }
        let (width, height) = looks::size(self)?;
        let has = json!([width, height]);
        let same = |n: usize| wanted[n].as_f64() == has[n].as_f64();
        (same(0) && same(1))
            .then_some(())
            .ok_or_else(|| format!("the window is {has}, not {wanted}"))
    }

    /// Resize the window from `from` to `to`, `by` so many points at a time,
    /// and back at once, with the checks made at every size on the way.
    fn resize_through(&mut self, with: &Value) -> Result<(), String> {
        only(with, "resize_through", &["from", "to", "by", "expect"])?;
        let side = |of: &str, n: usize| {
            let side = with[of][n].as_f64();
            side.ok_or(format!("resize_through has `{of}`: [width, height]"))
        };
        let (from, to) = (
            [side("from", 0)?, side("from", 1)?],
            [side("to", 0)?, side("to", 1)?],
        );
        let by = with["by"].as_f64().filter(|by| *by >= 1.);
        let by = by.ok_or("resize_through goes `by` so many points")?;
        let far = (to[0] - from[0]).abs().max((to[1] - from[1]).abs());
        let stops = (far / by).ceil().max(1.) as usize;
        for stop in (0..=stops).chain([0]) {
            let part = stop as f64 / stops as f64;
            let size = [0, 1].map(|n| (from[n] + (to[n] - from[n]) * part).round());
            self.world.call(json!({"call": "window", "size": size}))?;
            self.sized(&json!(size))?;
            expect::all(self, &with["expect"]).map_err(|e| format!("at {size:?}: {e}"))?;
        }
        Ok(())
    }

    /// Scroll `with` from its top to its end. As `{in, expect}`, the checks
    /// are made at every stop, and every control has to come into view.
    /// With `moves: true` it is a fault if there is nothing to scroll.
    fn scroll_through(&mut self, with: &Value) -> Result<(), String> {
        let checks = &with["expect"];
        let target = match &with["in"] {
            Value::Null => Target::parse(with)?,
            inside => {
                only(with, "scroll_through", &["in", "expect", "moves"])?;
                Target::parse(inside)?
            }
        };
        let (width, height) = looks::size(self)?;
        let far = (height / 2.).min(500.);
        let mut seen = BTreeSet::new();
        let mut last = self.world.tree()?;
        for stop in 0..100 {
            let nodes = last.nodes(&target).into_iter();
            let shown: Vec<_> = nodes.filter(|n| n.is("visible") == Some(true)).collect();
            // The wheel turns over the middle of a thing, which can lie under
            // what covers the edges of the window, or in the sidebar: take
            // the one nearest the middle of the window.
            let off_centre = |node: &Node| {
                let [x, y, w, h] = node.bounds;
                (x + w / 2. - width / 2.).hypot(y + h / 2. - height / 2.)
            };
            let first = shown
                .iter()
                .min_by(|a, b| off_centre(a).total_cmp(&off_centre(b)))
                .ok_or(format!("{} is not on show", target.words()))?;
            let at = json!({"path": first.path});
            seen.extend(shown.iter().map(|node| node.path.clone()));
            if !checks.is_null() {
                expect::all(self, checks).map_err(|e| format!("stop {stop}: {e}"))?;
            }
            self.world.call(json!({
                "call": "act", "action": "scroll", "target": at, "delta": [0, -far],
            }))?;
            let now = self.world.tree()?;
            if now != last {
                last = now;
                continue;
            }
            let nodes = last.nodes(&target).into_iter();
            if stop == 0 && with["moves"] == true {
                return Err(format!("{} does not scroll", target.words()));
            }
            let missed: Vec<_> = nodes
                .filter(|node| CONTROLS.contains(&node.role.as_str()))
                .filter(|node| !checks.is_null() && !seen.contains(&node.path))
                .map(Node::words)
                .collect();
            return match missed.first() {
                None => Ok(()),
                Some(one) => Err(format!("{} never in view: {one}", missed.len())),
            };
        }
        Err(format!("{} never ends", target.words()))
    }
}
