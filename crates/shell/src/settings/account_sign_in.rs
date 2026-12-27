// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account's sign-in and account actions, all through the account port:
//! signing in with an email code, connecting a wallet, signing out,
//! closing the account, removing a sign-in method or a computer, and
//! exporting the account's record. With an engine that has no
//! account calls the buttons that lead here are disabled with a note.

use std::sync::Arc;
use std::time::Instant;

use ui::{Context, PathPromptOptions};

use super::account_port::{EmailSignedIn, WalletStatus, WebPage, BAD_PAGE};
use super::data::Loaded;
use super::data_account::{well_formed, EmailFlow, SignOutFlow, WalletFlow};
use super::engine::Answer;
use super::Settings;
use crate::onboarding::calls::in_time;

/// Where the account's picture is kept, among the window's settings.
pub const PICTURE: &str = "account.picture";
/// The display name, kept on this computer and never sent.
pub const DISPLAY_NAME: &str = "account.display_name";

/// How often a waiting wallet is asked again, and the countdown ticks.
const TICK: std::time::Duration = crate::lifecycle::ASK_AGAIN;

impl Settings {
    /// "Continue with email".
    pub fn start_email(&mut self, cx: &mut Context<Self>) {
        if self.account.sign_in {
            self.account.flow_ask += 1;
            self.account.email = Some(EmailFlow {
                last_sent: self.account.code_sent,
                ..EmailFlow::default()
            });
            self.tick_resend(cx);
            cx.notify();
        }
    }

    pub fn close_email(&mut self, cx: &mut Context<Self>) {
        self.account.flow_ask += 1;
        self.account.email = None;
        self.email_tick = None;
        cx.notify();
    }

    /// "Use a different email": back to the address, which stays typed.
    pub fn email_back(&mut self, cx: &mut Context<Self>) {
        // A code still on its way belongs to the address left behind.
        self.account.flow_ask += 1;
        if let Some(flow) = &mut self.account.email {
            flow.busy = false;
            flow.sent = None;
            flow.code_error = None;
            cx.notify();
        }
    }

