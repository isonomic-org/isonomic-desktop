// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Engine: its services as the engine reports them, live; Retry on a
//! degraded one and its last lines; starting at login and staying when the
//! window closes (the same settings as General's); the versions; a file of
//! diagnostics; and restarting the engine.
//!
//! The services come from the client's watch on `system.subscribe`, so the
//! page follows them without asking. Everything goes through the SDK's
//! client: `system.retry`, `system.logs`, `system.shutdown`.

use std::rc::Rc;
use ui::assets::IconName;

use isonomic_proto::{ServiceState, ServiceStatus};
use ui::base::h_flex;
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::copy_button::CopyButton;
use ui::component::description_list::DescriptionList;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::{
    div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    TestSupportExt as _,
};

use super::super::dialogs::{confirm, logs};
use super::super::{ids, states};
use super::{general, PageInputs};

pub const PAGE: &str = "engine";

/// Ids of the page's parts.
/// Controls by name.
pub const VERSIONS: &str = "versions";
pub const DIAGNOSTICS: &str = "diagnostics";
pub const RESTART: &str = "restart";
pub const FIRST: &str = VERSIONS;

/// The id the services are drawn under: `settings.engine.services`.
pub fn services_id() -> SharedString {
    ids::section(PAGE, "Services")
}

/// The window's version, as built.
pub const WINDOW_VERSION: &str = env!("CARGO_PKG_VERSION");

/// This build's number, as releases are numbered; `None` in a build made
/// without one.
pub const WINDOW_BUILD: Option<&str> = option_env!("ISONOMIC_BUILD_NUMBER");

/// The window's version as update messages write it, "0.9.0 (335)", so an
/// update that was installed shows; the bare version without a number.
pub fn window_version() -> String {
    match WINDOW_BUILD.filter(|build| !build.is_empty() && *build != "dev") {
        Some(build) => format!("{WINDOW_VERSION} ({build})"),
        None => WINDOW_VERSION.to_string(),
    }
}

/// What a person calls a service; the technical name when there is no
/// plainer one.
pub fn plain_name(service: &str) -> String {
    match service {
        "postgres" => "Database".into(),
        "valkey" | "cache" => "Cache".into(),
        "qdrant" | "vector" => "Search index".into(),
        "models" | "llama" | "inference" => "Model server".into(),
        "storage" | "files" | "objects" => "File storage".into(),
        "connections" | "connectors" => "Connections".into(),
        other => other.to_string(),
    }
}

/// A service's state in a word, and how it reads at a glance. One starting
/// again after it was healthy is restarting.
pub fn state_word(status: &ServiceStatus) -> (&'static str, Tone) {
    match status.state {
        ServiceState::Healthy => ("Healthy", Tone::Success),
        ServiceState::Starting if status.last_healthy_unix.is_some() => ("Restarting", Tone::Info),
        ServiceState::Starting => ("Starting", Tone::Info),
        ServiceState::Degraded => ("Degraded", Tone::Danger),
        ServiceState::Stopped => ("Stopped", Tone::Neutral),
    }
}

/// The id of a service's row, `settings.engine.service.postgres`, or of a
/// part of it (`retry`, `log`) when `part` is not empty.
pub fn service_id(service: &str, part: &str) -> SharedString {
    let row = ids::control(PAGE, &format!("service.{service}"));
    if part.is_empty() {
        row
    } else {
        ids::part(&row, part)
    }
}

/// The rows of the section `title`, or `None` when it is not Engine's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Services" => services(inputs),
        "Startup" => vec![
            general::at_login(
                inputs,
                PAGE,
                "Start the engine at login",
                "The engine starts when you sign in, so apps are ready.",
            ),
            general::keep_running(&inputs.model),
        ],
        "Performance" => vec![states::later(
            ids::control(PAGE, "resource-profile"),
            "Resource profile",
            "Comes in a later version.",
        )],
        "Diagnostics" => vec![versions(PAGE, inputs), diagnostics(inputs), restart(inputs)],
        _ => return None,
    };
    Some(items)
}

