// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pictures of Settings, one for each page and each tab of a page, in the
//! light and the dark theme, 1480 points wide and from the top, to set
//! beside the design; and the page of each of two apps, also in the smallest
//! window. `ISONOMIC_SETTINGS_SHOTS` names the folder they go in and
//! `ISONOMIC_SETTINGS_SHOTS_ONLY` keeps the pages whose key holds its text; without
//! a folder, or without a headless renderer, nothing is taken.

extern crate ui as gpui;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use isonomic_app::MemorySettings;
use shell::settings::app_pages::{key, InstalledApp};
use shell::settings::engine::SettingsEngine;
use shell::settings::{nav, Settings};
use ui::component::theme::{Theme, ThemeMode};
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, HeadlessAppContext, Point,
    WindowBounds, WindowOptions,
};

#[path = "support/settings_fake.rs"]
#[allow(dead_code, reason = "shared with the other Settings tests")]
mod fake;

/// The app the settings under test have, and an invented one.
fn apps() -> Vec<InstalledApp> {
    let app = |id: &str, name: &str, icon: &str, kits: &[&str]| InstalledApp {
        id: id.into(),
        name: name.into(),
        version: "1.0.0".into(),
        icon: icon.into(),
        own_page: None,
        kits: kits.iter().map(|kit| (*kit).into()).collect(),
    };
    vec![
        app(fake::APP, "Chat", "chat", &["files", "web"]),
        app("com.example.notes", "Notes", "notebook", &["files"]),
    ]
}

struct Shots {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    view: Entity<Settings>,
    folder: PathBuf,
    taken: usize,
}

impl Shots {
    fn open(folder: PathBuf) -> Option<Shots> {
        let mut cx = std::panic::catch_unwind(|| {
            let platform = ui::platform::current_platform(true);
            HeadlessAppContext::with_platform(
                platform.text_system(),
                Arc::new(ui::assets::AllAssets),
                ui::platform::current_headless_renderer,
            )
        })
        .ok()?;
        cx.update(ui::init);
        let (window, view) = cx
            .update(|cx| {
                let options = WindowOptions {
                    focus: false,
                    show: false,
                    // The design's frames are 1480 wide.
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: size(px(1480.), px(968.)),
                    })),
                    ..Default::default()
                };
                ui::open_window(options, cx, |_, cx| {
                    cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
                })
            })
            .ok()?;
        cx.capture_screenshot(window).ok()?;
        Some(Shots {
            cx,
            window,
            view,
            folder,
            taken: 0,
        })
    }

    /// Each app's page, wide and in the smallest window, in both themes.
    fn app_pages(&mut self, wanted: &dyn Fn(&str) -> bool) {
        let (_kept, live) = fake::connected();
        let engine: Arc<dyn SettingsEngine> = Arc::new(fake::Fake {
            live,
            lists: fake::Lists::Filled,
        });
        for (width, height) in [(1480., 968.), (720., 600.)] {
            let options = WindowOptions {
                focus: false,
                show: false,
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(width), px(height)),
                })),
                ..Default::default()
            };
            let engine = Arc::clone(&engine);
            let opened = self.cx.update(|cx| {
                ui::open_window(options, cx, |_, cx| {
                    cx.new(|cx| {
                        let store = Arc::new(MemorySettings::default());
                        let mut view = Settings::new(store, Some(engine), cx);
                        view.set_apps(apps(), cx);
                        view
                    })
                })
            });
            let (window, view) = opened.expect("a window opens");
            (self.window, self.view) = (window, view.clone());
            for (mode, theme) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
                self.cx.update(|cx| Theme::change(mode, None, cx));
                let pages = [key(fake::APP), key("com.example.notes"), "privacy".into()];
                for page in pages.iter().filter(|page| wanted(page)) {
                    let opened = self
                        .cx
                        .update(|cx| view.update(cx, |view, cx| view.open(page, cx)));
                    assert!(opened, "{page}");
                    self.shot(&format!("{}-{width}-{theme}", page.replace('/', "-")));
                }
            }
        }
    }

    fn shot(&mut self, name: &str) {
        for _ in 0..6 {
            self.cx.advance_clock(Duration::from_millis(60));
            self.cx.run_until_parked();
            let _ = self
                .cx
                .update_window(self.window, |_, window, cx| window.render_frame(cx));
        }
        let image = self
            .cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                window.render_to_image()
            })
            .expect("the window is open")
            .expect("the window renders");
        self.taken += 1;
        let path = self.folder.join(format!("{:03}-{name}.png", self.taken));
        image.save(&path).expect("the picture saves");
    }
}

fn main() {
    let Some(folder) = std::env::var_os("ISONOMIC_SETTINGS_SHOTS").map(PathBuf::from) else {
        eprintln!("skipped: ISONOMIC_SETTINGS_SHOTS names no folder");
        return;
    };
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let Some(mut shots) = Shots::open(folder) else {
        eprintln!("skipped: no headless renderer here");
        return;
    };
    let only = std::env::var("ISONOMIC_SETTINGS_SHOTS_ONLY").ok();
    let wanted = |key: &str| only.as_deref().is_none_or(|only| key.contains(only));
    for (mode, theme) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        shots.cx.update(|cx| Theme::change(mode, None, cx));
        for page in nav::pages().filter(|page| wanted(page.key)) {
            let view = shots.view.clone();
            shots
                .cx
                .update(|cx| view.update(cx, |view, cx| view.open(page.key, cx)));
            let tabs = page.tabs.len().max(1);
            for tab in 0..tabs {
                let selection = shots.cx.update(|cx| view.read(cx).selection().clone());
                let ix = nav::index(page.key).expect("a page of the sidebar");
                shots
                    .cx
                    .update(|cx| selection.update(cx, |s, cx| s.select_tab(ix, tab, cx)));
                let name = match page.tabs.get(tab) {
                    Some(name) => format!(
                        "{}-{}-{theme}",
                        page.key,
                        shell::settings::pages::slug(name)
                    ),
                    None => format!("{}-{theme}", page.key),
                };
                shots.shot(&name);
            }
        }
    }
    shots.app_pages(&wanted);
    eprintln!("{} pictures", shots.taken);
}
