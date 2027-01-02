// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The treatments every page shares, built once: a row that is not
//! available yet or comes later, loading placeholders, an empty list, a
//! failed call, and the engine not running. Each says its state in words
//! as well as colour, and a row that cannot be used still says why.

use std::rc::Rc;

use super::ids;
use ui::component::alert::Alert;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::skeleton::Skeleton;
use ui::component::theme::ActiveTheme as _;
use ui::component::Sizable as _;
use ui::extra::common::Tone;
use ui::extra::empty_state_panel::{EmptyReason, EmptyStatePanel};
use ui::extra::explained_tooltip::ExplainedTooltip;
use ui::extra::status_badge::StatusBadge;
use ui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, TestSupportExt as _, Window,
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
    unusable(id.into(), title.into(), NOT_AVAILABLE, why.into()).id(ElementId::Integer(LATER_MARK))
}

/// The word on a row the engine keeps, while it is not running.
pub const UNREAD: &str = "Couldn\u{2019}t be read";

/// Why such a row shows nothing.
pub const UNREAD_OFFLINE: &str = "The engine keeps this, and it is not running.";

/// A row the engine keeps, drawn while it is not running: dimmed, with
/// "Couldn't be read" and the reason, instead of loading for ever.
pub fn unread_offline(id: impl Into<SharedString>, title: impl Into<SharedString>) -> SettingItem {
    unusable(id.into(), title.into(), UNREAD, UNREAD_OFFLINE.into())
}

/// A row for a later version. The window leaves it out, as the design
/// has no such rows; only its tests draw it (`Settings::show_left_out`).
pub fn later(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    why: impl Into<SharedString>,
) -> SettingItem {
    unusable(id.into(), title.into(), LATER, why.into()).id(ElementId::Integer(LATER_MARK))
}

fn unusable(
    id: SharedString,
    title: SharedString,
    word: &'static str,
    why: SharedString,
) -> SettingItem {
    let keywords = [title.clone()];
    let badge_title = title.clone();
    let field = SettingField::render(move |_, window, cx| {
        let shown = self::why(
            ids::part(&id, "tooltip"),
            badge("badge", word, Tone::Neutral, cx),
            badge_title.clone(),
            why.clone(),
            window,
            cx,
        );
        findable(id.clone(), findable(ids::part(&id, "why"), shown))
    });
    SettingItem::new(title, field)
        .disabled(true)
        .keywords(keywords)
}

/// What marks an unimplemented row, so the window can leave it out.
/// The library gives a row of drawn content no element id of its own, so
/// the mark names nothing on screen.
const LATER_MARK: u64 = u64::MAX;

/// Is `item` an unimplemented row ([`later`] or [`not_available`])?
pub fn is_placeholder(item: &SettingItem) -> bool {
    let id = match item {
        SettingItem::Item { id, .. }
        | SettingItem::Element { id, .. }
        | SettingItem::Link { id, .. } => id,
    };
    matches!(id, Some(ElementId::Integer(LATER_MARK)))
}

/// A status in a word. The tone is in its fill and its dot, and the word
/// is in the ink of the page, which is dark enough to read on every tone.
pub fn badge(
    id: impl Into<ElementId>,
    word: impl Into<SharedString>,
    tone: Tone,
    cx: &App,
) -> StatusBadge {
    let badge = StatusBadge::new(id, word)
        .tone(tone)
        .text_color(cx.theme().foreground);
    match tone {
        Tone::Neutral => badge,
        _ => badge.dot(),
    }
}

