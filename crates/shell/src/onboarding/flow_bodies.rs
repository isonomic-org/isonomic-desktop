// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What is in each later step's panel, under its heading. Every control
//! is Isonomic UI's: its buttons, switches, tabs, inputs and
//! alerts. What they show and keep is the backend's (`calls`); the two
//! lists are in `flow_lists`.

use ui::assets::IconName;
use ui::component::button::Button;
use ui::component::{Icon, Size};
use ui::onboarding::sign_in::{self as fourth};
use ui::onboarding::steps::{self as design};
use ui::onboarding::terms::{self as shared};
use ui::onboarding::OnboardingText as _;
use ui::onboarding::{self as page};
use ui::{
    div, px, AnyElement, Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, SharedString, Styled as _,
};

use super::steps;
use super::Onboarding;

pub(super) fn card() -> Div {
    let (pad_x, pad_y) = fourth::CARD_PAD;
    // The design's padding has the border in it.
    div()
        .w_full()
        .px(px(pad_x - 1.))
        .py(px(pad_y - 1.))
        .rounded(px(fourth::CARD_CORNER))
        .border_1()
        .border_color(page::hairline())
        .flex()
        .flex_col()
}

pub(super) fn text(size: (f32, f32)) -> Div {
    div().text_pair(size.0, size.1)
}

pub(super) fn caption(words: &'static str) -> Div {
    text(fourth::CAPTION)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fourth::faint())
        .child(words)
}

/// One of the design's icons, at the size it has in a button.
pub(super) fn icon(name: IconName) -> Icon {
    Icon::from(name).size(px(design::ICON))
}

/// Something pressed: a press on it is a press, not the start of moving
/// the window.
pub(super) fn held(control: impl IntoElement) -> Div {
    div()
        .flex_none()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(control)
}

/// An outlined button, as tall as the design's, with an icon before its
/// label if it has one.
pub(super) fn outlined(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    before: Option<IconName>,
) -> Button {
    let button = Button::new(id)
        .outline()
        .label(label)
        .h(px(design::BUTTON))
        .px(px(design::BUTTON_PAD));
    match before {
        Some(name) => button
            .icon(icon(name))
            .icon_size(Size::Size(px(design::ICON))),
        None => button,
    }
}

/// A note: a grey card with the "i" beside its title and its words. The
/// library's alert pins its icon to the top at its own size, so the card
/// is laid out here, with the library's icon.
pub(super) fn note(
    id: &'static str,
    (title, words): (impl Into<SharedString>, impl Into<SharedString>),
) -> impl IntoElement {
    let (pad_x, pad_y) = fourth::CARD_PAD;
    div()
        .id(id)
        .w_full()
        .px(px(pad_x - 1.))
        .py(px(pad_y - 1.))
        .flex()
        .items_center()
        .gap_3()
        .rounded(px(fourth::CARD_CORNER))
        .border_1()
        .border_color(page::hairline())
        .bg(design::field())
        .child(
            Icon::from(IconName::Information)
                .size(px(design::NOTE_ICON))
                .flex_none()
                .text_color(page::ink()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    text(design::NOTE_TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(page::ink())
                        .child(title.into()),
                )
                .child(
                    text(design::NOTE_TEXT)
                        .text_color(fourth::faint())
                        .child(words.into()),
                ),
        )
}

/// A name with a line about it under it.
pub(super) fn named(name: impl Into<SharedString>, about: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            text(fourth::ROW_TITLE)
                .font_weight(FontWeight::MEDIUM)
                .text_color(page::ink())
                .child(name.into()),
        )
        .child(
            text(design::SMALL)
                .text_color(fourth::faint())
                .child(about.into()),
        )
}

impl Onboarding {
    /// What the step after "Sign in to Isonomic" says, by what was chosen
    /// there.
    pub(super) fn created_says(&self) -> &'static steps::Created {
        match (&self.signed_in, self.restored) {
            (Some(_), true) => &steps::SIGNED_IN_RESTORED,
            (Some(_), false) => &steps::SIGNED_IN,
            (None, true) => &steps::RESTORED,
            (None, false) if self.accounts.available() => &steps::LOCAL,
            (None, false) => &steps::LOCAL_ONLY,
        }
    }

    fn created(&self, cx: &mut Context<Self>) -> AnyElement {
        let says = self.created_says();
        let id = self.id().unwrap_or_default();
        div()
            .w_full()
            .child(
                card()
                    .gap_2()
                    .bg(design::field())
                    .child(caption(says.caption))
                    .child(
                        // The address, with its button in its box.
                        div()
                            .w_full()
                            .pl_3()
                            .pr(px(design::ADDRESS_PAD))
                            .py(px(design::ADDRESS_PAD))
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(px(shared::ACTION_CORNER))
                            .border_1()
                            .border_color(shared::outline())
                            .bg(page::page())
                            .child(
                                text(fourth::ROW_TEXT)
                                    .flex_1()
                                    .font_family(shared::MONO)
                                    .text_color(page::ink())
                                    .child(id),
                            )
                            .child(held(
                                outlined(
                                    "onboarding-copy",
                                    if self.copied { "Copied" } else { "Copy" },
                                    None,
                                )
                                .on_click(cx.listener(|view, _, _, cx| view.copy_id(cx))),
                            )),
                    )
                    .child(
                        text(design::SMALL)
                            .max_w(px(design::NOTE_WIDE))
                            .text_color(fourth::faint())
                            .child(says.note),
                    ),
            )
            .into_any_element()
    }

    fn finish(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<_> = steps::RESIDENCY
            .iter()
            .enumerate()
            .map(|(index, (name, about, _))| {
                let row = div()
                    .w_full()
                    .py_4()
                    .flex()
                    .items_start()
                    .gap_3()
                    .border_color(page::hairline())
                    .child(named(*name, *about).max_w(px(design::SETTING_WIDE)))
                    .child(div().flex_1())
                    .child(self.switch(
                        steps::FINISH,
                        index,
                        (
                            self.residency[index],
                            index == 0 && self.backend.starts_at_login().is_none(),
                        ),
                        cx,
                    ));
                if index == 0 {
                    row
                } else {
                    row.border_t_1()
                }
            })
            .collect();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_5()
            .child(card().py_1p5().children(rows))
            .child(note("onboarding-finish-note", steps::AFTER))
            .into_any_element()
    }

    /// The body of step `index`'s panel.
    pub(super) fn body(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        match index {
            steps::CREATED => self.created(cx),
            steps::PASSKEY => self.passkey_body(cx),
            steps::MODELS => self.models_list(cx),
            steps::LINKS => self.links_list(cx),
            _ => self.finish(cx),
        }
    }
}
