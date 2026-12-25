// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The fourth screen's drawing: the ID card in the sidebar, and over it
//! the panel that slid in, with the ways on, or what is being waited
//! for in the browser, or the account signed in to.

use ui::assets::IconName;
use ui::component::spinner::Spinner;
use ui::component::{Disableable as _, Icon, Sizable as _, Size};
use ui::onboarding::sign_in::{self as design, at};
use ui::onboarding::steps as rows;
use ui::onboarding::terms::{self as shared};
use ui::onboarding::OnboardingText as _;
use ui::onboarding::{self as page};
use ui::{
    div, img, motion, px, AnyElement, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Styled as _, TestSupportExt as _,
};

use super::flow_bodies::{caption, card, held, named, note, outlined};
use super::flow_view::TUCKED;
use super::stage::Drawn;
use super::steps::sign_in as words;
use super::{flow, sign_in, Onboarding};
use crate::settings::account_port::{SignInWith, NO_SIGN_IN, NO_WALLET};

/// A row of the card: something in its tile, a name with a line about it,
/// and what can be pressed.
pub(super) fn row(first: bool, tile: impl IntoElement, name: Div, buttons: Vec<Div>) -> Div {
    let row = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(design::ROW_GAP))
        .py(px(design::ROW_PAD))
        .border_color(page::hairline());
    let row = if first { row } else { row.border_t_1() };
    row.child(
        div()
            .flex_none()
            .size(px(rows::LOGO))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(design::CARD_CORNER))
            .border_1()
            .border_color(page::hairline())
            .bg(rows::field())
            .text_color(page::ink())
            .child(tile),
    )
    .child(name.max_w(px(design::ROW_WIDE)))
    .child(div().flex_1())
    .children(buttons)
}

pub(super) fn mark(icon: IconName) -> Icon {
    Icon::from(icon).size(px(design::ROW_ICON))
}

fn turning() -> Spinner {
    Spinner::new().with_size(Size::Size(px(design::ROW_ICON)))
}

impl Onboarding {
    /// Whether the sign-in step is the one in view. Once a later step is
    /// on, its buttons are behind it, out of sight: no Tab stops.
    pub(super) fn sign_in_live(&self) -> bool {
        self.terms_now().is_none_or(|t| self.flow_at(t).is_none())
    }

    /// The ID card, at `p` seconds into the fourth screen. It goes under
    /// the panel, which it comes out from.
    pub(super) fn card_layer(&self, p: f32) -> impl IntoElement {
        let (middle_x, middle_y) = design::CARD_CENTRE;
        // On the next step it turns over and leaves by the left edge.
        let gone = self
            .flow_at(self.sign_in_on.map_or(0., |started| started + p))
            .map_or(0., |(_, f)| flow::left(f));
        let narrow = flow::turned(gone);
        let canvas = design::CARD_WIDE * design::CARD_CANVAS;
        // Under its panel it isn't drawn: going back, the panel leaves.
        let out = |frame: &&Drawn| {
            let drawn_for = self.sign_in_at(frame.at).unwrap_or(p);
            sign_in::flight(drawn_for).0 > TUCKED
        };
        let card = self.card_frame.as_ref().filter(out).map(|frame| {
            // Placed by the time its frame was drawn for.
            let drawn_for = self.sign_in_at(frame.at).unwrap_or(p);
            let (arrived, _) = sign_in::flight(drawn_for);
            let from = shared::SIDEBAR + shared::TUCK - (canvas - design::CARD_WIDE) / 2.;
            img(frame.image.clone())
                .absolute()
                .left(px(motion::between(from, middle_x - canvas / 2., arrived)
                    + canvas * (1. - narrow) / 2.
                    - (shared::SIDEBAR + 40.) * gone))
                .top(px(middle_y - canvas / 2.))
                .w(px(canvas * narrow))
                .h(px(canvas))
        });
        div().absolute().size_full().children(card)
    }

    /// The ways on. One that can't be used yet is drawn disabled, and says
    /// so.
    fn ways(&self, cx: &mut Context<Self>) -> AnyElement {
        let offered = self.may_sign_in();
        let live = self.sign_in_live();
        let by_wallet = self.accounts.offers_wallet();
        let wallet_says = match self.accounts.available() && !by_wallet {
            true => NO_WALLET,
            false => words::WALLET.1,
        };
        let wallet = outlined("onboarding-wallet", words::WALLET.2, None)
            .tab_stop(live)
            .disabled(!offered || !by_wallet)
            .on_click(cx.listener(|view, _, window, cx| {
                view.ask_to_sign_in(SignInWith::Wallet, window, cx)
            }));
        let email = outlined("onboarding-email", words::EMAIL.2, None)
            .tab_stop(live)
            .disabled(!offered)
            .on_click(cx.listener(|view, _, window, cx| {
                view.ask_to_sign_in(SignInWith::Email, window, cx)
            }));
        let local = outlined("onboarding-local", words::LOCAL.2, None)
            .tab_stop(live)
            .disabled(self.staying || self.unread)
            .on_click(cx.listener(|view, _, _, cx| view.stay_local(cx)));
        card()
            .id("onboarding-ways")
            .child(caption("CHOOSE HOW TO START"))
            .child(row(
                true,
                mark(IconName::Wallet),
                named(words::WALLET.0, wallet_says),
                vec![held(wallet)],
            ))
            .child(row(
                false,
                mark(IconName::Email),
                named(words::EMAIL.0, words::EMAIL.1),
                vec![held(email)],
            ))
            .child(row(
                false,
                mark(IconName::Laptop),
                named(words::LOCAL.0, words::LOCAL.1),
                vec![held(local)],
            ))
            .into_any_element()
    }