/// One row per service, or why there are none.
fn services(inputs: &PageInputs) -> Vec<SettingItem> {
    if inputs.engine.is_none() {
        return vec![states::not_available(
            services_id(),
            "Services",
            "This window was opened without the engine.",
        )
        .keywords(["Services", "Engine"])];
    }
    if inputs.offline {
        return vec![SettingItem::render(|_, _, _| {
            div().id(services_id()).test_support().w_full().child(
                div()
                    .id(ids::part(&services_id(), "offline"))
                    .test_support()
                    .child(Alert::warning(
                        ids::part(&services_id(), "offline-alert"),
                        states::OFFLINE,
                    )),
            )
        })
        .keywords(["Services", "Engine"])];
    }
    let Some(system) = inputs.live.system.clone() else {
        return vec![SettingItem::render(|_, _, _| {
            div()
                .id(services_id())
                .test_support()
                .w_full()
                .child(states::loading(
                    ids::part(&services_id(), "loading"),
                    "Services",
                ))
        })
        .keywords(["Services", "Engine"])];
    };
    if system.services.is_empty() {
        return vec![SettingItem::render(|_, _, _| {
            div()
                .id(services_id())
                .test_support()
                .w_full()
                .child(states::empty(
                    ids::part(&services_id(), "empty"),
                    IconName::ServerDns,
                    "No services",
                    "The engine reports no services.",
                    None,
                ))
        })];
    }
    system
        .services
        .iter()
        .enumerate()
        .map(|(ix, status)| service_row(ix == 0, status, inputs))
        .collect()
}

fn service_row(first: bool, status: &ServiceStatus, inputs: &PageInputs) -> SettingItem {
    let name = plain_name(&status.name);
    let service = status.name.clone();
    let (word, tone) = state_word(status);
    let degraded = status.state == ServiceState::Degraded;
    let retrying = inputs.ops.retrying.contains(&service);
    let failed = inputs
        .ops
        .retry_failed
        .as_ref()
        .filter(|(failed, _)| *failed == service)
        .map(|(_, why)| why.clone());
    let (view, engine) = (inputs.view.clone(), inputs.engine.clone());
    let field = SettingField::render(move |_, _, cx| {
        let badge = states::badge(service_id(&service, "state"), word, tone, cx);
        let retry = degraded.then(|| {
            let (view, service) = (view.clone(), service.clone());
            Button::new(service_id(&service, "retry"))
                .label("Retry")
                .small()
                .loading(retrying)
                .disabled(retrying)
                .on_click(move |_, _, cx| {
                    let _ = view.update(cx, |view, cx| view.retry(service.clone(), cx));
                })
        });
        let open_log = engine.clone().map(|engine| {
            let (service, label) = (service.clone(), SharedString::from(plain_name(&service)));
            Button::new(service_id(&service, "log"))
                .label("View log")
                .small()
                .ghost()
                .on_click(move |_, window, cx| {
                    let live = engine.live();
                    let source: std::sync::Arc<dyn crate::logs::LogSource> = engine.clone();
                    logs::open(service.clone(), label.clone(), source, live, window, cx);
                })
        });
        let row = h_flex()
            .id(service_id(&service, ""))
            .test_support()
            .gap_2()
            .items_center()
            .child(badge)
            .children(retry)
            .children(open_log);
        if first {
            div()
                .id(services_id())
                .test_support()
                .child(row)
                .into_any_element()
        } else {
            row.into_any_element()
        }
    });
    let description = match failed {
        Some(why) => SharedString::from(why),
        None if status.restart_count > 0 => SharedString::from(format!(
            "Runs as {}. Restarted {} times.",
            status.name, status.restart_count
        )),
        None => SharedString::from(format!("Runs as {}.", status.name)),
    };
    SettingItem::new(name.clone(), field)
        .description(description)
        .keywords([name, status.name.clone(), "Services".into()])
}

