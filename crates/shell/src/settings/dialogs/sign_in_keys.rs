// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The keys of Account's sign-in dialogs: where each starts, and what
//! Enter does in it outside its buttons.

use std::time::Instant;

use ui::{App, FocusHandle, Focusable as _, WeakEntity, Window};

use super::super::account_port::WalletStatus;
use super::super::data_account::{well_formed, AccountData};
use super::super::Settings;
use super::account::Which;
use super::sign_in::Parts;
use crate::dialog_keys::Enter;

impl Parts {
    /// Where the dialog `which` starts.
    pub fn start(&self, which: &Which, cx: &App) -> Option<FocusHandle> {
        match which {
            Which::Email => Some(self.email.focus_handle(cx)),
            Which::SignOut => Some(self.cancel.clone()),
            Which::Close | Which::Remove(_) => {
                self.typed.as_ref().map(|typed| typed.focus_handle(cx))
            }
            _ => None,
        }
    }

    /// Once the code is sent, what is typed next goes to its field.
    pub fn follow(&self, data: &AccountData, window: &mut Window, cx: &mut App) {
        let sent = data.email.as_ref().is_some_and(|flow| flow.sent.is_some());
        if sent && self.email.focus_handle(cx).is_focused(window) {
            self.code.focus_handle(cx).focus(window, cx);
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
                !matches!(flow.status, WalletStatus::Done(_) | WalletStatus::Refused)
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
