// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Add a connection by hand: a server at an address (https) with an
//! optional token, a server started on this computer (a command, which
//! runs without a sandbox), or a catalogue entry that signs in with a
//! pasted token. A token goes to the engine only as the call's secret,
//! never in the address, and is never logged.

use std::rc::Rc;

use isonomic_proto::connections::{AddConnection, ConnectionSecret, Server};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::form::{field, Form};
use ui::component::input::{Input, InputState};
use ui::component::{Disableable as _, WindowExt as _};
use ui::{
    div, App, AppContext as _, Entity, Focusable as _, InteractiveElement as _, ParentElement as _,
    SharedString, TestSupportExt as _, WeakEntity, Window,
};

use super::super::ids;
use super::super::Settings;
use crate::connectors::Connector;
use crate::dialog_keys::{DialogKeys, Enter};

/// What is being added.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A server at an address.
    Address,
    /// A server started on this computer.
    Local,
    /// A catalogue entry that takes a pasted token.
    Token(&'static Connector),
}

/// The dialog's id: `settings.connectors.add-dialog`.
pub fn id() -> SharedString {
    ids::control("connectors", "add-dialog")
}

/// The words of the warning shown before a local server is added.
pub const UNSANDBOXED: &str =
    "A local server runs on this computer as you, outside any sandbox. Add only one you trust.";

struct Fields {
    first: Entity<InputState>,
    token: Entity<InputState>,
    busy: bool,
    refused: Option<String>,
}

/// The call the fields make, or what is missing.
pub fn call(kind: Kind, first: &str, token: &str) -> Result<AddConnection, &'static str> {
    let (first, token) = (first.trim(), token.trim());
    let secret = (!token.is_empty()).then(|| ConnectionSecret::new(token));
    match kind {
        Kind::Address => {
            let host = first
                .strip_prefix("https://")
                .ok_or("The address starts with https://.")?;
            let host = host.split('/').next().unwrap_or_default();
            if host.is_empty() {
                return Err("The address names no server.");
            }
            // A token goes in its own field, never in the address.
            if host.contains('@') || first.contains('?') || first.contains('#') {
                return Err("Put the token in its own field, not in the address.");
            }
            Ok(AddConnection {
                name: host.to_string(),
                key: None,
                server: Server::Remote { url: first.into() },
                secret,
            })
        }
        Kind::Local => {
            let mut words = first.split_whitespace().map(str::to_owned);
            let command = words.next().ok_or("Type the command that starts it.")?;
            let name = command.rsplit('/').next().unwrap_or(&command).to_owned();
            Ok(AddConnection {
                name,
                key: None,
                server: Server::Local {
                    command,
                    args: words.collect(),
                },
                secret,
            })
        }
        Kind::Token(connector) => connector.add(token).ok_or("Paste the access token."),
    }
}

/// The key the add is known by while it is under way.
pub fn key(kind: Kind) -> String {
    match kind {
        Kind::Address => "custom.add-remote".into(),
        Kind::Local => "custom.add-local".into(),
        Kind::Token(connector) => connector.key.into(),
    }
}

