// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What closing, reopening and quitting do:
//!
//! - Closing the window hides it. The process stays resident for the menu
//!   bar icon; the engine keeps running.
//! - Reopening (Dock icon, menu bar Open) shows it again.
//! - Quit asks the engine to stop every service in order, waits until it
//!   has and until the last changes to settings are saved
//!   ([`before_quit`]), then ends the window process.
//! - The system's own quit (the Dock's Quit, logging out, shutting down)
//!   ends the window process within moments: the engine is asked to stop
//!   on the way out, and stops on its own ([`stop_engine_at_exit`]).

use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::future::{join, select, Either};
use isonomic_client::Client;
use ui::component::TitleBar;
use ui::{
    tokens, App, AsyncApp, Bounds, Global, Pixels, Size, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions,
};

/// How long Quit waits for the engine to finish stopping before the window
/// exits anyway. The engine keeps stopping in order on its own after that.
pub const QUIT_WAIT: Duration = Duration::from_secs(20);

/// How long Quit waits for the last changes to settings to be saved.
pub const SAVE_WAIT: Duration = Duration::from_millis(500);

/// How long Quit waits for an engine that doesn't answer yet to be told to
/// stop. Nothing is waited for after that.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// How long the window waits before asking a service that is still
/// working again, and between the ticks of a countdown it shows.
pub const ASK_AGAIN: Duration = Duration::from_secs(1);

/// The longest wait where each failed try waits longer than the last.
pub const ASK_AGAIN_MOST: Duration = Duration::from_secs(60);

/// How long one step of signing in with a code waits. Checking a code is
/// two or three calls, and whoever asked gives up after half a minute: the
/// steps end before that, so none is left running unseen.
pub const SIGN_IN_STEP: Duration = Duration::from_secs(9);

/// The window's title, as macOS shows it in the title bar, the Window menu
/// and the app switcher: the app's own name, so Isonomic Test's window
/// can be told from Isonomic's.
pub const TITLE: &str = app_name!();

/// The size to open at: the one last kept, else the design's
/// ([`tokens::window_size`], 1440 × 900), no smaller than
/// [`smallest_size`] and never larger than `screen`.
pub fn opening_size(
    remembered: Option<Size<Pixels>>,
    screen: Option<Size<Pixels>>,
) -> Size<Pixels> {
    let wanted = remembered
        .unwrap_or_else(tokens::window_size)
        .max(&tokens::window_minimum());
    fitted(wanted, screen)
}

/// The smallest the window can be made: [`tokens::window_minimum`], or all
/// of a `screen` that is smaller, so the window never has to leave it.
pub fn smallest_size(screen: Option<Size<Pixels>>) -> Size<Pixels> {
    fitted(tokens::window_minimum(), screen)
}

fn fitted(wanted: Size<Pixels>, screen: Option<Size<Pixels>>) -> Size<Pixels> {
    screen.map_or(wanted, |screen| wanted.min(&screen))
}

/// How the main window opens: centred, titled, at [`opening_size`] for the
/// screen it opens on.
pub fn window_options(cx: &App, remembered: Option<Size<Pixels>>) -> WindowOptions {
    let screen = cx.primary_display().map(|d| d.visible_bounds().size);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            opening_size(remembered, screen),
            cx,
        ))),
        window_min_size: Some(smallest_size(screen)),
        // The window's bar draws the title bar, and moves the window.
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..TitleBar::title_bar_options()
        }),
        app_id: Some(crate::APP_ID.into()),
        ..TitleBar::window_options()
    }
}

/// Name a window that has no title bar of the system's, such as first
/// use's, as the main window is named: the system still shows its title
/// in the task switcher and window list, and groups it by its class.
pub fn name_untitled(options: WindowOptions) -> WindowOptions {
    WindowOptions {
        app_id: Some(crate::APP_ID.into()),
        ..options
    }
}

/// The title of a window opened with [`name_untitled`], which can only
/// be given once it is open.
pub fn title_untitled(window: &mut Window) {
    window.set_window_title(TITLE);
}

/// Make the close button hide the app instead of closing the window.
pub fn hide_on_close(window: &mut Window, cx: &mut App) {
    window.on_window_should_close(cx, |_, cx| {
        cx.defer(hide);
        false
    });
}

