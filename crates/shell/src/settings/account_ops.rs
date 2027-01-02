// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Account and Devices & sync ask of the view: this computer's
//! identity and hardware from the engine, the account from the account
//! port.

use std::sync::Arc;

use futures::StreamExt as _;
use ui::Context;

use super::account_port::{AccountPort, EmailSignedIn, SIGN_OUT_PENDING};
use super::data::Loaded;
use super::data_account::EmailFor;
use super::Settings;

impl Settings {
    /// Answer account questions through `port`: the scripted one in tests.
    pub fn set_account_port(&mut self, port: Arc<dyn AccountPort>, cx: &mut Context<Self>) {
        self.take_port(port, cx);
        self.load_account(cx);
    }

    /// Ask `port` from now on, and read the account again when it says
    /// that something changed while a page shows it.
    pub(super) fn take_port(&mut self, port: Arc<dyn AccountPort>, cx: &mut Context<Self>) {
        let mut changes = port.changes();
        self.account_port = port;
        self.read_offers();
        self.account_changes = Some(cx.spawn(async move |view, cx| {
            while changes.next().await.is_some() {
                let read = view.update(cx, |view, cx| {
                    if view.account.asked {
                        view.load_account(cx);
                    }
                    if view.models.asked {
                        view.read_only_here(cx);
                    }
                });
                if read.is_err() {
                    return;
                }
            }
        }));
    }

    /// Which ways to sign in can be offered, as far as the port knows.
    fn read_offers(&mut self) {
        let pending = self.account_port.sign_out_pending();
        self.account.sign_out_pending = pending;
        if pending {
            self.account.account = Loaded::Failed(SIGN_OUT_PENDING.to_owned());
            self.account.computers = Loaded::Failed(SIGN_OUT_PENDING.to_owned());
        }
        self.account.sign_in = !pending && self.account_port.available();
        self.account.sign_in_unknown = !self.account_port.known();
        self.account.by_wallet = !pending && self.account_port.offers_wallet();
        self.account.serves = self.account_port.serves();
    }

    /// Draw what this version leaves out: the rows for a later version
    /// and removing another computer. The parts are kept working for a
    /// later version, and only their tests ask for them, the check build
    /// through `ISONOMIC_SETTINGS_LEFT_OUT`.
    pub fn show_left_out(&mut self, cx: &mut Context<Self>) {
        self.left_out = true;
        cx.notify();
    }

    /// The window, drawing what this version leaves out from the start
    /// ([`Self::show_left_out`]).
    pub fn showing_left_out(mut self) -> Self {
        self.left_out = true;
        self
    }

    /// What Account and Devices & sync show.
    pub fn account(&self) -> &super::data_account::AccountData {
        &self.account
    }

    /// Read this computer's identity and hardware, and the account it is
    /// in. Only the answers to the latest read are kept.
    pub fn load_account(&mut self, cx: &mut Context<Self>) {
        // The preceding action may already have locked the account.
        // Show that even if the new read waits for a reconnect.
        self.read_offers();
        self.account.asked = true;
        self.account.ask += 1;
        let ask = self.account.ask;
        let port = Arc::clone(&self.account_port);
        let (got, devices) = (port.get(), port.devices());
        cx.spawn(async move |view, cx| {
            let got = got.await;
            let devices = if port.sign_out_pending() {
                Err(SIGN_OUT_PENDING.to_owned())
            } else {
                devices.await
            };
            let _ = view.update(cx, |view, cx| {
                if view.account.ask == ask {
                    view.read_offers();
                    if !view.account.sign_out_pending {
                        view.account.account = Loaded::from(got);
                        view.settle_email();
                        view.account.computers = Loaded::from(devices);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        let Some(engine) = self.engine.clone().filter(|_| !self.offline()) else {
            return;
        };
        let (identity, profile) = (engine.identity(), engine.profile());
        cx.spawn(async move |view, cx| {
            let (identity, profile) = (identity.await, profile.await);
            let _ = view.update(cx, |view, cx| {
                if view.account.ask == ask {
                    view.account.identity = Loaded::from(identity);
                    view.account.profile = Loaded::from(profile);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A code whose check seemed to fail signed this computer in after
    /// all: the dialog that still shows the failure says so.
    fn settle_email(&mut self) {
        let Some(account) = self.account.signed_in() else {
            return;
        };
        // Adding an email: done only once the account has one.
        let computers = account.computers;
        let Some(flow) = &self.account.email else {
            return;
        };
        let has_email = account.has_email(&flow.email);
        if let Some(flow) = &mut self.account.email {
            let done = match flow.purpose {
                EmailFor::SignIn => Some(EmailSignedIn::among(computers)),
                EmailFor::Add => has_email.then_some(EmailSignedIn::Added),
                EmailFor::Change => has_email.then_some(EmailSignedIn::Changed),
            };
            if done.is_some() && flow.code_error.take().is_some() {
                flow.done = done;
            }
        }
    }

    /// One of Account's dialogs went away: by its own Close or Cancel, or
    /// by Escape, its backdrop or its close button. Its flow ends with it,
    /// so a wallet stops being asked and a late answer finds nothing to
    /// land in.
    pub fn release_account_dialogs(&mut self, cx: &mut Context<Self>) {
        let account = &mut self.account;
        account.flow_ask += 1;
        account.only_here = None;
        account.email = None;
        account.sign_out = None;
        self.email_tick = None;
        self.forget_wallet(cx);
        cx.notify();
    }
}
