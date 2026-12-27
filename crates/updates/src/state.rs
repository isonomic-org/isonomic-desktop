// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window shows of an update, and the few ways it changes.

/// How far an update has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// Nothing later than what runs, as far as is known.
    #[default]
    UpToDate,
    /// A later release is being downloaded and checked.
    Downloading,
    /// A later release is verified and staged: a relaunch opens it.
    Ready,
    /// The relaunch has begun.
    Relaunching,
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub stage: Stage,
    /// The release in question, as "0.9.1 (231)"; empty when up to date.
    pub version: String,
    /// What went wrong that the person should know and that still holds,
    /// in words for them. Network trouble is not one: the next check
    /// retries. Gone once a relaunch begins or a release is staged.
    pub problem: Option<String>,
    /// The release `problem` is about, written as `version` is; empty
    /// with no problem. A problem goes once the feed no longer has that
    /// release for this machine.
    pub about: String,
    /// How many times a problem has been said. A failure that repeats in
    /// the same words is still a new one to tell when this has moved.
    pub problems: u64,
    /// How many clicks on "Relaunch to update" have failed. When this
    /// has moved, `problem` is the answer to a click, to be said where
    /// the person is; a problem a check found in the background never
    /// moves it.
    pub failed_clicks: u64,
    /// The words of the last failed click, kept with its count: what is
    /// said over the window when `failed_clicks` moves, whatever a check
    /// has made of `problem` since.
    pub click_answer: Option<String>,
    /// The last check could not read the feed (no network, no feed, a
    /// signature that does not verify): "up to date" is not known. Not a
    /// problem: the next check retries.
    pub unchecked: bool,
    /// A later release the feed lists whose download broke off, for the
    /// network or the server, written as `version` is; empty otherwise.
    /// Not a problem: the next check tries again. But not up to date.
    pub missed: String,
}

impl State {
    /// A check read the feed, or `read` is false when it couldn't.
    /// `false` when that is what was already known.
    pub(crate) fn checked(&mut self, read: bool) -> bool {
        let changed = self.unchecked == read;
        self.unchecked = !read;
        changed
    }

    /// A relaunch into `about` failed: back to `resting`, with `text` as
    /// the click's answer. One change, so nobody who follows the state
    /// sees the button come back before the reason does.
    pub(crate) fn click_failed(&mut self, resting: (Stage, String), about: &str, text: String) {
        (self.stage, self.version) = resting;
        self.click_answer = Some(text.clone());
        self.problem = Some(text);
        self.about = about.to_string();
        self.problems += 1;
        self.failed_clicks += 1;
    }

    /// Say `text` about the release `about`. `false`, and nothing
    /// changed, when the same words are already on show.
    pub(crate) fn say(&mut self, about: &str, text: String) -> bool {
        if self.problem.as_deref() == Some(text.as_str()) {
            return false;
        }
        self.problem = Some(text);
        self.about = about.to_string();
        self.problems += 1;
        true
    }

    /// Nothing is wrong any more. `false` when nothing was.
    pub(crate) fn settled(&mut self) -> bool {
        self.about.clear();
        self.problem.take().is_some()
    }

    /// Drop a problem whose words `over` says no longer hold. `false`
    /// when the problem stays, or there was none.
    pub(crate) fn settle_where(&mut self, over: impl Fn(&str) -> bool) -> bool {
        self.problem.as_deref().is_some_and(over) && self.settled()
    }

    /// Drop a problem about a release that `holds` does not name any
    /// more. `false` when the problem stays, or there was none.
    pub(crate) fn settle(&mut self, holds: impl Fn(&str) -> bool) -> bool {
        self.problem.is_some() && !holds(&self.about) && self.settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_that_was_not_read_leaves_up_to_date_unknown() {
        let mut state = State::default();
        assert!(state.checked(false));
        assert!(state.unchecked);
        assert!(!state.checked(false));
        assert!(state.checked(true));
        assert!(!state.unchecked);
        assert!(!state.checked(true));
    }

    #[test]
    fn a_failed_click_is_one_change_of_state() {
        let mut state = State {
            stage: Stage::Relaunching,
            version: "0.9.1 (231)".into(),
            problems: 4,
            failed_clicks: 1,
            ..State::default()
        };
        let resting = (Stage::Ready, "0.9.1 (231)".to_string());
        state.click_failed(resting, "0.9.1 (231)", "it broke".into());
        assert_eq!(
            state,
            State {
                stage: Stage::Ready,
                version: "0.9.1 (231)".into(),
                problem: Some("it broke".into()),
                about: "0.9.1 (231)".into(),
                problems: 5,
                failed_clicks: 2,
                click_answer: Some("it broke".into()),
                unchecked: false,
                missed: String::new(),
            }
        );
    }

    #[test]
    fn a_problem_goes_with_the_release_it_is_about() {
        let mut state = State::default();
        assert!(state.say("0.9.1 (231)", "it broke".into()));
        // The same words again are not a change.
        assert!(!state.say("0.9.1 (231)", "it broke".into()));
        assert_eq!(state.problems, 1);
        // Still about a release the feed has: it stays.
        assert!(!state.settle(|about| about == "0.9.1 (231)"));
        assert_eq!(state.problem.as_deref(), Some("it broke"));
        // The feed has another, or none: it goes, and is not counted.
        assert!(state.settle(|about| about == "0.9.2 (240)"));
        assert_eq!((state.problem.as_deref(), state.about.as_str()), (None, ""));
        assert_eq!(state.problems, 1);
        assert!(!state.settle(|_| false));
    }
}