/// Put the app's windows away while it keeps running. The Mac hides the
/// app; elsewhere there is no hiding an app, so each window is minimised.
pub fn hide(cx: &mut App) {
    if cfg!(target_os = "macos") {
        cx.hide();
    } else {
        for handle in cx.windows() {
            let _ = handle.update(cx, |_, window, _| window.minimize_window());
        }
    }
}

/// Bring the app and its windows to the front.
pub fn show(cx: &mut App) {
    cx.activate(true);
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
    }
}

/// The engines the window's link starts, as a quit needs them.
pub trait EngineStarts: Send + Sync + 'static {
    /// Start no engine from now on. Returns at once.
    fn no_more(&self);
    /// Tell an engine that was started and can't be asked over its
    /// connection to stop. Blocks: called off the foreground thread.
    fn stop_started(&self);
}

struct Starts(Arc<dyn EngineStarts>);

impl Global for Starts {}

/// Make every end of the window end the engine too: however the app is
/// made to quit, the engine is asked to stop before the process goes, and
/// no other is started behind it. The framework leaves a fifth of a second
/// for this, enough to ask and not to wait: the engine is its own process
/// and stops in order after the window.
pub fn stop_engine_at_exit(client: Client, starts: Arc<dyn EngineStarts>, cx: &mut App) {
    cx.set_global(Starts(starts));
    cx.on_app_quit(move |cx| {
        start_no_more(cx);
        let stopping = ask_to_stop(client.clone(), cx);
        async move {
            stopping.await;
        }
    })
    .detach();
}

/// The window is quitting: its link starts no engine from now on.
fn start_no_more(cx: &App) {
    if let Some(starts) = cx.try_global::<Starts>() {
        starts.0.no_more();
    }
}

/// Ask the engine to stop: over the connection, or, where there is none
/// (it is still starting), as the link that started it can. Whether it
/// was asked over the connection, which it then drops.
fn ask_to_stop(client: Client, cx: &App) -> impl Future<Output = bool> + 'static {
    let starts = cx.try_global::<Starts>().map(|it| Arc::clone(&it.0));
    let background = cx.background_executor().clone();
    async move {
        let connected = client.live().borrow().connected;
        if connected && client.shutdown().await.is_ok() {
            return true;
        }
        if let Some(starts) = starts {
            // The system's own programs do it, and Quit never waits on
            // them for long.
            let timer = background.timer(STOP_WAIT);
            let told = background.spawn(async move { starts.stop_started() });
            select(told, timer).await;
        }
        false
    }
}

/// Starts what a quit waits for besides the engine.
type Wait = Rc<dyn Fn(&mut App) -> Task<()>>;

/// What every quit waits for besides the engine.
struct BeforeQuit(Wait);

impl Global for BeforeQuit {}

/// Make every quit (the Quit command, the menu bar icon's Quit, a
/// relaunch to update) also wait for `wait`: the last changes to settings
/// being saved. `wait` bounds itself by [`SAVE_WAIT`] and never blocks the
/// foreground thread.
pub fn before_quit(wait: impl Fn(&mut App) -> Task<()> + 'static, cx: &mut App) {
    cx.set_global(BeforeQuit(Rc::new(wait)));
}

/// What this quit waits for besides the engine, started now.
fn before_quitting(cx: &mut App) -> Task<()> {
    let wait = cx.try_global::<BeforeQuit>().map(|it| Rc::clone(&it.0));
    match wait {
        Some(wait) => wait(cx),
        None => Task::ready(()),
    }
}

