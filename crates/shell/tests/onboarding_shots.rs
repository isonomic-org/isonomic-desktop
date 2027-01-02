// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pictures of onboarding's screens, each at rest, for checking them
//! against the design: the real view in a headless window with a real
//! renderer, saved as `NN-name.png`.
//!
//! It runs only when `ONBOARDING_SHOTS` names the folder to save them in,
//! and is skipped where no headless renderer starts:
//!
//! ```sh
//! ONBOARDING_SHOTS=/tmp/shots cargo test -p shell --test onboarding_shots
//! ```
//!
//! What moves by a timer of its own (the laptop, the clipboard, the pen
//! and the ID card) may be missing from a picture; the panels never are.

extern crate ui as gpui;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use shell::onboarding::backend::{Memory, Sample};
use shell::onboarding::{self, Chosen, Onboarding};
use shell::settings::account_fake::Scripted;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext};

struct Shots {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    view: Entity<Onboarding>,
    sample: Arc<Sample>,
    folder: PathBuf,
    taken: usize,
}

impl Shots {
    fn open(folder: PathBuf) -> Option<Shots> {
        // No GPU and no software driver: no renderer starts.
        let mut cx = std::panic::catch_unwind(|| {
            let platform = ui::platform::current_platform(true);
            HeadlessAppContext::with_platform(
                platform.text_system(),
                std::sync::Arc::new(ui::assets::AllAssets),
                ui::platform::current_headless_renderer,
            )
        })
        .ok()?;
        cx.update(ui::init);
        // Signing in is offered as a build that can does, or not at all.
        let accounts = Arc::new(Scripted::default().without_wallet().only_here());
        let sample = Arc::new(if std::env::var_os("ONBOARDING_SHOTS_OFF").is_some() {
            Sample::default()
        } else {
            Sample::default().with_accounts(accounts)
        });
        let backend = Arc::clone(&sample);
        let (window, view) = cx
            .update(|cx| {
                let options = ui::WindowOptions {
                    focus: false,
                    show: false,
                    ..onboarding::window_options(cx)
                };
                ui::open_window(options, cx, |_, cx| {
                    cx.new(|cx| Onboarding::over(backend, cx))
                })
            })
            .ok()?;
        cx.capture_screenshot(window).ok()?;
        Some(Shots {
            cx,
            window,
            view,
            sample,
            folder,
            taken: 0,
        })
    }

    fn act(&mut self, act: impl FnOnce(&mut Onboarding, &mut ui::Context<Onboarding>)) {
        let view = self.view.clone();
        self.cx.update(|cx| view.update(cx, act));
        self.cx.run_until_parked();
    }

    /// Press what is called `id`, where it is on show.
    fn press(&mut self, id: &'static str) {
        let _ = self.cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            if window.try_find(id).is_some() {
                window.click(id, cx);
            }
        });
        self.cx.run_until_parked();
    }

    /// Take `count` characters back where the focus is.
    fn erase(&mut self, count: usize) {
        for _ in 0..count {
            let _ = self.cx.update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                let key = ui::Keystroke {
                    modifiers: Default::default(),
                    key: "backspace".to_owned(),
                    key_char: None,
                };
                window.dispatch_keystroke(key, cx);
            });
            self.cx.run_until_parked();
        }
    }

    /// Type `text` where the focus is.
    fn keys(&mut self, text: &str) {
        for key in text.chars() {
            let _ = self.cx.update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                let key = ui::Keystroke {
                    modifiers: Default::default(),
                    key: key.to_string(),
                    key_char: Some(key.to_string()),
                };
                window.dispatch_keystroke(key, cx);
            });
            self.cx.run_until_parked();
        }
    }

    /// Draw until what is drawn off the foreground thread has come, then
    /// save the window as it is.
    fn shot(&mut self, name: &str) {
        self.shot_after(12, name);
    }

    /// The same after `rounds` draws, each 40 ms after the last.
    fn shot_after(&mut self, rounds: usize, name: &str) {
        for _ in 0..rounds {
            // Timers run by this clock, not the wall's.
            self.cx.advance_clock(Duration::from_millis(40));
            self.cx.run_until_parked();
            let _ = self
                .cx
                .update_window(self.window, |_, window, cx| window.render_frame(cx));
            std::thread::sleep(Duration::from_millis(40));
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
        let path = self.folder.join(format!("{:02}-{name}.png", self.taken));
        image.save(&path).expect("the picture saves");
    }
}

