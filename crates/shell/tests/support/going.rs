// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Going to an app's tab in a test window, as a link or search does.

use shell::Shell;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};

/// Go to the tab of `id` shown last, or open one, and draw. It does not
/// settle: an app that is granted on the engine's own threads must be waited
/// for, as `wait_until` does.
#[allow(dead_code)]
pub fn go(cx: &mut TestAppContext, window: AnyWindowHandle, shell: &Entity<Shell>, id: &str) {
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| shell.open_app(id, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}

/// Close the tab of `id` from its own close button, as a person does: the
/// pointer goes over the tab first, since an idle tab shows its button only
/// under the pointer.
#[allow(dead_code)]
pub fn close(cx: &mut TestAppContext, window: AnyWindowHandle, shell: &Entity<Shell>, id: &str) {
    let place = shell
        .read_with(cx, |shell, _| {
            shell.open_tabs().iter().position(|open| *open == id)
        })
        .unwrap_or_else(|| panic!("no tab {id} to close"));
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.hover(ui::SharedString::from(format!("tab-{id}")), cx);
        window.render_frame(cx);
        window.click(("tab-close", place), cx);
        window.render_frame(cx);
    })
    .unwrap();
}