/// The window's and the engine's versions, with a way to copy them.
pub fn versions(page: &'static str, inputs: &PageInputs) -> SettingItem {
    let id = ids::control(page, VERSIONS);
    let engine_version = inputs.live.engine.clone();
    SettingItem::render(move |_, _, _| {
        let engine = engine_version
            .clone()
            .unwrap_or_else(|| states::NOT_AVAILABLE.to_string());
        let list = DescriptionList::new()
            .columns(1)
            .item("Isonomic Desktop", window_version(), 1)
            .item("Engine", engine.clone(), 1);
        let copied = format!("Isonomic Desktop {}\nEngine {engine}", window_version());
        div()
            .id(id.clone())
            .test_support()
            .w_full()
            .child(list)
            .child(
                CopyButton::new(ids::part(&id, "copy"))
                    .label("Copy versions")
                    .value(copied),
            )
    })
    .keywords([
        "Version",
        "Engine version",
        "Window version",
        "About & updates",
    ])
}

fn diagnostics(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let busy = inputs.ops.collecting;
    let said = inputs.ops.diagnostics.clone();
    let usable = inputs.engine.is_some();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        div()
            .id(ids::control(PAGE, DIAGNOSTICS))
            .test_support()
            .child(
                Button::new(ids::part(&ids::control(PAGE, DIAGNOSTICS), "button"))
                    .label("Collect diagnostics")
                    .loading(busy)
                    .disabled(busy || !usable)
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| view.collect_diagnostics(cx));
                    }),
            )
    });
    let description = said.unwrap_or_else(|| {
        "Each service\u{2019}s last lines and the engine\u{2019}s status, in one file you choose."
            .into()
    });
    SettingItem::new("Collect diagnostics into a file", field)
        .description(SharedString::from(description))
        .keywords(["Diagnostics", "Logs"])
}

fn restart(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let busy = inputs.ops.restarting;
    let usable = inputs.engine.is_some() && !inputs.offline;
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        div().id(ids::control(PAGE, RESTART)).test_support().child(
            Button::new(ids::part(&ids::control(PAGE, RESTART), "button"))
                .label("Restart the engine")
                .loading(busy)
                .disabled(busy || !usable)
                .on_click(move |_, window, cx| {
                    let view = view.clone();
                    confirm::open(
                        ids::control(PAGE, "restart-dialog"),
                        "Restart the engine?",
                        "Apps pause while it restarts, and any task running now stops.",
                        "Restart",
                        Rc::new(move |_, cx| {
                            let _ = view.update(cx, |view, cx| view.restart_engine(cx));
                        }),
                        window,
                        cx,
                    );
                }),
        )
    });
    let description = match &inputs.ops.restart_failed {
        Some(why) => SharedString::from(why.clone()),
        None => SharedString::from("Stops the engine in order and starts it again."),
    };
    SettingItem::new("Restart the engine", field)
        .description(description)
        .keywords(["Restart", "Engine"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: ServiceState, last_healthy: Option<i64>) -> ServiceStatus {
        ServiceStatus {
            name: "postgres".into(),
            tier: 1,
            state,
            restart_count: 0,
            last_healthy_unix: last_healthy,
        }
    }

    #[test]
    fn starting_again_after_being_healthy_reads_as_restarting() {
        let word = |state, last_healthy| state_word(&status(state, last_healthy)).0;
        assert_eq!(word(ServiceState::Starting, None), "Starting");
        assert_eq!(word(ServiceState::Starting, Some(1)), "Restarting");
        assert_eq!(word(ServiceState::Healthy, Some(1)), "Healthy");
        assert_eq!(word(ServiceState::Degraded, Some(1)), "Degraded");
        assert_eq!(word(ServiceState::Stopped, Some(1)), "Stopped");
    }
}
