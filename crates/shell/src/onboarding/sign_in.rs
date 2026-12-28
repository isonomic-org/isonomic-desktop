// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Onboarding's fourth screen, "Sign in to Isonomic", which follows the
//! signing: its panel slides over the last from the right, and the ID card
//! turns over as it comes out from under it into the sidebar.
//!
//! The ways on: continue with an email, in this window (`email`); connect a
//! phone wallet by its QR code, where that is offered (`wallet_pairing`);
//! or stay local. Staying local makes no account: this Mac's own
//! Isonomic ID is all there is, and signing in is offered again in
//! Settings.
//!
//! Its times are seconds since the signing ended, which is itself a time
//! on the third screen's clock, so every drawn frame is placed by one
//! clock.

use std::sync::Arc;
use std::time::Instant;

use device3d::{Camera, Framing, Model, ModelError, Transform};
use ui::onboarding::sign_in::{self as design, at};
use ui::onboarding::terms;
use ui::{motion, AppContext as _, ClipboardItem, Context, RenderImage};

use super::rewind::Land;
use super::stage::{self, Display, Drawn};
use super::steps::sign_in as words;
use super::{Onboarding, FRAME};
use crate::settings::account_port::{AccountInfo, WalletStatus};
use crate::settings::data::Loaded;
use crate::settings::dialogs::wallet;
use crate::settings::wallet_pairing::{follow, PairFor, WalletFlow};

static CARD: &[u8] = include_bytes!("../../../../assets/onboarding/id-card-black.glb");

pub struct IdCard {
    model: Model,
    camera: Camera,
}

impl IdCard {
    /// Read the model. Slow enough to keep off the foreground thread.
    pub fn load() -> Result<IdCard, ModelError> {
        let model = Model::read(CARD)?;
        // Seen from above, as it lies.
        let camera = Camera::front(
            &model,
            terms::CLIPBOARD_ELEVATION,
            Framing {
                fill: 1.,
                lift: 0.,
                aspect: 1.,
            },
        );
        Ok(IdCard { model, camera })
    }

    /// The card with `turn` degrees still to make: it turns over about the
    /// line up the page.
    pub fn draw(&self, turn: f32, scale: f32) -> Arc<RenderImage> {
        let side = design::CARD_WIDE * design::CARD_CANVAS;
        stage::frame(
            (&self.model, &self.camera, &[]),
            Transform::turn_about(self.camera.up, turn.to_radians(), self.model.centre()),
            true,
            (side, side),
            design::CARD_WIDE,
            scale,
            Display::NONE,
        )
    }

    /// Draw every frame of its flight, ahead of it.
    pub fn warm(&self, scale: f32) {
        for p in stage::ticks(at::CARD_FLIES - 0.05, at::CARD_FLIES + at::FLIGHT + 0.05) {
            self.draw(flight(p).1, scale);
        }
    }
}

/// How far in the card is `p` seconds in (0 to 1), and the turn it has
/// left to make, in degrees.
pub fn flight(p: f32) -> (f32, f32) {
    let arrived = motion::ease(
        motion::CARRY,
        motion::progress(p, at::CARD_FLIES, at::FLIGHT),
    );
    (arrived, (1. - arrived) * 360. * design::TURNS)
}

impl Onboarding {
    /// Seconds since the fourth screen started, at `t` on the third
    /// screen's clock.
    pub fn sign_in_at(&self, t: f32) -> Option<f32> {
        self.sign_in_on.map(|started| t - started)
    }

    /// The phone wallet being connected, if one is.
    pub fn wallet(&self) -> Option<&WalletFlow> {
        self.wallet.as_ref()
    }

    /// The account signed in to, once there is one.
    pub fn signed_in(&self) -> Option<&AccountInfo> {
        self.signed_in.as_ref()
    }

    /// Is the fourth screen up, with none of the later steps over it?
    fn choosing(&self) -> bool {
        self.sign_in_on.is_some() && self.flow.is_none() && self.rewinding().is_none()
    }

