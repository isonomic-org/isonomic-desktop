// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The account's own email: "Add an email" on an account that has none,
//! as a wallet's, and "Change" on a wallet account's. Both take the same
//! email and code steps as signing in with one. Adding goes through the
//! port's `email_add_*`; changing through `email_change_*`, with a code to
//! the new address and then one to the address the account has.

use ui::Context;

use super::account_port::EmailSignedIn;
use super::data_account::{EmailFlow, EmailFor};
use super::engine::Answer;
use super::Settings;

impl Settings {
    /// "Add an email", where the engine serves it.
    pub fn start_adding_email(&mut self, cx: &mut Context<Self>) {
        if self.account_port.serves().add_email {
            self.start_email_flow(EmailFor::Add, cx);
        }
    }

    /// "Change" beside a wallet account's email, where the engine serves it.
    pub fn start_changing_email(&mut self, cx: &mut Context<Self>) {
        if self.account_port.serves().change_email {
            self.start_email_flow(EmailFor::Change, cx);
        }
    }

    fn start_email_flow(&mut self, purpose: EmailFor, cx: &mut Context<Self>) {
        self.account.flow_ask += 1;
        self.account.email = Some(EmailFlow {
            purpose,
            last_sent: self.account.code_sent,
            ..EmailFlow::default()
        });
        self.tick_resend(cx);
        cx.notify();
    }

    fn email_purpose(&self) -> EmailFor {
        self.account
            .email
            .as_ref()
            .map_or(EmailFor::SignIn, |flow| flow.purpose)
    }

    /// Send the code: to sign in, to add the email, or to change to it.
    pub(super) fn code_sent_by(&self, email: String) -> Answer<()> {
        match self.email_purpose() {
            EmailFor::SignIn => self.account_port.email_begin(email),
            EmailFor::Add => self.account_port.email_add_begin(email),
            EmailFor::Change => self.account_port.email_change_begin(email),
        }
    }

    /// Changing, and the code just typed was the new address's: keep it and
    /// ask for the one sent to the address the account has. Whether it was.
    pub(super) fn kept_new_code(&mut self, code: &str, cx: &mut Context<Self>) -> bool {
        let Some(flow) = &mut self.account.email else {
            return false;
        };
        if flow.purpose != EmailFor::Change || flow.new_code.is_some() {
            return false;
        }
        flow.new_code = Some(code.to_owned());
        flow.code_error = None;
        cx.notify();
        true
    }

    /// Check the code sent to the flow's address (changing: and the one
    /// sent to the account's address).
    pub(super) fn code_checked_by(&self, code: String) -> Answer<EmailSignedIn> {
        let Some(flow) = &self.account.email else {
            return self.account_port.email_verify(String::new(), code);
        };
        let email = flow.email.clone();
        let done = |answer: Answer<()>, done| -> Answer<EmailSignedIn> {
            Box::pin(async move { answer.await.map(|()| done) })
        };
        match (flow.purpose, flow.new_code.clone()) {
            (EmailFor::Add, _) => done(
                self.account_port.email_add_finish(email, code),
                EmailSignedIn::Added,
            ),
            (EmailFor::Change, Some(new_code)) => done(
                self.account_port.email_change_finish(email, new_code, code),
                EmailSignedIn::Changed,
            ),
            _ => self.account_port.email_verify(email, code),
        }
    }
}
