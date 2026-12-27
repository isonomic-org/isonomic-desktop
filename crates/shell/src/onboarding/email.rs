// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Email on the fourth screen, inside this window: the address, which is
//! there from the start, then "Enter the code" with the six digits sent to
//! it. They are the calls Settings, Account makes. A right code signs this
//! computer in and the next step comes on; a refusal is said as the engine
//! says it, and the address and the code can be tried again. Nothing typed
//! here is logged.
//!
//! An answer that comes after "Previous step" or "Use another email"
//! belongs to what was left behind and changes nothing on screen. A code
//! being checked can't be left behind: it may sign this computer in.

use std::time::Instant;

use ui::component::button::{Button, ButtonVariants as _};
use ui::component::input::{Input, InputEvent, InputState};
use ui::component::Disableable as _;
use ui::extra::labelled_field::LabelledField;
use ui::extra::verification_code_field::{CodeEvent, VerificationCodeField};
use ui::onboarding::sign_in as design;
use ui::{
    div, px, AnyElement, AppContext as _, ClickEvent, Context, Entity, Focusable as _,
    InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
};

use super::calls::in_time;
use super::flow_bodies::held;
use super::steps::sign_in as words;
use super::Onboarding;
use crate::lifecycle::ASK_AGAIN;
use crate::settings::account_port::{no_mail, SignInWith};
use crate::settings::data_account::{well_formed, EmailFlow};

/// How many digits a code has.
const DIGITS: usize = 6;

/// The two fields, and where signing in with them stands.
pub(super) struct Entry {
    address: Entity<InputState>,
    code: Entity<VerificationCodeField>,
    pub(super) flow: EmailFlow,
    /// What is busy is sending another code, not checking one.
    resending: bool,
    /// The cursor goes back to the address at the next frame.
    refocus: bool,
}

