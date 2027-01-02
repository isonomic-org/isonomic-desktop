// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Connect a wallet" in Account: a phone wallet paired by its QR code
//! (`wallet_pairing`). The person first says whether the wallet already
//! has an Isonomic Account; the pairing is then begun for that, and
//! followed to its end. Letting it go cancels it at once.

use std::sync::Arc;

use ui::{ClipboardItem, Context};

use super::account_port::WalletStatus;
use super::wallet_pairing::{follow, PairFor, Seen, WalletFlow};
use super::Settings;

impl Settings {
    /// "Connect a wallet": first, whether the wallet has an account. Tried
    /// again, that is known: the pairing begins at once.
    pub fn start_wallet(&mut self, cx: &mut Context<Self>) {
        if !self.account.sign_in || !self.account.by_wallet {
            return;
        }
        let again = self.account.wallet.as_ref().and_then(|flow| flow.purpose);
        self.forget_wallet(cx);
        self.account.wallet = Some(WalletFlow::default());
        cx.notify();
        if let Some(purpose) = again {
            self.pair_wallet(purpose, cx);
        }
    }

    /// Pair a wallet for `purpose`: a new account at its address, or
    /// this computer joining the account it has. Also "Try again".
    pub fn pair_wallet(&mut self, purpose: PairFor, cx: &mut Context<Self>) {
        if self.account.wallet.is_none() {
            return;
        }
        self.forget_wallet(cx);
        self.account.wallet = Some(WalletFlow::for_purpose(purpose));
        cx.notify();
        let ask = self.wallet_ask;
        let port = Arc::clone(&self.account_port);
        let wanted = move |view: &Self| view.wallet_ask == ask && view.account.wallet.is_some();
        follow(port, purpose, cx, wanted, |view: &mut Self, seen, cx| {
            let done = matches!(&seen, Seen::Now(Ok(WalletStatus::Done(_))));
            if let Some(flow) = view.account.wallet.as_mut() {
                flow.seen(seen);
            }
            if done {
                view.load_account(cx);
            }
            cx.notify();
        });
    }

    pub fn close_wallet(&mut self, cx: &mut Context<Self>) {
        self.forget_wallet(cx);
        cx.notify();
    }

    /// "Copy link", for a wallet on this computer: the link as given.
    pub fn copy_wallet_link(&mut self, cx: &mut Context<Self>) {
        let flow = self.account.wallet.as_ref();
        if let Some(pairing) = flow.and_then(WalletFlow::open) {
            cx.write_to_clipboard(ClipboardItem::new_string(pairing.uri.clone()));
        }
    }

    /// Stop following a wallet. A pairing still open is cancelled, so a
    /// phone that signs later signs nothing in.
    pub(super) fn forget_wallet(&mut self, cx: &mut Context<Self>) {
        self.wallet_ask += 1;
        let Some(flow) = self.account.wallet.take() else {
            return;
        };
        if let Some(pairing) = flow.open() {
            self.cancel_wallet(pairing.id.clone(), cx);
        }
    }

    /// Cancel pairing `id`, then read the account: a wallet that was
    /// connected just before still shows on the page.
    fn cancel_wallet(&mut self, id: String, cx: &mut Context<Self>) {
        let cancelled = self.account_port.wallet_cancel(id);
        cx.spawn(async move |view, cx| {
            if let Err(why) = cancelled.await {
                reports::log::line(&format!("settings: wallet not cancelled: {why}"));
            }
            let _ = view.update(cx, |view, cx| view.load_account(cx));
        })
        .detach();
    }
}