/// Stop the engine in order, then quit. Returns at once; the work runs on
/// GPUI's foreground executor and never blocks it.
pub fn quit(client: Client, cx: &mut App) {
    start_no_more(cx);
    let saved = before_quitting(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        join(stop_engine(&client, cx), saved).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// Stop the engine in order, and quit only once it has, however long that
/// takes: for a relaunch into a new version, which must not meet the old
/// engine. Quit from the menu meanwhile still quits as [`quit`] does.
///
/// - Not connected at the click: the engine may be on its way back (the
///   link reconnecting, the engine restarted). It is waited for up to
///   [`QUIT_WAIT`], and stopped if it comes; one that does not come is
///   not running.
/// - Connected: asked to stop, and asked again every [`QUIT_WAIT`] while
///   it is still connected, a refused or failed request included. Each
///   wait that passes is a line in the log, so a stop that never ends is
///   seen there.
pub fn quit_once_stopped(client: Client, cx: &mut App) {
    let saved = before_quitting(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        join(stop_for_relaunch(&client, cx), saved).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// The engine stopped as [`quit_once_stopped`] says.
async fn stop_for_relaunch(client: &Client, cx: &mut AsyncApp) {
    let mut live = client.live();
    if !live.borrow().connected {
        let timer = cx.background_executor().timer(QUIT_WAIT);
        let came = Box::pin(live.wait_for(|view| view.connected));
        if let Either::Right(_) | Either::Left((Err(_), _)) = select(came, timer).await {
            cx.update(|cx| start_no_more(cx));
            return;
        }
    }
    cx.update(|cx| start_no_more(cx));
    while live.borrow().connected {
        // One wait covers the request and the stop: an engine that
        // never answers is asked again like one that never stops.
        let timer = cx.background_executor().timer(QUIT_WAIT);
        let refused = std::cell::RefCell::new(None);
        let stopped = Box::pin(async {
            if let Err(error) = client.shutdown().await {
                *refused.borrow_mut() = Some(error.to_string());
            }
            // An error here is the link gone, and the engine with it.
            let _ = live.wait_for(|view| !view.connected).await;
        });
        if matches!(select(stopped, timer).await, Either::Left(_)) {
            break;
        }
        let said = match refused.take() {
            Some(error) => format!("the engine was asked to stop ({error})"),
            None => "the engine is still stopping".to_string(),
        };
        logged(
            format!("relaunch: {said} after {QUIT_WAIT:?}; asking again"),
            cx,
        )
        .await;
    }
}

/// A line in the window's log, written off the foreground thread.
async fn logged(text: String, cx: &mut AsyncApp) {
    cx.background_executor()
        .spawn(async move { reports::log::line(&text) })
        .await;
}

/// Ask the engine to shut down and wait until it has dropped the
/// connection, or `QUIT_WAIT` passes. One that is not connected is not
/// waited for.
async fn stop_engine(client: &Client, cx: &mut AsyncApp) {
    let mut live = client.live();
    let asked = cx.update(|cx| ask_to_stop(client.clone(), cx));
    if !asked.await {
        return;
    }
    let timer = cx.background_executor().timer(QUIT_WAIT);
    let gave_up = {
        let stopped = Box::pin(live.wait_for(|view| !view.connected));
        matches!(select(stopped, timer).await, Either::Right(_))
    };
    if gave_up {
        eprintln!("[isonomic-desktop] engine still stopping after {QUIT_WAIT:?}; quitting anyway");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::{px, size};

    /// Isonomic Test's window says so, so it can be told from Isonomic's.
    #[test]
    fn the_title_is_the_apps_own_name() {
        let test = cfg!(feature = "test-sign-in");
        assert_eq!(TITLE, if test { "Isonomic Test" } else { "Isonomic" });
    }

    #[test]
    fn the_window_opens_at_the_design_size_or_the_last_one_and_always_fits() {
        let mac13 = Some(size(px(1440.), px(875.)));
        assert_eq!(opening_size(None, None), size(px(1440.), px(900.)));
        assert_eq!(opening_size(None, mac13), size(px(1440.), px(875.)));
        let kept = Some(size(px(1200.), px(800.)));
        assert_eq!(opening_size(kept, mac13), size(px(1200.), px(800.)));
        let big = Some(size(px(2400.), px(1400.)));
        assert_eq!(opening_size(big, mac13), size(px(1440.), px(875.)));
        // Kept by a build whose window could be made smaller.
        let small = Some(size(px(300.), px(900.)));
        assert_eq!(opening_size(small, mac13), size(px(720.), px(875.)));
        let screen = Some(size(px(640.), px(480.)));
        assert_eq!(opening_size(None, screen), size(px(640.), px(480.)));
        assert_eq!(smallest_size(screen), size(px(640.), px(480.)));
        assert_eq!(smallest_size(mac13), size(px(720.), px(600.)));
    }
}