impl Onboarding {
    /// The field for the address, as the screen comes on.
    pub(super) fn open_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.email.is_some() {
            return;
        }
        let address = cx.new(|cx| InputState::new(window, cx).placeholder(words::ADDRESS.1));
        cx.subscribe_in(
            &address,
            window,
            |view, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.continue_with_email(window, cx);
                }
                // A new address has no complaint yet.
                let unsent = view
                    .email
                    .as_mut()
                    .filter(|entry| entry.flow.sent.is_none());
                if let Some(entry) = unsent.filter(|_| matches!(event, InputEvent::Change)) {
                    if entry.address.read(cx).value().trim() != entry.flow.email {
                        entry.flow.error = None;
                    }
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
            // Another code still waits its turn when the screen was left
            // and came on again.
            flow: EmailFlow {
                last_sent: self.code_sent,
                ..EmailFlow::default()
            },
            resending: false,
            refocus: false,
        });
        self.count_down(cx);
        cx.notify();
    }

    /// "Continue with email", or Enter in the field: send a code to the
    /// address, once "Only this device" is known to be off. After a code
    /// was checked and the account couldn't be read, look again.
    pub fn continue_with_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.unread {
            return self.read_account(None, cx);
        }
        let Some(entry) = self
            .email
            .as_mut()
            .filter(|entry| entry.flow.sent.is_none())
        else {
            return;
        };
        let typed = entry.address.read(cx).value();
        if !well_formed(&typed) {
            entry.flow.email = typed.trim().to_owned();
            entry.flow.error = Some(words::ADDRESS.2.to_owned());
            cx.notify();
            return;
        }
        self.ask_to_sign_in(SignInWith::Email, window, cx);
    }

    /// Why the last code could not be sent, while it is said: under the
    /// address, or under the boxes for another code.
    pub fn email_said(&self) -> Option<&str> {
        self.email.as_ref()?.flow.error.as_deref()
    }

    /// Is an email under way: a code being sent, or one sent?
    pub(super) fn emailing(&self) -> bool {
        self.email
            .as_ref()
            .is_some_and(|entry| entry.flow.busy || entry.flow.sent.is_some())
    }

    /// Six empty boxes for a code, which is checked once they are full.
    fn code_field(window: &mut Window, cx: &mut Context<Self>) -> Entity<VerificationCodeField> {
        let code = cx.new(|cx| VerificationCodeField::new(DIGITS, cx));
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

    /// Back to the address, which stays typed: the ways on are offered
    /// again.
    pub(super) fn close_email(&mut self, cx: &mut Context<Self>) {
        self.forget_only_here(cx);
        self.email_ask += 1;
        if let Some(entry) = &mut self.email {
            entry.flow.busy = false;
            entry.flow.sent = None;
            entry.flow.error = None;
            entry.resending = false;
            entry.refocus = true;
            cx.notify();
        }
    }

    /// Put the cursor back in the address, where it was asked for.
    pub(super) fn refocus_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.email.as_mut().filter(|entry| entry.refocus) else {
            return;
        };
        entry.refocus = false;
        if entry.flow.sent.is_none() {
            window.focus(&entry.address.focus_handle(cx), cx);
        }
    }

    /// "Use another email": back to the address, with the cursor in it.
    fn another_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.checking_code() {
            return;
        }
        self.close_email(cx);
        self.refocus_email(window, cx);
        self.count_down(cx);
    }

    /// Send a code to the address typed, once "Only this device" is off,
    /// and "Resend code" once it may.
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
                    Err(why) => {
                        // Said under the address, or under the boxes when
                        // another code could not be sent.
                        if entry.flow.sent.is_some() {
                            let said = why.clone().into();
                            entry
                                .code
                                .update(cx, |code, cx| code.set_error(Some(said), cx));
                        } else {
                            // The address can be put right and tried again.
                            window.focus(&entry.address.focus_handle(cx), cx);
                        }
                        entry.flow.error = Some(why);
                    }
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
            view.made = checked.as_ref().ok().copied();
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

    /// The field for the address, and what is said under it: why it was
    /// refused, or how long until another code may be sent.
    pub(super) fn address_field(&self, entry: &Entry) -> AnyElement {
        let flow = &entry.flow;
        let wait = flow.resend_in(Instant::now());
        let hint = match () {
            _ if flow.busy => Some("Sending your code\u{2026}".to_owned()),
            _ if wait > 0 => Some(format!("You can send another code in {wait}\u{a0}s.")),
            _ => None,
        };
        let field = LabelledField::new("onboarding-email-field", words::ADDRESS.0)
            .input(Input::new(&entry.address))
            .error(flow.error.clone().map(Into::into));
        let field = match hint {
            Some(hint) => field.hint(hint),
            None => field,
        };
        div()
            .id("onboarding-email-address")
            .test_support()
            .max_w(px(design::ROW_WIDE))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(field)
            .into_any_element()
    }

    /// Can "Continue with email" be pressed?
    pub(super) fn may_send(&self, cx: &mut Context<Self>) -> bool {
        self.unread
            || self.email.as_ref().is_some_and(|entry| {
                let flow = &entry.flow;
                self.may_sign_in()
                    && flow.sent.is_none()
                    && !flow.busy
                    && flow.resend_in(Instant::now()) == 0
                    && well_formed(&entry.address.read(cx).value())
            })
    }

    /// "Enter the code": the six boxes, with their resend, and the way back
    /// to the address.
    pub(super) fn code_body(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let another = Button::new("onboarding-email-different")
            .label(words::ANOTHER_EMAIL)
            .ghost()
            .tab_stop(self.sign_in_live())
            .disabled(self.checking_code())
            .on_click(cx.listener(|view, click: &ClickEvent, window, cx| {
                // Drawn after Continue: the second press of a double-click
                // on it can land here, and isn't meant.
                if click.click_count() < 2 {
                    view.another_email(window, cx)
                }
            }));
        div()
            .id("onboarding-email-code")
            .test_support()
            .role(Role::Group)
            .aria_label(self.code_lead(entry))
            .flex()
            .flex_col()
            .items_start()
            .gap_4()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(entry.code.clone())
            .child(held(another))
            .into_any_element()
    }

    /// What "Enter the code" says it was sent to; in a test build, with no
    /// mail, the code itself.
    pub(super) fn code_lead(&self, entry: &Entry) -> String {
        let email = &entry.flow.email;
        match self.accounts.code_to_show(email) {
            Some(code) => no_mail(email, &code),
            None => words::code_sent_to(email),
        }
    }
}
