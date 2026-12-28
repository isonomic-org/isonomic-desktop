// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Onboarding: its own window, apart from the app's (design "Onboarding
//! 0.4"). Fixed at 1280 × 800, all page, with no title bar and nothing to
//! close, shrink or grow it by. It opens before the app's window does, and
//! hands over when the person has chosen how to start.
//!
//! It opens on the first two screens as one continuous motion: the
//! mark plays its intro in the centre with its sound, turns and shrinks
//! into its corner,
//! the laptop somersaults up from the bottom edge as its display lights,
//! and the title and the two buttons come up after it.
//!
//! Pressing "Get started" brings the third screen, "Before you
//! continue" (`terms`), which runs from its own clock.
//!
//! Everything is drawn from one clock that starts at the first frame. The
//! laptop's frames are drawn off the foreground thread, each for the time
//! it will be shown at.

mod art;
pub mod backend;
pub(crate) mod calls;
mod device;
mod email;
pub mod engine;
mod flow;
mod flow_bodies;
mod flow_lists;
mod flow_view;
mod focus_start;
mod laptop;
mod links;
pub mod machine;
mod machines;
mod only_here;
mod props;
pub mod recover;
mod rewind;
mod setup_view;
mod sign_in;
mod sign_in_view;
mod signature;
mod signing;
mod signing_view;
mod sound;
mod stage;
mod steps;
mod terms;
mod terms_view;
mod view;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ui::onboarding::at;
use ui::{
    App, AppContext as _, Bounds, Context, Entity, EventEmitter, WindowBackgroundAppearance,
    WindowBounds, WindowOptions,
};

use crate::settings::account_port::{AccountInfo, AccountPort, EmailSignedIn};
use crate::settings::only_here::OnlyHere;
use crate::settings::wallet_pairing::WalletFlow;
use backend::Backend;
pub use laptop::still;
use laptop::Scene;
use props::Props;
use sign_in::IdCard;
use sound::Sound;
use stage::Drawn;
use ui::component::input::InputState;

/// The shortest time between asking for two frames. A little under the
/// screen's sixtieth of a second: handing a frame to the window takes the
/// rest.
const FRAME: Duration = Duration::from_millis(13);

/// What the person chose: to recover an account, on "Get started", or a
/// new one, once they have finished the last step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    NewAccount,
    Recover,
}

