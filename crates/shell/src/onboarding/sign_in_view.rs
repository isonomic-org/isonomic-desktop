// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The fourth screen's drawing: the ID card in the sidebar, and over it
//! the panel that slid in: the email field with the other ways on, "Enter
//! the code", a phone wallet being connected, or the account signed in
//! to.

use ui::assets::IconName;
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::group_box::{GroupBox, GroupBoxVariants as _};
use ui::component::label::Label;
use ui::component::list::ListItem;
use ui::component::spinner::Spinner;
use ui::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _, Icon, Sizable as _, Size};
use ui::extra::common::Tone;
use ui::extra::status_badge::StatusBadge;
use ui::onboarding::sign_in::{self as design, at};
use ui::onboarding::steps as rows;
use ui::onboarding::terms::{self as shared};
use ui::onboarding::OnboardingText as _;
use ui::onboarding::{self as page};
use ui::prelude::FluentBuilder as _;
use ui::{
    div, img, motion, px, AnyElement, App, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, TestSupportExt as _,
};

use super::calls::NO_ANSWER;
use super::flow_bodies::{card, held, icon, named, outlined};
use super::flow_view::TUCKED;
use super::stage::Drawn;
use super::steps::sign_in as words;
use super::{flow, sign_in, Onboarding};
use crate::settings::account_port::{AccountInfo, SignInWith, WalletStatus, NO_SIGN_IN};
use crate::settings::dialogs::wallet;
use crate::settings::wallet_pairing::{PairFor, WalletFlow};

/// While the engine makes the pairing.
const STARTING: &str = "Starting\u{2026}";
const SIGNING_IN: &str = "Signing in\u{2026}";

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

/// A list of rows that each lead somewhere, in an outlined group.
fn choices(id: &'static str, rows: impl IntoIterator<Item = impl IntoElement>) -> AnyElement {
    held(GroupBox::new().outline().children(rows))
        .id(id)
        .test_support()
        .into_any_element()
}

/// A row's icon, its name and the line about it.
fn choice_text(
    mark: IconName,
    name: &'static str,
    about: impl Into<SharedString>,
    cx: &App,
) -> Div {
    h_flex().flex_1().gap_3().child(Icon::from(mark)).child(
        v_flex().items_start().child(Label::new(name)).child(
            Label::new(about)
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        ),
    )
}

/// A row that does something when pressed, with a chevron at its end: a
/// ghost button, so the keyboard and a screen reader reach it as one.
fn choice(
    id: &'static str,
    mark: IconName,
    (name, about): (&'static str, &'static str),
    cx: &App,
) -> Button {
    Button::new(id)
        .ghost()
        .accessibility_label(format!("{name}. {about}"))
        .w_full()
        .h_auto()
        .py_2()
        .child(choice_text(mark, name, about, cx))
        .child(Icon::from(IconName::ChevronRight))
}