    /// Can a way to sign in be started now?
    pub(super) fn may_sign_in(&self) -> bool {
        let busy = self.wallet.is_some()
            || self.only_here.is_some()
            || self.staying
            || self.signed_in.is_some();
        self.choosing() && !busy && !self.reading && self.accounts.available()
    }

    /// "Connect wallet", once "Only this device" is off: first, whether the
    /// wallet already has an account.
    pub fn start_wallet(&mut self, cx: &mut Context<Self>) {
        if !self.may_sign_in() || !self.accounts.offers_wallet() || self.emailing() {
            return;
        }
        self.wallet = Some(WalletFlow::default());
        self.sign_in_ask += 1;
        self.trouble = None;
        cx.notify();
    }

    /// Pair a phone wallet for `purpose`, and go on once this Mac is in.
    pub fn pair_wallet(&mut self, purpose: PairFor, cx: &mut Context<Self>) {
        if self
            .wallet
            .as_ref()
            .is_none_or(|flow| flow.purpose.is_some())
        {
            return;
        }
        self.wallet = Some(WalletFlow::for_purpose(purpose));
        self.sign_in_ask += 1;
        cx.notify();
        let ask = self.sign_in_ask;
        let accounts = Arc::clone(&self.accounts);
        let wanted = move |view: &Self| view.sign_in_ask == ask && view.wallet.is_some();
        follow(
            accounts,
            purpose,
            cx,
            wanted,
            move |view: &mut Self, seen, cx| {
                let going = view.wallet.as_mut().is_some_and(|flow| flow.seen(seen));
                cx.notify();
                if !going {
                    view.wallet_ended(ask, cx);
                }
            },
        );
    }

    /// The pairing ended: signed in, or why not.
    fn wallet_ended(&mut self, ask: u64, cx: &mut Context<Self>) {
        let Some(flow) = &self.wallet else {
            return;
        };
        let why = match (&flow.pairing, &flow.status) {
            (Loaded::Failed(why), _) => why.clone(),
            (_, WalletStatus::Done(_)) => {
                let got = self.accounts.get();
                cx.spawn(async move |view, cx| {
                    let got = got.await;
                    let _ = view.update(cx, |view, cx| match got {
                        Ok(Some(account)) => view.sign_in_done(ask, account, cx),
                        Ok(None) => view.sign_in_failed(ask, words::NOT_FINISHED.into(), cx),
                        // Signed in all the same: look again once the ways are back.
                        Err(why) => {
                            view.sign_in_failed(ask, why, cx);
                            view.find_account(cx);
                        }
                    });
                })
                .detach();
                return;
            }
            (_, WalletStatus::Declined) => wallet::DECLINED.into(),
            (_, WalletStatus::NoAnswer) => wallet::NO_ANSWER.into(),
            (_, WalletStatus::Refused(why)) => why.clone(),
            _ => return,
        };
        self.sign_in_failed(ask, why, cx);
    }

    /// "Copy link", for a wallet on this Mac.
    pub fn copy_wallet_link(&mut self, cx: &mut Context<Self>) {
        if let Some(pairing) = self.wallet.as_ref().and_then(WalletFlow::open) {
            cx.write_to_clipboard(ClipboardItem::new_string(pairing.uri.clone()));
        }
    }

    /// The engine says this Mac is signed in. That stands even when the
    /// person pressed Cancel a moment too late: the screen then says so.
    fn sign_in_done(&mut self, ask: u64, account: AccountInfo, cx: &mut Context<Self>) {
        // Not by an email code: nothing says a new account was made.
        self.made = None;
        self.signed_in_as(account, self.sign_in_ask == ask, cx);
    }

    /// This Mac is signed in to `account`: go on, if that is still what the
    /// person waits for.
    pub(super) fn signed_in_as(
        &mut self,
        account: AccountInfo,
        wanted: bool,
        cx: &mut Context<Self>,
    ) {
        self.signed_in = Some(account);
        self.copied = false;
        self.close_email(cx);
        if wanted {
            self.wallet = None;
            self.trouble = None;
            cx.activate(true);
            self.begin_steps(cx);
        } else {
            // Nor is another way still being waited for.
            self.cancel_sign_in(cx);
        }
        cx.notify();
    }