pub struct Onboarding {
    /// When the first frame was drawn: every motion is timed from it.
    started: Option<Instant>,
    /// Pixels to a point on the window's screen, as of the last draw.
    scale: f32,
    /// The page, drawn 1280 by 800, scrolls in a window that is smaller
    /// (`view::fit`), and is first scrolled to its actions.
    page: ui::ScrollHandle,
    fitted: bool,
    /// The laptop's model, once read.
    scene: Option<Arc<Scene>>,
    /// The laptop's latest frame. It rests as the last one drawn.
    frame: Option<Drawn>,
    /// The mark's sound, in the window a person sees; none in a test's.
    sound: Option<Sound>,
    /// When "Get started" was pressed: the third screen's clock.
    terms: Option<Instant>,
    /// That clock running backward, while a press on "Decline" or
    /// "Previous step" is played.
    rewind: Option<rewind::Rewind>,
    /// Have that screen's 3D frames been drawn ahead, and was "Get
    /// started" pressed before they were?
    warmed: bool,
    wants_terms: bool,
    /// The clipboard's and the pen's models, once read.
    props: Option<Arc<Props>>,
    /// Their latest frames. They rest as the last ones drawn.
    clipboard: Option<Drawn>,
    pen: Option<Drawn>,
    /// When "Accept and continue" was pressed, on the third screen's
    /// clock, and whether onboarding has handed over since.
    signed: Option<f32>,
    handed_over: bool,
    /// The ID card's model, once read, and its latest frame.
    card: Option<Arc<IdCard>>,
    card_frame: Option<Drawn>,
    /// When the fourth screen started, on the third screen's clock.
    sign_in_on: Option<f32>,
    /// The screen the keyboard's focus last started on, and the focus its
    /// main button takes.
    screen_on: Option<focus_start::Screen>,
    start: ui::FocusHandle,
    /// What answers for accounts; the wallet being connected,
    /// and which it is, so that a late answer to an earlier one is known;
    /// whether "Stay local" is being answered; and the account signed in
    /// to, if the person did.
    accounts: Arc<dyn AccountPort>,
    wallet: Option<WalletFlow>,
    sign_in_ask: u64,
    staying: bool,
    signed_in: Option<AccountInfo>,
    /// What the email code just checked did: a new account, or a join.
    made: Option<EmailSignedIn>,
    /// "Only this device" is read, or asked about, before signing in.
    only_here: Option<OnlyHere>,
    only_here_ask: u64,
    /// "Continue with email" while it is open; which it is, so that a late
    /// answer to an earlier one is known; when a code was last sent; and
    /// what counts down to the next.
    email: Option<email::Entry>,
    email_ask: u64,
    code_sent: Option<Instant>,
    /// A code may have signed this Mac in, and the account is not read yet.
    unread: bool,
    reading: bool,
    email_tick: Option<ui::Task<()>>,
    /// The later steps: their art, once read; where they are; when
    /// "Getting Isonomic ready" began; and their lists' switches. All
    /// times are on the third screen's clock.
    art: Option<Arc<art::Art>>,
    flow: Option<flow::Flow>,
    finishing: Option<f32>,
    models: Vec<bool>,
    links: Vec<bool>,
    /// The fields of the connectors that ask for a token or an address,
    /// by their place in the catalogue, made at the first draw; and the
    /// row whose field shows.
    fields: Option<Vec<(usize, Entity<InputState>)>>,
    asking_for: Option<usize>,
    /// The last step's switch.
    at_login: bool,
    /// The two lists' chosen tabs and their search boxes, which are made
    /// at the first draw.
    tabs: [usize; 2],
    search: Option<[Entity<InputState>; 2]>,
    /// What this Mac is called, for "Getting Isonomic ready".
    device: ui::SharedString,
    /// What answers for the engine and this Mac, and what the last call
    /// that failed said, shown under the step's buttons.
    backend: Arc<dyn Backend>,
    trouble: Option<ui::SharedString>,
    /// The person's ID, once made, and whether it was copied.
    account: Option<backend::Account>,
    copied: bool,
    /// The models this Mac may run, once listed; whether they are being
    /// asked for; and what went wrong if they couldn't be.
    catalog: Option<backend::Catalog>,
    catalog_asked: bool,
    catalog_trouble: Option<ui::SharedString>,
    /// "Getting Isonomic ready": what is said under its pill, and
    /// whether that went wrong; whether its work is done; and whether its
    /// screen has played.
    setup: Option<(ui::SharedString, bool)>,
    set_up_done: bool,
    setup_shown: bool,
    /// "Recover your account", while it is open.
    recovering: Option<Entity<recover::Recover>>,
    /// Was the account recovered from a kit? Then the later steps say so.
    /// Never reset: once restored, the engine holds that ID, and declining
    /// the terms and starting again reads the same ID back.
    restored: bool,
}

impl EventEmitter<Chosen> for Onboarding {}

impl Drop for Onboarding {
    fn drop(&mut self) {
        stage::forget();
    }
}

