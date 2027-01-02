// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Add a model provider: its name, how it is spoken to, its address and
//! its API key. "Test and add" is the test: the engine lists the
//! provider's models with the key before it keeps it, and a refusal comes
//! back in the engine's words. The key is a masked field, goes to the
//! engine as the call's secret and nowhere else, and is never logged.

use std::rc::Rc;

use isonomic_proto::connections::ConnectionSecret;
use isonomic_proto::providers::{AddProvider, ProviderFormat};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::form::{field, Form};
use ui::component::input::{Input, InputState};
use ui::component::radio::{Radio, RadioGroup};
use ui::component::{Disableable as _, WindowExt as _};
use ui::{
    div, App, AppContext as _, Entity, Focusable as _, InteractiveElement as _, ParentElement as _,
    SharedString, TestSupportExt as _, WeakEntity, Window,
};

use super::super::ids;
use super::super::Settings;
use crate::dialog_keys::{DialogKeys, Enter};

/// The dialog's id: `settings.models.add-provider-dialog`.
pub fn id() -> SharedString {
    ids::control("models", "add-provider-dialog")
}

/// What the dialog holds between frames.
struct Fields {
    name: Entity<InputState>,
    url: Entity<InputState>,
    key: Entity<InputState>,
    /// 0 for chat completions, 1 for messages.
    format: usize,
    busy: bool,
    refused: Option<String>,
}

/// The call the fields make, or what is missing.
pub fn call(name: &str, format: usize, url: &str, key: &str) -> Result<AddProvider, &'static str> {
    let (name, url) = (name.trim(), url.trim());
    if name.is_empty() {
        return Err("Give the provider a name.");
    }
    if !(url.starts_with("https://") || on_this_computer(url)) {
        return Err("The address starts with https://.");
    }
    // The key goes in its own field, never in the address.
    let authority = url.split("://").nth(1).unwrap_or_default();
    let authority = authority.split('/').next().unwrap_or_default();
    if authority.contains('@') || url.contains('?') || url.contains('#') {
        return Err("Put the key in its own field, not in the address.");
    }
    // The engine takes no provider without a key.
    if key.trim().is_empty() {
        return Err("Enter the provider's API key.");
    }
    Ok(AddProvider {
        name: name.to_string(),
        key: None,
        format: if format == 1 {
            ProviderFormat::Messages
        } else {
            ProviderFormat::Chat
        },
        url: url.to_string(),
        secret: ConnectionSecret::new(key.trim()),
    })
}

/// A plain http address is taken only for a provider on this computer:
/// a key never crosses the network unencrypted.
fn on_this_computer(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// Open the dialog over Settings, `view`.
pub fn open(view: WeakEntity<Settings>, window: &mut Window, cx: &mut App) {
    let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
    let url = cx.new(|cx| InputState::new(window, cx).placeholder("https://"));
    let key = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("API key")
            .masked(true)
    });
    let start = name.focus_handle(cx);
    let form = cx.new(|_| Fields {
        name,
        url,
        key,
        format: 0,
        busy: false,
        refused: None,
    });
    let id = id();
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let state = form.read(cx);
        let busy = state.busy;
        let choose = form.clone();
        let formats = RadioGroup::horizontal(ids::part(&id, "format"))
            .selected_index(Some(state.format))
            .disabled(busy)
            .child(Radio::new("chat").label("Chat completions"))
            .child(Radio::new("messages").label("Messages"))
            .on_click(move |ix, _, cx| {
                choose.update(cx, |form, cx| {
                    form.format = *ix;
                    cx.notify();
                });
            });
        let fields = Form::vertical()
            .child(
                field()
                    .label("Name")
                    .child(Input::new(&state.name).disabled(busy)),
            )
            .child(field().label("Format").child(formats))
            .child(
                field()
                    .label("Address")
                    .child(Input::new(&state.url).disabled(busy)),
            )
            .child(
                field()
                    .label("API key")
                    .child(Input::new(&state.key).disabled(busy)),
            );
        let refused = state.refused.clone().map(|why| {
            div()
                .id(ids::part(&id, "refused"))
                .test_support()
                .child(Alert::error("refused", why))
        });
        let (submit, view) = (form.clone(), view.clone());
        let send = Rc::new(move |window: &mut Window, cx: &mut App| {
            submit_form(&submit, &view, window, cx);
        });
        let enter = if busy {
            Enter::Stays
        } else {
            Enter::Does(send.clone())
        };
        let dialog = dialog
            .title("Add a provider")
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
                        .label("Test and add")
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
    form: &Entity<Fields>,
    view: &WeakEntity<Settings>,
    window: &mut Window,
    cx: &mut App,
) {
    let state = form.read(cx);
    let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
    let add = call(
        &value(&state.name),
        state.format,
        &value(&state.url),
        &value(&state.key),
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
    let Ok(task) = view.update(cx, |view, cx| view.add_provider(add, cx)) else {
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
    fn the_fields_make_the_call_and_say_what_is_missing() {
        assert!(call(" ", 0, "https://x.example", "k").is_err());
        assert!(call("Lab", 0, "x.example", "k").is_err());
        assert!(call("Lab", 0, "http://lab.example/v1", "k").is_err());
        assert!(call("Lab", 0, "http://localhost:8080/v1", "k").is_ok());
        assert!(call("Lab", 0, "http://[::1]:8080/v1", "k").is_ok());
        assert!(call("Lab", 0, "http://localhost:x@far.example/v1", "k").is_err());
        assert!(call("Lab", 0, "https://u:k@x.example/v1", "k").is_err());
        assert!(call("Lab", 0, "https://x.example/v1?key=k", "k").is_err());
        assert_eq!(
            call("Lab", 0, "https://x.example/v1", " ").unwrap_err(),
            "Enter the provider's API key."
        );
        let add = call(" Lab ", 1, "https://x.example/v1 ", " k ").unwrap();
        assert_eq!(add.name, "Lab");
        assert_eq!(add.format, ProviderFormat::Messages);
        assert_eq!(add.secret.reveal(), "k");
        assert!(!format!("{add:?}").contains("\"k\""));
    }
}
