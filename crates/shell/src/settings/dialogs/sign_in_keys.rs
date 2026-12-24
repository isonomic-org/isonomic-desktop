// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The keys of Account's sign-in dialogs: where the focus goes at
//! each step, and what Enter does outside the buttons.

use std::time::Instant;

use ui::{App, FocusHandle, Focusable as _, WeakEntity};

use super::super::account_port::WalletStatus;
use super::super::data::Loaded;
use super::super::data_account::{well_formed, AccountData};
use super::super::Settings;
use super::account::Which;
use super::sign_in::Parts;
use crate::dialog_keys::Enter;

impl Parts {
    /// The step the dialog `which` is at, and where the focus goes when it
    /// gets there: the field to type in, or Cancel before signing out.
    pub fn step(
        &self,
        which: &Which,
        data: &AccountData,
        cx: &App,
    ) -> (&'static str, Option<FocusHandle>) {
        if let Some(only) = &data.only_here {
            return (if only.asks() { "only-here" } else { "reading" }, None);
        }
        match which {
            Which::Email => match &data.email {
                None => ("closed", None),
                Some(flow) if flow.done.is_some() => ("done", None),
                Some(flow) if flow.sent.is_some() => ("code", Some(self.code.focus_handle(cx))),
                Some(_) => ("email", Some(self.email.focus_handle(cx))),
            },
            Which::Wallet => {
                let step = match data.wallet.as_ref().map(|flow| (&flow.page, &flow.status)) {
                    None => "closed",
                    Some((Loaded::Failed(_), _)) => "failed",
                    Some((Loaded::Ready(_), WalletStatus::Waiting)) => "waiting",
                    Some((Loaded::Ready(_), WalletStatus::Declined | WalletStatus::NoAnswer)) => {
                        "unanswered"
                    }
                    Some((Loaded::Ready(_), _)) => "over",
                    Some(_) => "starting",
                };
                (step, None)
            }
            Which::SignOut if data.sign_out.is_some() => ("ask", Some(self.cancel.clone())),
            Which::SignOut => ("result", None),
            _ if self.confirmed.lock().unwrap().is_some() => ("result", None),
            _ => (
                "ask",
                self.typed.as_ref().map(|typed| typed.focus_handle(cx)),
            ),
        }
    }

    /// What Enter does in the dialog `which`, outside its buttons.
    pub fn enter(
        &self,
        which: &Which,
        view: &WeakEntity<Settings>,
        data: &AccountData,
        cx: &App,
    ) -> Enter {
        // Agreeing, or not, needs its button.
        if data.only_here.as_ref().is_some_and(|only| only.asks()) {
            return Enter::Stays;
        }
        let under_way = match which {
            Which::Email => match &data.email {
                Some(flow) if flow.done.is_none() => {
                    let ready = flow.sent.is_none()
                        && !flow.busy
                        && flow.resend_in(Instant::now()) == 0
                        && well_formed(&self.email.read(cx).value());
                    if ready {
                        let (email, view) = (self.email.clone(), view.clone());
                        return Enter::does(move |_, cx| {
                            let typed = email.read(cx).value().to_string();
                            let _ = view.update(cx, |v, cx| v.send_code(&typed, cx));
                        });
                    }
                    true
                }
                _ => false,
            },
            Which::Wallet => data.wallet.as_ref().is_some_and(|flow| {
                !matches!(
                    flow.status,
                    WalletStatus::Done(_) | WalletStatus::Refused(_)
                )
            }),
            Which::SignOut => data.sign_out.is_some(),
            _ => self.confirmed.lock().unwrap().is_none(),
        };
        if under_way {
            Enter::Stays
        } else {
            Enter::Closes
        }
    }
}
