// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account's dialogs. Each opens over Settings and draws, frame by frame,
//! where its flow stands in the view (`data_account`), so the flow can be
//! driven and checked without a person. When a flow ends the dialog says
//! how it went and offers Close.
//!
//! This file holds the opening; the dialogs themselves are in `sign_in`.

use ui::component::button::Button;
use ui::component::dialog::DialogFooter;
use ui::component::WindowExt as _;
use ui::{
    div, AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _, WeakEntity, Window,
};

use super::super::account_port::SignInWith;
use super::super::only_here::{OnlyHere, Stands};
use super::super::{ids, Settings};
use super::sign_in;
use crate::dialog_keys::DialogKeys;

/// Which dialog to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    Email,
    Wallet,
    SignOut,
    Close,
    /// Remove the computer with this id from the account.
    Remove(String),
}

impl Which {
    /// The dialog's id: `settings.account.email-dialog`.
    pub fn id(&self) -> SharedString {
        match self {
            Self::Email => ids::control("account", "email-dialog"),
            Self::Wallet => ids::control("account", "wallet-dialog"),
            Self::SignOut => ids::control("account", "sign-out-dialog"),
            Self::Close => ids::control("account", "close-dialog"),
            Self::Remove(_) => ids::control("devices", "remove-dialog"),
        }
    }
}

/// Start the flow `which` on Settings, `view`, and open its dialog.
pub fn open(view: WeakEntity<Settings>, which: Which, window: &mut Window, cx: &mut App) {
    let Some(settings) = view.upgrade() else {
        return;
    };
    settings.update(cx, |settings, cx| match &which {
        Which::Email => settings.ask_to_sign_in(SignInWith::Email, cx),
        Which::Wallet => settings.ask_to_sign_in(SignInWith::Wallet, cx),
        Which::SignOut => settings.start_sign_out(cx),
        Which::Close | Which::Remove(_) => {}
    });
    let parts = sign_in::Parts::new(&view, &which, window, cx);
    let id = which.id();
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(settings) = view.upgrade() else {
            return dialog;
        };
        let data = settings.read(cx).account().clone();
        let showing = &which;
        // While what the person agreed to is on its way, the dialog's own
        // buttons are the only way out.
        let locked = match showing {
            Which::Email | Which::Wallet => {
                let turning_off = |only: &OnlyHere| only.stands == Stands::TurningOff;
                data.only_here.as_ref().is_some_and(turning_off)
                    || data.email.as_ref().is_some_and(|flow| flow.checking)
            }
            _ => false,
        };
        let enter = parts.enter(showing, &view, &data, cx);
        let (step, field) = parts.step(showing, &data, cx);
        drawn.follow(step, field.as_ref(), window, cx);
        let (title, body, footer) = sign_in::body(showing, &view, &data, &parts, cx);
        let released = view.clone();
        let dialog = dialog
            .title(title)
            .centered()
            .keyboard(!locked)
            .overlay_closable(!locked)
            .close_button(!locked)
            .on_close(move |_, _, cx| {
                let _ = released.update(cx, |v, cx| v.release_account_dialogs(cx));
            });
        let body = div().id(id.clone()).test_support().w_full().child(body);
        drawn.dress(dialog, body, footer, enter, cx)
    });
    keys.start(None, window, cx);
}

/// What a dialog shows: its title, its body and its buttons.
pub type Shown = (SharedString, AnyElement, DialogFooter);

/// A button on a dialog, named under its dialog's id.
pub fn action(
    dialog: &SharedString,
    name: &str,
    label: impl Into<SharedString>,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::new(ids::part(dialog, name))
        .label(label.into())
        .on_click(move |_, window, cx| act(window, cx))
}

/// Run `act` on Settings, from a dialog's button.
pub fn on(
    view: &WeakEntity<Settings>,
    act: impl Fn(&mut Settings, &mut ui::Context<Settings>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, cx| {
        let _ = view.update(cx, |view, cx| act(view, cx));
    }
}

/// The footer of a dialog whose flow has ended: Close.
pub fn closing(view: &WeakEntity<Settings>, dialog: &SharedString) -> DialogFooter {
    DialogFooter::new().child(action(dialog, "close", "Close", leave(view)))
}

/// Close the dialog, and end its flow with it.
pub fn leave(view: &WeakEntity<Settings>) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |window, cx| {
        window.close_dialog(cx);
        let _ = view.update(cx, |v, cx| v.release_account_dialogs(cx));
    }
}

/// A line, findable under `id`.
pub fn line(id: SharedString, text: impl Into<SharedString>) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .child(text.into())
        .into_any_element()
}
