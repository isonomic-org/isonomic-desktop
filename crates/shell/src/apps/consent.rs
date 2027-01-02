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
use ui::component::StyledExt as _;
use ui::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, Window,
};

use super::asks::{asks, Approved, Ask};
use super::{AppState, AppTab};

impl AppTab {
    pub(super) fn prior_approval(&self) -> Option<Approved> {
        let manifest = self.registration.manifest();
        if self.host.fixture {
            Some(Approved::fixture(manifest))
        } else {
            Approved::prior(self.host.settings.as_ref(), manifest)
        }
    }

    /// Grant the token if there is none yet, and build the app. The task
    /// ends once the engine has answered.
    pub(super) fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        if !matches!(self.state, AppState::Closed | AppState::Failed(_)) {
            return Task::ready(());
        }
        if let Some(client) = self.granted() {
            self.open(client, window, cx);
            return Task::ready(());
        }
        let Some(approved) = self.prior_approval() else {
            self.state = AppState::Reviewing;
            cx.notify();
            return Task::ready(());
        };
        self.start_grant(approved, window, cx)
    }

    pub(super) fn start_grant(
        &mut self,
        approved: Approved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let request = self.grant_request.begin();
        self.state = AppState::Granting;
        cx.notify();
        let pending = self.grant(approved, cx);
        let asking = pending.as_ref().clone();
        self.waiter = Some(pending);
        cx.spawn_in(window, async move |tab, cx| {
            let granted = asking.await;
            let _ = tab.update_in(cx, |tab, window, cx| {
                if !tab.grant_request.accepts(request, &tab.state) {
                    return;
                }
                tab.waiter = None;
                match granted {
                    Ok(client) => tab.open(client, window, cx),
                    Err(error) => {
                        tab.state = AppState::Failed(error);
                        cx.notify();
                    }
                }
            });
        })
    }

    fn allow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.state, AppState::Reviewing) {
            return;
        }
        let approved = Approved::allow(self.host.settings.as_ref(), self.registration.manifest());
        self.behind = false;
        if let Some(client) = self.granted() {
            self.open(client, window, cx);
        } else {
            self.start_grant(approved, window, cx).detach();
        }
    }

    fn decline(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, AppState::Reviewing) {
            self.pending_links.clear();
            self.pending_files.clear();
            self.state = AppState::Declined;
            cx.notify();
        }
    }

    fn review(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, AppState::Declined) {
            self.state = AppState::Reviewing;
            cx.notify();
        }
    }
}

/// What `manifest` asks for, and the person's two answers.
pub(super) fn asking(manifest: &Manifest, cx: &mut Context<AppTab>) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let rows: Vec<_> = asks(manifest).iter().map(|ask| row(ask, cx)).collect();
    v_flex()
        .id("app-asks")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .p_6()
        .child(
            v_flex()
                .flex_none()
                .gap_4()
                .child(
                    h_flex().child(
                        v_flex()
                            .child(
                                Label::new(format!("{} asks for", manifest.name)).font_semibold(),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(format!("{} · Version {}", manifest.id, manifest.version)),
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
                    "Allow this access on this device? You’ll be asked again if the app requests more.",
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
            "{name} isn\u{2019}t open. No new access was granted."
        )))
        .child(
            Button::new("app-asks-review")
                .label("See what it asks for")
                .on_click(cx.listener(|tab, _, _, cx| tab.review(cx))),
        )
        .into_any_element()
}

/// One tab can close and request access again while its old answer is pending.
#[derive(Default)]
pub(super) struct GrantRequest(u64);

impl GrantRequest {
    pub(super) fn begin(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }

    pub(super) fn accepts(&self, request: u64, state: &AppState) -> bool {
        self.0 == request && matches!(state, AppState::Granting)
    }
}

#[test]
fn reopening_does_not_accept_an_earlier_grant_or_refusal() {
    let mut tab = GrantRequest::default();
    let old = tab.begin();
    assert!(!tab.accepts(old, &AppState::Closed));
    let current = tab.begin();
    assert!(!tab.accepts(old, &AppState::Granting));
    assert!(tab.accepts(current, &AppState::Granting));
    assert!(!tab.accepts(current, &AppState::Declined));
}

#[cfg(test)]
#[path = "grant_tests.rs"]
mod grant_tests;
