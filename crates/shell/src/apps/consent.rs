// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The screen an app opens on before the person has let it in: what it
//! asks for, from its manifest, with Allow and Not now. Nothing reaches
//! the engine until the person allows it.

use isonomic_proto::manifest::Manifest;
use ui::base::{h_flex, v_flex};
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::label::Label;
use ui::component::theme::ActiveTheme as _;
use ui::component::{Icon, IconName, Sizable as _, StyledExt as _};
use ui::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, TestSupportExt as _,
};

use super::asks::{asks, Ask};
use super::AppTab;

/// What `manifest` asks for, and the person's two answers.
pub(super) fn asking(manifest: &Manifest, cx: &mut Context<AppTab>) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let icon = crate::view::catalog_icon(&manifest.icon)
        .map(Icon::from)
        .unwrap_or_else(|| Icon::new(IconName::LayoutDashboard));
    let rows: Vec<_> = asks(manifest).iter().map(|ask| row(ask, cx)).collect();
    v_flex()
        .id("app-asks")
        .test_support()
        .size_full()
        .items_center()
        .justify_center()
        .p_6()
        .child(
            v_flex()
                .max_w_128()
                .gap_4()
                .child(
                    h_flex().gap_3().child(icon.large()).child(
                        v_flex()
                            .child(
                                Label::new(format!("{} asks for", manifest.name)).font_semibold(),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(format!("Version {}", manifest.version)),
                            ),
                    ),
                )
                .child(
                    v_flex()
                        .id("app-asks-list")
                        .test_support()
                        .gap_3()
                        .children(rows),
                )
                .child(div().text_sm().text_color(muted).child(
                    "You can see and end what it holds in Activity, and it asks again \
                     before it reaches for anything more.",
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("app-asks-decline")
                                .label("Not now")
                                .on_click(cx.listener(|tab, _, _, cx| tab.decline(cx))),
                        )
                        .child(
                            Button::new("app-asks-allow")
                                .primary()
                                .label("Allow")
                                .on_click(cx.listener(|tab, _, window, cx| tab.allow(window, cx))),
                        ),
                ),
        )
        .into_any_element()
}

fn row(ask: &Ask, cx: &mut Context<AppTab>) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let mut text = v_flex()
        .min_w_0()
        .flex_1()
        .child(Label::new(ask.title.clone()));
    if let Some(detail) = &ask.detail {
        text = text.child(
            div()
                .text_sm()
                .text_color(muted)
                .child(SharedString::from(detail.clone())),
        );
    }
    h_flex()
        .id(SharedString::from(format!("app-ask-{}", ask.id)))
        .test_support()
        .items_start()
        .gap_2()
        .child(Icon::new(IconName::Check).small().text_color(muted))
        .child(text)
}

/// The screen after Not now: nothing was granted, and the person can look
/// again.
pub(super) fn declined(name: &str, cx: &mut Context<AppTab>) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .id("app-declined")
        .test_support()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .p_6()
        .child(div().text_color(muted).child(format!(
            "{name} isn\u{2019}t open. It has been given nothing."
        )))
        .child(
            Button::new("app-asks-review")
                .label("See what it asks for")
                .on_click(cx.listener(|tab, _, _, cx| tab.review(cx))),
        )
        .into_any_element()
}
