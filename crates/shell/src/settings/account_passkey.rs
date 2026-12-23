// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adding a passkey to the account and removing one. Adding opens our web
//! page in the browser, where the system asks for a fingerprint or a face,
//! and waits for the engine to say that the person is done there. Like any
//! change to the account it is one at a time, and Cancel gives it up.

use std::sync::Arc;

use ui::{AppContext as _, Context};

use super::account_port::{WebPage, BAD_PAGE};
use super::Settings;

/// The account changes these are, by name.
pub const ADD: &str = "passkey.add";
pub const REMOVE: &str = "passkey.remove";

impl Settings {
    /// "Add a passkey": only to an account this computer is in.
    pub fn add_passkey(&mut self, cx: &mut Context<Self>) {
        if self.account.busy.is_some() || self.account.signed_in().is_none() {
            return;
        }
        self.account.busy = Some(ADD);
        self.account.passkey_said = None;
        self.account.passkey_page = None;
        self.account.passkey_ask += 1;
        let ask = self.account.passkey_ask;
        cx.notify();
        let port = Arc::clone(&self.account_port);
        let begun = port.passkey_begin();
        cx.spawn(async move |view, cx| {
            let page = match begun.await {
                Ok(page) if page.is_secure() => page,
                Ok(page) => {
                    cx.background_spawn(port.web_cancel(page.id)).detach();
                    let _ = view.update(cx, |view, cx| {
                        view.passkey_ended(ask, Err(BAD_PAGE.into()), cx)
                    });
                    return;
                }
                Err(why) => {
                    let _ = view.update(cx, |view, cx| view.passkey_ended(ask, Err(why), cx));
                    return;
                }
            };
            let wanted = view.update(cx, |view, cx| view.passkey_opens(ask, &page, cx));
            if !matches!(wanted, Ok(true)) {
                // Cancelled before the page was here.
                let _ = port.web_cancel(page.id).await;
                return;
            }
            let ended = port.passkey_finish(page.id.clone()).await.map(|_| ());
            if ended.is_err() {
                // The page may still be open: nothing done there counts now.
                cx.background_spawn(port.web_cancel(page.id)).detach();
            }
            let _ = view.update(cx, |view, cx| view.passkey_ended(ask, ended, cx));
        })
        .detach();
    }

    /// The page is here: open it, unless nobody waits for it any more.
    fn passkey_opens(&mut self, ask: u64, page: &WebPage, cx: &mut Context<Self>) -> bool {
        let wanted = self.account.passkey_ask == ask;
        if wanted {
            cx.open_url(&page.url);
            self.account.passkey_page = Some(page.clone());
            cx.notify();
        }
        wanted
    }

    /// The person is done on the page, or it could not be opened. One added
    /// a moment after Cancel is still there, so the account is read again.
    fn passkey_ended(&mut self, ask: u64, ended: Result<(), String>, cx: &mut Context<Self>) {
        let added = ended.is_ok();
        if self.account.passkey_ask == ask {
            self.account.busy = None;
            self.account.passkey_page = None;
            self.account.passkey_said = ended.err();
            cx.activate(true);
            cx.notify();
        }
        if added {
            self.load_account(cx);
        }
    }

    /// "Open the page again": the browser's tab was closed, say.
    pub fn open_passkey_page(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &self.account.passkey_page {
            cx.open_url(&page.url);
        }
    }

    /// "Cancel" while the page is open: the engine forgets it.
    pub fn cancel_passkey(&mut self, cx: &mut Context<Self>) {
        if self.account.busy != Some(ADD) {
            return;
        }
        self.account.busy = None;
        self.account.passkey_ask += 1;
        if let Some(page) = self.account.passkey_page.take() {
            let cancelled = self.account_port.web_cancel(page.id);
            cx.spawn(async move |_, _| {
                if let Err(why) = cancelled.await {
                    reports::log::line(&format!("settings: passkey page not cancelled: {why}"));
                }
            })
            .detach();
        }
        cx.notify();
    }

    /// Remove a passkey, once asked. Whether it went to the port.
    pub fn remove_passkey(&mut self, id: String, cx: &mut Context<Self>) -> bool {
        if self.account.busy.is_some() {
            return false;
        }
        self.account.passkey_said = None;
        let call = self.account_port.passkey_remove(id);
        self.account_action(REMOVE, call, cx)
    }
}
