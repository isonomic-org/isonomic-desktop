// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A problem report the person starts from About: what they are asked,
//! what is written, and that only their own answer sends or deletes it.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use isonomic_client::Live;
use reports::kept::Kept;
use reports::settings::{self, Mode, ReportSettings};
use reports::store::Store;
use serde_json::json;
use shell::problems::ProblemReports;
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext, WindowOptions,
};

fn keep_report(capsule: &std::path::Path, kind: &str, at: u128) {
    let document = json!({ "format": 1, "kind": kind, "component": { "id": "window" } });
    Store::in_capsule(capsule).save(&document, at).unwrap();
}

fn open(
    cx: &mut TestAppContext,
    capsule: &std::path::Path,
) -> (AnyWindowHandle, Entity<ProblemReports>, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    let kept = Arc::new(Kept::in_capsule(capsule));
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, cx);
                shell.watch_reports(kept, cx);
                shell
            })
        })
        .expect("open test window")
    });
    draw(cx, window);
    let reports = shell.read_with(cx, |s, _| s.reports().cloned()).unwrap();
    (window, reports, shell)
}

fn draw(cx: &mut TestAppContext, window: AnyWindowHandle) {
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some_and(|e| e.visible())
    })
    .unwrap()
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    draw(cx, window);
}

fn dialog_open(cx: &mut TestAppContext, window: AnyWindowHandle) -> bool {
    cx.update_window(window, |_, window, cx| window.has_active_dialog(cx))
        .unwrap()
}

fn title(cx: &mut TestAppContext, reports: &Entity<ProblemReports>) -> String {
    reports.read_with(cx, |r, _| r.title())
}

fn writer(capsule: &std::path::Path) -> Arc<reports::panic::Context> {
    Arc::new(reports::panic::Context {
        store: Store::in_capsule(capsule),
        build: reports::Build::default(),
        system: std::sync::Mutex::new(reports::System::default()),
        home: Some("/Users/someone".into()),
        apps: Vec::new(),
        tab: std::sync::Mutex::new(None),
        started: std::time::Instant::now(),
    })
}

/// Open About and press "Report a problem".
fn start_by_hand(cx: &mut TestAppContext, window: AnyWindowHandle, shell: &Entity<Shell>) {
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.offer_settings(Arc::new(isonomic_app::MemorySettings::default()), cx);
            shell.show_settings_page("about", window, cx);
        });
    })
    .unwrap();
    draw(cx, window);
    let press = shell.read_with(cx, |shell, cx| {
        let settings = shell.settings().unwrap().read(cx);
        settings.about().report.clone().expect("a way to report")
    });
    cx.update_window(window, |_, window, cx| press(window, cx))
        .unwrap();
    draw(cx, window);
    assert!(shown(cx, window, "report-by-hand"));
}

fn type_in(cx: &mut TestAppContext, window: AnyWindowHandle, words: &str) {
    VisualTestContext::from_window(window, cx).simulate_input(words);
    draw(cx, window);
}

#[ui::test]
fn a_problem_the_person_describes_is_shown_whole_before_anything_happens(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    // Whatever the setting says, their own report waits for their answer.
    let never = ReportSettings { mode: Mode::Never };
    settings::save(capsule.path(), &never).unwrap();
    let (window, reports, shell) = open(cx, capsule.path());
    reports.update(cx, |r, _| r.write_with(writer(capsule.path())));

    start_by_hand(cx, window, &shell);
    click(cx, window, "report-by-hand-next");
    assert!(shown(cx, window, "report-by-hand-refused"));
    assert!(Kept::in_capsule(capsule.path()).pending().is_empty());

    type_in(
        cx,
        window,
        "It didn't open /Users/someone/plan.md and can't close",
    );
    click(cx, window, "report-by-hand-next");
    draw(cx, window);
    assert!(!shown(cx, window, "report-by-hand"));
    assert!(shown(cx, window, "report-notice"));
    assert_eq!(title(cx, &reports), "Your problem report");
    let kept = Kept::in_capsule(capsule.path()).pending().remove(0);
    assert_eq!(
        kept.document["description"],
        json!(["It didn\u{2019}t open ~/plan.md and can\u{2019}t close"])
    );
    assert_eq!(
        reports.read_with(cx, |r, _| r.outgoing()),
        Some(kept.bytes.clone())
    );

    // Kept, it outlives "Never send", which deletes the others.
    keep_report(capsule.path(), "panic", 1);
    click(cx, window, "report-keep");
    draw(cx, window);
    assert!(!dialog_open(cx, window));
    let left = Kept::in_capsule(capsule.path()).pending();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].path, kept.path);
    let (window, _, _) = open(cx, capsule.path());
    assert!(!dialog_open(cx, window));
    assert_eq!(Kept::in_capsule(capsule.path()).pending().len(), 1);
}