impl Onboarding {
    /// Onboarding over the design's samples, for a test or a drawing.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::over(Arc::new(backend::Sample::default()), cx)
    }

    /// Onboarding over `backend`.
    pub fn over(backend: Arc<dyn Backend>, cx: &mut Context<Self>) -> Self {
        // Which ways to sign in can be offered is asked now, so that it is
        // known when their screen comes.
        let accounts = backend.accounts().get();
        cx.spawn(async move |view, cx| {
            let _ = accounts.await;
            let _ = view.update(cx, |_, cx| cx.notify());
        })
        .detach();
        // Read the model while the mark plays.
        cx.spawn(async move |view, cx| {
            // The Mac's name is asked of a program, so never on this thread.
            let name = cx.background_spawn(async { device::name() }).await;
            let _ = view.update(cx, |view, cx| {
                view.device = name.into();
                cx.notify();
            });
            let scene = cx.background_spawn(async { Scene::load() }).await;
            let _ = view.update(cx, |view, _| view.scene = scene.ok().map(Arc::new));
            let props = cx.background_spawn(async { Props::load() }).await;
            let _ = view.update(cx, |view, _| view.props = props.ok().map(Arc::new));
            let card = cx.background_spawn(async { IdCard::load() }).await;
            let _ = view.update(cx, |view, _| view.card = card.ok().map(Arc::new));
            let _ = view.update(cx, |_, cx| Onboarding::load_art(cx));
        })
        .detach();
        Self {
            started: None,
            scale: 1.,
            page: ui::ScrollHandle::new(),
            fitted: false,
            scene: None,
            frame: None,
            sound: None,
            terms: None,
            props: None,
            clipboard: None,
            pen: None,
            rewind: None,
            warmed: false,
            wants_terms: false,
            signed: None,
            handed_over: false,
            card: None,
            card_frame: None,
            sign_in_on: None,
            screen_on: None,
            start: cx.focus_handle(),
            accounts: backend.accounts(),
            wallet: None,
            sign_in_ask: 0,
            staying: false,
            signed_in: None,
            made: None,
            only_here: None,
            only_here_ask: 0,
            email: None,
            email_ask: 0,
            code_sent: None,
            unread: false,
            reading: false,
            email_tick: None,
            art: None,
            flow: None,
            finishing: None,
            models: Vec::new(),
            links: vec![false; crate::connectors::CONNECTORS.len()],
            fields: None,
            asking_for: None,
            at_login: backend.starts_at_login().unwrap_or(false),
            tabs: [0; 2],
            search: None,
            device: device::THIS_MAC.into(),
            backend,
            trouble: None,
            account: None,
            copied: false,
            catalog: None,
            catalog_asked: false,
            catalog_trouble: None,
            setup: None,
            set_up_done: false,
            setup_shown: false,
            recovering: None,
            restored: false,
        }
    }

    /// Play the mark's sound with its intro.
    pub fn with_sound(mut self) -> Self {
        self.sound = Sound::load();
        self
    }

    /// Seconds since the first frame; zero before it.
    pub fn now(&self) -> f32 {
        self.started
            .map_or(0., |started| started.elapsed().as_secs_f32())
    }

    /// Jump to the end of the motion, as a test or a returning person would
    /// want it.
    pub fn skip(&mut self, cx: &mut Context<Self>) {
        // A test doesn't wait for frames drawn ahead.
        self.warmed = true;
        let end = Duration::from_secs_f32(at::END + 1.);
        self.started = Some(Instant::now().checked_sub(end).unwrap_or_else(Instant::now));
        cx.notify();
    }

    /// Has every motion ended?
    pub fn settled(&self) -> bool {
        self.now() >= at::END
    }

    /// A press on one of the two ways to start. A new account goes on to
    /// the third screen, and so does one the person has: signing in with its
    /// email or its wallet finds it. Only where nothing can sign
    /// in is it brought back from a saved kit ("Recover your account").
    pub fn choose(&mut self, choice: Chosen, cx: &mut Context<Self>) {
        match choice {
            Chosen::Recover if !self.accounts.available() => self.begin_recover(cx),
            Chosen::NewAccount | Chosen::Recover => self.begin_terms(cx),
        }
    }

    /// Start the clock and the laptop's frames. Called at the first draw.
    fn start(&mut self, cx: &mut Context<Self>) {
        self.started = Some(Instant::now());
        if let Some(sound) = &self.sound {
            sound.play();
        }
        // While the mark plays, the laptop's flight is drawn ahead, and
        // then what "Get started" sets going.
        cx.spawn(async move |view, cx| {
            let (scale, scene, props) = loop {
                let Ok((scale, scene, props)) = view.update(cx, |view, _| {
                    (view.scale, view.scene.clone(), view.props.clone())
                }) else {
                    return;
                };
                if let (true, Some(scene), Some(props)) = (scale > 0., scene, props) {
                    break (scale, scene, props);
                }
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
            };
            let began = Instant::now();
            let flight = scene.clone();
            cx.background_spawn(async move {
                let ends = at::LAPTOP_RISES + at::LAPTOP_FLIGHT;
                // Nothing else is drawn in 3D yet: these take every core.
                for now in stage::ticks(at::LAPTOP_RISES - 0.25, ends) {
                    laptop::draw(&flight, now, scale);
                }
            })
            .await;
            // The next screen's are drawn once this one's motion is over.
            loop {
                let Ok(now) = view.update(cx, |view, _| view.now()) else {
                    return;
                };
                if now >= at::END {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_secs_f32(at::END - now))
                    .await;
            }
            cx.background_spawn(async move {
                stage::ahead(|| terms::warm(Some(&scene), Some(&props), scale));
            })
            .await;
            reports::log::line(&format!(
                "onboarding: the first screens' frames were drawn ahead in {:.1} s",
                began.elapsed().as_secs_f32()
            ));
            let _ = view.update(cx, |view, cx| {
                view.warmed = true;
                if std::mem::take(&mut view.wants_terms) {
                    view.begin_terms(cx);
                }
            });
        })
        .detach();
        cx.spawn(async move |view, cx| {
            // The first frame is drawn a little ahead of the flight.
            let lead = at::LAPTOP_RISES - 0.25;
            cx.background_executor()
                .timer(Duration::from_secs_f32(lead))
                .await;
            let flight_ends = at::LAPTOP_RISES + at::LAPTOP_FLIGHT;
            let mut drawn = 0;
            // How long a frame takes to draw: it is drawn for that far ahead.
            let mut lead = 1. / 60.;
            loop {
                let Ok((now, scale, scene)) =
                    view.update(cx, |view, _| (view.now(), view.scale, view.scene.clone()))
                else {
                    return;
                };
                let Some(scene) = scene else {
                    // No model: there is no laptop to show.
                    return;
                };
                let began = Instant::now();
                let last = now >= flight_ends;
                // Drawn for when it will be on screen.
                let shown_at = stage::snap((now + lead).min(flight_ends));
                let image = cx
                    .background_spawn(async move { laptop::draw(&scene, shown_at, scale) })
                    .await;
                lead = began.elapsed().as_secs_f32().clamp(1. / 60., 0.1);
                let kept = view.update(cx, |view, cx| {
                    let frame = Drawn {
                        image,
                        at: shown_at,
                    };
                    stage::put(&mut view.frame, frame, cx);
                    cx.notify();
                });
                drawn += 1;
                if kept.is_err() || last {
                    break;
                }
                // No faster than the screen shows them.
                if let Some(spare) = FRAME.checked_sub(began.elapsed()) {
                    cx.background_executor().timer(spare).await;
                }
            }
            reports::log::line(&format!(
                "onboarding: the laptop's flight drew {drawn} frames in {:.1} s",
                at::LAPTOP_FLIGHT + 0.25
            ));
        })
        .detach();
    }
}

