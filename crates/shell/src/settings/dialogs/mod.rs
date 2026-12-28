// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings' dialogs, one file each.

pub mod account;
pub mod add_connection;
pub mod add_provider;
pub mod confirm;
pub mod delete_all;
pub mod dictionary;
pub mod logs;
pub mod sign_in;
mod sign_in_keys;
pub mod wallet;

use ui::base::{h_flex, v_flex};
use ui::{IntoElement, ParentElement as _, SharedString, Styled as _};

/// What an act that can't be undone does, one line each. The library's
/// typed confirmation cuts a line that is wider than the dialog, so the
/// lines are drawn here, where they wrap.
fn what_happens(lines: &[&'static str]) -> impl IntoElement {
    v_flex().w_full().gap_2().children(lines.iter().map(|line| {
        h_flex()
            .w_full()
            .items_start()
            .gap_2()
            .child(ui::div().flex_none().child("\u{2022}"))
            .child(
                ui::div()
                    .flex_1()
                    .min_w_0()
                    .child(SharedString::from(*line)),
            )
    }))
}
