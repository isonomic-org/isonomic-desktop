// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Add a passkey", the step after "You're signed in": optional, and
//! there only for a person who signed in. Our web page asks the browser for
//! the passkey, so the system itself asks for Touch ID; the window never
//! does. A passkey is one more way in to the account there already is: it
//! never makes one, and staying local has no such step.

use ui::assets::IconName;
use ui::component::Disableable as _;
use ui::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, TestSupportExt as _,
};

use super::flow_bodies::{card, held, icon, named, note, outlined};
use super::sign_in_view::{mark, row, turning};
use super::steps::{self, passkey as words};
use super::web::For;
use super::Onboarding;
use crate::settings::account_port::Passkey;

impl Onboarding {
    /// The passkey added on this step, once there is one.
    pub fn passkey(&self) -> Option<&Passkey> {
        self.passkey.as_ref()
    }

    /// "Add passkey": open our page in the browser, and say so here once
    /// the engine says the person is done there.
    pub fn add_passkey(&mut self, cx: &mut Context<Self>) {
        let here = self.flow.is_some_and(|flow| flow.step == steps::PASSKEY);
        let may = here && self.settled_flow() && self.signed_in.is_some();
        if !may || self.waiting.is_some() || self.passkey.is_some() {
            return;
        }
        let begun = self.accounts.passkey_begin();
        self.open_page(
            (For::Passkey, begun),
            |accounts, id| accounts.passkey_finish(id),
            // One added a moment after Cancel is still there: say so, and
            // ask for no other.
            |view, ask, passkey, cx| {
                view.passkey = Some(passkey);
                if view.page_ask != ask {
                    view.cancel_page(cx);
                }
            },
            cx,
        );
    }

    /// Step `index`'s forward button: here "Skip", until a passkey is added.
    pub(super) fn forward(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        const ID: &str = "onboarding-next";
        if index == steps::PASSKEY && self.passkey.is_none() {
            let skip = outlined(ID, words::SKIP, None)
                .on_click(cx.listener(|view, _, _, cx| view.next_step(cx)));
            return held(skip.child(icon(IconName::ArrowRight))).into_any_element();
        }
        self.action(ID, steps::STEPS[index].forward, true, Self::next_step, cx)
            .into_any_element()
    }

    /// The step's body.
    pub(super) fn passkey_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let waiting = self.waiting.as_ref().filter(|w| w.what == For::Passkey);
        let (id, tile, (name, about), buttons) = if self.passkey.is_some() {
            (
                "onboarding-passkey-added",
                mark(IconName::Checkmark).into_any_element(),
                words::ADDED,
                vec![],
            )
        } else if let Some(waiting) = waiting {
            let says = if waiting.page.is_some() {
                words::WAITS
            } else {
                steps::sign_in::OPENING
            };
            (
                "onboarding-passkey-waiting",
                turning().into_any_element(),
                says,
                self.page_buttons(cx),
            )
        } else {
            let add = outlined("onboarding-passkey-add", words::ADD, None)
                .disabled(self.signed_in.is_none())
                .on_click(cx.listener(|view, _, _, cx| view.add_passkey(cx)));
            (
                "onboarding-passkey-offer",
                mark(IconName::FingerprintRecognition).into_any_element(),
                words::OFFER,
                vec![held(add)],
            )
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                card()
                    .id(id)
                    .test_support()
                    .child(row(true, tile, named(name, about), buttons)),
            )
            .child(note("onboarding-passkey-note", words::NOTE))
            .into_any_element()
    }
}
