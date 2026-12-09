// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether the person is acting in an app right now, for the user-action
//! token an app needs to decide an approval (`AppContext::user_action`).
//!
//! An app's tab arms the gate from capture-phase listeners on its own
//! root: a mouse press or release, or a key press or release (a focused
//! button clicks on the release of Enter or Space), that the window
//! dispatches through the tab. Pointer events reach the tab only while it
//! is on screen under the pointer, and key events only while focus is
//! inside it, so a background or hidden tab never arms it. The window must
//! also be active. The gate is cleared once that event's dispatch is over,
//! and the first ask takes it, so one input mints at most one token. Ask
//! synchronously in the handler: a subscription, observer or deferred
//! callback the handler sets off runs after the gate has closed. Only
//! an ask on the thread that dispatched the input counts: a task on
//! another thread can't take the gate during an unrelated click.
//!
//! This keeps an app's own timers, streams and model output from getting a
//! token while the app asks only from its controls. It is not a defence
//! against an app that fakes input to itself: an app runs in the window's
//! process, and the engine checks each token against one approval.

use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use isonomic_app::{ShellUserActions, UserActionSource};
use isonomic_client::Agents;
use ui::Window;

/// The app the person is acting in during the current input event, if
/// any, and the thread that dispatched that event.
#[derive(Default)]
pub struct UserInput(Mutex<Option<(String, ThreadId)>>);

impl UserInput {
    /// An input event for `app` is being dispatched: arm until it ends.
    pub fn arm(self: &Arc<Self>, app: &str, window: &mut Window, cx: &mut ui::App) {
        if !window.is_window_active() {
            return;
        }
        *self.lock() = Some((app.to_string(), thread::current().id()));
        // Cleared at the end of this dispatch, even if the window is gone
        // by then.
        let gate = Arc::clone(self);
        cx.defer(move |_| gate.clear());
    }

    /// Whether `app` may have a token now. True at most once per input.
    pub fn take(&self, app: &str) -> bool {
        let mut armed = self.lock();
        let here = thread::current().id();
        if armed
            .as_ref()
            .is_some_and(|(armed, on)| armed == app && *on == here)
        {
            *armed = None;
            true
        } else {
            false
        }
    }

    pub fn clear(&self) {
        *self.lock() = None;
    }

    /// The window's token source over this gate: the shell's `agents`
    /// mint (`approvals.user_action` with the asking app).
    pub fn source(self: &Arc<Self>, agents: Agents) -> Arc<dyn UserActionSource> {
        let gate = Arc::clone(self);
        Arc::new(ShellUserActions::new(agents, move |app| gate.take(app)))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(String, ThreadId)>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_input_lets_one_app_ask_once() {
        let gate = UserInput::default();
        let armed = || Some(("com.isonomic.chat".to_string(), thread::current().id()));
        *gate.lock() = armed();
        assert!(!gate.take("com.isonomic.other"));
        assert!(gate.take("com.isonomic.chat"));
        assert!(!gate.take("com.isonomic.chat"), "a second ask in one input");
        *gate.lock() = armed();
        gate.clear();
        assert!(!gate.take("com.isonomic.chat"), "after the input ended");
    }

    #[test]
    fn an_ask_from_another_thread_does_not_take_the_gate() {
        let gate = Arc::new(UserInput::default());
        *gate.lock() = Some(("com.isonomic.chat".to_string(), thread::current().id()));
        let other = Arc::clone(&gate);
        let took = thread::spawn(move || other.take("com.isonomic.chat"))
            .join()
            .unwrap();
        assert!(!took, "a background task asked during the click");
        assert!(
            gate.take("com.isonomic.chat"),
            "the click's own ask still can"
        );
    }
}
