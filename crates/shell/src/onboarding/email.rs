// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Continue with email" on the fourth screen, inside this window: the
//! address, then the six digits sent to it. They are the fields Settings,
//! Account has, over the same calls. A right code signs this Mac in and the
//! next step comes on; a refusal is said as the engine says it, and the
//! address and the code can be tried again. Nothing typed here is logged.
//!
//! An answer that comes after Cancel, "Previous step" or "Use a different
//! email" belongs to what was left behind and changes nothing on screen. A
//! code being checked can't be left behind: it may sign this Mac in.

use std::time::Instant;

use ui::assets::IconName;
use ui::component::input::{Input, InputEvent, InputState};
use ui::component::Disableable as _;
use ui::extra::verification_code_field::{CodeEvent, VerificationCodeField};
use ui::onboarding::sign_in as design;
use ui::{
    div, px, AnyElement, AppContext as _, ClickEvent, Context, Entity, Focusable as _,
    InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
};

use super::calls::in_time;
use super::flow_bodies::{card, held, outlined};
use super::sign_in_view::{mark, row};
use super::steps::sign_in as words;
use super::Onboarding;
use crate::lifecycle::ASK_AGAIN;
use crate::settings::account_port::no_mail;
use crate::settings::data_account::{well_formed, EmailFlow};

/// How many digits a code has.
const DIGITS: usize = 6;

/// The two fields, and where signing in with them stands.
pub(super) struct Entry {
    address: Entity<InputState>,
    code: Entity<VerificationCodeField>,
    flow: EmailFlow,
    /// What is busy is sending another code, not checking one.
    resending: bool,
}

