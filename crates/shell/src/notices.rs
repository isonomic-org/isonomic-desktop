// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! System notifications: what the window tells the person while it is not
//! the one in front. Settings' Notifications page chooses the kinds, the
//! apps, and whether a notice says more than which app it is from.
//!
//! Told today: a model download started in Settings that finished or
//! failed, a service of the engine that stopped, an update that is ready,
//! and an app that asks for attention. The system asks the person's leave
//! at the first one; a refusal is the system's to keep, and is not read
//! back.

use std::collections::HashMap;

use isonomic_app::Attention;
use isonomic_client::Live;
use isonomic_proto::ServiceState;
use tokio::sync::watch;
use ui::{AnyWindowHandle, Context, Entity, SharedString, SystemNotification, Window};

use crate::apps::AppTab;
use crate::problems::service_name;
use crate::settings::pages::notifications::{self as page, app_field};
use crate::settings::DownloadEnded;
use crate::Shell;

/// Shown in place of a notice's words while "Show content in
/// notifications" is off.
pub const NO_CONTENT: &str = "Something needs a look.";

/// Something to tell the person.
struct Notice {
    /// The switches it obeys on the Notifications page, all of them.
    switches: Vec<String>,
    /// What pressing it opens, and what a newer notice replaces.
    tag: String,
    /// Which app it is from.
    from: SharedString,
    says: String,
}

/// The window's hold on notices.
#[derive(Default)]
pub struct Slot {
    /// The window they are about, once it sends any.
    window: Option<AnyWindowHandle>,
    /// What each app last asked for.
    asked: HashMap<String, Attention>,
}

/// The window's own name on its notices.
const WINDOW: &str = "Isonomic";
/// Tags of the window's own notices; an app's is `app:<id>`.
const MODEL: &str = "model:";
const SERVICE: &str = "service:";
const UPDATE: &str = "update";
const APP: &str = "app:";

impl Shell {
    /// Tell the person what happens while another window is in front, and
    /// open what a notice is about when it is pressed. `live` is the
    /// engine's status.
    pub fn send_notices(
        &mut self,
        live: watch::Receiver<Live>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shell, handle) = (cx.weak_entity(), window.window_handle());
        self.notices.window = Some(handle);
        cx.on_system_notification_response(move |pressed, cx| {
            let shell = shell.clone();
            cx.activate(true);
            let _ = handle.update(cx, |_, window, cx| {
                window.activate_window();
                let _ = shell.update(cx, |shell, cx| shell.open_notice(&pressed.tag, window, cx));
            });
        });
        self.follow_services(live, cx);
    }

    /// Say each service that stops, once, and take it back when it runs.
    fn follow_services(&mut self, mut live: watch::Receiver<Live>, cx: &mut Context<Self>) {
        cx.spawn(async move |shell, cx| {
            let mut was: HashMap<String, ServiceState> = HashMap::new();
            while live.changed().await.is_ok() {
                let system = live.borrow_and_update().system.clone();
                let Some(system) = system else { continue };
                for service in system.services {
                    let before = was.insert(service.name.clone(), service.state);
                    if before == Some(service.state) {
                        continue;
                    }
                    let told = shell.update(cx, |shell, cx| match service.state {
                        ServiceState::Degraded => shell.tell(
                            Notice {
                                switches: vec![page::ENGINE.into()],
                                tag: format!("{SERVICE}{}", service.name),
                                from: WINDOW.into(),
                                says: format!("{} stopped working.", service_name(&service.name)),
                            },
                            cx,
                        ),
                        ServiceState::Healthy if before == Some(ServiceState::Degraded) => {
                            cx.dismiss_system_notification(&format!("{SERVICE}{}", service.name));
                        }
                        _ => {}
                    });
                    if told.is_err() {
                        return;
                    }
                }
            }
        })
        .detach();
    }

    /// A model download started in Settings came to its end.
    pub(crate) fn tell_download(&mut self, ended: &DownloadEnded, cx: &mut Context<Self>) {
        let says = match ended.failed {
            false => format!("{} is ready to use.", ended.name),
            true => format!("{} could not be downloaded.", ended.name),
        };
        let notice = Notice {
            switches: vec![page::DOWNLOADS.into()],
            tag: format!("{MODEL}{}", ended.model),
            from: WINDOW.into(),
            says,
        };
        self.tell(notice, cx);
    }

    /// The update `version` can be installed.
    pub(crate) fn tell_update_ready(&mut self, version: &str, cx: &mut Context<Self>) {
        let notice = Notice {
            switches: vec![page::UPDATES.into()],
            tag: UPDATE.into(),
            from: WINDOW.into(),
            says: format!("Isonomic {version} is ready to install."),
        };
        self.tell(notice, cx);
    }

    /// The app in `tab` may ask for attention it did not ask for before:
    /// said only when it asks for more.
    pub(crate) fn attention_changed(&mut self, tab: &Entity<AppTab>, cx: &mut Context<Self>) {
        let app = tab.read(cx);
        let now = app.attention();
        let manifest = app.registration().manifest();
        let (id, name) = (manifest.id.clone(), manifest.name.clone());
        let before = self.notices.asked.insert(id.clone(), now);
        let before = before.unwrap_or_default();
        if before == now {
            return;
        }
        let tag = format!("{APP}{id}");
        let says = match (before, now) {
            (_, Attention::None) => return cx.dismiss_system_notification(&tag),
            (Attention::None, Attention::Dot) => "Something is new.".to_string(),
            (Attention::Count(had), Attention::Count(has)) if has <= had => return,
            (_, Attention::Count(0)) => return,
            (_, Attention::Count(1)) => "1 thing is waiting for you.".to_string(),
            (_, Attention::Count(n)) => format!("{n} things are waiting for you."),
            _ => return,
        };
        // A count is of what waits for the person's answer.
        let mut switches = vec![app_field(&id)];
        if matches!(now, Attention::Count(_)) {
            switches.push(page::APPROVALS.into());
        }
        let notice = Notice {
            switches,
            tag,
            from: name.into(),
            says,
        };
        self.tell(notice, cx);
    }

    /// Hand `notice` to the system, unless the window is in front, its
    /// switch is off, or the switches have not been read yet.
    fn tell(&mut self, notice: Notice, cx: &mut Context<Self>) {
        let Some(window) = self.notices.window else {
            return;
        };
        if in_front(window, cx) {
            return;
        }
        let Some(model) = self.settings_model().map(|model| model.read(cx)) else {
            return;
        };
        if !model.loaded() || !notice.switches.iter().all(|kind| model.flag(kind, true)) {
            return;
        }
        let body = match model.flag(page::SHOW_CONTENT, false) {
            true => notice.says.into(),
            false => NO_CONTENT.into(),
        };
        cx.show_system_notification(SystemNotification {
            tag: notice.tag.into(),
            title: notice.from,
            body,
            actions: Vec::new(),
        });
    }

    /// Open what the notice `tag` is about.
    fn open_notice(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(app) = tag.strip_prefix(APP) {
            self.open_app(app, window, cx);
        } else if tag.starts_with(MODEL) {
            self.show_settings_page("models", window, cx);
        } else if tag.starts_with(SERVICE) {
            self.show_settings_page("engine", window, cx);
        } else if tag == UPDATE {
            self.show_settings_page("about", window, cx);
        }
    }
}

/// Whether the person is looking at the window.
fn in_front(window: AnyWindowHandle, cx: &ui::App) -> bool {
    cx.active_window() == Some(window)
}