/// Open the dialog for `kind` over Settings, `view`.
pub fn open(view: WeakEntity<Settings>, kind: Kind, window: &mut Window, cx: &mut App) {
    let first = cx.new(|cx| {
        let hint = match kind {
            Kind::Address => "https://",
            Kind::Local => "The command, then its arguments",
            Kind::Token(_) => "",
        };
        InputState::new(window, cx).placeholder(hint)
    });
    let token = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("Token")
            .masked(true)
    });
    let start = match kind {
        Kind::Address | Kind::Local => first.focus_handle(cx),
        Kind::Token(_) => token.focus_handle(cx),
    };
    let form = cx.new(|_| Fields {
        first,
        token,
        busy: false,
        refused: None,
    });
    let id = id();
    let title: SharedString = match kind {
        Kind::Address => "Add a server by address".into(),
        Kind::Local => "Add a local server".into(),
        Kind::Token(connector) => format!("Connect {}", connector.name).into(),
    };
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let state = form.read(cx);
        let busy = state.busy;
        let fields = match kind {
            Kind::Address => Form::vertical()
                .child(
                    field()
                        .label("Address")
                        .child(Input::new(&state.first).disabled(busy)),
                )
                .child(
                    field()
                        .label("Token (optional)")
                        .child(Input::new(&state.token).disabled(busy)),
                ),
            Kind::Local => Form::vertical().child(
                field()
                    .label("Command")
                    .child(Input::new(&state.first).disabled(busy)),
            ),
            Kind::Token(_) => Form::vertical().child(
                field()
                    .label("Access token")
                    .child(Input::new(&state.token).disabled(busy)),
            ),
        };
        let warning = matches!(kind, Kind::Local).then(|| {
            div()
                .id(ids::part(&id, "unsandboxed"))
                .test_support()
                .child(Alert::warning("unsandboxed", UNSANDBOXED))
        });
        let refused = state.refused.clone().map(|why| {
            div()
                .id(ids::part(&id, "refused"))
                .test_support()
                .child(Alert::error("refused", why))
        });
        let (submit, view) = (form.clone(), view.clone());
        let send = Rc::new(move |window: &mut Window, cx: &mut App| {
            submit_form(kind, &submit, &view, window, cx);
        });
        let enter = if busy {
            Enter::Stays
        } else {
            Enter::Does(send.clone())
        };
        let dialog = dialog
            .title(title.clone())
            .centered()
            // While the engine answers, the dialog stays: its answer
            // closes this dialog and no other.
            .keyboard(!busy)
            .overlay_closable(!busy)
            .close_button(!busy);
        drawn.dress(
            dialog,
            div()
                .id(id.clone())
                .test_support()
                .children(warning)
                .child(fields)
                .children(refused),
            DialogFooter::new()
                .child(
                    Button::new(ids::part(&id, "cancel"))
                        .label("Cancel")
                        .disabled(busy)
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new(ids::part(&id, "confirm"))
                        .primary()
                        .label("Add")
                        .loading(busy)
                        .disabled(busy)
                        .on_click(move |_, window, cx| send(window, cx)),
                ),
            enter,
            cx,
        )
    });
    keys.start(Some(&start), window, cx);
}

fn submit_form(
    kind: Kind,
    form: &Entity<Fields>,
    view: &WeakEntity<Settings>,
    window: &mut Window,
    cx: &mut App,
) {
    let state = form.read(cx);
    let add = call(
        kind,
        &state.first.read(cx).value(),
        &state.token.read(cx).value(),
    );
    let add = match add {
        Ok(add) => add,
        Err(missing) => {
            form.update(cx, |form, cx| {
                form.refused = Some(missing.to_string());
                cx.notify();
            });
            return;
        }
    };
    let Ok(task) = view.update(cx, |view, cx| view.add_connection(key(kind), add, cx)) else {
        return;
    };
    form.update(cx, |form, cx| {
        form.busy = true;
        form.refused = None;
        cx.notify();
    });
    let form = form.clone();
    window
        .spawn(cx, async move |cx| {
            let answer = task.await;
            let _ = cx.update(|window, cx| match answer {
                Ok(()) => window.close_dialog(cx),
                Err(why) => form.update(cx, |form, cx| {
                    form.busy = false;
                    form.refused = Some(why);
                    cx.notify();
                }),
            });
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_https_and_never_carries_the_token() {
        assert!(call(Kind::Address, "http://tools.example", "").is_err());
        assert!(call(Kind::Address, "https://me:pw@tools.example", "").is_err());
        assert!(call(Kind::Address, "https://tools.example/mcp?token=t", "").is_err());
        assert!(call(Kind::Address, "https://tools.example/mcp#t", "").is_err());
        let add = call(Kind::Address, "https://tools.example/mcp", "t-1").unwrap();
        assert_eq!(add.name, "tools.example");
        assert_eq!(
            add.secret.map(|s| s.reveal().to_owned()).as_deref(),
            Some("t-1")
        );
        let open = call(Kind::Address, "https://tools.example/mcp", " ").unwrap();
        assert!(open.secret.is_none());
    }

    #[test]
    fn a_local_server_is_a_command_and_its_arguments() {
        assert!(call(Kind::Local, "  ", "").is_err());
        let add = call(Kind::Local, "/usr/bin/tool --stdio", "").unwrap();
        assert_eq!(add.name, "tool");
        assert_eq!(
            add.server,
            Server::Local {
                command: "/usr/bin/tool".into(),
                args: vec!["--stdio".into()]
            }
        );
    }
}
