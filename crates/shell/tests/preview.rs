// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Preview tab in a headless window: a view document joins the rail,
//! draws live, keeps its state across a new version and an edit, reaches
//! nothing outside its frame, and says what was wrong with a broken one.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_client::Live;
use shell::logs::LogSource;
use shell::preview::{PREVIEW_TAB, SAMPLE};
use shell::Shell;
use tokio::sync::watch;
use ui::preview::Preview;
use ui::test::{TestQueryExt as _, TestWindowExt as _};
use ui::views::{Edit, Host as _, Value};
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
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

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    cx.update(|cx| {
        ui::init(cx);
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
    })
}

fn frames(cx: &mut TestAppContext, window: AnyWindowHandle) {
    for _ in 0..3 {
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).map(|e| e.visible()).unwrap_or(false)
    })
    .unwrap()
}

fn preview(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    title: &str,
    source: &str,
) -> Entity<Preview> {
    let (title, source) = (title.to_owned(), source.to_owned());
    let preview = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_preview(title, &source, window, cx)
            })
        })
        .unwrap();
    frames(cx, window);
    preview
}

/// The text the first node with `tag` showed in the last frame.
fn text_of(cx: &mut TestAppContext, preview: &Entity<Preview>, tag: &str) -> Option<String> {
    cx.update(|cx| {
        let pane = preview.read(cx).pane().read(cx);
        let id = pane.find(tag)?;
        pane.shown(id).map(str::to_owned)
    })
}

#[ui::test]
fn a_document_opens_the_preview_tab_and_draws(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    assert!(shown(cx, window, "rail-home"));
    assert!(!shown(cx, window, "rail-preview"));

    let preview = preview(cx, window, &shell, "Team plan", SAMPLE);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        PREVIEW_TAB
    );
    for id in ["rail-preview", "preview", "preview-header", "preview-view"] {
        assert!(shown(cx, window, id), "{id} is not on screen");
    }
    assert_eq!(
        text_of(cx, &preview, "Heading").as_deref(),
        Some("Team plan")
    );
    assert!(cx.update(|cx| preview.read(cx).diagnostics(cx).is_empty()));
    // Nothing went wrong, so there is no line under the view.
    assert!(!shown(cx, window, "preview-status"));

    // Home is still one click away, and the preview stays in the rail.
    cx.update_window(window, |_, window, cx| window.click("rail-home", cx))
        .unwrap();
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        "home"
    );
    assert!(shown(cx, window, "rail-preview"));
}

#[ui::test]
fn a_new_version_and_an_edit_keep_the_views_state(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let preview = preview(cx, window, &shell, "Team plan", SAMPLE);
    let pane = cx.update(|cx| preview.read(cx).pane().clone());
    let slider = cx.update(|cx| pane.read(cx).find("Slider")).unwrap();
    pane.update(cx, |pane, cx| {
        pane.set_state("local.seats", Value::Num(80.0), cx).unwrap()
    });
    frames(cx, window);

    // A second document replaces the first: one tab, the same pane.
    let larger = SAMPLE.replace("max={200}", "max={500}");
    let again = self::preview(cx, window, &shell, "Team plan, larger", &larger);
    assert_eq!(again, preview);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.preview().cloned()),
        Some(preview.clone())
    );
    assert_eq!(cx.update(|cx| preview.read(cx).version()), 2);
    assert_eq!(cx.update(|cx| pane.read(cx).find("Slider")), Some(slider));
    assert_eq!(
        cx.update(|cx| pane.read(cx).state("local.seats")),
        Value::Num(80.0)
    );

    // An edit by find and replace, the way a view is updated.
    let edited = shell.update(cx, |shell, cx| {
        shell.edit_preview(&[Edit::new("Save plan", "Keep plan")], cx)
    });
    assert_eq!(edited, Ok(()));
    frames(cx, window);
    assert!(cx.update(|cx| preview.read(cx).source(cx).contains("Keep plan")));
    assert_eq!(cx.update(|cx| pane.read(cx).find("Slider")), Some(slider));
    assert_eq!(
        cx.update(|cx| pane.read(cx).state("local.seats")),
        Value::Num(80.0)
    );

    // An edit that does not match changes nothing and says why.
    let before = cx.update(|cx| preview.read(cx).source(cx).to_owned());
    let refused = shell.update(cx, |shell, cx| {
        shell.edit_preview(&[Edit::new("No such text", "x")], cx)
    });
    assert!(refused.is_err());
    assert_eq!(
        cx.update(|cx| preview.read(cx).source(cx).to_owned()),
        before
    );
    assert_eq!(cx.update(|cx| preview.read(cx).version()), 3);
}

#[ui::test]
fn the_view_reaches_nothing_outside_its_frame(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let preview = preview(cx, window, &shell, "Team plan", SAMPLE);
    let host = cx.update(|cx| preview.read(cx).host().clone());
    assert!(host.data("orders").is_err());
    assert!(host.query("orders", &Value::Null).is_err());
    assert!(host.open("https://example.com").is_err());
    assert!(host.image("logo").is_err());
    assert!(host.slot("map").is_err());
    assert!(host.notify("hello").is_err());
    assert!(host.confirm("sure?").is_err());
    assert!(host.dialog("Settings").is_err());
    // Only the clock is given.
    assert!(host.time().is_some());

    // A new document starts with nothing refused.
    preview.update(cx, |p, cx| p.set_source("Team plan", SAMPLE, cx));
    frames(cx, window);
    assert_eq!(host.last_refused(), None);
    assert!(!shown(cx, window, "preview-status"));

    // The view's own button asks the host to save, and is refused.
    let target = cx
        .update_window(window, |_, window, _| {
            window
                .find_all_by_label("Save plan")
                .first()
                .and_then(|e| e.path().last().cloned())
        })
        .unwrap()
        .expect("the view's button is on screen");
    cx.update_window(window, |_, window, cx| window.click(target, cx))
        .unwrap();
    frames(cx, window);
    assert_eq!(host.last_refused().as_deref(), Some("function 'save'"));
    assert!(shown(cx, window, "preview-status"));
    let status = cx.update(|cx| preview.read(cx).status(cx)).unwrap();
    assert!(
        status.starts_with("Previews do not allow function 'save'."),
        "{status}"
    );
}

#[ui::test]
fn a_broken_document_shows_what_is_wrong(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let broken = "<View version=\"0.1\"><Col><Sliderr min={1} /><Text>Still drawn</Text>";
    let preview = preview(cx, window, &shell, "Broken", broken);
    assert!(shown(cx, window, "preview"));
    assert_eq!(
        text_of(cx, &preview, "Text").as_deref(),
        Some("Still drawn")
    );
    let problems = cx.update(|cx| preview.read(cx).diagnostics(cx));
    assert!(!problems.is_empty());
    let status = cx.update(|cx| preview.read(cx).status(cx)).unwrap();
    assert!(status.contains("in this view."), "{status}");
}
