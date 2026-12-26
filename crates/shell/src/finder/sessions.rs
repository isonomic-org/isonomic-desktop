// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps' sessions in the search box, found by title: a chat, to the
//! person.
//!
//! The engine is asked once each time the box opens, never for a letter: it
//! reads every session each time. What it said last is shown until it
//! answers. That is kept in memory only, and not for an app that has been
//! on screen since: a session may have been deleted there.

use std::collections::HashMap;

use find::{Candidate, ItemKey, Millis};
use isonomic_client::{Agents, ClientError};
use isonomic_proto::agents::{ListSessions, SessionSummary};
use ui::{AppContext as _, Context, Window};

use super::open::Target;
use super::sources::{Item, Kind};
use crate::Shell;

/// How many sessions one page has, and how many pages are read.
const PAGE: u32 = 1000;
const PAGES: usize = 3;
/// The most letters of a title that are kept.
const LONGEST_TITLE: usize = 200;

/// The link that opens a session, from its app's id and its own. `None`
/// for an app whose sessions have none: they are not listed.
pub type SessionLink = fn(app: &str, session: &str) -> Option<String>;

#[derive(Clone, Debug, PartialEq)]
struct Session {
    app: String,
    id: String,
    title: String,
    changed: Millis,
}

#[derive(Default)]
pub(super) struct Sessions {
    source: Option<(Agents, SessionLink)>,
    /// What the engine said last.
    kept: Vec<Session>,
    /// How often the engine was asked. Only its answer to the last ask is
    /// kept: one that took longer than the next is older.
    asks: u64,
    /// Another app was on screen since the last ask: its answer is for the
    /// open box only.
    passed: bool,
    /// The session opened from the box last, until another tab or
    /// another link is.
    pub shown: Option<ItemKey>,
}

impl Sessions {
    /// The app with this id is or was on screen: what is known of its
    /// sessions may be over.
    pub fn drop_app(&mut self, app: &str) {
        self.kept.retain(|session| session.app != app);
        self.passed = true;
    }

    /// The engine is asked now: the number of this ask.
    fn ask(&mut self) -> u64 {
        self.passed = false;
        self.asks += 1;
        self.asks
    }

    /// Keep what the engine said to `ask`, unless it may be over.
    fn keep(&mut self, ask: u64, found: Vec<Session>) {
        if self.asks == ask && !self.passed {
            self.kept = found;
        }
    }
}

/// Every session that is not archived. An app may use archiving as its
/// delete, so showing one could bring back what the person deleted.
async fn read(agents: Agents) -> Result<Vec<SessionSummary>, ClientError> {
    let mut all = Vec::new();
    let mut cursor = None;
    for _ in 0..PAGES {
        let (items, next) = agents
            .list(ListSessions {
                archived: Some(false),
                cursor,
                limit: PAGE,
                ..Default::default()
            })
            .await?;
        all.extend(items);
        cursor = next;
        if cursor.is_none() {
            break;
        }
    }
    Ok(all)
}

/// The sessions with a title of their own. A fork is a version of the
/// session it came from: it is not listed, and makes that one newer.
fn named(all: Vec<SessionSummary>) -> Vec<Session> {
    let parents: HashMap<&str, &str> = all
        .iter()
        .filter_map(|one| Some((one.id.as_str(), one.forked_from.as_ref()?.session.as_str())))
        .collect();
    let mut newest: HashMap<&str, u64> = HashMap::new();
    for one in &all {
        let mut root = one.id.as_str();
        // As many steps as there are forks: two may name each other.
        for _ in 0..parents.len() {
            match parents.get(root) {
                Some(parent) => root = parent,
                None => break,
            }
        }
        let at = newest.entry(root).or_default();
        *at = (*at).max(one.updated_at);
    }
    let roots = all.iter().filter(|one| one.forked_from.is_none());
    roots
        .filter_map(|one| {
            let title = one.title.as_deref()?;
            let words: Vec<&str> = title.split_whitespace().collect();
            let title: String = words.join(" ").chars().take(LONGEST_TITLE).collect();
            let changed = newest.get(one.id.as_str()).copied();
            (!title.is_empty()).then(|| Session {
                app: one.app.as_str().to_owned(),
                id: one.id.as_str().to_owned(),
                title,
                changed: Millis::try_from(changed.unwrap_or(one.updated_at)).unwrap_or(Millis::MAX),
            })
        })
        .collect()
}

/// How long ago `then` was, in one short word.
fn age(then: Millis, now: Millis) -> String {
    let minutes = now.saturating_sub(then).max(0) / 60_000;
    match minutes {
        0 => "now".to_owned(),
        1..60 => format!("{minutes}m"),
        60..1_440 => format!("{}h", minutes / 60),
        1_440..10_080 => format!("{}d", minutes / 1_440),
        10_080..524_160 => format!("{}w", minutes / 10_080),
        _ => format!("{}y", (minutes / 525_600).max(1)),
    }
}

