// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Only this device" and signing in. While that setting is on the engine
//! sends nothing out, and signing in has to. So before a way to sign in is
//! started, the setting is read, and a person who has it on is asked to
//! turn it off. Nothing is sent before they agree, and declining leaves
//! everything as it was.
//!
//! This holds where the question stands and its words, which onboarding
//! asks too, and Account's side of it: the question is drawn in the dialog
//! of the way chosen.

use std::future::Future;
use std::sync::Arc;

use futures::future::{select, Either};
use ui::base::v_flex;
use ui::component::alert::Alert;
use ui::component::button::ButtonVariants as _;
use ui::component::dialog::DialogFooter;
use ui::component::Disableable as _;
use ui::{
    div, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _, WeakEntity,
};

use super::account_port::{AccountPort, SignInWith};
use super::dialogs::account::{action, closing, leave, line, on, Shown, Which};
use super::{ids, Settings};
use crate::onboarding::calls::{in_time, LOOK_AGAIN};

pub const TITLE: &str = "\u{201c}Only this device\u{201d} is on";
/// What signing in needs, and what turning the setting off changes.
pub const ABOUT: &str =
    "Your account needs the internet, so this setting has to be off. Turning it \
     off also lets online models you have connected be used. Nothing is sent until you agree.";
pub const TURN_OFF: &str = "Turn it off";
pub const KEEP_ON: &str = "Keep it on";

/// A way to sign in was chosen, and the setting stands in between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlyHere {
    pub with: SignInWith,
    pub stands: Stands,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stands {
    /// The setting is being read.
    Reading,
    /// It could not be read, and why. Nothing is started.
    Unread(String),
    /// It is on, and the person is asked; with why it could not be turned
    /// off, when they agreed and it failed.
    Asking(Option<String>),
    /// They agreed, and it is being turned off.
    TurningOff,
}

impl OnlyHere {
    pub fn reading(with: SignInWith) -> Self {
        Self {
            with,
            stands: Stands::Reading,
        }
    }

    /// Is the person being asked, or did they just agree?
    pub fn asks(&self) -> bool {
        matches!(self.stands, Stands::Asking(_) | Stands::TurningOff)
    }
}

/// Turn the setting off. When that fails it is read once more: an answer
/// can be lost on its way, and the person must not be told that it is on
/// when it no longer is.
pub(crate) fn turn_off(
    port: &Arc<dyn AccountPort>,
    cx: &App,
) -> impl Future<Output = Result<(), String>> {
    let left = in_time(port.leave_only_this_device(), cx);
    let (port, executor) = (Arc::clone(port), cx.background_executor().clone());
    async move {
        let Err(why) = left.await else {
            return Ok(());
        };
        let wait = Box::pin(executor.timer(LOOK_AGAIN));
        match select(port.only_this_device(), wait).await {
            Either::Left((Ok(false), _)) => Ok(()),
            _ => Err(why),
        }
    }
}

impl Settings {
    /// "Continue with email" and "Connect a wallet": start that way, once
    /// "Only this device" is known to be off.
    pub fn ask_to_sign_in(&mut self, with: SignInWith, cx: &mut Context<Self>) {
        let offered = with != SignInWith::Wallet || self.account.by_wallet;
        if !self.account.sign_in || !offered {
            return;
        }
        self.account.flow_ask += 1;
        self.account.only_here = Some(OnlyHere::reading(with));
        cx.notify();
        let ask = self.account.flow_ask;
        let read = in_time(self.account_port.only_this_device(), cx);
        cx.spawn(async move |view, cx| {
            let read = read.await;
            let _ = view.update(cx, |view, cx| {
                if view.account.flow_ask == ask {
                    match read {
                        Ok(false) => view.start_way(with, cx),
                        Ok(true) => view.only_here_stands(Stands::Asking(None), cx),
                        Err(why) => view.only_here_stands(Stands::Unread(why), cx),
                    }
                }
            });
        })
        .detach();
    }

    /// "Turn it off", and go on to the way chosen.
    pub fn leave_only_here(&mut self, cx: &mut Context<Self>) {
        let asking = |only: &&OnlyHere| matches!(only.stands, Stands::Asking(_));
        let Some(with) = self
            .account
            .only_here
            .as_ref()
            .filter(asking)
            .map(|o| o.with)
        else {
            return;
        };
        self.only_here_stands(Stands::TurningOff, cx);
        let ask = self.account.flow_ask;
        let left = turn_off(&self.account_port, cx);
        cx.spawn(async move |view, cx| {
            let left = left.await;
            let _ = view.update(cx, |view, cx| {
                if view.account.flow_ask == ask {
                    match left {
                        Ok(()) => view.start_way(with, cx),
                        Err(why) => view.only_here_stands(Stands::Asking(Some(why)), cx),
                    }
                }
            });
        })
        .detach();
    }

    fn only_here_stands(&mut self, stands: Stands, cx: &mut Context<Self>) {
        if let Some(only) = &mut self.account.only_here {
            only.stands = stands;
            cx.notify();
        }
    }

    fn start_way(&mut self, with: SignInWith, cx: &mut Context<Self>) {
        self.account.only_here = None;
        match with {
            // Signed in, the email step adds one to the account, or
            // changes the one it has.
            SignInWith::Email => match self.account.signed_in().map(|a| a.email.is_some()) {
                Some(true) => self.start_changing_email(cx),
                Some(false) => self.start_adding_email(cx),
                None => self.start_email(cx),
            },
            SignInWith::Wallet => self.start_wallet(cx),
        }
    }
}

/// The dialog `which` while the setting stands in between.
pub fn body(
    which: &Which,
    title: SharedString,
    view: &WeakEntity<Settings>,
    only: &OnlyHere,
) -> Shown {
    let id = which.id();
    let failed = match &only.stands {
        Stands::Reading => {
            let body = line(ids::part(&id, "starting"), "Starting\u{2026}");
            return (title, body, closing(view, &id));
        }
        Stands::Unread(why) => {
            let body = line(ids::part(&id, "failed"), why.clone());
            return (title, body, closing(view, &id));
        }
        Stands::Asking(failed) => failed.as_ref(),
        Stands::TurningOff => None,
    };
    let busy = only.stands == Stands::TurningOff;
    let mut body = v_flex()
        .gap_3()
        .w_full()
        .child(line(ids::part(&id, "only-here"), ABOUT));
    if let Some(why) = failed {
        body = body.child(
            div()
                .id(ids::part(&id, "error"))
                .test_support()
                .child(Alert::error("alert", why.clone())),
        );
    }
    let footer = DialogFooter::new()
        .child(action(&id, "cancel", KEEP_ON, leave(view)).disabled(busy))
        .child(
            action(
                &id,
                "turn-off",
                TURN_OFF,
                on(view, |v, cx| v.leave_only_here(cx)),
            )
            .primary()
            .disabled(busy),
        );
    (TITLE.into(), body.into_any_element(), footer)
}
