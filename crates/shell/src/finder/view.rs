// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The search box as it is drawn while it is open: the library's command
//! list, with the rows the window chose and in its order.

use std::time::Duration;

use find::{Habits, Here, ItemKey};
use ui::base::actions::{Confirm, SelectDown, SelectUp};
use ui::base::h_flex;
use ui::component::command::{Command, CommandGroup, CommandItem, CommandState};
use ui::component::key_hint::KeyHint;
use ui::component::theme::ActiveTheme as _;
use ui::component::{Icon, IndexPath, Sizable as _};
use ui::{
    div, tokens, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, FontWeight,
    HighlightStyle, InteractiveElement as _, IntoElement, Keystroke, MouseButton,
    ParentElement as _, Render, SharedString, Styled as _, StyledText, TestSupportExt as _, Window,
};

use super::memory::now;
use super::open::Chosen;
use super::rows::{self, By, Row, Section};
use super::sources::{Item, APP};
use super::BoxKey;
use crate::view::catalog_icon;

pub(super) enum Event {
    Chosen(Chosen),
    /// Something opened before is to be forgotten.
    Forgotten(ItemKey),
}

/// The box while it is open.
pub struct Finder {
    /// Everything in the box: what is clicked in it may take the focus
    /// from its field.
    pub(super) focus: FocusHandle,
    list: Entity<CommandState>,
    /// Everything there is to find, the apps' sessions last.
    items: Vec<Item>,
    /// How many of them are not sessions.
    fixed: usize,
    /// Sessions that came while the person was moving through the rows:
    /// listed from the next letter on, so that no row moves under them.
    late: Option<Vec<Item>>,
    /// The engine has not answered yet.
    asking: bool,
    /// The engine did not answer.
    away: bool,
    here: Here,
    on_screen: ItemKey,
    /// What was opened last, newest first.
    recent: Vec<ItemKey>,
    habits: Habits,
    typed: SharedString,
    sections: Vec<Section>,
}

impl EventEmitter<Event> for Finder {}

impl Finder {
    pub(super) fn new(
        items: Vec<Item>,
        on_screen: ItemKey,
        recent: Vec<ItemKey>,
        habits: Habits,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut finder = Self {
            focus: cx.focus_handle(),
            list: cx.new(|cx| CommandState::new(window, cx)),
            fixed: items.len(),
            items,
            late: None,
            asking: false,
            away: false,
            here: Here {
                app: (on_screen.source == APP).then(|| on_screen.id.clone()),
            },
            on_screen,
            recent,
            habits,
            typed: SharedString::default(),
            sections: Vec::new(),
        };
        finder.look();
        finder
    }

    /// Put the cursor in the field.
    pub(super) fn focus_field(&self, window: &mut Window, cx: &mut App) {
        self.list.update(cx, |list, cx| list.focus(window, cx));
    }

    /// What is typed.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// Whether the engine has still to answer which chats there are.
    pub fn is_asking(&self) -> bool {
        self.asking
    }

    /// What is listed, as it is read: each heading with the titles under it.
    pub fn listed(&self) -> Vec<(Option<&'static str>, Vec<String>)> {
        let title = |row: &Row| self.items[row.item].candidate.title.clone();
        let sections = self.sections.iter();
        sections
            .map(|section| (section.heading, section.rows.iter().map(title).collect()))
            .collect()
    }