impl Shell {
    /// Find sessions in the search box too, asked of `agents`: the window's
    /// own, which sees every app's. `link` says how one is opened.
    pub fn find_sessions(&mut self, agents: Agents, link: SessionLink) {
        self.finder.sessions.source = Some((agents, link));
    }

    /// The rows of the sessions known now, of apps that are in the lineup.
    fn session_items(&self, sessions: &[Session], now: Millis) -> Vec<Item> {
        let Some((_, link)) = &self.finder.sessions.source else {
            return Vec::new();
        };
        let row = |session: &Session| {
            let tab = self
                .listed
                .iter()
                .find(|tab| tab.id == session.app.as_str());
            let tab = tab.filter(|tab| tab.app.is_some())?;
            Some(Item {
                candidate: Candidate {
                    key: ItemKey::new("session", format!("{}/{}", session.app, session.id)),
                    title: session.title.clone(),
                    words: Vec::new(),
                    home: Some(session.app.clone()),
                    changed: Some(session.changed),
                },
                kind: Kind::Session,
                icon: tab.icon.clone(),
                note: format!("{} \u{b7} {}", tab.title, age(session.changed, now)).into(),
                keys: None,
                suggested: false,
                target: Target::Link(link(&session.app, &session.id)?),
            })
        };
        sessions.iter().filter_map(row).collect()
    }

    /// Show the sessions known from before in the open box, and ask the
    /// engine for those there are now.
    pub(super) fn ask_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((agents, _)), Some(finder)) =
            (self.finder.sessions.source.clone(), self.finder().cloned())
        else {
            return;
        };
        let on_screen = self.selected_app().to_owned();
        self.finder.sessions.drop_app(&on_screen);
        let ask = self.finder.sessions.ask();
        let known = self.session_items(&self.finder.sessions.kept, super::memory::now());
        finder.update(cx, |finder, cx| finder.asked(known, window, cx));
        cx.spawn_in(window, async move |shell, cx| {
            let answer = cx.background_spawn(async move { read(agents).await.map(named) });
            let answer = answer.await;
            let _ = shell.update_in(cx, |shell, window, cx| {
                let away = answer.is_err();
                let sessions = answer.unwrap_or_default();
                let items = shell.session_items(&sessions, super::memory::now());
                shell.finder.sessions.keep(ask, sessions);
                // A box opened since has asked for itself.
                if shell.finder() == Some(&finder) {
                    finder.update(cx, |finder, cx| finder.answered(items, away, window, cx));
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn session(id: &str, title: Option<&str>, from: Option<&str>, at: u64) -> SessionSummary {
        let mut value = json!({
            "id": id, "app": "com.isonomic.chat", "class": "interactive",
            "preset": { "id": "p", "version": 1 }, "status": "active",
            "created_at": 1, "updated_at": at, "last_seq": 1,
        });
        if let Some(title) = title {
            value["title"] = title.into();
        }
        if let Some(from) = from {
            value["forked_from"] = json!({ "session": from, "seq": 1 });
        }
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_fork_is_not_listed_and_makes_its_first_session_newer() {
        let found = named(vec![
            session("a", Some("Launch\n plan"), None, 5),
            session("b", Some("Launch plan"), Some("a"), 7),
            session("c", Some("Launch plan"), Some("b"), 9),
            session("d", None, None, 3),
            session("e", Some("  "), None, 3),
            session("f", Some("Of one that is gone"), Some("gone"), 3),
            session("g", Some("Round"), Some("h"), 3),
            session("h", Some("Round"), Some("g"), 3),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Launch plan");
        assert_eq!(found[0].changed, 9);
    }

    #[test]
    fn only_the_answer_to_the_last_ask_is_kept() {
        let old = || named(vec![session("a", Some("Deleted since"), None, 5)]);
        let mut sessions = Sessions::default();
        let (first, second) = (sessions.ask(), sessions.ask());
        sessions.keep(second, Vec::new());
        sessions.keep(first, old());
        assert!(sessions.kept.is_empty());
        let third = sessions.ask();
        sessions.drop_app("com.isonomic.docs");
        sessions.keep(third, old());
        assert!(sessions.kept.is_empty());
        let fourth = sessions.ask();
        sessions.keep(fourth, old());
        assert_eq!(sessions.kept, old());
    }

    #[test]
    fn an_age_is_one_short_word() {
        const MINUTE: Millis = 60_000;
        const DAY: Millis = 1_440 * MINUTE;
        for (ago, word) in [
            (-MINUTE, "now"),
            (59 * MINUTE, "59m"),
            (60 * MINUTE, "1h"),
            (DAY, "1d"),
            (7 * DAY, "1w"),
            (364 * DAY, "1y"),
            (800 * DAY, "2y"),
        ] {
            assert_eq!(age(1_000 * DAY - ago, 1_000 * DAY), word);
        }
    }
}