/// `control`, which is off, with the reason on hover, and under it while
/// Tab is there. The library draws a reason on one line and cuts it, so it
/// is given as the note's body, which wraps. `id` is the only one of its
/// kind in the window.
pub fn why(
    id: impl Into<SharedString>,
    control: impl IntoElement,
    title: impl Into<SharedString>,
    reason: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let (id, reason) = (id.into(), reason.into());
    let focus = window
        .use_keyed_state(ids::part(&id, "focus"), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let shown = focus.is_focused(window).then(|| {
        ui::div()
            .text_sm()
            .text_color(cx.theme().foreground)
            .child(reason.clone())
    });
    ui::base::v_flex()
        .track_focus(&focus)
        .items_end()
        .gap_1()
        .child(ExplainedTooltip::new(id, control, title).body(reason))
        .children(shown)
}

/// Placeholders for values not read yet: the rows keep their titles,
/// nothing spins for the whole page.
pub fn loading(id: impl Into<SharedString>, what: impl Into<SharedString>) -> impl IntoElement {
    let id = id.into();
    let skeletons = ui::base::v_flex()
        .w_full()
        .gap_2()
        .child(
            Skeleton::new()
                .w_full()
                .h_4()
                .loading_label(ElementId::from(id.clone()), what),
        )
        .child(Skeleton::new().secondary().w_full().h_4());
    findable(id, skeletons)
}

/// A list with nothing in it: an icon for what the list holds, one line
/// and, where it helps, one action.
pub fn empty(
    id: impl Into<SharedString>,
    icon: ui::assets::IconName,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    action: Option<(SharedString, Action)>,
) -> impl IntoElement {
    let id = id.into();
    let panel = EmptyStatePanel::new("panel", EmptyReason::Fresh, title, body)
        .icon(icon)
        .bare(true);
    let panel = match action {
        Some((label, act)) => panel.primary(label, move |window, cx| act(window, cx)),
        None => panel,
    };
    findable(id, panel)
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
        .child(findable(id.clone(), Alert::error("alert", message.into())))
        .child(
            Button::new(ElementId::from(ids::part(&id, "retry")))
                .label("Retry")
                .small()
                .on_click(move |_, window, cx| retry(window, cx)),
        )
}

/// The banner at the top of a page that needs the engine while it is not
/// running, with a way to the Engine page. What the window keeps itself
/// still works under it.
pub fn offline(key: &str, open_engine: Action) -> impl IntoElement {
    let id = ids::offline(key);
    ui::base::v_flex()
        .id(id.clone())
        .test_support()
        .w_full()
        .gap_2()
        .child(
            ui::div()
                .id(ids::part(&id, "alert"))
                .test_support()
                .w_full()
                .child(Alert::warning("message", OFFLINE)),
        )
        .child(
            Button::new(ids::part(&id, "open-engine"))
                .label(OPEN_ENGINE)
                .small()
                .on_click(move |_, window, cx| open_engine(window, cx)),
        )
}

/// Said over every page when a change could not be saved.
pub const SAVE_FAILED: &str = "Your last change couldn't be saved, so the settings \
     you saved before are back";

/// The banner over every page when a change could not be saved: what
/// happened, the system's `reason`, and that the saved values are back.
pub fn save_failed(reason: &str) -> impl IntoElement {
    let message: SharedString = format!("{SAVE_FAILED} ({reason}).").into();
    findable(ids::SAVE_FAILED, Alert::error("alert", message))
}

/// A quiet note on a page: the library's plain alert, grey with the "i",
/// as the design draws a note. Alerts in colour are kept for what went
/// wrong or needs care.
pub fn note(id: impl Into<ElementId>, words: impl Into<ui::component::text::Text>) -> Alert {
    Alert::new(id, words)
}

/// A section that holds nothing yet, found in tests by `id`.
pub fn not_built(id: SharedString) -> impl IntoElement {
    let panel_id = ids::part(&id, "panel");
    ui::div().id(id).test_support().w_full().child(
        ui::div().id(panel_id).test_support().w_full().child(
            EmptyStatePanel::new("empty", EmptyReason::Fresh, NOT_AVAILABLE, NOT_BUILT)
                .compact(true)
                .bare(true),
        ),
    )
}

/// The end of a row in a list: its state and its buttons, side by side.
/// `row` names it for tests; the list's first row also carries `list`, so
/// the search lands on the list.
pub fn row_end(
    row: Option<SharedString>,
    list: Option<SharedString>,
    parts: impl IntoIterator<Item = AnyElement>,
) -> AnyElement {
    let end = ui::base::h_flex().gap_2().items_center().children(parts);
    let end = match row {
        Some(id) => findable(id, end).into_any_element(),
        None => end.into_any_element(),
    };
    match list {
        Some(id) => findable(id, end).into_any_element(),
        None => end,
    }
}

/// `child` under the id `id`, so that checks find it by that id. The
/// library's badges, alerts and panels are not found by their own ids.
pub fn findable(id: impl Into<SharedString>, child: impl IntoElement) -> impl IntoElement {
    ui::div()
        .id(ElementId::from(id.into()))
        .test_support()
        .child(child)
}
