// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The onboarding window's view in a headless window: once its motion has
//! ended, the title and both buttons are in place; a new account goes
//! through the third screen, whose buttons decline or accept.

extern crate ui as gpui;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use shell::onboarding::backend::Sample;
use shell::onboarding::{self, Chosen, Onboarding};
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Onboarding>) {
    cx.update(|cx| {
        ui::init(cx);
        let options = onboarding::window_options(cx);
        ui::open_window(options, cx, |_, cx| cx.new(Onboarding::new)).expect("open test window")
    })
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window
            .try_find(id)
            .map(|element| element.visible())
            .unwrap_or(false)
    })
    .unwrap()
}

#[ui::test]
fn the_window_is_the_design_s_fixed_page(cx: &mut TestAppContext) {
    let options = cx.update(|cx| onboarding::window_options(cx));
    assert!(options.titlebar.is_none());
    assert!(!options.is_resizable && !options.is_minimizable);
}

#[ui::test]
fn once_settled_it_offers_the_two_ways_to_start(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    assert!(shown(cx, window, "onboarding"));
    view.update(cx, |view, cx| view.skip(cx));
    assert!(view.read_with(cx, |view, _| view.settled()));
    for id in [
        "onboarding-title",
        "onboarding-new-account",
        "onboarding-recover",
    ] {
        assert!(shown(cx, window, id), "{id}");
    }
}

#[ui::test]
fn a_button_says_what_was_chosen(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    let chosen = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&chosen);
    cx.update(|cx| {
        cx.subscribe(&view, move |_, choice: &Chosen, _| {
            heard.borrow_mut().push(*choice)
        })
        .detach();
    });
    view.update(cx, |view, cx| view.skip(cx));
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    // Recovering opens its card over the page; Back closes it, and
    // nothing is chosen.
    click(cx, "onboarding-recover");
    assert!(shown(cx, window, "recover"));
    click(cx, "recover-back");
    assert!(!shown(cx, window, "recover"));
    assert!(chosen.borrow().is_empty());

    // A new account goes to the third screen first, and is only chosen
    // once its terms are accepted.
    click(cx, "onboarding-new-account");
    assert!(chosen.borrow().is_empty());
    view.update(cx, |view, cx| view.skip_terms(cx));
    for id in ["onboarding-terms", "onboarding-stepper"] {
        assert!(shown(cx, window, id), "{id}");
    }

    // Declining goes back to the two ways to start.
    click(cx, "onboarding-decline");
    view.update(cx, |view, cx| view.skip_rewind(cx));
    assert!(view.read_with(cx, |view, _| view.terms_now().is_none()));
    click(cx, "onboarding-new-account");
    view.update(cx, |view, cx| view.skip_terms(cx));
    // Accepting plays the signing first, then the fourth screen comes on.
    click(cx, "onboarding-accept");
    assert!(chosen.borrow().is_empty());
    click(cx, "onboarding-decline");
    assert!(view.read_with(cx, |view, _| view.terms_now().is_some()));
    view.update(cx, |view, cx| view.skip_signing(cx));
    view.update(cx, |view, cx| view.skip_sign_in(cx));
    cx.run_until_parked();
    assert!(shown(cx, window, "onboarding-sign-in"));
    assert!(chosen.borrow().is_empty());

    // "Previous step" goes back to the terms, which can be accepted again.
    click(cx, "onboarding-previous");
    view.update(cx, |view, cx| view.skip_rewind(cx));
    assert!(!shown(cx, window, "onboarding-sign-in"));
    click(cx, "onboarding-accept");
    view.update(cx, |view, cx| view.skip_signing(cx));
    view.update(cx, |view, cx| view.skip_sign_in(cx));
    cx.run_until_parked();

    // "Stay local" brings on the later steps, each over the last; the
    // account is chosen after the last, once.
    click(cx, "onboarding-local");
    view.update(cx, |view, cx| view.skip_flow(cx));
    cx.run_until_parked();
    for step in [
        "onboarding-created",
        "onboarding-models",
        "onboarding-links",
        "onboarding-finish",
    ] {
        assert!(shown(cx, window, step), "{step}");
        assert!(chosen.borrow().is_empty());
        if step == "onboarding-models" {
            // "Previous step" goes back, and the step comes on again.
            click(cx, "onboarding-back");
            view.update(cx, |view, cx| view.skip_flow(cx));
            assert!(shown(cx, window, "onboarding-created") && !shown(cx, window, step));
            click(cx, "onboarding-next");
            view.update(cx, |view, cx| view.skip_flow(cx));
            assert!(shown(cx, window, step));
        }
        click(cx, "onboarding-next");
        view.update(cx, |view, cx| view.skip_flow(cx));
    }
    view.update(cx, |view, cx| view.skip_flow(cx));
    cx.run_until_parked();
    assert_eq!(*chosen.borrow(), [Chosen::NewAccount]);
}

/// On a screen smaller than the page, the window is smaller, and the page
/// is scrolled to where each step keeps its buttons, so the steps can be
/// finished by pointer.
#[ui::test]
fn a_smaller_window_shows_the_buttons_of_each_step(cx: &mut TestAppContext) {
    let (wide, tall) = (1024., 678.);
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let mut options = onboarding::window_options(cx);
        options.window_bounds = Some(ui::WindowBounds::Windowed(ui::Bounds::new(
            ui::point(ui::px(0.), ui::px(0.)),
            ui::size(ui::px(wide), ui::px(tall)),
        )));
        ui::open_window(options, cx, |_, cx| cx.new(Onboarding::new)).expect("open test window")
    });
    let within = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let bounds = window.try_find(id).expect(id).bounds();
            bounds.origin.x >= ui::px(0.)
                && bounds.origin.y >= ui::px(0.)
                && bounds.origin.x + bounds.size.width <= ui::px(wide)
                && bounds.origin.y + bounds.size.height <= ui::px(tall)
        })
        .unwrap()
    };
    view.update(cx, |view, cx| view.skip(cx));
    assert!(within(cx, "onboarding-new-account"));
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("onboarding-new-account", cx);
    })
    .unwrap();
    cx.run_until_parked();
    view.update(cx, |view, cx| view.skip_terms(cx));
    for id in ["onboarding-accept", "onboarding-decline"] {
        assert!(within(cx, id), "{id}");
    }
}

/// Without a pointer, the first screen's button has the focus: keys reach
/// nothing until something has it. The story first-use.keyboard-only goes on.
#[ui::test]
fn the_keyboard_starts_on_the_welcome_screens_button(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    view.update(cx, |view, cx| view.skip(cx));
    let focused = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window
                .try_find("onboarding-new-account")
                .and_then(|e| e.focus_state())
        })
        .unwrap()
    };
    cx.run_until_parked();
    assert_eq!(focused(cx), Some(true));
}

/// It has no title bar of the system's, but is named as the main window
/// is: by its title, and on Linux by its class too.
#[ui::test]
fn the_window_is_named_as_the_app(cx: &mut TestAppContext) {
    let options = cx.update(|cx| onboarding::window_options(cx));
    assert_eq!(options.app_id.as_deref(), Some(shell::APP_ID));
    cx.update(|cx| {
        ui::init(cx);
        onboarding::open(cx, Arc::new(Sample::default()), |_| {}).expect("opened");
    });
    let window = cx.update(|cx| cx.windows()[0]);
    let title = VisualTestContext::from_window(window, cx).window_title();
    assert_eq!(title.as_deref(), Some(shell::lifecycle::TITLE));
}
