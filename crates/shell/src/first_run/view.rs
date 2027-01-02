// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! First run's layout: on the muted page fill, the wordmark,
//! the stepper, then one card holding the steps, one group per step.
//! Continue stays in a footer pinned at the foot (a recorded deviation: the
//! steps can be taller than the window). Isonomic UI's components as
//! built, its spacing and type, both themes, every action a button.

use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::copy_button::CopyButton;
use ui::component::group_box::GroupBox;
use ui::component::label::Label;
use ui::component::progress::Progress;
use ui::component::spinner::Spinner;
use ui::component::stepper::{Stepper, StepperItem};
use ui::component::theme::ActiveTheme as _;
use ui::component::{Disableable as _, Icon, IconName, Sizable as _, StyledExt as _};
use ui::extra::wordmark::Wordmark;
use ui::{
    div, tokens, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
};

use super::{FirstRun, IdStep, Memory, ModelStep};

/// An Isonomic ID shortened in the middle so it fits its line: the first
/// 16 and the last 8 characters, with an ellipsis between.
pub fn shortened(id: &str) -> String {
    const HEAD: usize = 16;
    const TAIL: usize = 8;
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= HEAD + TAIL + 1 {
        return id.to_string();
    }
    let head: String = chars[..HEAD].iter().collect();
    let tail: String = chars[chars.len() - TAIL..].iter().collect();
    format!("{head}…{tail}")
}

/// A line tests can find by `id`.
fn line(id: &'static str, text: impl Into<SharedString>) -> impl IntoElement {
    div().id(id).test_support().child(text.into())
}

impl FirstRun {
    /// How many steps are done, in order: the Capsule always is, then the
    /// memory check, the ID and the model.
    fn steps_done(&self) -> usize {
        match (&self.memory, &self.id, &self.model) {
            (Memory::Enough(_), IdStep::Ready(_), ModelStep::Installed(_)) => 4,
            (Memory::Enough(_), IdStep::Ready(_), _) => 3,
            (Memory::Enough(_), _, _) => 2,
            _ => 1,
        }
    }

    /// The download's share done, when the engine knows its size.
    fn fraction(&self) -> Option<f32> {
        match &self.model {
            ModelStep::Downloading {
                received,
                total: Some(total),
                ..
            } if *total > 0 => Some((*received as f64 / *total as f64 * 100.0) as f32),
            _ => None,
        }
    }
}

impl Render for FirstRun {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let capsule = if self.created {
            concat!(
                "A few checks before your first chat. Your Capsule was created on this ",
                computer!(),
                ": it keeps everything Isonomic stores, and everything runs here."
            )
        } else {
            concat!(
                "A few checks before your first chat. Your Capsule is on this ",
                computer!(),
                ": it keeps everything Isonomic stores, and everything runs here."
            )
        };
        let (memory_id, memory_text) = self.memory_line();

        let mut memory = GroupBox::new()
            .id("first-run-memory")
            .title(Label::new("Memory").font_semibold())
            .child(
                h_flex()
                    .gap_2()
                    .children(
                        matches!(self.memory, Memory::Checking).then(|| Spinner::new().small()),
                    )
                    .child(line(memory_id, memory_text)),
            );
        match &self.memory {
            Memory::TooLittle(_) => {
                memory = memory.child(Alert::error(
                    "memory-too-little-alert",
                    concat!(
                        "Local models need more memory than this ",
                        computer!(),
                        " has, so Isonomic can't finish setting up here."
                    ),
                ));
            }
            Memory::Failed(_) => {
                memory = memory.child(
                    h_flex().child(
                        Button::new("memory-check-again")
                            .label("Check again")
                            .on_click(cx.listener(|view, _, _, cx| view.check_memory(cx))),
                    ),
                );
            }
            _ => {}
        }

