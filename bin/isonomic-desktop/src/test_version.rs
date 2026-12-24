// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The test version's own start and end: its Capsule, and the stand-in
//! sign-in service it runs (`engine_link::test_version`).

use std::path::Path;

use engine_link::test_version::{StandIn, PROGRAM};
use ui::{App, AppContext as _};

pub use engine_link::test_version::use_own_capsule;

ui::actions!(isonomic, [StartOver]);

/// The app menu's item for [`StartOver`]. Nothing is deleted.
pub const START_OVER: &str = "Quit and Start Over with Another Test Account";

/// Serve [`StartOver`] over the Capsule at `root`: it quits, and the next
/// start is a first one.
fn serve_start_over(root: &Path, cx: &mut App) {
    let root = root.to_owned();
    cx.on_action(
        move |_: &StartOver, cx| match engine_link::test_version::start_over(&root) {
            Ok(()) => cx.dispatch_action(&crate::Quit),
            Err(error) => reports::log::line(&format!("not starting over: {error}")),
        },
    );
}

/// Run the stand-in beside this program until the window quits.
pub fn serve(root: &Path, cx: &mut App) {
    serve_start_over(root, cx);
    let beside = std::env::current_exe().map(|window| window.with_file_name(PROGRAM));
    match beside.and_then(|program| StandIn::keep(program, root)) {
        Ok(kept) => cx
            .on_app_quit(move |cx| {
                let kept = kept.clone();
                cx.background_spawn(async move { kept.stop() })
            })
            .detach(),
        Err(error) => reports::log::line(&format!("test sign-in not started: {error}")),
    }
}
