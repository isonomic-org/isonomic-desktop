// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The onboarding window's drawing: every piece placed where the design
//! places it in the 1280 × 800 page, moved by the one clock.

use ui::assets::IconName;
use ui::component::button::Button;
use ui::component::input::{InputEvent, InputState};
use ui::component::link::Link;
use ui::component::Icon;
use ui::onboarding::terms::at as third;
use ui::onboarding::OnboardingText as _;
use ui::onboarding::{self as design, at};
use ui::prelude::FluentBuilder as _;
use ui::AppContext as _;
use ui::{
    canvas, div, logo, motion, point, px, Context, FontWeight, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window,
};

use super::{laptop, terms, Chosen, Onboarding};

/// How far below its place something starts so that it is under the
/// window's bottom edge.
fn below(top: f32) -> f32 {
    design::HEIGHT - top + 8.
}

/// How far something that is leaving has gone, `t` seconds after the
/// press on "Get started"; nothing before it.
fn departed(t: Option<f32>) -> f32 {
    t.map_or(0., |t| {
        motion::ease(motion::DEPART, motion::progress(t, 0., third::LEAVE))
    })
}

/// The same for "Get started", which leaves a step later.
fn departed_after(t: Option<f32>) -> f32 {
    departed(t.map(|t| t - third::LEAVE_STAGGER))
}

impl Onboarding {
    /// "Get started", which leaves to the right when pressed.
    fn new_account(&self, now: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let (wide, tall) = design::BUTTON;
        let (pad_left, pad_right) = design::BUTTON_PAD;
        let top = design::BUTTON_TOP;
        let risen = motion::ease(
            motion::ARRIVE,
            motion::progress(now, at::BUTTONS_RISE, at::RISE),
        );
        let gone = departed_after(self.terms_now());
        let ring = div()
            .flex_none()
            .size(px(design::RING))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border(px(design::RING_LINE))
            .border_color(design::hairline())
            .child(Icon::from(IconName::ArrowRight).size(px(design::ARROW)));
        div()
            .absolute()
            .left(px(
                design::BUTTON_LEFT + (design::WIDTH - design::BUTTON_LEFT + 8.) * gone
            ))
            .top(px(top + below(top) * (1. - risen)))
            // A press here is a press, not the start of moving the window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("onboarding-new-account")
                    .outline()
                    // Out of sight behind the terms, Tab no longer stops here.
                    .tab_stop(self.terms_now().is_none())
                    .when(self.terms_now().is_none(), |button| {
                        button.track_focus(&self.start)
                    })
                    .w(px(wide))
                    .h(px(tall))
                    .pl(px(pad_left))
                    .pr(px(pad_right))
                    .rounded(px(tall / 2.))
                    .shadow(design::button_glow())
                    .on_click(cx.listener(|view, _, _, cx| view.choose(Chosen::NewAccount, cx)))
                    .child(
                        div()
                            .w(px(wide - pad_left - pad_right - 2.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_points(design::BUTTON_LABEL)
                            .font_weight(FontWeight::MEDIUM)
                            .child("Get started")
                            .child(ring),
                    ),
            )
    }

    /// "Recover existing account", a link under it that leads to signing
    /// in, so it is drawn only where signing in is offered. It drops out of
    /// the window when a new account is started.
    fn recover(&self, now: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let (left, _, wide, _) = design::TITLE;
        let (size, line) = design::LINK_LABEL;
        let top = design::LINK_TOP;
        let risen = motion::ease(
            motion::ARRIVE,
            motion::progress(now, at::BUTTONS_RISE + at::BUTTON_STAGGER, at::RISE),
        );
        div()
            .id("onboarding-recover")
            .test_support()
            .absolute()
            .left(px(left))
            .top(px(top
                + below(top) * (1. - risen)
                + below(top) * departed(self.terms_now())))
            .w(px(wide))
            .flex()
            .justify_center()
            .child(
                Link::new("onboarding-recover-link")
                    .text_pair(size, line)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(design::ink())
                    .tab_stop(self.terms_now().is_none())
                    .on_click(cx.listener(|view, _, _, cx| view.choose(Chosen::Recover, cx)))
                    .child("Recover existing account"),
            )
    }
}

impl Render for Onboarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.started.is_none() {
            self.start(cx);
        }
        self.scale = window.scale_factor();
        self.focus_start(window, cx);
        if self.search.is_none() {
            self.search = Some([0, 1].map(|_| {
                let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
                // What is sought changes what its list shows.
                cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
                .detach();
                search
            }));
        }
        if self.fields.is_none() {
            self.fields = Some(self.make_fields(window, cx));
        }
        // The fourth screen comes on with its email field, the cursor in it.
        if self.sign_in_on.is_some() && self.accounts.available() {
            self.open_email(window, cx);
            self.refocus_email(window, cx);
        }
        self.land();
        let now = self.now();
        let third_now = self.terms_now();
        // The third screen's dotted line never stops pulsing.
        if now < at::END || third_now.is_some() {
            window.request_animation_frame();
        }