        let mut id = GroupBox::new()
            .id("first-run-id")
            .title(Label::new("Your Isonomic ID").font_semibold())
            .child(div().text_color(muted).child(concat!(
                "Your ID is how your apps, and later your other devices, know it's you. \
                     It's made on this ",
                computer!(),
                " and its key stays here."
            )));
        match &self.id {
            IdStep::Waiting => {
                id = id.child(line("id-waiting", "Made once the memory check passes."));
            }
            IdStep::Creating => {
                id = id.child(
                    h_flex()
                        .gap_2()
                        .child(Spinner::new().small())
                        .child(line("id-creating", "Creating your ID")),
                );
            }
            IdStep::Ready(value) => {
                id = id.child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .id("id-ready")
                                .test_support()
                                .font_family(theme.mono_font_family.clone())
                                // Shortened in the middle; the copy button
                                // beside it copies the whole ID.
                                .child(SharedString::from(shortened(value))),
                        )
                        .child(
                            CopyButton::new("id-copy")
                                .value(value.clone())
                                .tooltip("Copy your ID")
                                .accessibility_label("Copy your Isonomic ID"),
                        ),
                );
            }
            IdStep::Failed(error) => {
                id = id
                    .child(
                        div().id("id-failed").test_support().child(
                            Alert::error("id-failed-alert", error.clone())
                                .title("Isonomic couldn't create your ID"),
                        ),
                    )
                    .child(
                        h_flex().child(
                            Button::new("id-retry")
                                .label("Try again")
                                .on_click(cx.listener(|view, _, _, cx| view.retry_identity(cx))),
                        ),
                    );
            }
        }

        let mut model = GroupBox::new()
            .id("first-run-model")
            .title(Label::new("Local model").font_semibold());
        if let Some((id, text)) = self.model_line() {
            model = model.child(
                h_flex()
                    .gap_2()
                    .children(
                        matches!(self.model, ModelStep::Choosing).then(|| Spinner::new().small()),
                    )
                    .child(line(id, text)),
            );
        } else {
            model = model.child(
                div()
                    .text_color(muted)
                    .child("Chosen once your ID is made."),
            );
        }
        match &self.model {
            ModelStep::Ready(_) => {
                model = model.child(
                    h_flex().child(
                        Button::new("model-download")
                            .primary()
                            .label("Download")
                            .on_click(cx.listener(|view, _, _, cx| view.start_download(cx))),
                    ),
                );
            }
            ModelStep::Downloading { .. } => {
                let progress = match self.fraction() {
                    Some(value) => Progress::new("model-progress").value(value),
                    None => Progress::new("model-progress").loading(true),
                };
                model = model
                    .child(progress.accessibility_label("Model download"))
                    .child(
                        h_flex().child(
                            Button::new("model-cancel")
                                .label("Cancel download")
                                .on_click(cx.listener(|view, _, _, cx| view.cancel_download(cx))),
                        ),
                    );
            }
            ModelStep::Failed { .. } => {
                model = model.child(
                    h_flex().child(
                        Button::new("model-retry")
                            .label("Try again")
                            .on_click(cx.listener(|view, _, _, cx| view.start_download(cx))),
                    ),
                );
            }
            _ => {}
        }

        let ready = self.ready();
        // The design's card: white, a 1 px border, 16 radius, 28 padding,
        // 14 between its children, a medium shadow, 600 wide.
        let mut card = v_flex()
            .id("first-run-card")
            .test_support()
            .w_full()
            .max_w(tokens::card_width())
            .p_7()
            .gap_3p5()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded_2xl()
            .shadow_md()
            .child(
                div()
                    .text_color(muted)
                    .child(line("capsule-ready", capsule)),
            )
            .child(memory)
            .child(id)
            .child(model);
        if let Some(error) = &self.error {
            card = card.child(div().id("first-run-failed").test_support().child(
                Alert::error("first-run-failed-alert", error.clone()).title("Couldn't finish"),
            ));
        }
        // The page: wordmark, stepper, card, 20 apart and centred.
        let page = v_flex()
            .w_full()
            .max_w(tokens::card_width())
            .items_center()
            .gap_4()
            .child(
                // The brand's wordmark: "Isonomic" in the sans, Regular.
                div()
                    .id("first-run-wordmark")
                    .test_support()
                    .child(Wordmark::new().size(tokens::wordmark_size())),
            )
            .child(
                // Only finished steps are filled, each with a check: the step
                // being worked on and the ones after it are not, so the
                // stepper reads as progress.
                Stepper::new("first-run-steps")
                    .w_full()
                    .disabled(true)
                    .selected_index(self.steps_done() - 1)
                    .items(
                        ["Capsule", "Memory", "Isonomic ID", "Local model"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                let item = StepperItem::new().child(label);
                                if i < self.steps_done() {
                                    item.icon(Icon::from(IconName::Check))
                                } else {
                                    item
                                }
                            }),
                    ),
            )
            .child(card);
        let footer = h_flex()
            .id("first-run-footer")
            .test_support()
            .w_full()
            .justify_center()
            .p_4()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .w_full()
                    .max_w(tokens::card_width())
                    .justify_end()
                    .child(
                        Button::new("first-run-continue")
                            .primary()
                            .label(if self.finishing {
                                "Finishing"
                            } else {
                                "Continue"
                            })
                            .disabled(!ready || self.finishing)
                            .on_click(cx.listener(|view, _, _, cx| view.finish(cx))),
                    ),
            );
        // The steps scroll; Continue stays in view at the foot.
        v_flex()
            .id("first-run")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .id("first-run-steps-body")
                    .flex_1()
                    .w_full()
                    .items_center()
                    .p_4()
                    .overflow_y_scroll()
                    .child(page),
            )
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::shortened;

    #[test]
    fn a_long_id_is_shortened_in_the_middle_and_a_short_one_is_not() {
        let id = "did:iso:3f9c0a7e1b2d4c5f8e6a7b9c0d1e2f3a3f9c0a7e1b2d4c5f8e6a7b9c0d1e2f3a";
        let short = shortened(id);
        assert_eq!(short, "did:iso:3f9c0a7e…0d1e2f3a");
        assert!(short.chars().count() < 30);
        assert_eq!(shortened("did:iso:abc"), "did:iso:abc");
    }
}
