// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Convert the engine's account and device records for Settings.

use isonomic_client::{AccountCalls, ClientError};
use isonomic_proto::account::{self as wire, Anchor};

use super::super::account_port::{AccountComputer, AccountInfo, AccountKind, ChainStatus};

/// The account as the pages show it; `None` for this computer's own
/// identity, which is no account.
pub(super) async fn read(calls: &AccountCalls) -> Result<Option<AccountInfo>, ClientError> {
    let account = calls.get().await?;
    if !account.signed_in() {
        return Ok(None);
    }
    let methods = calls.methods().await?;
    // Not listed yet, or not this time: the person is signed in either way,
    // and the list itself says why.
    let computers = match calls.devices().await {
        Ok(devices) => Some(devices.len()),
        Err(error) if super::pending(&error) => return Err(error),
        Err(_) => None,
    };
    Ok(Some(AccountInfo {
        address: account.address,
        kind: match account.kind {
            wire::AccountKind::Wallet => AccountKind::Wallet,
            wire::AccountKind::IsonomicWallet => AccountKind::BuiltIn,
            _ => AccountKind::Device,
        },
        created_at: account.created,
        chain: chain(account.anchor),
        email: methods.email,
        wallet: methods.wallet,
        computers,
    }))
}

fn chain(anchor: Anchor) -> ChainStatus {
    match anchor {
        Anchor::NotAnchored => ChainStatus::NotOnChainYet,
        Anchor::Anchored => ChainStatus::OnChain,
        Anchor::Fork => ChainStatus::ForkFound,
        Anchor::Paused => ChainStatus::Paused,
        // Behind, checking, and what a newer engine says.
        _ => ChainStatus::Checking,
    }
}

pub(super) fn computer(device: wire::Device) -> AccountComputer {
    AccountComputer {
        kind: match device.kind {
            wire::DeviceKind::Laptop => "Laptop",
            wire::DeviceKind::Desktop => "Desktop",
            _ => "Computer",
        }
        .into(),
        id: device.id,
        name: device.name,
        added_at: Some(device.added),
        fingerprint: Some(device.fingerprint),
        this: device.this,
        waiting: device.pending,
    }
}
