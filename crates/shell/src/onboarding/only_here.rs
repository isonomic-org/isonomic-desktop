// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Only this device" on the fourth screen. A person who has that setting
//! on is asked to turn it off before a way to sign in is started, in the
//! words Settings, Account asks in. Nothing is sent before they agree, and
//! "Keep it on" goes back to the ways on with nothing changed.

use ui::assets::IconName;
use ui::component::Disableable as _;
use ui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    TestSupportExt as _, Window,
};

use super::calls::in_time;
use super::flow_bodies::{card, held, named, outlined};
use super::sign_in_view::{mark, row};
use super::Onboarding;
use crate::settings::account_port::SignInWith;
use crate::settings::only_here::{turn_off, OnlyHere, Stands, ABOUT, KEEP_ON, TITLE, TURN_OFF};

impl Onboarding {
    /// "Connect wallet" and "Continue with email": start that way, once
    /// "Only this device" is known to be off.
    pub fn ask_to_sign_in(
        &mut self,
        with: SignInWith,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let offered = with != SignInWith::Wallet || self.accounts.offers_wallet();
        if !self.may_sign_in() || !offered || self.email.is_some() {
            return;
        }
        self.trouble = None;
        self.only_here = Some(OnlyHere::reading(with));
        self.only_here_ask += 1;
        cx.notify();
        let ask = self.only_here_ask;
        let read = in_time(self.accounts.only_this_device(), cx);
        cx.spawn_in(window, async move |view, cx| {
            let read = read.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.only_here_ask != ask {
                    return;
                }
                match read {
                    Ok(false) => view.start_way(with, window, cx),
                    Ok(true) => view.only_here_asks(with, cx),
                    Err(why) => {
                        view.forget_only_here(cx);
                        view.troubled(why);
                    }
                }
            });
        })
        .detach();
    }

    /// "Turn it off", and go on to the way chosen.
    pub fn leave_only_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asking = |only: &&mut OnlyHere| only.stands == Stands::Asking(None);
        let Some(only) = self.only_here.as_mut().filter(asking) else {
            return;
        };
        only.stands = Stands::TurningOff;
        let with = only.with;
        self.trouble = None;
        cx.notify();
        let ask = self.only_here_ask;
        let left = turn_off(&self.accounts, cx);
        cx.spawn_in(window, async move |view, cx| {
            let left = left.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.only_here_ask != ask {
                    return;
                }
                match left {
                    Ok(()) => view.start_way(with, window, cx),
                    Err(why) => {
                        view.only_here_asks(with, cx);
                        view.troubled(why);
                    }
                }
            });
        })
        .detach();
    }

    /// Is the setting being turned off? That was agreed to, so the screen
    /// stays until it is known.
    pub(super) fn turning_off(&self) -> bool {
        let only = self.only_here.as_ref();
        only.is_some_and(|only| only.stands == Stands::TurningOff)
    }

    /// "Keep it on", and leaving the screen: the way chosen isn't started.
    pub fn forget_only_here(&mut self, cx: &mut Context<Self>) {
        self.only_here_ask += 1;
        if self.only_here.take().is_some() {
            cx.notify();
        }
    }

    fn only_here_asks(&mut self, with: SignInWith, cx: &mut Context<Self>) {
        let stands = Stands::Asking(None);
        self.only_here = Some(OnlyHere { with, stands });
        cx.notify();
    }

    fn start_way(&mut self, with: SignInWith, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_only_here(cx);
        match with {
            SignInWith::Email => self.start_email(window, cx),
            SignInWith::Wallet => self.sign_in(with, cx),
        }
    }

    /// The card that asks, while it does.
    pub(super) fn only_here_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let only = self.only_here.as_ref().filter(|only| only.asks())?;
        let busy = only.stands == Stands::TurningOff;
        let off = outlined("onboarding-only-here-off", TURN_OFF, None)
            .tab_stop(self.sign_in_live())
            .disabled(busy)
            .on_click(cx.listener(|view, _, window, cx| view.leave_only_here(window, cx)));
        let keep = outlined("onboarding-only-here-keep", KEEP_ON, None)
            .tab_stop(self.sign_in_live())
            .disabled(busy)
            .on_click(cx.listener(|view, _, _, cx| {
                view.trouble = None;
                view.forget_only_here(cx);
            }));
        let card = card().id("onboarding-only-here").test_support().child(row(
            true,
            mark(IconName::Laptop),
            named(TITLE, ABOUT),
            vec![held(off), held(keep)],
        ));
        Some(card.into_any_element())
    }
}