    /// Send a code to `email` (Continue, and Resend once it may).
    pub fn send_code(&mut self, email: &str, cx: &mut Context<Self>) {
        let Some(flow) = &mut self.account.email else {
            return;
        };
        let email = email.trim().to_string();
        if flow.busy || !well_formed(&email) || flow.resend_in(Instant::now()) > 0 {
            return;
        }
        flow.email = email.clone();
        flow.busy = true;
        flow.error = None;
        cx.notify();
        let sent = self.code_sent_by(email);
        let ask = self.account.flow_ask;
        cx.spawn(async move |view, cx| {
            let sent = sent.await;
            let _ = view.update(cx, |view, cx| {
                if sent.is_ok() {
                    // Resend waits even when the dialog was closed and
                    // opened again since.
                    let now = Some(Instant::now());
                    view.account.code_sent = now;
                    if let Some(flow) = &mut view.account.email {
                        flow.last_sent = now;
                        view.tick_resend(cx);
                    }
                }
                if view.account.flow_ask != ask {
                    return;
                }
                if let Some(flow) = &mut view.account.email {
                    flow.busy = false;
                    match sent {
                        Ok(()) => {
                            flow.sent = Some(Instant::now());
                            flow.last_sent = flow.sent;
                            flow.shown = view.account_port.code_to_show(&flow.email);
                            flow.code_error = None;
                            view.tick_resend(cx);
                        }
                        Err(why) => flow.error = Some(why),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Redraw each second while Resend counts down.
    pub(super) fn tick_resend(&mut self, cx: &mut Context<Self>) {
        self.email_tick = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(TICK).await;
            let waiting = view.update(cx, |view, cx| {
                cx.notify();
                view.account
                    .email
                    .as_ref()
                    .is_some_and(|flow| flow.resend_in(Instant::now()) > 0)
            });
            if !matches!(waiting, Ok(true)) {
                break;
            }
        }));
    }

    /// Check the six digits; a wrong or old code says so under the field.
    pub fn verify_code(&mut self, code: &str, cx: &mut Context<Self>) {
        let Some(flow) = &mut self.account.email else {
            return;
        };
        if flow.busy || flow.sent.is_none() || code.len() != 6 {
            return;
        }
        flow.busy = true;
        flow.checking = true;
        flow.code_error = None;
        cx.notify();
        let (port, adding, email) = (
            Arc::clone(&self.account_port),
            flow.adding,
            flow.email.clone(),
        );
        let checked = in_time(self.code_checked_by(code.to_string()), cx);
        let ask = self.account.flow_ask;
        cx.spawn(async move |view, cx| {
            let checked = match checked.await {
                Err(why) => {
                    // An answer can be lost on its way: the account says.
                    let read = view.update(cx, |_, cx| in_time(port.get(), cx));
                    let Ok(read) = read else {
                        return;
                    };
                    match read.await {
                        Ok(Some(account)) if !adding => Ok(EmailSignedIn::among(account.computers)),
                        Ok(Some(account)) if account.has_email(&email) => Ok(EmailSignedIn::Added),
                        _ => Err(why),
                    }
                }
                done => done,
            };
            let _ = view.update(cx, |view, cx| {
                if view.account.flow_ask != ask {
                    // A sign-in that finished still shows on the page.
                    view.load_account(cx);
                    return;
                }
                if let Some(flow) = &mut view.account.email {
                    flow.busy = false;
                    flow.checking = false;
                    match checked {
                        Ok(done) => flow.done = Some(done),
                        Err(why) => flow.code_error = Some(why),
                    }
                }
                view.load_account(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// "Connect a wallet": our page in the browser, then its answers.
    pub fn start_wallet(&mut self, cx: &mut Context<Self>) {
        if !self.account.sign_in || !self.account.by_wallet {
            return;
        }
        self.forget_wallet(cx);
        self.account.wallet = Some(WalletFlow {
            page: Loaded::Waiting,
            status: WalletStatus::Waiting,
        });
        cx.notify();
        let ask = self.wallet_ask;
        let begun = self.account_port.wallet_begin();
        cx.spawn(async move |view, cx| {
            let begun = begun.await;
            let id = begun.as_ref().ok().map(|page| page.id.clone());
            let opened = view.update(cx, |view, cx| view.wallet_begun(ask, begun, cx));
            let (Ok(true), Some(id)) = (opened, id) else {
                return;
            };
            loop {
                let Ok(asked) =
                    view.update(cx, |view, _| view.account_port.wallet_status(id.clone()))
                else {
                    return;
                };
                let status = asked.await;
                let waiting = view.update(cx, |view, cx| view.wallet_stands(ask, status, cx));
                if !matches!(waiting, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(TICK).await;
                let current = view.read_with(cx, |view, _| view.wallet_ask == ask);
                if !matches!(current, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// The page for attempt `ask` came, or why not: open it, if it is still
    /// wanted and one of ours to open. Whether to wait for its answer.
    fn wallet_begun(
        &mut self,
        ask: u64,
        begun: Result<WebPage, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let flow = self.account.wallet.as_mut();
        let Some(flow) = flow.filter(|_| self.wallet_ask == ask) else {
            // Let go before its page came: nobody will finish it.
            if let Ok(page) = begun {
                self.cancel_wallet(page.id, cx);
            }
            return false;
        };
        let mut refused = None;
        flow.page = match begun {
            Ok(page) if page.is_secure() => {
                cx.open_url(&page.url);
                Loaded::Ready(page)
            }
            Ok(page) => {
                refused = Some(page.id);
                Loaded::Failed(BAD_PAGE.to_owned())
            }
            Err(why) => Loaded::Failed(why),
        };
        let opened = flow.page.ready().is_some();
        if let Some(id) = refused {
            self.cancel_wallet(id, cx);
        }
        cx.notify();
        opened
    }

    /// Where attempt `ask` stands. Whether to ask again.
    fn wallet_stands(
        &mut self,
        ask: u64,
        status: Result<WalletStatus, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let flow = self.account.wallet.as_mut();
        let Some(flow) = flow.filter(|_| self.wallet_ask == ask) else {
            return false;
        };
        cx.notify();
        match status {
            Ok(status) => {
                flow.status = status;
                let waiting = flow.status == WalletStatus::Waiting;
                if matches!(flow.status, WalletStatus::Done(_)) {
                    self.load_account(cx);
                }
                waiting
            }
            Err(why) => {
                let failed = std::mem::replace(&mut flow.page, Loaded::Failed(why));
                if let Loaded::Ready(page) = failed {
                    self.cancel_wallet(page.id, cx);
                }
                false
            }
        }
    }

    pub fn close_wallet(&mut self, cx: &mut Context<Self>) {
        self.forget_wallet(cx);
        cx.notify();
    }

    /// "Open the page again": the browser's tab was closed, say.
    pub fn open_wallet_page(&mut self, cx: &mut Context<Self>) {
        let flow = self.account.wallet.as_ref();
        if let Some(page) = flow.and_then(|flow| flow.page.ready()) {
            cx.open_url(&page.url);
        }
    }

    /// Stop waiting for a wallet. One still being connected is cancelled,
    /// so finishing it later in the browser signs nothing in.
    pub(super) fn forget_wallet(&mut self, cx: &mut Context<Self>) {
        self.wallet_ask += 1;
        let Some(flow) = self.account.wallet.take() else {
            return;
        };
        if let (WalletStatus::Waiting, Loaded::Ready(page)) = (flow.status, flow.page) {
            self.cancel_wallet(page.id, cx);
        }
    }

    /// Forget attempt `id`, then read the account: a wallet that was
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

    /// "Sign out on this computer".
    pub fn start_sign_out(&mut self, cx: &mut Context<Self>) {
        self.account.sign_out = Some(SignOutFlow::default());
        cx.notify();
    }

    pub fn close_sign_out(&mut self, cx: &mut Context<Self>) {
        self.account.sign_out = None;
        cx.notify();
    }

    pub fn sign_out_deletes(&mut self, delete_data: bool, cx: &mut Context<Self>) {
        if let Some(flow) = &mut self.account.sign_out {
            flow.delete_data = delete_data && self.account.serves.delete_data;
            cx.notify();
        }
    }

    /// Whether signing out must wait for the kit: the only computer of an
    /// account made on a device, with the kit not saved. Never while the
    /// kit is left out: there would be no way on.
    pub fn kit_guard(&self) -> bool {
        use super::account_port::AccountKind;
        let Some(account) = self.account.signed_in().filter(|_| self.left_out) else {
            return false;
        };
        matches!(account.kind, AccountKind::Device | AccountKind::BuiltIn)
            && account.computers.is_none_or(|n| n <= 1)
            && !self.recovery_kit_saved()
    }

    /// The engine said this identity's recovery kit is saved.
    pub fn recovery_kit_saved(&self) -> bool {
        use super::pages::account::KitRow;
        matches!(&self.kit, Some(KitRow::Known(status)) if status.saved_at.is_some())
    }

    /// Sign out, keeping or deleting this computer's data as chosen. The
    /// choice is asked each time and never kept.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        let delete = self
            .account
            .sign_out
            .as_ref()
            .is_some_and(|f| f.delete_data);
        if self.kit_guard() {
            return;
        }
        if self.account.busy.is_some() {
            if let Some(flow) = &mut self.account.sign_out {
                flow.blocked = true;
                cx.notify();
            }
            return;
        }
        self.account.sign_out = None;
        let call = self.account_port.sign_out(delete);
        self.account_action("sign-out", call, cx);
    }

    /// Close the account, after its typed confirmation. Whether it went
    /// to the port: not while another account change is under way.
    pub fn close_account(&mut self, delete_data: bool, cx: &mut Context<Self>) -> bool {
        if self.account.busy.is_some() {
            return false;
        }
        let call = self.account_port.close(delete_data);
        self.account_action("close", call, cx)
    }

    pub fn remove_email(&mut self, cx: &mut Context<Self>) {
        if self.account.busy.is_none() {
            let call = self.account_port.email_remove();
            self.account_action("email.remove", call, cx);
        }
    }

    pub fn unlink_wallet(&mut self, cx: &mut Context<Self>) {
        if self.account.busy.is_none() {
            let call = self.account_port.wallet_unlink();
            self.account_action("wallet.unlink", call, cx);
        }
    }

    /// Remove a computer from the account, after its typed confirmation.
    /// Never this computer, and never the only one while its kit is not
    /// saved; not while another account change is under way. Whether it
    /// went to the port.
    pub fn remove_computer(&mut self, id: String, cx: &mut Context<Self>) -> bool {
        let computers = self
            .account
            .computers
            .ready()
            .map_or(&[][..], Vec::as_slice);
        let this = computers.iter().any(|c| c.id == id && c.this);
        let only = computers.len() <= 1;
        if this || (only && self.kit_guard()) || self.account.busy.is_some() {
            return false;
        }
        let call = self.account_port.remove_device(id);
        self.account_action("remove", call, cx)
    }

    /// Run an account action, then read the account again. Whether it
    /// started: one account change at a time.
    fn account_action(
        &mut self,
        name: &'static str,
        call: Answer<()>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.account.busy.is_some() {
            return false;
        }
        self.account.busy = Some(name);
        self.account.failed = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let done = call.await;
            let _ = view.update(cx, |view, cx| {
                view.account.busy = None;
                view.account.failed = done.err().map(|why| (name, why));
                view.load_account(cx);
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// "Export account data": ask where, then ask the port for the record
    /// and write it there.
    pub fn export_account(&mut self, cx: &mut Context<Self>) {
        if self.account.busy.is_some() {
            return;
        }
        self.account.busy = Some("export");
        self.account.failed = None;
        cx.notify();
        let folder = super::files_ops::save_folder(&self.model, cx);
        let asked = cx.prompt_for_new_path(&folder, Some("Isonomic Account.json"));
        cx.spawn(async move |view, cx| {
            let path = match asked.await {
                Ok(Ok(Some(path))) => Some(path),
                _ => None,
            };
            let made = match &path {
                Some(_) => view.update(cx, |view, _| view.account_port.export()).ok(),
                None => None,
            };
            let said = match (path, made) {
                (Some(path), Some(made)) => match made.await {
                    Ok(text) => {
                        let to = path.clone();
                        let written = cx
                            .background_executor()
                            .spawn(async move { std::fs::write(&to, text) });
                        match written.await {
                            Ok(()) => Some(Ok(format!("Saved to {}.", path.display()))),
                            Err(error) => Some(Err(format!("Could not save the file: {error}."))),
                        }
                    }
                    Err(why) => Some(Err(why)),
                },
                _ => None,
            };
            let _ = view.update(cx, |view, cx| {
                view.account.busy = None;
                match said {
                    Some(Ok(at)) => view.account.exported = Some(at),
                    Some(Err(why)) => view.account.failed = Some(("export", why)),
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Choose…" a picture: kept on this computer, never sent.
    pub fn choose_picture(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = view.update(cx, |view, cx| {
                        let path = path.display().to_string();
                        view.model
                            .update(cx, |model, cx| model.set(PICTURE, path.into(), cx));
                    });
                }
            }
        })
        .detach();
    }
}