#[ui::test]
fn a_described_problem_can_be_dropped_and_a_failed_write_is_said(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    let (window, reports, shell) = open(cx, capsule.path());
    reports.update(cx, |r, _| r.write_with(writer(capsule.path())));
    start_by_hand(cx, window, &shell);
    type_in(cx, window, "The list is empty");
    // A file stands where the reports go.
    std::fs::write(capsule.path().join("reports"), "").unwrap();
    click(cx, window, "report-by-hand-next");
    draw(cx, window);
    assert!(shown(cx, window, "report-by-hand-refused"));

    std::fs::remove_file(capsule.path().join("reports")).unwrap();
    click(cx, window, "report-by-hand-next");
    draw(cx, window);
    assert!(shown(cx, window, "report-notice"));
    click(cx, window, "report-dont-send");
    draw(cx, window);
    assert!(!dialog_open(cx, window));
    assert!(Kept::in_capsule(capsule.path()).pending().is_empty());
}

/// Counts what is sent.
struct Counted(Arc<AtomicUsize>);

impl reports::send::Sender for Counted {
    fn send(
        &self,
        _: String,
        _: String,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = reports::send::Attempt> + Send>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { reports::send::Attempt::Sent })
    }
}

#[ui::test]
fn sending_automatically_leaves_a_described_problem_to_the_person(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    let always = ReportSettings { mode: Mode::Always };
    settings::save(capsule.path(), &always).unwrap();
    let (window, reports, shell) = open(cx, capsule.path());
    let sent = Arc::new(AtomicUsize::new(0));
    let sender = Arc::new(Counted(sent.clone()));
    reports.update(cx, |r, cx| {
        r.write_with(writer(capsule.path()));
        r.send_with(sender, "reports.example.com".into(), cx);
    });
    start_by_hand(cx, window, &shell);
    type_in(cx, window, "The list is empty");
    click(cx, window, "report-by-hand-next");
    draw(cx, window);
    click(cx, window, "report-keep");
    draw(cx, window);
    assert_eq!(sent.load(Ordering::SeqCst), 0, "kept, so not sent");
    // The next launch does not send it either.
    let (again, later, _) = open(cx, capsule.path());
    let sender = Arc::new(Counted(sent.clone()));
    later.update(cx, |r, cx| {
        r.send_with(sender, "reports.example.com".into(), cx)
    });
    keep_report(capsule.path(), "panic", 1);
    cx.update_window(again, |_, window, cx| {
        later.update(cx, |r, cx| r.review(window, cx))
    })
    .unwrap();
    draw(cx, again);
    assert_eq!(sent.load(Ordering::SeqCst), 1, "only the other one");
    assert_eq!(Kept::in_capsule(capsule.path()).pending().len(), 1);
    sent.store(0, Ordering::SeqCst);

    start_by_hand(cx, window, &shell);
    type_in(cx, window, "It is still empty");
    click(cx, window, "report-by-hand-next");
    draw(cx, window);
    click(cx, window, "report-send");
    draw(cx, window);
    assert_eq!(sent.load(Ordering::SeqCst), 1);
    assert_eq!(Kept::in_capsule(capsule.path()).pending().len(), 1);
}

#[ui::test]
fn a_report_cancelled_while_it_is_written_is_not_kept(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    let (window, reports, shell) = open(cx, capsule.path());
    reports.update(cx, |r, _| r.write_with(writer(capsule.path())));
    start_by_hand(cx, window, &shell);
    type_in(cx, window, "The list is empty");
    // Both presses land before the write has had a turn.
    cx.update_window(window, |_, window, cx| {
        window.click("report-by-hand-next", cx);
        window.click("report-by-hand-cancel", cx);
    })
    .unwrap();
    draw(cx, window);
    draw(cx, window);
    assert!(!shown(cx, window, "report-notice"));
    assert!(Kept::in_capsule(capsule.path()).pending().is_empty());
}

#[ui::test]
fn a_description_is_never_replaced_by_a_new_notice(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    let (window, reports, shell) = open(cx, capsule.path());
    reports.update(cx, |r, _| r.write_with(writer(capsule.path())));
    start_by_hand(cx, window, &shell);
    type_in(cx, window, "Only an unfinished description");
    keep_report(capsule.path(), "panic", 1);
    cx.update_window(window, |_, window, cx| {
        reports.update(cx, |r, cx| r.review(window, cx))
    })
    .unwrap();
    draw(cx, window);
    assert!(shown(cx, window, "report-by-hand"));
    assert!(!shown(cx, window, "report-notice"));
    click(cx, window, "report-by-hand-cancel");
    draw(cx, window);
    assert!(shown(cx, window, "report-notice"));
    let pending = Kept::in_capsule(capsule.path()).pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].document["kind"], "panic");
    assert!(pending[0].document.get("description").is_none());
}