/// How the onboarding window opens: centred, fixed, with no title bar. Its
/// corners are the page's own, so the window behind them is clear.
pub fn window_options(cx: &App) -> WindowOptions {
    crate::lifecycle::name_untitled(WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            view::fitting(cx),
            cx,
        ))),
        titlebar: None,
        is_resizable: false,
        is_minimizable: false,
        is_movable: true,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    })
}

/// Open onboarding. When the person has accepted the terms for a new
/// account the window goes and `next` runs, which opens the app's window.
pub fn open(
    cx: &mut App,
    backend: Arc<dyn Backend>,
    next: impl FnOnce(&mut App) + 'static,
) -> Option<Entity<Onboarding>> {
    let mut next = Some(next);
    let opened = ui::open_window(window_options(cx), cx, |window, cx| {
        crate::lifecycle::title_untitled(window);
        let view = cx.new(|cx| Onboarding::over(backend, cx).with_sound());
        let handle = window.window_handle();
        cx.subscribe(&view, move |_, choice: &Chosen, cx| {
            // Recovering an account ends as a new one does, with this.
            if *choice != Chosen::NewAccount {
                return;
            }
            if let Some(next) = next.take() {
                cx.defer(move |cx| {
                    // The app's window opens first and takes the keyboard;
                    // this one closes a moment later. Closed in the same
                    // turn, the system raises an exception over the window
                    // it was still watching for its Touch Bar, and the app
                    // dies.
                    next(cx);
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_secs_f32(at::CLOSES_AFTER))
                            .await;
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                    })
                    .detach();
                });
            }
        })
        .detach();
        view
    });
    match opened {
        Ok((_, view)) => Some(view),
        Err(error) => {
            reports::log::line(&format!("onboarding window did not open: {error}"));
            None
        }
    }
}