impl Onboarding {
    /// "Continue with email": show the field for the address.
    pub fn start_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_sign_in() || self.email.is_some() {
            return;
        }
        self.trouble = None;
        if self.unread {
            return self.read_account(None, cx);
        }
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("name@example.com"));
        cx.subscribe_in(
            &address,
            window,
            |view, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.send_code(window, cx);
                }
                cx.notify();
            },
        )
        .detach();
        let code = Self::code_field(window, cx);
        window.focus(&address.focus_handle(cx), cx);
        self.email = Some(Entry {
            address,
            code,
            // Another code still waits its turn when the field was closed
            // and opened again.
            flow: EmailFlow {
                last_sent: self.code_sent,
                ..EmailFlow::default()
            },
            resending: false,
        });
        self.email_ask += 1;
        self.count_down(cx);
        cx.notify();
    }

    /// Six empty boxes for a code, which is checked once they are full.
    fn code_field(window: &mut Window, cx: &mut Context<Self>) -> Entity<VerificationCodeField> {
        let code = cx
            .new(|cx| VerificationCodeField::new(DIGITS, cx).groups(vec![DIGITS / 2, DIGITS / 2]));
        cx.subscribe_in(
            &code,
            window,
            |view, _, event: &CodeEvent, window, cx| match event {
                CodeEvent::Complete(code) => view.check_code(code.clone(), cx),
                CodeEvent::Resend => view.send_code(window, cx),
            },
        )
        .detach();
        code
    }

    /// Leave the email: the ways on are offered again.
    pub(super) fn close_email(&mut self, cx: &mut Context<Self>) {
        self.forget_only_here(cx);
        self.email_ask += 1;
        if self.email.take().is_some() {
            cx.notify();
        }
    }

    /// "Cancel".
    pub fn cancel_email(&mut self, cx: &mut Context<Self>) {
        if !self.checking_code() {
            self.close_email(cx);
        }
    }

    /// "Use a different email": back to the address, which stays typed.
    fn different_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.checking_code() {
            return;
        }
        self.email_ask += 1;
        // The digits typed for the address left behind go with their field.
        let code = Self::code_field(window, cx);
        if let Some(entry) = &mut self.email {
            entry.code = code;
            entry.flow.busy = false;
            entry.flow.sent = None;
            entry.flow.error = None;
            window.focus(&entry.address.focus_handle(cx), cx);
            cx.notify();
        }
        self.count_down(cx);
    }

    /// Send a code to the address typed: "Continue", Enter, and "Resend
    /// code" once it may.
    pub fn send_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = &mut self.email else {
            return;
        };
        let address = match entry.flow.sent {
            Some(_) => entry.flow.email.clone(),
            None => entry.address.read(cx).value().trim().to_owned(),
        };
        let flow = &mut entry.flow;
        if flow.busy || !well_formed(&address) || flow.resend_in(Instant::now()) > 0 {
            return;
        }
        flow.email.clone_from(&address);
        flow.busy = true;
        flow.error = None;
        entry.resending = flow.sent.is_some();
        let sending = in_time(self.accounts.email_begin(address), cx);
        let ask = self.email_ask;
        cx.spawn_in(window, async move |view, cx| {
            let sent = sending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                let now = Some(Instant::now());
                if sent.is_ok() {
                    view.code_sent = now;
                    if let Some(entry) = &mut view.email {
                        entry.flow.last_sent = now;
                    }
                    view.count_down(cx);
                }
                // Digits typed meanwhile were for the code before: a new field.
                let code = Self::code_field(window, cx);
                let Some(entry) = view.email.as_mut().filter(|_| view.email_ask == ask) else {
                    return;
                };
                entry.flow.busy = false;
                entry.resending = false;
                if entry.flow.sent.is_some() || sent.is_ok() {
                    window.focus(&code.focus_handle(cx), cx);
                    entry.code = code;
                }
                match sent {
                    Ok(()) => entry.flow.sent = now,
                    Err(why) => entry.flow.error = Some(why),
                }
                view.count_down(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Tell the code's field how long until another may be sent, each
    /// second until it may.
    fn count_down(&mut self, cx: &mut Context<Self>) {
        self.email_tick = Some(cx.spawn(async move |view, cx| loop {
            let left = view.update(cx, |view, cx| {
                let entry = view.email.as_ref()?;
                let left = entry.flow.resend_in(Instant::now());
                entry
                    .code
                    .update(cx, |code, cx| code.set_resend_in(Some(left as u32), cx));
                cx.notify();
                Some(left)
            });
            if !matches!(left, Ok(Some(1..))) {
                return;
            }
            cx.background_executor().timer(ASK_AGAIN).await;
        }));
    }

    /// All six digits are in: check them, then read the account they
    /// signed this Mac in to.
    fn check_code(&mut self, code: String, cx: &mut Context<Self>) {
        let Some(entry) = self.email.as_mut() else {
            return;
        };
        if entry.flow.busy || entry.flow.sent.is_none() {
            return;
        }
        entry.flow.busy = true;
        entry.flow.error = None;
        let field = entry.code.clone();
        field.update(cx, |field, cx| field.set_checking(true, cx));
        let checking = self.accounts.email_verify(entry.flow.email.clone(), code);
        self.unread = true;
        self.ask(checking, cx, |view, checked, cx| {
            view.read_account(checked.err(), cx);
        });
        cx.notify();
    }

    /// A code was checked: read the account this Mac is signed in to, if it
    /// is, and go on. The account is asked even after a refusal, since an
    /// answer can be lost on its way. Until it is read, staying local is
    /// not offered: it might not be true.
    fn read_account(&mut self, refused: Option<String>, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.reading, true) {
            return;
        }
        self.ask(self.accounts.get(), cx, |view, read, cx| {
            view.reading = false;
            match read {
                Ok(Some(account)) => {
                    view.unread = false;
                    view.signed_in_as(account, true, cx);
                }
                Ok(None) => {
                    view.unread = false;
                    match (refused, &mut view.email) {
                        (Some(why), Some(entry)) => {
                            entry.flow.busy = false;
                            entry
                                .code
                                .update(cx, |code, cx| code.set_error(Some(why.into()), cx));
                        }
                        _ => {
                            view.close_email(cx);
                            view.troubled(words::NOT_FINISHED.to_owned());
                        }
                    }
                }
                Err(why) => {
                    view.close_email(cx);
                    view.troubled(format!("{} {why}", words::NOT_READ));
                }
            }
        });
        cx.notify();
    }

    /// As if the wait for another code were over, as a test wants it.
    pub fn skip_resend_wait(&mut self, cx: &mut Context<Self>) {
        self.code_sent = None;
        if let Some(entry) = &mut self.email {
            entry.flow.last_sent = None;
        }
        self.count_down(cx);
    }

    /// Is a code being checked? It can't be taken back, so nothing that
    /// leaves it behind can be pressed until it is answered.
    pub(super) fn checking_code(&self) -> bool {
        self.email
            .as_ref()
            .is_some_and(|entry| entry.flow.busy && entry.flow.sent.is_some() && !entry.resending)
    }

    /// The card while an email is being signed in with: the address, or
    /// the digits sent to it.
    pub(super) fn email_card(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let flow = &entry.flow;
        let cancel = held(
            outlined("onboarding-email-cancel", "Cancel", None)
                .tab_stop(self.sign_in_live())
                .disabled(self.checking_code())
                .on_click(cx.listener(|view, _, _, cx| view.cancel_email(cx))),
        );
        let field = div()
            .w_full()
            .pl(px(design::FIELD_IN))
            .pb(px(design::ROW_PAD))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let (id, about, field, first): (_, _, _, _) = if flow.sent.is_some() {
            let different = held(
                outlined("onboarding-email-different", "Use a different email", None)
                    .tab_stop(self.sign_in_live())
                    .disabled(self.checking_code())
                    .on_click(cx.listener(|view, click: &ClickEvent, window, cx| {
                        // Drawn where Continue was: the second press of a
                        // double-click on Continue lands here, and isn't meant.
                        if click.click_count() < 2 {
                            view.different_email(window, cx)
                        }
                    })),
            );
            let shown = self.accounts.code_to_show(&flow.email);
            let about = match &shown {
                Some(code) => no_mail(&flow.email, code),
                None => format!("We sent a six-digit code to {}.", flow.email),
            };
            (
                "onboarding-email-code",
                about,
                field.child(entry.code.clone()),
                different,
            )
        } else {
            let wait = flow.resend_in(Instant::now());
            let ok = well_formed(&entry.address.read(cx).value()) && !flow.busy && wait == 0;
            let next = held(
                outlined("onboarding-email-continue", "Continue", None)
                    .tab_stop(self.sign_in_live())
                    .disabled(!ok)
                    .on_click(cx.listener(|view, _, window, cx| view.send_code(window, cx))),
            );
            let about = if flow.busy {
                "Sending your code\u{2026}".to_owned()
            } else if wait > 0 {
                format!("You can send another code in {wait}\u{a0}s.")
            } else {
                words::EMAIL.1.to_owned()
            };
            let input = div()
                .max_w(px(design::ROW_WIDE))
                .child(Input::new(&entry.address));
            ("onboarding-email-address", about, field.child(input), next)
        };
        let said = flow.error.clone().map(|why| {
            div()
                .id("onboarding-email-error")
                .test_support()
                .pl(px(design::FIELD_IN))
                .pb(px(design::ROW_PAD))
                .text_color(design::wrong())
                .child(why)
        });
        card()
            .id(id)
            .role(Role::Group)
            .aria_label(about.clone())
            .test_support()
            .child(row(
                true,
                mark(IconName::Email),
                super::flow_bodies::named(words::WITH_EMAIL, about),
                vec![first, cancel],
            ))
            .child(field)
            .children(said)
            .into_any_element()
    }
}