    /// The card, as things stand: waiting for the browser, signed in, an
    /// email being typed, or the ways on.
    fn sign_in_card(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(waiting) = &self.waiting {
            let (name, about) = match (&waiting.page, waiting.with) {
                (None, _) => (words::OPENING.0, words::OPENING.1.to_owned()),
                (Some(page), with) => {
                    let name = match with {
                        SignInWith::Wallet => words::WALLET_WAITS,
                        SignInWith::Email => words::EMAIL_WAITS,
                    };
                    (name, words::waits_for(page.code.as_deref()))
                }
            };
            let again = waiting.page.is_some().then(|| {
                held(
                    outlined("onboarding-page-again", "Open the page again", None)
                        .tab_stop(self.sign_in_live())
                        .on_click(cx.listener(|view, _, _, cx| view.open_page_again(cx))),
                )
            });
            let cancel = held(
                outlined("onboarding-cancel", "Cancel", None)
                    .tab_stop(self.sign_in_live())
                    .on_click(cx.listener(|view, _, _, cx| view.cancel_sign_in(cx))),
            );
            return card()
                .id("onboarding-waiting")
                .test_support()
                .child(row(
                    true,
                    turning(),
                    named(name, about),
                    again.into_iter().chain([cancel]).collect(),
                ))
                .into_any_element();
        }
        if let Some(account) = &self.signed_in {
            let go = held(
                outlined("onboarding-carry-on", "Continue", None)
                    .tab_stop(self.sign_in_live())
                    .on_click(cx.listener(|view, _, _, cx| view.carry_on(cx))),
            );
            return card()
                .id("onboarding-signed-in")
                .test_support()
                .child(row(
                    true,
                    mark(IconName::Checkmark),
                    named(words::DONE, words::signed_in_with(account)),
                    vec![go],
                ))
                .into_any_element();
        }
        if let Some(entry) = &self.email {
            return self.email_card(entry, cx);
        }
        if let Some(asks) = self.only_here_card(cx) {
            return asks;
        }
        self.ways(cx)
    }

    /// The panel, which slides over the last one from the right.
    pub(super) fn sign_in_panel(&self, p: f32, cx: &mut Context<Self>) -> impl IntoElement {
        // Once a later step is on, this step's button is behind it.
        let live = self
            .flow_at(self.sign_in_on.map_or(0., |started| started + p))
            .is_none();
        let slid = motion::ease(motion::ARRIVE, motion::progress(p, 0., at::SLIDE));
        let (left, top, wide) = design::CONTENT;
        let (heading, heading_line) = shared::HEADING;
        let (sub, sub_line) = shared::SUBHEADING;
        let away = page::WIDTH - shared::SIDEBAR + 8.;
        let (id, says) = if self.accounts.available() {
            ("onboarding-sign-in-note", words::NOTE)
        } else {
            ("onboarding-no-sign-in", (NO_SIGN_IN, words::STAY_FOR_NOW))
        };
        let lead = match (self.accounts.available(), self.restored) {
            (true, false) if self.accounts.offers_wallet() => words::LEAD,
            (true, false) => words::EMAIL_LEAD,
            (true, true) if self.accounts.offers_wallet() => words::RESTORED_LEAD,
            (true, true) => words::RESTORED_EMAIL_LEAD,
            (false, false) => words::LOCAL_LEAD,
            (false, true) => words::RESTORED_LOCAL_LEAD,
        };
        let under = div().id(id).test_support().child(note("note", says));
        div()
            .id("onboarding-sign-in")
            .test_support()
            .absolute()
            .left(px(shared::SIDEBAR + away * (1. - slid)))
            .top_0()
            .w(px(page::WIDTH - shared::SIDEBAR))
            .h_full()
            // Opaque: it covers the last panel, and the sidebar's props
            // start hidden under it.
            .rounded_tr(page::corner())
            .rounded_br(page::corner())
            .bg(page::page())
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(wide))
                    .flex()
                    .flex_col()
                    .gap(px(design::GAP))
                    .child(
                        div()
                            .w(px(design::HEAD))
                            .flex()
                            .flex_col()
                            .gap(px(design::HEAD_GAP))
                            .child(
                                div()
                                    .text_pair(heading, heading_line)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(page::ink())
                                    .child(words::TITLE),
                            )
                            .child(
                                div()
                                    .text_pair(sub, sub_line)
                                    .text_color(shared::quiet())
                                    .child(lead),
                            ),
                    )
                    .child(self.sign_in_card(cx))
                    .child(under),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(px(shared::FOOTER))
                    .px(px(shared::FOOTER_PAD))
                    .border_t_1()
                    .border_color(page::hairline())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.action(
                        "onboarding-previous",
                        "Previous step",
                        (false, live),
                        Onboarding::previous_step,
                        cx,
                    ))
                    .children(self.trouble_line()),
            )
    }
}
