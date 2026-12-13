// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! How Activity is drawn: one section per app, its waiting approvals
//! first, then its tool kits, its remembered approvals and its folders.

use isonomic_proto::agents::PendingApproval;
use isonomic_proto::permissions::{KitState, KitSwitch, Permissions, RememberedApproval};
use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::label::Label;
use ui::component::spinner::Spinner;
use ui::component::theme::ActiveTheme as _;
use ui::component::{Disableable as _, Sizable as _, StyledExt as _};
use ui::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
};

use crate::activity::{
    approval_label, effect_label, kit_label, kit_state_label, remember_label, Activity, AppActivity,
};

fn id(parts: &[&str]) -> SharedString {
    SharedString::from(parts.join("-"))
}

impl Activity {
    fn waiting_row(&self, waiting: &PendingApproval, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let request = &waiting.request;
        let key = format!("{}-{}", waiting.session, request.approval);
        let mut text = v_flex()
            .min_w_0()
            .flex_1()
            .child(Label::new(request.summary.clone()).font_semibold());
        let effects: Vec<String> = request.effects.iter().map(effect_label).collect();
        let mut said = effects.join(", ");
        if let Some(scope) = &request.scope {
            said = if said.is_empty() {
                scope.label.clone()
            } else {
                format!("{said} \u{b7} {}", scope.label)
            };
        }
        if !said.is_empty() {
            text = text.child(div().text_sm().text_color(muted).child(said));
        }
        for item in &request.preview {
            text = text.child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(format!("{}: {}", item.label, item.value)),
            );
        }
        let (deny, allow) = (waiting.clone(), waiting.clone());
        h_flex()
            .id(id(&["activity-waiting", &key]))
            .test_support()
            .items_start()
            .gap_2()
            .py_2()
            .child(text)
            .child(
                Button::new(id(&["activity-deny", &key]))
                    .small()
                    .label("Deny")
                    .disabled(self.is_changing())
                    .on_click(cx.listener(move |view, _, _, cx| view.decide(&deny, false, cx))),
            )
            .child(
                Button::new(id(&["activity-allow", &key]))
                    .small()
                    .primary()
                    .label("Allow")
                    .disabled(self.is_changing())
                    .on_click(cx.listener(move |view, _, _, cx| view.decide(&allow, true, cx))),
            )
            .into_any_element()
    }

    fn kit_row(&self, app: &str, kit: &KitSwitch, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let on = kit.state == KitState::On;
        let (app_id, name) = (app.to_string(), kit.kit.clone());
        h_flex()
            .id(id(&["activity-kit", app, &kit.kit]))
            .test_support()
            .gap_2()
            .py_1()
            .child(
                v_flex()
                    .flex_1()
                    .child(Label::new(kit_label(&kit.kit)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(kit_state_label(kit.state)),
                    ),
            )
            .child(
                Button::new(id(&["activity-kit-switch", app, &kit.kit]))
                    .small()
                    .label(if on { "Turn off" } else { "Turn on" })
                    .disabled(self.is_changing())
                    .on_click(
                        cx.listener(move |view, _, _, cx| view.switch_kit(&app_id, &name, !on, cx)),
                    ),
            )
            .into_any_element()
    }

    fn remembered_row(
        &self,
        app: &str,
        approval: &RememberedApproval,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let (app_id, approval_id) = (app.to_string(), approval.id.clone());
        h_flex()
            .id(id(&["activity-remembered", app, &approval.id]))
            .test_support()
            .gap_2()
            .py_1()
            .child(
                v_flex()
                    .flex_1()
                    .child(Label::new(approval_label(approval)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(remember_label(&approval.remember)),
                    ),
            )
            .child(
                Button::new(id(&["activity-forget", app, &approval.id]))
                    .small()
                    .label("End")
                    .disabled(self.is_changing())
                    .on_click(
                        cx.listener(move |view, _, _, cx| view.forget(&app_id, &approval_id, cx)),
                    ),
            )
            .into_any_element()
    }

    fn held(&self, app: &str, held: &Permissions, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted = cx.theme().muted_foreground;
        let mut rows = Vec::new();
        for kit in &held.kits {
            rows.push(self.kit_row(app, kit, cx));
        }
        for approval in &held.approvals {
            rows.push(self.remembered_row(app, approval, cx));
        }
        if !held.folders.is_empty() {
            let count = held.folders.len();
            let said = if count == 1 {
                "1 folder linked".to_string()
            } else {
                format!("{count} folders linked")
            };
            rows.push(
                div()
                    .id(id(&["activity-folders", app]))
                    .test_support()
                    .text_sm()
                    .text_color(muted)
                    .child(said)
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .id(id(&["activity-nothing", app]))
                    .test_support()
                    .text_sm()
                    .text_color(muted)
                    .child("Nothing allowed beyond what it asked for when you opened it.")
                    .into_any_element(),
            );
        }
        rows
    }

    fn section(&self, app: &AppActivity, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut section = v_flex()
            .id(id(&["activity-app", &app.id]))
            .test_support()
            .gap_2()
            .pb_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Label::new(app.name.clone()).font_semibold());
        if let Some(error) = &app.error {
            section = section.child(
                div()
                    .id(id(&["activity-app-error", &app.id]))
                    .test_support()
                    .child(Alert::error(
                        id(&["activity-app-error-alert", &app.id]),
                        error.clone(),
                    )),
            );
        }
        if !app.waiting.is_empty() {
            let rows: Vec<_> = app
                .waiting
                .iter()
                .map(|w| self.waiting_row(w, cx))
                .collect();
            section = section
                .child(div().text_sm().text_color(muted).child("Waiting for you"))
                .children(rows);
        }
        if app.unopened {
            section = section.child(
                div()
                    .id(id(&["activity-unopened", &app.id]))
                    .test_support()
                    .text_sm()
                    .text_color(muted)
                    .child("Not opened yet, so it holds nothing."),
            );
        }
        match &app.held {
            Some(held) => {
                let rows = self.held(&app.id, held, cx);
                section
                    .child(div().text_sm().text_color(muted).child("Allowed"))
                    .children(rows)
            }
            None => section,
        }
        .into_any_element()
    }
}