/// The account signed in to: what with, and that it is.
pub(super) fn account_row(account: &AccountInfo, cx: &App) -> AnyElement {
    let (_, name, about) = words::signed_in_with(account);
    let mark = if account.email.is_some() {
        IconName::Email
    } else {
        IconName::Wallet
    };
    let row = ListItem::new("onboarding-signed-in-row")
        .child(choice_text(mark, name, about, cx))
        .suffix(|_, _| {
            div()
                .id("onboarding-signed-in-badge")
                .test_support()
                .child(StatusBadge::new("signed-in-badge", words::DONE_BADGE).tone(Tone::Success))
        });
    choices("onboarding-signed-in", [row])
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

    /// The ways on besides email: a wallet, where this build offers one,
    /// and staying local.
    fn ways(&self, cx: &mut Context<Self>) -> AnyElement {
        let wallet = self.accounts.offers_wallet().then(|| {
            choice("onboarding-wallet", IconName::Wallet, words::WALLET, cx)
                .tab_stop(self.sign_in_live())
                .disabled(!self.may_sign_in() || self.emailing())
                .on_click(cx.listener(|view, _, window, cx| {
                    view.ask_to_sign_in(SignInWith::Wallet, window, cx)
                }))
        });
        let local = choice("onboarding-local", IconName::Laptop, words::LOCAL, cx)
            .tab_stop(self.sign_in_live())
            .disabled(self.staying || self.unread || self.checking_code())
            .on_click(cx.listener(|view, _, _, cx| view.stay_local(cx)));
        choices("onboarding-ways", wallet.into_iter().chain([local]))
    }

    /// A phone wallet being connected: whether it has an account yet, then
    /// its QR code and where the pairing stands, with Cancel.
    fn wallet_card(&self, flow: &WalletFlow, cx: &mut Context<Self>) -> AnyElement {
        let live = self.sign_in_live();
        let button = |id: &'static str, label: &'static str| outlined(id, label).tab_stop(live);
        let cancel = held(
            button("onboarding-cancel", "Cancel")
                .on_click(cx.listener(|view, _, _, cx| view.cancel_sign_in(cx))),
        );
        let pair = |id, label, purpose| {
            held(
                button(id, label)
                    .on_click(cx.listener(move |view, _, _, cx| view.pair_wallet(purpose, cx))),
            )
        };
        let body = match (flow.purpose, wallet::pairing("onboarding-wallet", flow)) {
            (None, _) => row(
                true,
                icon(IconName::Wallet),
                named(words::WALLET.0, wallet::CHOOSE),
                vec![
                    pair("onboarding-wallet-join", wallet::JOIN, PairFor::Join),
                    pair(
                        "onboarding-wallet-new",
                        wallet::NEW_ACCOUNT,
                        PairFor::NewAccount,
                    ),
                    cancel,
                ],
            )
            .into_any_element(),
            (Some(_), Some(open)) => {
                let copy = held(
                    button("onboarding-wallet-copy", "Copy link")
                        .on_click(cx.listener(|view, _, _, cx| view.copy_wallet_link(cx))),
                );
                v_flex()
                    .w_full()
                    .gap(px(design::GAP))
                    .child(open)
                    .child(
                        h_flex()
                            .justify_end()
                            .gap(px(design::GAP))
                            .child(copy)
                            .child(cancel),
                    )
                    .into_any_element()
            }
            // Signed by the phone: this Mac's account is being read.
            (Some(_), None) if matches!(flow.status, WalletStatus::Done(_)) => {
                row(true, turning(), named(words::WALLET.0, SIGNING_IN), vec![]).into_any_element()
            }
            (Some(_), None) => row(
                true,
                turning(),
                named(words::WALLET.0, STARTING),
                vec![cancel],
            )
            .into_any_element(),
        };
        card()
            .id("onboarding-waiting")
            .test_support()
            .child(body)
            .into_any_element()
    }

    /// The card, as things stand: a wallet being connected, signed in, an
    /// email being typed, or the ways on.
    fn sign_in_card(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(flow) = &self.wallet {
            return self.wallet_card(flow, cx);
        }
        if let Some(account) = &self.signed_in {
            // Once the next step is over this one, the row is drawn there.
            if !self.sign_in_live() {
                return div().into_any_element();
            }
            return account_row(account, cx);
        }
        if let Some(asks) = self.only_here_card(cx) {
            return asks;
        }
        match &self.email {
            Some(entry) if entry.flow.sent.is_some() => self.code_body(entry, cx),
            Some(entry) => div()
                .flex()
                .flex_col()
                .gap(px(design::GAP))
                // Once a later step is over this one the field goes: it
                // is out of sight, and the kit's field is always a Tab stop.
                .when(self.sign_in_live(), |this| {
                    this.child(self.address_field(entry))
                })
                .child(self.ways(cx))
                .into_any_element(),
            None => self.ways(cx),
        }
    }

    /// The heading and the lead, as things stand.
    fn sign_in_says(&self) -> (&'static str, String) {
        if let Some(account) = &self.signed_in {
            let (heading, lead) = words::signed_in_says(account, self.made);
            return (heading, lead.to_owned());
        }
        if let Some(entry) = self
            .email
            .as_ref()
            .filter(|entry| entry.flow.sent.is_some())
        {
            return (words::CODE_TITLE, self.code_lead(entry));
        }
        let lead = match (self.accounts.available(), self.restored) {
            (false, _) if !self.accounts.known() => words::ENGINE_WAITS_LEAD,
            (true, false) => words::LEAD,
            (true, true) if self.accounts.offers_wallet() => words::RESTORED_LEAD,
            (true, true) => words::RESTORED_EMAIL_LEAD,
            (false, false) => words::LOCAL_LEAD,
            (false, true) => words::RESTORED_LOCAL_LEAD,
        };
        (words::TITLE, lead.to_owned())
    }

    /// The footer's button forward: "Continue with email" while an email
    /// can be typed, "Continue" once signed in.
    fn forward(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.signed_in.is_some() {
            let go = Self::footer_button("onboarding-carry-on", "Continue")
                .primary()
                .tab_stop(self.sign_in_live())
                .when(self.sign_in_live(), |button| {
                    button.track_focus(&self.start)
                })
                .child(icon(IconName::ArrowRight))
                .on_click(cx.listener(|view, _, _, cx| view.carry_on(cx)));
            return Some(held(go));
        }
        let typing = self
            .email
            .as_ref()
            .is_some_and(|entry| entry.flow.sent.is_none());
        let shown = typing && self.accounts.available() && self.wallet.is_none();
        shown.then(|| {
            held(
                Self::footer_button("onboarding-email-continue", words::SEND)
                    .primary()
                    .tab_stop(self.sign_in_live())
                    .disabled(!self.may_send(cx))
                    .on_click(
                        cx.listener(|view, _, window, cx| view.continue_with_email(window, cx)),
                    ),
            )
        })
    }

    /// The panel, which slides over the last one from the right.
    pub(super) fn sign_in_panel(&self, p: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let live = self.sign_in_live();
        let slid = motion::ease(motion::ARRIVE, motion::progress(p, 0., at::SLIDE));
        let (left, top, wide) = design::CONTENT;
        let (heading, heading_line) = shared::HEADING;
        let (sub, sub_line) = shared::SUBHEADING;
        let away = page::WIDTH - shared::SIDEBAR + 8.;
        let (id, note) = if self.accounts.available() {
            ("onboarding-sign-in-note", Alert::new("note", words::NOTE))
        } else if !self.accounts.known() {
            ("onboarding-engine-waits", Alert::new("note", NO_ANSWER))
        } else {
            let note = Alert::new("note", words::STAY_FOR_NOW).title(NO_SIGN_IN);
            ("onboarding-no-sign-in", note)
        };
        let under = div()
            .id(id)
            .test_support()
            .child(note.icon(IconName::Laptop));
        let (title, lead) = self.sign_in_says();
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
                                    .child(title),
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
                    .children(self.trouble_line())
                    .children(self.forward(cx)),
            )
    }
}
