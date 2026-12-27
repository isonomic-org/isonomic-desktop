// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window shows while no tab is open: "No tabs open". It is not
//! a tab: the strip never lists it, and it can't be closed or kept. It also
//! holds what the person should know or do, which the window shows above
//! any tab ([`NoTabs::alerts`]).
//!
//! It holds the latest `Live` value, which the window's state reads, and
//! redraws when the engine link's watch changes. It never polls and never
//! calls the engine while drawing.

use isonomic_client::Live;
use isonomic_proto::agents::SchemaVersion;
use tokio::sync::watch;
use ui::base::v_flex;
use ui::component::alert::Alert;
use ui::{
    div, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, TestSupportExt as _, Window,
};

pub struct NoTabs {
    live: Live,
    /// Why the engine can't be reached, from the engine link.
    problem: Option<String>,
    /// Things the person should know or do, each with its title, shown
    /// until the next launch.
    notices: Vec<(SharedString, String)>,
    /// The titles of notices that follow something's state
    /// ([`NoTabs::replace_notice`]): they stay until it changes, where the
    /// others can be closed.
    following: Vec<SharedString>,
}

/// A warning when the engine writes agent sessions in a schema version this
/// window can't read. Apps would show such sessions generically or not at
/// all, so the person is told to update.
pub fn schema_warning(live: &Live) -> Option<String> {
    let schema = live.schema?;
    if schema.readable() {
        return None;
    }
    Some(format!(
        "The engine writes conversations in a newer format (version {}) than this window reads (version {}). Update Isonomic to see them.",
        schema.version,
        SchemaVersion::CURRENT.version
    ))
}

impl NoTabs {
    pub fn new(live: watch::Receiver<Live>, cx: &mut Context<Self>) -> Self {
        let current = live.borrow().clone();
        let mut updates = live;
        cx.spawn(async move |view, cx| {
            // Wakes only when the engine link publishes a change.
            while updates.changed().await.is_ok() {
                let latest = updates.borrow_and_update().clone();
                let redrawn = view.update(cx, |view, cx| {
                    view.live = latest;
                    cx.notify();
                });
                if redrawn.is_err() {
                    break; // the window is gone
                }
            }
        })
        .detach();
        Self {
            live: current,
            problem: None,
            notices: Vec::new(),
            following: Vec::new(),
        }
    }

    /// Show a notice titled `title`, such as "move the app". Each one is
    /// shown once, under the ones before it.
    pub fn add_notice(
        &mut self,
        title: impl Into<SharedString>,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let title = title.into();
        if !self.notices.iter().any(|(t, x)| *t == title && *x == text) {
            self.notices.push((title, text));
            cx.notify();
        }
    }

    /// Take down every notice titled `title`, and show `text` under that
    /// title if there is one: for a notice that follows something's state.
    pub fn replace_notice(
        &mut self,
        title: impl Into<SharedString>,
        text: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let title = title.into();
        if !self.following.contains(&title) {
            self.following.push(title.clone());
        }
        self.notices.retain(|(t, _)| *t != title);
        self.notices.extend(text.map(|text| (title, text)));
        cx.notify();
    }

    /// Take down the notice titled `title` that says `text`, as its close
    /// button does.
    pub fn close_notice(&mut self, title: &str, text: &str, cx: &mut Context<Self>) {
        self.notices.retain(|(t, x)| t != title || x != text);
        cx.notify();
    }

    /// The notices on show: each one's title and text, oldest first.
    pub fn notices(&self) -> &[(SharedString, String)] {
        &self.notices
    }

    /// Follow the engine link's problems: shown while not connected.
    pub fn follow_problems(
        &mut self,
        mut problems: watch::Receiver<Option<String>>,
        cx: &mut Context<Self>,
    ) {
        self.problem = problems.borrow_and_update().clone();
        cx.spawn(async move |view, cx| {
            while problems.changed().await.is_ok() {
                let latest = problems.borrow_and_update().clone();
                let redrawn = view.update(cx, |view, cx| {
                    view.problem = latest;
                    cx.notify();
                });
                if redrawn.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The problem on screen, if any.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref().filter(|_| !self.live.connected)
    }

    /// The engine's state as the window last heard it.
    pub fn live(&self) -> &Live {
        &self.live
    }
}

/// A message box that tests can find by `id`.
fn alert(id: SharedString, alert: Alert) -> impl IntoElement {
    div().id(id).test_support().child(alert)
}

impl NoTabs {
    /// What the person should know or do, as kit alerts, while there is
    /// any. The window draws them above whatever is on screen, a tab or
    /// "No tabs open", so a kept tab never hides them.
    /// `this` is the entity itself, which a notice's close button updates.
    pub(crate) fn alerts(&self, this: &Entity<Self>) -> Option<impl IntoElement> {
        let notices = self.notices.iter().enumerate().map(|(i, (title, text))| {
            let id = format!("notice-{i}");
            let notice = Alert::warning(SharedString::from(format!("{id}-alert")), text.clone())
                .title(title.clone());
            let notice = match self.following.contains(title) {
                true => notice,
                false => {
                    let (this, title, text) = (this.clone(), title.clone(), text.clone());
                    notice.on_close(move |_, _, cx| {
                        this.update(cx, |no_tabs, cx| no_tabs.close_notice(&title, &text, cx));
                    })
                }
            };
            alert(id.into(), notice)
        });
        let notices = (!self.notices.is_empty()).then(|| {
            v_flex()
                .id("notices")
                .test_support()
                .gap_2()
                .children(notices)
        });
        let problem = self.problem().map(|problem| {
            alert(
                "engine-problem".into(),
                Alert::error("engine-problem-alert", problem.to_string())
                    .title("The engine isn't running"),
            )
        });
        let schema = schema_warning(&self.live).map(|warning| {
            alert(
                "schema-unreadable".into(),
                Alert::warning("schema-unreadable-alert", warning).title("Update Isonomic"),
            )
        });
        let any = notices.is_some() || problem.is_some() || schema.is_some();
        any.then(|| {
            v_flex()
                .id("alerts")
                .test_support()
                .w_full()
                .p_2()
                .gap_2()
                .children(notices)
                .children(problem)
                .children(schema)
        })
    }
}

impl Render for NoTabs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::view::empty_state(
            crate::tabs::NO_TABS,
            "",
            "No tabs open",
            "Click the plus button to open an app.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_session_schema_is_flagged_and_the_same_or_older_is_not() {
        let at = |version, revision| Live {
            schema: Some(SchemaVersion { version, revision }),
            ..Live::default()
        };
        let current = SchemaVersion::CURRENT;
        assert_eq!(schema_warning(&Live::default()), None);
        assert_eq!(
            schema_warning(&at(current.version, current.revision + 1)),
            None
        );
        assert_eq!(
            schema_warning(&at(current.version.saturating_sub(1), 0)),
            None
        );
        let warning = schema_warning(&at(current.version + 1, 0)).unwrap();
        assert!(warning.contains(&format!("version {}", current.version + 1)));
    }
}