impl Render for Activity {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut header = h_flex()
            .gap_2()
            .child(Label::new("Activity").font_semibold().flex_1());
        if self.is_changing() {
            // Every control that changes something is disabled meanwhile.
            header = header.child(
                h_flex()
                    .id("activity-changing")
                    .test_support()
                    .gap_2()
                    .text_sm()
                    .text_color(muted)
                    .child(Spinner::new().small())
                    .child("Saving your change\u{2026}"),
            );
        } else if self.is_reading() {
            header = header.child(
                div()
                    .id("activity-reading")
                    .test_support()
                    .child(Spinner::new().small()),
            );
        }
        header = header.child(
            Button::new("activity-refresh")
                .small()
                .ghost()
                .label("Refresh")
                .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
        );
        let mut body =
            v_flex()
                .id("activity")
                .test_support()
                .size_full()
                .overflow_y_scroll()
                .gap_4()
                .p_6()
                .child(header)
                .child(div().text_sm().text_color(muted).child(
                    "What your apps are waiting on you for, and what you have let them do.",
                ));
        if let Some(error) = self.change_error() {
            body = body.child(
                div()
                    .id("activity-error")
                    .test_support()
                    .child(Alert::error("activity-error-alert", error.to_string())),
            );
        }
        if self.apps().is_empty() {
            return body.child(
                div()
                    .id("activity-none")
                    .test_support()
                    .text_color(muted)
                    .child("No app here runs assistant conversations yet."),
            );
        }
        let sections: Vec<_> = self.apps().iter().map(|a| self.section(a, cx)).collect();
        body.children(sections)
    }
}