        // The mark: its intro, then the turn into the corner.
        // The intro starts with the sound's first note.
        let frame = logo::frame_at(std::time::Duration::from_secs_f32(
            (now - at::MARK_STARTS).max(0.),
        ));
        let gone = motion::ease(
            motion::CARRY,
            motion::progress(now, at::MARK_LEAVES, at::MARK_TRAVEL),
        );
        let mark = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let (rest_x, rest_y) = design::MARK_REST_CENTRE;
                let centre = point(
                    bounds.origin.x + px(motion::between(design::WIDTH / 2., rest_x, gone)),
                    bounds.origin.y + px(motion::between(design::HEIGHT / 2., rest_y, gone)),
                );
                logo::paint_at(
                    centre,
                    px(motion::between(design::MARK_INTRO, design::MARK_REST, gone)),
                    design::MARK_SPIN * gone,
                    frame,
                    design::ink(),
                    window,
                );
            },
        )
        .absolute()
        .size_full();

        // The laptop: always its 3D model, as its latest drawn frame on a
        // larger canvas, and placed by the time that frame was drawn for. It
        // flies up on the second screen, across to the sidebar on the
        // third, and rests as its last frame.
        let margin = (design::LAPTOP_CANVAS - 1.) / 2.;
        let own_laptop = self.frame.as_ref().filter(|_| !self.is_setting_up());
        let laptop = own_laptop.map(|frame| {
            let ((left, top, wide, tall), drop) = match third_now {
                None => {
                    let (landed, _, _) = laptop::flight(frame.at);
                    let (_, top, _, tall) = design::LAPTOP;
                    (design::LAPTOP, (below(top) + tall * margin) * (1. - landed))
                }
                Some(_) => (terms::laptop_box(terms::laptop_move(frame.at).0), 0.),
            };
            let canvas = (
                left - wide * margin,
                top - tall * margin + drop,
                wide * design::LAPTOP_CANVAS,
                tall * design::LAPTOP_CANVAS,
            );
            laptop::shown(frame.image.clone(), canvas).id("onboarding-laptop")
        });

        let (title_left, title_top, title_wide, title_tall) = design::TITLE;
        let title_risen = motion::ease(
            motion::ARRIVE,
            motion::progress(now, at::TITLE_RISES, at::RISE),
        );
        let title = div()
            .id("onboarding-title")
            .test_support()
            .absolute()
            .left(px(title_left))
            .top(px(title_top
                + below(title_top) * (1. - title_risen)
                + below(title_top) * departed(third_now)))
            .w(px(title_wide))
            .h(px(title_tall))
            .flex()
            .items_center()
            .justify_center()
            .text_pair(design::TITLE_SIZE, title_tall)
            .font_weight(FontWeight::MEDIUM)
            .text_color(design::ink())
            .child(concat!("Welcome to ", app_name!()));

        let new_account = self.new_account(now, cx);
        let recover = self.recover(now, cx);

        let page = div()
            .relative()
            .flex_none()
            .w(px(design::WIDTH))
            .h(px(design::HEIGHT))
            .overflow_hidden()
            .bg(design::page())
            // With no title bar, the page itself moves the window.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .children(third_now.map(|t| self.terms_backdrop(t)))
            .child(mark)
            .children(laptop)
            .child(title)
            .child(new_account)
            .when(self.accounts.available(), |page| page.child(recover))
            .children(third_now.map(|t| self.terms_front(t, cx)));
        self.fit(window);
        div()
            .id("onboarding")
            .test_support()
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.page)
            .rounded(design::corner())
            .bg(design::page())
            .child(page)
    }
}

/// The window's size: the page's own 1280 by 800, or less on a screen
/// that is smaller, so the whole window is on the screen.
pub fn fitting(cx: &ui::App) -> ui::Size<ui::Pixels> {
    let mut size = design::window_size();
    if let Some(screen) = cx.primary_display().map(|display| display.bounds().size) {
        size.width = size.width.min(screen.width);
        size.height = size.height.min(screen.height);
    }
    size
}

impl Onboarding {
    /// In a window smaller than the page, scroll it once to its bottom
    /// right, where every step keeps its buttons; the rest is a scroll
    /// away, by wheel or trackpad, and Tab scrolls to what it reaches.
    fn fit(&mut self, window: &mut Window) {
        if self.fitted {
            return;
        }
        let over = self.page.max_offset();
        if over.x > px(0.) || over.y > px(0.) {
            self.page.set_offset(point(-over.x, -over.y));
            self.fitted = true;
        } else if window.viewport_size().width >= px(design::WIDTH) {
            // The page fits: nothing to scroll, now or later.
            self.fitted = window.viewport_size().height >= px(design::HEIGHT);
        }
    }
}
