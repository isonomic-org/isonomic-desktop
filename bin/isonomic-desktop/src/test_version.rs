// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The test version's own start and end: its Capsule, and the sign-in
//! service it uses: the hosted test service it was built for, or the
//! stand-in it runs (`engine_link::test_version`).

use std::path::Path;
use std::rc::Rc;

use engine_link::test_version::{StandIn, ENV_URL, PROGRAM};
use shell::settings::dialogs::confirm;
use ui::{App, AppContext as _, Window};

use crate::window_settings::QuitWindow;

pub use engine_link::test_version::{use_hosted_sign_in, use_own_capsule};

ui::actions!(isonomic, [StartOver]);

/// The app menu's item for [`StartOver`].
pub const START_OVER: &str = "Start Over with Another Test Account\u{2026}";

/// Serve [`StartOver`] over the Capsule at `root`: once it is confirmed in
/// `window`, `quit` runs, and the next start is a first one. Nothing is
/// deleted. Before `window` is open, in first use, it doesn't ask.
pub fn serve_start_over(
    root: &Path,
    window: &QuitWindow,
    quit: impl Fn(&mut App) + 'static,
    cx: &mut App,
) {
    let (root, window, quit) = (root.to_owned(), window.clone(), Rc::new(quit));
    cx.on_action(move |_: &StartOver, cx| {
        let (root, quit) = (root.clone(), Rc::clone(&quit));
        let start_over = move |cx: &mut App| match engine_link::test_version::start_over(&root) {
            Ok(()) => quit(cx),
            Err(error) => reports::log::line(&format!("not starting over: {error}")),
        };
        let Some(target) = *window.borrow() else {
            start_over(cx);
            return;
        };
        let start_over = Rc::new(move |_: &mut Window, cx: &mut App| start_over(cx));
        shell::lifecycle::show(cx);
        // The menu still holds the window while this is served.
        cx.defer(move |cx| {
            let _ = target.update(cx, |_, window, cx| {
                confirm::open(
                    "start-over".into(),
                    "Start over with another test account?",
                    "Isonomic Test quits. Open it again to sign in as someone else. \
                     Nothing is deleted: what is here now is kept in a folder beside the new one.",
                    "Quit and start over",
                    start_over,
                    window,
                    cx,
                )
            });
        });
    });
}

/// Run the stand-in beside this program until the window quits, unless
/// the engine signs in against a hosted test service.
pub fn serve(root: &Path, cx: &mut App) {
    if std::env::var_os(ENV_URL).is_some() {
        reports::log::line("test sign-in: the hosted test service");
        return;
    }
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
