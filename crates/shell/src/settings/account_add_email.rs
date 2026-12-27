// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Add an email" on an account that has none, as a wallet's: the same
//! email and code steps as signing in with one, through the port's
//! `email_add_*`. Once added, the email brings the account to a new
//! computer too.

use ui::Context;

use super::account_port::EmailSignedIn;
use super::data_account::EmailFlow;
use super::engine::Answer;
use super::Settings;

impl Settings {
    /// "Add an email", where the engine serves it.
    pub fn start_adding_email(&mut self, cx: &mut Context<Self>) {
        if !self.account_port.serves().add_email {
            return;
        }
        self.account.flow_ask += 1;
        self.account.email = Some(EmailFlow {
            adding: true,
            last_sent: self.account.code_sent,
            ..EmailFlow::default()
        });
        self.tick_resend(cx);
        cx.notify();
    }

    fn adding_email(&self) -> bool {
        self.account.email.as_ref().is_some_and(|flow| flow.adding)
    }

    /// Send the code: to sign in, or to add the email.
    pub(super) fn code_sent_by(&self, email: String) -> Answer<()> {
        match self.adding_email() {
            true => self.account_port.email_add_begin(email),
            false => self.account_port.email_begin(email),
        }
    }

    /// Check the code sent to the flow's address.
    pub(super) fn code_checked_by(&self, code: String) -> Answer<EmailSignedIn> {
        let email = self
            .account
            .email
            .as_ref()
            .map(|flow| flow.email.clone())
            .unwrap_or_default();
        if !self.adding_email() {
            return self.account_port.email_verify(email, code);
        }
        let added = self.account_port.email_add_finish(email, code);
        Box::pin(async move { added.await.map(|()| EmailSignedIn::Added) })
    }
}