    fn sign_in_failed(&mut self, ask: u64, said: String, cx: &mut Context<Self>) {
        if self.sign_in_ask == ask && self.wallet.take().is_some() {
            self.troubled(said);
            cx.activate(true);
            cx.notify();
        }
    }

    /// "Cancel" while a wallet is being connected: a pairing still open is
    /// cancelled, so a phone that signs later signs nothing in; then the
    /// account is read again, in case the phone signed just before.
    pub fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.wallet.take() else {
            return;
        };
        self.sign_in_ask += 1;
        if let Some(pairing) = flow.open() {
            let cancelled = self.accounts.wallet_cancel(pairing.id.clone());
            cx.spawn(async move |view, cx| {
                if let Err(said) = cancelled.await {
                    reports::log::line(&format!("onboarding: wallet not cancelled: {said}"));
                }
                // The phone may have signed a moment before Cancel.
                let _ = view.update(cx, |view, cx| view.find_account(cx));
            })
            .detach();
        }
        cx.notify();
    }

    /// "Stay local": this Mac's own Isonomic ID, and no account.
    pub fn stay_local(&mut self, cx: &mut Context<Self>) {
        // A code being sent, or one sent, is left behind; one being
        // checked may sign this computer in, so it is waited for.
        let busy = self.wallet.is_some() || self.checking_code() || self.signed_in.is_some();
        if !self.choosing() || busy || self.unread {
            return;
        }
        if std::mem::replace(&mut self.staying, true) {
            return;
        }
        self.close_email(cx);
        self.trouble = None;
        cx.notify();
        self.ask(self.backend.create_account(), cx, |view, made, cx| {
            view.staying = false;
            match made {
                Ok(account) => {
                    view.account = Some(account);
                    view.begin_steps(cx);
                }
                Err(said) => view.troubled(said),
            }
        });
    }

    /// "Continue", once signed in and come back to this screen.
    pub fn carry_on(&mut self, cx: &mut Context<Self>) {
        if self.signed_in.is_some() {
            self.begin_steps(cx);
        }
    }

    /// This Mac may be signed in already, from an onboarding that was
    /// closed before its end: then the fourth screen says so.
    fn find_account(&mut self, cx: &mut Context<Self>) {
        if self.signed_in.is_some() {
            return;
        }
        let got = self.accounts.get();
        cx.spawn(async move |view, cx| {
            let got = got.await;
            // Which ways can be offered is known from here on.
            let _ = view.update(cx, |_, cx| cx.notify());
            if let Ok(Some(account)) = got {
                let _ = view.update(cx, |view, cx| {
                    let busy = view.wallet.is_some() || view.staying;
                    if view.choosing() && !busy && view.signed_in.is_none() {
                        view.signed_in = Some(account);
                        view.made = None;
                        view.close_email(cx);
                        view.trouble = None;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Bring the first of the later steps on.
    fn begin_steps(&mut self, cx: &mut Context<Self>) {
        if !self.choosing() {
            return;
        }
        if let Some(t) = self.terms_now() {
            self.start_flow(t, cx);
        }
    }

    /// The signing is over: bring the fourth screen on.
    pub(super) fn begin_sign_in(&mut self, cx: &mut Context<Self>) {
        let (Some(pressed), Some(started), None) = (self.terms, self.terms_now(), self.sign_in_on)
        else {
            return;
        };
        self.sign_in_on = Some(started);
        self.find_account(cx);
        cx.notify();
        cx.spawn(async move |view, cx| {
            let mut last = f32::MIN;
            let mut lead = 1. / 60.;
            loop {
                let Ok(Some((p, at_time, scale, card))) = view.update(cx, |view, _| {
                    let t = view.terms_now()?;
                    let p = view.sign_in_at(t)?;
                    (view.terms == Some(pressed)).then(|| (p, t, view.scale, view.card.clone()))
                }) else {
                    return;
                };
                let ends = at::CARD_FLIES + at::FLIGHT;
                let began = Instant::now();
                let shown = stage::snap(p + lead);
                let drawn_for = at_time + shown - p;
                let due = shown >= at::CARD_FLIES - 0.05 && last < ends;
                if let (true, Some(card)) = (due, card) {
                    let image = cx
                        .background_spawn(async move { card.draw(flight(shown).1, scale) })
                        .await;
                    last = shown;
                    lead = began.elapsed().as_secs_f32().clamp(1. / 60., 0.1);
                    let kept = view.update(cx, |view, cx| {
                        if view.sign_in_on.is_none() {
                            return;
                        }
                        let frame = Drawn {
                            image,
                            at: drawn_for,
                        };
                        stage::put(&mut view.card_frame, frame, cx);
                        cx.notify();
                    });
                    if kept.is_err() {
                        return;
                    }
                }
                if p >= ends {
                    return;
                }
                if let Some(spare) = FRAME.checked_sub(began.elapsed()) {
                    cx.background_executor().timer(spare).await;
                }
            }
        })
        .detach();
    }

    /// Jump to the end of the fourth screen's motion, as a test wants it.
    pub fn skip_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Some(started) = self.sign_in_on.as_mut() {
            *started -= at::END + 1.;
        }
        cx.notify();
    }

    /// "Previous step": from "Enter the code", back to the address.
    /// Otherwise the screen's coming on plays backward, the
    /// clipboard and the pen come back, the signing is undone, and the
    /// terms are as they were before they were accepted. A wallet still
    /// pairing is let go.
    pub fn previous_step(&mut self, cx: &mut Context<Self>) {
        let held = self.staying || self.checking_code() || self.turning_off();
        if held || self.flow.is_some() || self.rewinding().is_some() {
            return;
        }
        // From "Enter the code", back to the address.
        if self
            .email
            .as_ref()
            .is_some_and(|entry| entry.flow.sent.is_some())
        {
            return self.close_email(cx);
        }
        let (Some(started), Some(signed), Some(t)) =
            (self.sign_in_on, self.signed, self.terms_now())
        else {
            return;
        };
        self.close_email(cx);
        self.cancel_sign_in(cx);
        self.trouble = None;
        let from = t.min(started + at::END);
        let returned = signed + terms::signs::CLIPBOARD_LEAVES;
        self.rewind_to((from, returned, signed), Land::Terms, cx);
    }

    /// The terms are as they were before they were accepted.
    pub(super) fn unsign(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.terms_now() else {
            return;
        };
        self.sign_in_on = None;
        self.signed = None;
        if let Some(old) = self.card_frame.take() {
            cx.drop_image(old.image, None);
        }
        // The clipboard and the pen are drawn again where they rested.
        if let Some(props) = self.props.clone() {
            let scale = self.scale;
            cx.spawn(async move |view, cx| {
                let drawn = cx
                    .background_spawn(async move {
                        (props.clipboard(0., 0., scale), props.pen(0., scale))
                    })
                    .await;
                let _ = view.update(cx, |view, cx| {
                    if view.signed.is_some() || view.terms.is_none() {
                        return;
                    }
                    for (slot, image) in [(&mut view.clipboard, drawn.0), (&mut view.pen, drawn.1)]
                    {
                        stage::put(slot, Drawn { image, at: t }, cx);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_loads_and_draws_on_its_canvas() {
        let card = IdCard::load().unwrap();
        let side = design::CARD_WIDE * design::CARD_CANVAS;
        assert!((card.draw(0., 1.).size(0).width.0 as f32 - side).abs() <= 1.);
    }

    #[test]
    fn the_card_arrives_upright() {
        let (arrived, turn) = flight(at::CARD_FLIES);
        assert!(arrived < 1e-3 && (turn - 360.).abs() < 0.5);
        let (arrived, turn) = flight(at::CARD_FLIES + at::FLIGHT);
        assert!((arrived - 1.).abs() < 1e-3 && turn.abs() < 0.5);
    }
}
