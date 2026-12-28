// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Account and Devices & sync ask of the view: this computer's
//! identity and hardware from the engine, the account from the account
//! port, and the recovery kit's save and restore over the engine's
//! identity calls. The words are read only to draw them, and neither they
//! nor the kit are ever logged.

use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt as _;
use isonomic_proto::identity::{KitRestore, RecoveryKit, RecoveryWords};
use ui::{Context, PathPromptOptions};

use super::account_port::{AccountPort, EmailSignedIn};
use super::data::Loaded;
use super::data_account::{checked_words, EmailFor, KitFlow, RestoreFlow};
use super::Settings;
use crate::onboarding::calls::{write_kit_file, KIT_FILE};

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
        self.account.sign_in = self.account_port.available();
        self.account.sign_in_unknown = !self.account_port.known();
        self.account.by_wallet = self.account_port.offers_wallet();
        self.account.serves = self.account_port.serves();
    }

    /// Draw what this version leaves out: the rows for a later version,
    /// saving and restoring a recovery kit, with its hold on signing out,
    /// and removing another computer.
    /// People get back into an account with their email or their wallet.
    /// The parts are kept working for a later version, and only their
    /// tests ask for them, the check build through
    /// `ISONOMIC_SETTINGS_LEFT_OUT`.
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
        self.account.asked = true;
        self.account.ask += 1;
        let ask = self.account.ask;
        let port = Arc::clone(&self.account_port);
        let (got, devices) = (port.get(), port.devices());
        cx.spawn(async move |view, cx| {
            let (got, devices) = (got.await, devices.await);
            let _ = view.update(cx, |view, cx| {
                if view.account.ask == ask {
                    view.read_offers();
                    view.account.account = Loaded::from(got);
                    view.settle_email();
                    view.account.computers = Loaded::from(devices);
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

    /// "Save recovery kit": the engine makes the kit and it is shown once.
    pub fn save_kit(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.account.kit = Some(KitFlow::default());
        self.account.kit_ask += 1;
        let ask = self.account.kit_ask;
        cx.notify();
        let made = engine.kit_export();
        cx.spawn(async move |view, cx| {
            let made = made.await;
            let _ = view.update(cx, |view, cx| {
                if view.account.kit_ask != ask {
                    return;
                }
                if let Some(flow) = &mut view.account.kit {
                    flow.kit = Loaded::from(made);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// "Save kit file…": ask where, then write the kit as the engine gave it.
    pub fn save_kit_file(&mut self, cx: &mut Context<Self>) {
        if self.kit_shown().is_none() {
            return;
        }
        let asked = cx.prompt_for_new_path(&documents(), Some(KIT_FILE));
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(path))) = asked.await {
                let _ = view.update(cx, |view, cx| view.save_kit_to(path, cx));
            }
        })
        .detach();
    }

    /// Write the kit to `path`. The file never holds the words.
    pub fn save_kit_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(kit) = self.kit_shown() else {
            return;
        };
        let (document, to) = (kit.kit.clone(), path.clone());
        let ask = self.account.kit_ask;
        let written = cx
            .background_executor()
            .spawn(async move { write_kit_file(&to, &document) });
        cx.spawn(async move |view, cx| {
            let written = written.await;
            let _ = view.update(cx, |view, cx| {
                if view.account.kit_ask != ask {
                    return;
                }
                if let Some(flow) = &mut view.account.kit {
                    flow.file = Some(match written {
                        Ok(()) => Ok(path.display().to_string()),
                        Err(error) => Err(format!(
                            "The kit file couldn\u{2019}t be saved there ({error}). Choose another place."
                        )),
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// "I wrote the words down and saved the file."
    pub fn tick_kit(&mut self, ticked: bool, cx: &mut Context<Self>) {
        if let Some(flow) = &mut self.account.kit {
            flow.ticked = ticked;
            cx.notify();
        }
    }

    /// Done: tell the engine the kit is saved, then read its status again.
    pub fn finish_kit(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let Some(flow) = &mut self.account.kit else {
            return;
        };
        if !flow.ticked || flow.finishing || flow.kit.ready().is_none() {
            return;
        }
        flow.finishing = true;
        flow.refused = None;
        cx.notify();
        let ask = self.account.kit_ask;
        let saved = engine.kit_saved();
        cx.spawn(async move |view, cx| {
            let saved = saved.await;
            let _ = view.update(cx, |view, cx| {
                // An answer for a kit no longer on show only reads the
                // status again; a newer kit's words stay where they are.
                let current = view.account.kit_ask == ask;
                match saved {
                    Ok(()) => {
                        if current {
                            view.account.kit = None;
                        }
                        if let Some(engine) = view.engine.clone() {
                            view.follow_kit(engine, cx);
                        }
                    }
                    Err(_) if !current => {}
                    Err(why) => {
                        if let Some(flow) = &mut view.account.kit {
                            flow.finishing = false;
                            flow.refused = Some(why);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Close the kit dialog. Before Done it asks first, saying the kit
    /// stays "Not saved yet"; asked again, it closes.
    pub fn close_kit(&mut self, cx: &mut Context<Self>) {
        match &mut self.account.kit {
            Some(flow) if flow.kit.ready().is_some() && !flow.leaving => flow.leaving = true,
            _ => self.account.kit = None,
        }
        cx.notify();
    }

    /// Back to the kit from the question about leaving.
    pub fn stay_on_kit(&mut self, cx: &mut Context<Self>) {
        if let Some(flow) = &mut self.account.kit {
            flow.leaving = false;
            cx.notify();
        }
    }

    /// The words to draw, while the kit dialog shows them.
    pub fn kit_words(&self) -> Option<&[String]> {
        self.kit_shown().map(|kit| kit.words.reveal())
    }

    fn kit_shown(&self) -> Option<&RecoveryKit> {
        self.account.kit.as_ref()?.kit.ready()
    }

    /// One of Account's dialogs went away: by its own Close or Cancel, or
    /// by Escape, its backdrop or its close button. Its flow ends with it,
    /// so a wallet stops being asked, the words are no longer held, and a
    /// late answer finds nothing to land in. A restore under way is kept:
    /// its dialog cannot be closed until the engine answers.
    pub fn release_account_dialogs(&mut self, cx: &mut Context<Self>) {
        let account = &mut self.account;
        account.kit = None;
        account.kit_ask += 1;
        account.flow_ask += 1;
        account.restored = false;
        if !account.restore.as_ref().is_some_and(|flow| flow.busy) {
            account.restore = None;
        }
        account.only_here = None;
        account.email = None;
        account.sign_out = None;
        self.email_tick = None;
        self.forget_wallet(cx);
        cx.notify();
    }

    /// "I have a recovery kit": the restore dialog.
    pub fn start_restore(&mut self, cx: &mut Context<Self>) {
        self.account.flow_ask += 1;
        self.account.restored = false;
        self.account.restore = Some(RestoreFlow::default());
        cx.notify();
    }

    pub fn close_restore(&mut self, cx: &mut Context<Self>) {
        self.account.flow_ask += 1;
        self.account.restore = None;
        cx.notify();
    }

    /// Open the kit file through the system's picker.
    pub fn choose_restore_file(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        let ask = self.account.flow_ask;
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = view.update(cx, |view, cx| {
                        if view.account.flow_ask == ask {
                            view.use_restore_file(path, cx);
                        }
                    });
                }
            }
        })
        .detach();
    }

    /// Read the kit file at `path`; it is sent as it is, never parsed.
    pub fn use_restore_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let read = cx.background_executor().spawn({
            let path = path.clone();
            async move { crate::onboarding::recover::read_kit_file(&path) }
        });
        let ask = self.account.flow_ask;
        cx.spawn(async move |view, cx| {
            let read = read.await;
            let _ = view.update(cx, |view, cx| {
                if view.account.flow_ask != ask {
                    return;
                }
                if let Some(flow) = &mut view.account.restore {
                    match read {
                        Ok(text) => {
                            let name = path.file_name().map_or_else(
                                || path.display().to_string(),
                                |name| name.to_string_lossy().into_owned(),
                            );
                            flow.file = Some((name, text));
                            flow.problem = None;
                        }
                        Err(why) => flow.problem = Some(why),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Restore with the words `typed`. The words are checked here first;
    /// then the person is asked before this computer's unused ID is set
    /// aside; then the engine restores, and the new kit's save step
    /// follows at once.
    pub fn restore_kit(&mut self, typed: &str, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let Some(flow) = &mut self.account.restore else {
            return;
        };
        if flow.busy {
            return;
        }
        flow.refused = None;
        let Some((_, kit)) = flow.file.clone() else {
            flow.problem = Some("Open the kit file first.".into());
            cx.notify();
            return;
        };
        let words = match checked_words(typed) {
            Ok(words) => words,
            Err(problem) => {
                flow.problem = Some(problem);
                cx.notify();
                return;
            }
        };
        flow.problem = None;
        if !flow.confirming {
            flow.confirming = true;
            cx.notify();
            return;
        }
        flow.busy = true;
        cx.notify();
        let restored = engine.kit_restore(KitRestore {
            kit,
            words: RecoveryWords::new(words),
            // Asked for above. The engine refuses an ID that has apps,
            // chats or files, and says so.
            replace_unused: true,
        });
        cx.spawn(async move |view, cx| {
            let restored = restored.await;
            let _ = view.update(cx, |view, cx| {
                match restored {
                    Ok(restored) => {
                        view.account.restore = None;
                        view.account.restored = true;
                        view.account.kit_ask += 1;
                        view.account.kit = Some(KitFlow {
                            kit: Loaded::Ready(RecoveryKit {
                                id: restored.id,
                                words: restored.words,
                                kit: restored.kit,
                            }),
                            note: Some(restored.note),
                            ..KitFlow::default()
                        });
                        view.load_account(cx);
                        if let Some(engine) = view.engine.clone() {
                            view.follow_kit(engine, cx);
                        }
                    }
                    Err(why) => {
                        if let Some(flow) = &mut view.account.restore {
                            flow.busy = false;
                            flow.confirming = false;
                            flow.refused = Some(why);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Where a saved file is offered first.
fn documents() -> PathBuf {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Documents"))
        .unwrap_or_default()
}
