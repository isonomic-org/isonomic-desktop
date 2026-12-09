// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A view in the Preview tab stays inside its frame: a link in its text
//! opens only through the preview's host, which refuses it, and never
//! through the system; its pictures are asked of the host by name and never
//! fetched from a network address; its popups, even one the view opens by
//! itself, are drawn inside the frame; and its dialogs are refused.

extern crate ui as gpui;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use isonomic_client::Live;
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::http_client::{FakeHttpClient, Response};
use ui::preview::Preview;
use ui::test::TestWindowExt as _;
use ui::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// The window, with every address something tried to load written down.
struct Open {
    window: AnyWindowHandle,
    preview: Entity<Preview>,
    fetched: Arc<Mutex<Vec<String>>>,
}

fn open(cx: &mut TestAppContext, title: &str, source: &str) -> Open {
    let (_, live) = watch::channel(Live::default());
    let fetched: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = fetched.clone();
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        cx.set_http_client(FakeHttpClient::create(move |req| {
            log.lock().unwrap().push(req.uri().to_string());
            let refused = Response::builder().status(403).body(Default::default());
            async move { Ok(refused.unwrap()) }
        }));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(700.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Shell::new(live, Arc::new(NoLogs), cx))
        })
        .expect("open test window")
    });
    let (title, source) = (title.to_owned(), source.to_owned());
    let preview = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_preview(title, &source, window, cx)
            })
        })
        .unwrap();
    frames(cx, window);
    Open {
        window,
        preview,
        fetched,
    }
}

fn frames(cx: &mut TestAppContext, window: AnyWindowHandle) {
    for _ in 0..3 {
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
}

fn nothing_fetched(open: &Open) {
    let fetched = open.fetched.lock().unwrap();
    assert!(fetched.is_empty(), "loaded from an address: {fetched:?}");
}

#[ui::test]
fn a_link_in_the_views_text_opens_only_through_the_preview(cx: &mut TestAppContext) {
    const SRC: &str = r#"<View version="0.1">
  <Markdown>[Read the terms of the agreement before you sign anything at all](https://example.com/terms)</Markdown>
</View>"#;
    let open = open(cx, "Terms", SRC);
    let host = cx.update(|cx| open.preview.read(cx).host().clone());
    let view = cx
        .update_window(open.window, |_, window, _| {
            window.try_find("preview-view").map(|e| e.bounds())
        })
        .unwrap()
        .expect("the view is on screen");
    // Press along the first lines of the view until the link is hit.
    for dy in (2..60).step_by(2) {
        let at = point(view.origin.x + px(40.), view.origin.y + px(dy as f32));
        cx.update_window(open.window, |_, window, cx| window.drag(at, at, cx))
            .unwrap();
        frames(cx, open.window);
        if host.last_refused().is_some() {
            break;
        }
    }
    assert_eq!(
        host.last_refused().as_deref(),
        Some("opening 'https://example.com/terms'")
    );
    let status = cx.update(|cx| open.preview.read(cx).status(cx)).unwrap();
    assert!(
        status.starts_with("Previews do not allow opening"),
        "{status}"
    );
    // Nor was the system asked to open it.
    assert_eq!(cx.opened_url(), None);
    nothing_fetched(&open);
}

#[ui::test]
fn pictures_are_asked_of_the_preview_by_name_and_never_loaded(cx: &mut TestAppContext) {
    const SRC: &str = r#"<View version="0.1">
  <Markdown>{"A ![Map][m].\n\n[m]: private-map"}</Markdown>
  <Markdown>{"A ![Harbour](https://example.com/harbour.png) and <img src='file:///etc/logo.png' alt='Logo'>."}</Markdown>
</View>"#;
    let open = open(cx, "Pictures", SRC);
    let host = cx.update(|cx| open.preview.read(cx).host().clone());
    // Only the name reaches the host, and it is refused. The addresses come
    // after it, so one that reached the host would be the last refused.
    assert_eq!(host.last_refused().as_deref(), Some("image 'private-map'"));
    let codes: Vec<String> = cx.update(|cx| {
        let preview = open.preview.read(cx);
        // The second text body, the one with only addresses.
        let pane = preview.pane().read(cx);
        let first = pane.find("Markdown");
        preview
            .diagnostics(cx)
            .into_iter()
            .filter(|d| d.node.is_some() && d.node != first)
            .map(|d| d.code)
            .collect()
    });
    assert!(
        codes.iter().any(|c| c == "url-not-allowed"),
        "the text's addresses are refused: {codes:?}"
    );
    nothing_fetched(&open);
}

#[ui::test]
fn popups_stay_inside_the_frame(cx: &mut TestAppContext) {
    // The popover opens by itself, from the view's own starting state.
    const SRC: &str = r#"<View version="0.1" local={{ p: true, d: true }}>
  <Popover label="Details" bind={local.p}><Text>Inside</Text></Popover>
  <Dialog bind={local.d} title="Settings"><Text>Asked</Text></Dialog>
</View>"#;
    let open = open(cx, "Popups", SRC);
    let pane = cx.update(|cx| open.preview.read(cx).pane().clone());
    assert!(cx.update(|cx| pane.read(cx).contained()));
    assert!(
        cx.update(|cx| pane.read(cx).contained_popups()) >= 1,
        "the popover is drawn in the pane's own layer"
    );
    // The dialog is refused by the host, so none is drawn at all.
    let host = cx.update(|cx| open.preview.read(cx).host().clone());
    assert_eq!(cx.update(|cx| pane.read(cx).open_dialogs()), 0);
    assert_eq!(host.last_refused().as_deref(), Some("a dialog 'Settings'"));
}
