// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The automation port, in the check build only: a UI test lists and drives
//! a window's elements over a socket only the person running it can
//! open. It starts when `ISONOMIC_UI_AUTOMATION_SOCKET` names one, and its
//! call log goes where `ISONOMIC_UI_AUTOMATION_LOG` says. The first-use
//! window has it while there is one, and the main window from then on.
//!
//! Any other build has no port: [`start`] does nothing there, and the
//! library refuses to compile it without debug assertions, which no release
//! build has.

use ui::{AnyWindowHandle, App};

/// The running port, kept for as long as the app runs.
#[cfg(feature = "check-build")]
struct Running(#[allow(dead_code)] ui::automation::Automation);

#[cfg(feature = "check-build")]
impl ui::Global for Running {}

/// Whether a test drives this app.
pub fn asked() -> bool {
    #[cfg(feature = "check-build")]
    return ui::automation::AutomationOptions::from_env().is_some();
    #[cfg(not(feature = "check-build"))]
    false
}

/// Answer calls about `window`, when a test asks for it, and no longer about
/// the window before it: whoever was connected has to connect again.
#[cfg(feature = "check-build")]
pub fn start(window: AnyWindowHandle, cx: &mut App) {
    let Some(options) = ui::automation::AutomationOptions::from_env() else {
        return;
    };
    if cx.has_global::<Running>() {
        drop(cx.remove_global::<Running>());
    }
    match ui::automation::Automation::start(window, options, cx) {
        Ok(port) => {
            reports::log::line(&format!("automation port at {}", port.socket().display()));
            cx.set_global(Running(port));
        }
        Err(error) => reports::log::line(&format!("automation port not started: {error}")),
    }
}

#[cfg(not(feature = "check-build"))]
pub fn start(_: AnyWindowHandle, _: &mut App) {}
