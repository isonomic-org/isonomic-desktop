// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The treatments every page shares, built once: a row that is not
//! available yet or comes later, loading placeholders, an empty list, a
//! failed call, and the engine not running. Each says its state in words
//! as well as colour, and a row that cannot be used still says why.

use std::rc::Rc;

use ui::component::alert::Alert;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::skeleton::Skeleton;
use ui::component::Sizable as _;
use ui::extra::common::Tone;
use ui::extra::empty_state_panel::{EmptyReason, EmptyStatePanel};
use ui::extra::explained_tooltip::ExplainedTooltip;
use ui::extra::status_badge::StatusBadge;
use ui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _, Window,
};

/// What a press does.
pub type Action = Rc<dyn Fn(&mut Window, &mut App)>;

/// The word on a row that is part of this version but waits on the engine
/// or on a part of the library that is not there yet.
pub const NOT_AVAILABLE: &str = "Not available yet";

/// The word on a row that comes in a later version.
pub const LATER: &str = "Later";

/// Said at the top of a page that needs the engine while it is not
/// running.
pub const OFFLINE: &str = "The engine is not running.";

/// The button that goes to the Engine page from that banner.
pub const OPEN_ENGINE: &str = "Open Engine";

/// Why a part of Settings that is not built yet shows nothing.
pub const NOT_BUILT: &str = "This part of Settings is not built yet.";

/// A row of this version that cannot work yet: dimmed, not actionable,
/// with "Not available yet" and, on hover or focus, `why` in plain words
/// ("This needs an engine update"). Its caller names the missing call in a
/// comment.
pub fn not_available(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    why: impl Into<SharedString>,
) -> SettingItem {
    unusable(id.into(), title.into(), NOT_AVAILABLE, why.into())
}

/// A row for a later version, drawn only where the design draws it.
pub fn later(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    why: impl Into<SharedString>,
) -> SettingItem {
    unusable(id.into(), title.into(), LATER, why.into())
}

fn unusable(
    id: SharedString,
    title: SharedString,
    word: &'static str,
    why: SharedString,
) -> SettingItem {
    let keywords = [title.clone()];
    let badge_title = title.clone();
    // Found in tests by `id`.
    let field = SettingField::render(move |_, _, _| {
        let badge_id = SharedString::from(format!("{id}-badge"));
        let badge = StatusBadge::new(ElementId::from(badge_id), word).tone(Tone::Neutral);
        let explained = ExplainedTooltip::new(
            ElementId::from(SharedString::from(format!("{id}-why"))),
            badge,
            badge_title.clone(),
        )
        .off_because(why.clone());
        ui::div().id(id.clone()).test_support().child(explained)
    });
    SettingItem::new(title, field)
        .disabled(true)
        .keywords(keywords)
}

/// Placeholders for values not read yet: the rows keep their titles,
/// nothing spins for the whole page.
pub fn loading(id: impl Into<ElementId>, what: impl Into<SharedString>) -> impl IntoElement {
    ui::base::v_flex()
        .w_full()
        .gap_2()
        .child(Skeleton::new().w_full().h_4().loading_label(id, what))
        .child(Skeleton::new().secondary().w_full().h_4())
}

/// A list with nothing in it: one line and, where it helps, one action.
pub fn empty(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    action: Option<(SharedString, Action)>,
) -> impl IntoElement {
    let panel = EmptyStatePanel::new(id, EmptyReason::Fresh, title, body).compact(true);
    match action {
        Some((label, act)) => panel.primary(label, move |window, cx| act(window, cx)),
        None => panel,
    }
}

/// A call that failed: the engine's words as it gave them, and Retry.
pub fn failed(
    id: impl Into<SharedString>,
    message: impl Into<SharedString>,
    retry: Action,
) -> impl IntoElement {
    let id = id.into();
    ui::base::v_flex()
        .w_full()
        .gap_2()
        .child(Alert::error(ElementId::from(id.clone()), message.into()))
        .child(
            Button::new(ElementId::from(SharedString::from(format!("{id}-retry"))))
                .label("Retry")
                .small()
                .outline()
                .on_click(move |_, window, cx| retry(window, cx)),
        )
}

/// The banner at the top of a page that needs the engine while it is not
/// running, with a way to the Engine page. What the window keeps itself
/// still works under it.
pub fn offline(open_engine: Action) -> impl IntoElement {
    ui::base::v_flex()
        .id("settings-offline")
        .test_support()
        .w_full()
        .gap_2()
        .child(Alert::warning("settings-offline-alert", OFFLINE))
        .child(
            Button::new("settings-open-engine")
                .label(OPEN_ENGINE)
                .small()
                .outline()
                .on_click(move |_, window, cx| open_engine(window, cx)),
        )
}

/// A section that holds nothing yet, found in tests by `id`.
pub fn not_built(id: SharedString) -> impl IntoElement {
    let panel_id = SharedString::from(format!("{id}-panel"));
    ui::div().id(id).test_support().w_full().child(
        EmptyStatePanel::new(panel_id, EmptyReason::Fresh, NOT_AVAILABLE, NOT_BUILT)
            .compact(true)
            .bare(true),
    )
}
