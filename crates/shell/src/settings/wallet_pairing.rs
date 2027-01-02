// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connecting a phone wallet by its QR code, inside the window, as Settings
//! and onboarding both do it. The engine makes a pairing, the window draws
//! its link as a QR code beside this computer's name and key fingerprint,
//! and follows the pairing's states until it ends. The window never talks
//! to the phone, and no browser takes part.
//!
//! [`WalletFlow`] is what is shown; [`follow`] asks the engine, step by
//! step, and hands each answer to the view that started it.

use std::sync::Arc;

use ui::Context;

use super::account_port::{AccountPort, WalletStatus};
use super::data::Loaded;

/// How long to wait before asking again when the engine answered at once
/// with nothing new, so an engine that does not wait for the next step is
/// not asked in a busy loop.
const TICK: std::time::Duration = crate::lifecycle::ASK_AGAIN;

/// Said where the engine can't reach the service that carries the phone's
/// answers, or this version has none set up.
pub const NO_PHONE_WALLET: &str =
    "Connecting a phone wallet isn\u{2019}t available right now. Sign in with your email instead.";

/// What a pairing is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairFor {
    /// A new account at the wallet's address, with this computer in it.
    NewAccount,
    /// This computer joins the account the wallet already has.
    Join,
}

/// A pairing to show.
#[derive(Clone, PartialEq, Eq)]
pub struct Pairing {
    /// What the engine calls it.
    pub id: String,
    /// The link the phone scans, drawn and copied as given. It carries the
    /// key the phone's answers are sealed with, so it is never printed.
    pub uri: String,
    /// This computer's name and key fingerprint, which the phone's
    /// signature names.
    pub computer_name: String,
    pub fingerprint: String,
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pairing(..)")
    }
}

/// One state of a pairing, counted from 1.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PairingStep {
    pub step: u32,
    pub status: WalletStatus,
}

/// Connecting a phone wallet, as it stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WalletFlow {
    /// `None` until the person says whether the wallet has an account.
    pub purpose: Option<PairFor>,
    pub pairing: Loaded<Pairing>,
    pub status: WalletStatus,
}

impl WalletFlow {
    /// A flow about to begin a pairing for `purpose`.
    pub fn for_purpose(purpose: PairFor) -> Self {
        Self {
            purpose: Some(purpose),
            ..Self::default()
        }
    }

    /// The pairing still open: shown, and not ended. It is the one to
    /// cancel when the person lets it go.
    pub fn open(&self) -> Option<&Pairing> {
        self.pairing.ready().filter(|_| !self.status.ended())
    }

    /// Take in what the engine answered. Whether to keep following.
    pub fn seen(&mut self, seen: Seen) -> bool {
        match seen {
            Seen::Begun(begun) => {
                self.pairing = begun.into();
                self.pairing.ready().is_some()
            }
            Seen::Now(Ok(status)) => {
                self.status = status;
                !self.status.ended()
            }
            Seen::Now(Err(why)) => {
                self.pairing = Loaded::Failed(why);
                false
            }
        }
    }
}

/// An answer about a pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Begun(Result<Pairing, String>),
    Now(Result<WalletStatus, String>),
}

/// Begin a pairing for `purpose` and follow it to its end, handing each
/// answer to `seen` while `wanted` says the view still waits for it. A
/// pairing that comes once nobody wants it is cancelled here; one let go
/// later is cancelled by whoever let it go, at once, since a status call
/// may wait minutes for the phone.
pub fn follow<V: 'static>(
    port: Arc<dyn AccountPort>,
    purpose: PairFor,
    cx: &mut Context<V>,
    wanted: impl Fn(&V) -> bool + 'static,
    mut seen: impl FnMut(&mut V, Seen, &mut Context<V>) + 'static,
) {
    let begun = port.wallet_begin(purpose);
    cx.spawn(async move |view, cx| {
        let begun = begun.await;
        let id = begun.as_ref().ok().map(|pairing| pairing.id.clone());
        let kept = view.update(cx, |view, cx| {
            let kept = wanted(view);
            if kept {
                seen(view, Seen::Begun(begun), cx);
            }
            kept
        });
        let Some(id) = id else {
            return;
        };
        if !matches!(kept, Ok(true)) {
            let _ = port.wallet_cancel(id).await;
            return;
        }
        let mut after = None;
        loop {
            let answer = port.wallet_status(id.clone(), after).await;
            // Its status unread, the pairing is let go: no phone can sign
            // this computer in after the window said it failed.
            let lost = answer.is_err();
            let fresh = answer.as_ref().map_or(true, |now| Some(now.step) != after);
            let ended = answer.as_ref().map_or(true, |now| now.status.ended());
            if let Ok(now) = &answer {
                after = Some(now.step);
            }
            let now = Seen::Now(answer.map(|now| now.status));
            let kept = view.update(cx, |view, cx| {
                let kept = wanted(view);
                if kept {
                    seen(view, now, cx);
                }
                kept
            });
            if lost {
                let _ = port.wallet_cancel(id).await;
                return;
            }
            if ended || !matches!(kept, Ok(true)) {
                return;
            }
            if !fresh {
                cx.background_executor().timer(TICK).await;
                if !matches!(view.read_with(cx, |view, _| wanted(view)), Ok(true)) {
                    return;
                }
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown() -> Pairing {
        Pairing {
            id: "pair-1".into(),
            uri: "pair:secret".into(),
            computer_name: "Ana's Mac".into(),
            fingerprint: "AB12".into(),
        }
    }

    #[test]
    fn a_flow_follows_until_its_pairing_ends() {
        let mut flow = WalletFlow::for_purpose(PairFor::NewAccount);
        assert!(flow.open().is_none());
        assert!(flow.seen(Seen::Begun(Ok(shown()))));
        assert_eq!(flow.open(), Some(&shown()));
        assert!(flow.seen(Seen::Now(Ok(WalletStatus::Signing))));
        assert!(!flow.seen(Seen::Now(Ok(WalletStatus::Declined))));
        assert!(flow.open().is_none(), "an ended pairing is not cancelled");
    }

    #[test]
    fn a_failure_ends_the_flow_and_the_link_is_never_printed() {
        let mut flow = WalletFlow::for_purpose(PairFor::Join);
        assert!(!flow.seen(Seen::Begun(Err(NO_PHONE_WALLET.into()))));
        assert_eq!(flow.pairing, Loaded::Failed(NO_PHONE_WALLET.into()));
        assert!(!format!("{:?}", shown()).contains("secret"));
    }
}
