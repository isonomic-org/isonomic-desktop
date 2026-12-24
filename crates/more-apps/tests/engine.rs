// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every app of this build in the window on a real engine: the ones for the
//! start are built with no tab open, then each opens, closes and opens
//! again. Skipped without `ISONOMIC_E2E_ENGINE` and `ISONOMIC_E2E_BUNDLE`.
//! `ISONOMIC_SHOTS=<folder>` keeps a picture of each step.

extern crate ui as gpui;
use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, Registration, SettingsStore};
use shell::{
    apps::{lineup, AppHost, AppState, LINEUP},
    logs::LogSource,
    Shell,
};
use std::sync::Arc;
use std::time::Duration;
use ui::component::theme::{Theme, ThemeMode};
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AppContext as _, Bounds, HeadlessAppContext, Point, WindowBounds, WindowOptions,
};

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}
#[path = "../../shell/tests/features/rig.rs"]
#[allow(dead_code)]
mod rig;

fn all() -> Vec<Registration> {
    let mut apps = vec![isonomic_app::register::<isonomic_chat::Chat>()];
    apps.extend(more_apps::apps());
    apps
}

fn main() {
    let folder = std::env::var_os("ISONOMIC_SHOTS").map(std::path::PathBuf::from);
    if let Some(folder) = &folder {
        std::fs::create_dir_all(folder).unwrap();
    }
    let Some(rig) = rig::Rig::start("apps") else {
        return;
    };
    rig.healthy();
    let client = rig.client();
    let p = ui::platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        p.text_system(),
        Arc::new(ui::assets::AllAssets),
        ui::platform::current_headless_renderer,
    );
    cx.update(ui::init);
    let kept: Arc<dyn SettingsStore> = Arc::new(MemorySettings::default());
    let host = AppHost::new(client.clone(), kept.clone());
    let live = client.live();
    let (w, shell) = cx.update(|cx| {
        ui::open_window(
            WindowOptions {
                focus: false,
                show: false,
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(1440.), px(900.)),
                })),
                ..Default::default()
            },
            cx,
            |_, cx| {
                cx.new(|cx| {
                    let mut s = Shell::new(live, Arc::new(NoLogs), cx);
                    s.mount_lineup(lineup(&LINEUP, all()), &host, cx);
                    s
                })
            },
        )
        .unwrap()
    });
    let settle = |cx: &mut HeadlessAppContext, n: usize| {
        for _ in 0..n {
            std::thread::sleep(Duration::from_millis(25));
            cx.advance_clock(Duration::from_millis(60));
            cx.run_until_parked();
            let _ = cx.update_window(w, |_, win, cx| win.render_frame(cx));
        }
    };
    let shot = |cx: &mut HeadlessAppContext, n: &str| {
        let Some(folder) = &folder else { return };
        let picture = cx.capture_screenshot(w).unwrap();
        picture.save(folder.join(format!("{n}.png"))).unwrap()
    };
    cx.update_window(w, |_, win, cx| {
        Theme::change(ThemeMode::Light, Some(win), cx)
    })
    .unwrap();
    let is_open = |cx: &mut HeadlessAppContext, app: &str| {
        cx.update(|cx| {
            let tab = shell.read(cx).app(app).unwrap().read(cx);
            assert!(matches!(tab.state(), AppState::Open(_)), "{app}");
        })
    };
    let first = more_apps::at_start();
    cx.update_window(w, |_, win, cx| {
        shell.update(cx, |s, cx| s.load_at_start(&first, win, cx))
    })
    .unwrap();
    settle(&mut cx, 120);
    for app in &first {
        is_open(&mut cx, app);
    }
    cx.update(|cx| assert_eq!(shell.read(cx).open_tabs().len(), 1));
    shot(&mut cx, "start");
    let apps: Vec<String> = all().iter().map(|app| app.manifest().id.clone()).collect();
    for time in ["", "-again"] {
        for app in &apps {
            cx.update_window(w, |_, win, cx| {
                win.render_frame(cx);
                shell.update(cx, |s, cx| s.open_app(app, win, cx));
            })
            .unwrap();
            settle(&mut cx, 100);
            is_open(&mut cx, app);
            shot(&mut cx, &format!("{app}{time}"));
        }
        for app in &apps {
            let closed = cx.update_window(w, |_, win, cx| {
                shell.update(cx, |s, cx| s.close_tab(app, win, cx))
            });
            assert!(closed.unwrap(), "{app}");
        }
        settle(&mut cx, 40);
    }
}
