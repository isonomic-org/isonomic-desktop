// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Going to an app's tab in a test window, as a link or search does.

use shell::Shell;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};

/// Go to the tab of `id` shown last, or open one, and draw. It does not
/// settle: an app that is granted on the engine's own threads must be waited
/// for, as `wait_until` does.
pub fn go(cx: &mut TestAppContext, window: AnyWindowHandle, shell: &Entity<Shell>, id: &str) {
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| shell.open_app(id, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}