    /// The engine was asked for the sessions. `known` are those from before.
    pub(super) fn asked(&mut self, known: Vec<Item>, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = true;
        self.list_sessions(known, cx);
        cx.spawn_in(window, async move |finder, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = finder.update_in(cx, |finder, window, cx| {
                if finder.asking {
                    let list = finder.list.clone();
                    list.update(cx, |list, cx| list.set_loading(true, window, cx));
                }
            });
        })
        .detach();
    }

    /// The engine answered with `sessions`, or is `away`.
    pub(super) fn answered(
        &mut self,
        sessions: Vec<Item>,
        away: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        (self.asking, self.away) = (false, away);
        self.list
            .update(cx, |list, cx| list.set_loading(false, window, cx));
        let at = self.list.read(cx).selected_index();
        if at.is_some_and(|at| at != IndexPath::default()) {
            self.late = Some(sessions);
            cx.notify();
        } else {
            self.list_sessions(sessions, cx);
        }
    }

    fn list_sessions(&mut self, sessions: Vec<Item>, cx: &mut Context<Self>) {
        self.items.truncate(self.fixed);
        self.items.extend(sessions);
        self.look();
        cx.notify();
    }

    fn look(&mut self) {
        let by = By {
            habits: &self.habits,
            recent: &self.recent,
            on_screen: &self.on_screen,
            here: &self.here,
            now: now(),
        };
        self.sections = rows::sections(&self.items, &self.typed, &by);
    }

    /// Serve one of the box's own keys, which the library's list lacks.
    pub(super) fn key(&mut self, key: BoxKey, window: &mut Window, cx: &mut Context<Self>) {
        let mut send = |action: Box<dyn ui::Action>| {
            window.dispatch_action(action, cx);
        };
        match key {
            BoxKey::Down => send(Box::new(SelectDown)),
            BoxKey::Up => send(Box::new(SelectUp)),
            BoxKey::Enter => send(Box::new(Confirm { secondary: false })),
            BoxKey::Row(at) => {
                let mut rows = self.sections.iter().flat_map(|section| &section.rows);
                if let Some(item) = rows.nth(at).map(|row| row.item) {
                    self.choose(item, cx);
                }
            }
            BoxKey::Forget => self.forget(cx),
            BoxKey::Toggle | BoxKey::Nothing => {}
        }
    }

    /// The row at `path`, as the list counts: by section, then by place.
    fn choose_at(&mut self, path: IndexPath, cx: &mut Context<Self>) {
        let section = self.sections.get(path.section);
        if let Some(row) = section.and_then(|section| section.rows.get(path.row)) {
            self.choose(row.item, cx);
        }
    }

    fn choose(&mut self, item: usize, cx: &mut Context<Self>) {
        let item = &self.items[item];
        cx.emit(Event::Chosen(Chosen {
            key: item.candidate.key.clone(),
            query: rows::query(&self.typed),
            target: item.target.clone(),
        }));
    }

    /// Forget that the highlighted row was opened, where it is a recent one.
    fn forget(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.list.read(cx).selected_index() else {
            return;
        };
        let section = self.sections.get(path.section);
        let section = section.filter(|section| section.heading == Some(rows::LAST_OPENED));
        let Some(row) = section.and_then(|section| section.rows.get(path.row)) else {
            return;
        };
        let key = self.items[row.item].candidate.key.clone();
        self.recent.retain(|other| *other != key);
        self.look();
        cx.emit(Event::Forgotten(key));
        cx.notify();
    }

    /// The `at`th row of the box, showing `row`.
    fn row(&self, at: usize, row: &Row, quiet: bool) -> CommandItem {
        let item = &self.items[row.item];
        let title = SharedString::from(item.candidate.title.clone());
        let icon = catalog_icon(&item.icon);
        // Under a heading that says it, the note would only say it again.
        let note = Some(item.note.clone()).filter(|note| !quiet || note == "Open");
        let keys = match item.keys {
            Some(keys) => Keystroke::parse(keys).ok(),
            None => Keystroke::parse(FIRST_ROW)
                .ok()
                .filter(|_| at < rows::MOST)
                .map(|first| Keystroke {
                    key: (at + 1).to_string(),
                    ..first
                }),
        };
        let bold: Vec<_> = row.bold.clone();
        // The name a screen reader says: the drawing below has none.
        CommandItem::new().label(title.clone()).child(move |_, cx| {
            let strong = HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            };
            let quiet = cx.theme().muted_foreground;
            let title = StyledText::new(title.clone())
                .with_highlights(bold.iter().map(|part| (part.clone(), strong)));
            h_flex()
                .h_6()
                .flex_1()
                .min_w_0()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .size_4()
                        .flex_shrink_0()
                        .children(icon.map(|icon| Icon::from(icon).small().text_color(quiet))),
                )
                .child(div().min_w_0().truncate().child(title))
                .children(note.clone().map(|note| {
                    let note = div().flex_1().min_w_0().truncate().child(note);
                    note.text_xs().text_color(quiet)
                }))
                .children(keys.clone().map(|keys| {
                    let keys = KeyHint::new(keys);
                    div().flex_shrink_0().ml_auto().child(keys)
                }))
        })
    }

    fn nothing(&self, cx: &App) -> impl IntoElement {
        // Nobody knows yet.
        if self.asking {
            return div();
        }
        let typed = self.typed.trim();
        let nothing = div()
            .id("finder-nothing")
            .test_support()
            .py_6()
            .w_full()
            .text_center()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(format!("Nothing called \u{201c}{typed}\u{201d}."));
        div().child(nothing)
    }
}