impl Shots {
    /// `ONBOARDING_SHOTS_TROUBLE` is set: pictures of what is shown when
    /// the engine refuses, or this Mac is short of memory, instead of the
    /// screens at rest.
    fn troubles(mut self) {
        const SAYS: &str =
            "The key store did not let Isonomic save your ID. Unlock it and try again.";
        self.sample.with_memory(Memory::Short {
            has: 8 << 30,
            needs: 16 << 30,
        });
        self.act(|view, cx| view.skip(cx));
        self.act(|view, cx| view.choose(Chosen::NewAccount, cx));
        self.act(|view, cx| view.skip_terms(cx));
        self.act(|view, cx| view.accept(cx));
        self.act(|view, cx| view.skip_signing(cx));
        self.act(|view, cx| view.skip_sign_in(cx));
        self.sample.refuse("create_account", SAYS);
        self.act(|view, cx| view.stay_local(cx));
        self.shot("id-refused");
        self.sample.recover();
        self.act(|view, cx| view.stay_local(cx));
        self.act(|view, cx| view.skip_flow(cx));
        self.act(|view, cx| view.next_step(cx));
        self.act(|view, cx| view.skip_flow(cx));
        self.shot("models-short-of-memory");
    }

    /// `ONBOARDING_SHOTS_BACK` is set: pictures of "Decline" and of
    /// "Previous step" on the fourth screen under way, about two a second,
    /// instead of the screens at rest.
    fn going_back(mut self) {
        self.act(|view, cx| view.skip(cx));
        self.act(|view, cx| view.choose(Chosen::NewAccount, cx));
        self.act(|view, cx| view.skip_terms(cx));
        self.shot("terms");
        self.act(|view, cx| view.decline(cx));
        for _ in 0..24 {
            self.shot_after(1, "declining");
        }
        self.act(|view, cx| view.choose(Chosen::NewAccount, cx));
        self.act(|view, cx| view.skip_terms(cx));
        self.act(|view, cx| view.accept(cx));
        // The signing, then the fourth screen coming on.
        for _ in 0..18 {
            self.shot("signing");
        }
        self.act(|view, cx| view.previous_step(cx));
        for _ in 0..40 {
            self.shot_after(1, "going-back");
        }
    }
}

/// Not under the test harness: the Mac's platform starts only on the main
/// thread.
/// A picture of every Mac's model as the window shows it at rest.
fn macs(folder: &std::path::Path) {
    for mac in onboarding::machine::every() {
        let still = onboarding::still(&mac, 2.).expect("the model reads");
        let size = still.size(0);
        let mut pixels = still.as_bytes(0).expect("one frame").to_vec();
        // The window's pictures are blue first; a file's are red first.
        let (reds_and_blues, _) = pixels.as_chunks_mut::<4>();
        reds_and_blues.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        let (wide, tall) = (size.width.0 as u32, size.height.0 as u32);
        let picture = image::RgbaImage::from_raw(wide, tall, pixels).expect("the picture's size");
        let file = folder.join(format!("mac-{}.png", mac.enclosure));
        picture.save(file).expect("the picture saves");
    }
}

fn main() {
    let Some(folder) = std::env::var_os("ONBOARDING_SHOTS").map(PathBuf::from) else {
        eprintln!("skipped: ONBOARDING_SHOTS names no folder");
        return;
    };
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    if std::env::var_os("ONBOARDING_SHOTS_MACS").is_some() {
        return macs(&folder);
    }
    let Some(mut shots) = Shots::open(folder) else {
        eprintln!("skipped: no headless renderer here");
        return;
    };
    if std::env::var_os("ONBOARDING_SHOTS_BACK").is_some() {
        return shots.going_back();
    }
    if std::env::var_os("ONBOARDING_SHOTS_TROUBLE").is_some() {
        return shots.troubles();
    }
    shots.act(|view, cx| view.skip(cx));
    shots.shot("get-started");
    shots.act(|view, cx| view.choose(Chosen::NewAccount, cx));
    shots.act(|view, cx| view.skip_terms(cx));
    shots.shot("terms");
    shots.act(|view, cx| view.accept(cx));
    shots.act(|view, cx| view.skip_signing(cx));
    shots.act(|view, cx| view.skip_sign_in(cx));
    shots.shot("sign-in");
    shots.keys("offline@example.com");
    shots.press("onboarding-email-continue");
    shots.shot("sign-in-only-this-device");
    shots.press("onboarding-only-here-off");
    shots.shot("sign-in-email-refused");
    shots.erase("offline@example.com".len());
    shots.keys("person@example.com");
    shots.press("onboarding-email-continue");
    shots.keys("000000");
    shots.shot("sign-in-email-wrong-code");
    if std::env::var_os("ONBOARDING_SHOTS_LOCAL").is_some() {
        shots.act(|view, cx| view.previous_step(cx));
        shots.act(|view, cx| view.stay_local(cx));
    } else {
        shots.keys("123456");
    }
    shots.act(|view, cx| view.skip_flow(cx));
    shots.shot("created");
    shots.act(|view, cx| view.next_step(cx));
    for step in ["models", "links", "finish"] {
        shots.act(|view, cx| view.skip_flow(cx));
        shots.shot(step);
        shots.act(|view, cx| view.next_step(cx));
    }
    std::thread::sleep(Duration::from_millis(1500));
    shots.shot("setting-up");
}