/// Said while the engine cannot be reached.
const AWAY: &str = "Chats come back when the engine does.";
/// How long an answer may take before the box says that it waits.
const SLOW: Duration = Duration::from_millis(200);

/// The key that opens the first row. The next has the next digit.
#[cfg(target_os = "macos")]
const FIRST_ROW: &str = "cmd-1";
#[cfg(not(target_os = "macos"))]
const FIRST_ROW: &str = "ctrl-1";

impl Render for Finder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut at = 0;
        let mut groups = Vec::new();
        for section in &self.sections {
            let mut group = CommandGroup::new();
            if let Some(heading) = section.heading {
                group = group.label(heading);
            }
            for row in &section.rows {
                group = group.item(self.row(
                    at,
                    row,
                    section.heading.is_some_and(|h| h != rows::LAST_OPENED),
                ));
                at += 1;
            }
            groups.push(group);
        }
        let mut list = Command::new(&self.list)
            .placeholder(super::PLACEHOLDER)
            // The rows are chosen and put in order here.
            .filterable(false)
            .bordered(false)
            // The dialog's own corners, which the list is drawn over.
            .rounded(cx.theme().radius_lg)
            .max_h(tokens::finder_list_height(window.viewport_size().height))
            .on_query({
                let finder = cx.weak_entity();
                move |typed, _, cx| {
                    let typed = SharedString::from(typed.to_owned());
                    let _ = finder.update(cx, |finder, cx| {
                        finder.typed = typed;
                        match finder.late.take() {
                            Some(sessions) => finder.list_sessions(sessions, cx),
                            None => finder.look(),
                        }
                        cx.notify();
                    });
                }
            })
            .on_confirm({
                let finder = cx.weak_entity();
                // The rows as they are now: a letter typed just before
                // Enter has changed them.
                move |path, _, cx| {
                    let _ = finder.update(cx, |finder, cx| finder.choose_at(path, cx));
                }
            })
            .empty({
                let finder = cx.weak_entity();
                move |_, _, cx| {
                    let finder = finder.upgrade();
                    div().children(finder.map(|finder| finder.read(cx).nothing(cx)))
                }
            })
            .footer({
                let away = self.away;
                move |_, _, cx| foot(away, cx)
            });
        for group in groups {
            list = list.group(group);
        }
        div()
            .id("finder")
            .test_support()
            .track_focus(&self.focus)
            // A click beside the field leaves the cursor in it.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, window, cx| {
                    let finder = cx.entity();
                    window.defer(cx, move |window, cx| {
                        finder.update(cx, |finder, cx| finder.focus_field(window, cx))
                    });
                }),
            )
            .w_full()
            .child(list)
    }
}

/// The line under the list: what Enter does, or that chats are missing;
/// and the one sign to know.
fn foot(away: bool, cx: &App) -> impl IntoElement {
    let hint = |keys: &'static str, text: &'static str| {
        h_flex()
            .gap_1()
            .items_center()
            .children(Keystroke::parse(keys).ok().map(KeyHint::new))
            .child(text)
    };
    h_flex()
        .w_full()
        .px_3()
        .py_2()
        .justify_between()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(if away {
            div()
                .id("finder-away")
                .test_support()
                .child(AWAY)
                .into_any_element()
        } else {
            hint("enter", "Open").into_any_element()
        })
        .child(hint(">", "Commands only"))
}
