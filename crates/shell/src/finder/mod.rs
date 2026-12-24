// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's search box: one box over every screen, opened by a key,
//! that finds an app, a page or section of Settings or a command of the
//! window, and opens or runs it.
//!
//! What it can find ([`sources`]) is read when it opens; the `find` crate
//! says what fits a text and in which order ([`rows`]); it is drawn with
//! Isonomic UI's command list ([`view`]) in a dialog, so the library puts
//! it above everything and gives the focus back; and [`open`] goes where a
//! row says. The apps' sessions are found by title ([`sessions`]); what else
//! apps hold is not in it yet.

mod memory;
mod open;
mod rows;
mod sessions;
mod sources;
mod view;

use ui::component::dialog::DialogEntrance;
use ui::component::key_hint::KeyHint;
use ui::component::WindowExt as _;
use ui::{
    tokens, Action, AppContext as _, Context, Entity, Keystroke, ParentElement as _, Styled as _,
    Subscription, Window,
};

use crate::Shell;
pub use memory::{SearchStore, SettingsSearch, SEARCH_KEY};
pub use sessions::SessionLink;
pub(crate) use sources::{app_key, on_screen};
use view::Event;
pub use view::Finder;

/// The name checks know the box's dialog by.
pub const DIALOG: &str = "finder";

/// The key that opens the box and closes it again, on every screen.
#[cfg(target_os = "macos")]
pub const KEY: &str = "cmd-k";
#[cfg(not(target_os = "macos"))]
pub const KEY: &str = "ctrl-k";

/// What the box can find, said in its empty field and on Home's.
pub(crate) const PLACEHOLDER: &str = "Search apps, chats, settings and commands";

/// The key that opens the box, drawn as a key.
pub(crate) fn key_hint() -> Option<KeyHint> {
    Keystroke::parse(KEY).ok().map(KeyHint::new)
}

/// Something the window can do from anywhere.
pub struct Command {
    /// A verb first.
    pub name: &'static str,
    /// Its icon, by its name in the library's catalog.
    pub icon: &'static str,
    /// Its key, such as `cmd-,`, if it has one.
    pub keys: Option<&'static str>,
    /// Other names it is found by.
    pub words: &'static [&'static str],
    /// Listed before anything is typed.
    pub suggested: bool,
    /// Only there when Settings is.
    pub in_settings: bool,
    pub action: Box<dyn Action>,
}

/// A key the window takes for the box, before any app's binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxKey {
    /// Opens the box, or closes it.
    Toggle,
    Down,
    Up,
    Enter,
    /// Opens the row at this place, counted from 0.
    Row(usize),
    /// Forgets the recent thing highlighted, with nothing typed.
    Forget,
    /// Kept from doing what it does elsewhere: Tab would leave the box.
    Nothing,
}

impl BoxKey {
    fn of(key: &Keystroke, cx: &ui::App) -> Option<Self> {
        let own = Keystroke::parse(KEY).ok()?;
        if own.key == key.key && own.modifiers == key.modifiers {
            return Some(Self::Toggle);
        }
        let held = &key.modifiers;
        let only = held.number_of_modifiers() == 1;
        match key.key.as_str() {
            "tab" => Some(Self::Nothing),
            "n" if only && held.control => Some(Self::Down),
            "p" if only && held.control => Some(Self::Up),
            "backspace" if only && held.secondary(cx) => Some(Self::Forget),
            "enter" if only && held.secondary(cx) => Some(Self::Enter),
            digit if only && held.secondary(cx) => match digit.parse::<usize>() {
                Ok(at @ 1..=rows::MOST) => Some(Self::Row(at - 1)),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The window's commands, and the box while it is open.
#[derive(Default)]
pub(crate) struct Slot {
    commands: Vec<Command>,
    memory: memory::Memory,
    sessions: sessions::Sessions,
    open: Option<(Entity<Finder>, Subscription)>,
}

impl Slot {
    /// Another tab takes the place of the one on screen.
    pub(crate) fn tab_changes(&mut self, from: &str, to: &str) {
        self.sessions.drop_app(from);
        self.sessions.drop_app(to);
        self.place_changes();
    }

    /// A link takes the app it names to another place.
    pub(crate) fn place_changes(&mut self) {
        self.sessions.shown = None;
    }
}

impl Shell {
    /// List `commands` in the search box.
    pub fn offer_commands(&mut self, commands: Vec<Command>) {
        self.finder.commands = commands;
    }

    /// The search box, while it is open.
    pub fn finder(&self) -> Option<&Entity<Finder>> {
        self.finder.open.as_ref().map(|(finder, _)| finder)
    }

    /// What `key` is to the search box, whatever has the focus: an app may
    /// bind the same key for itself, and the window's comes first. All but
    /// the key that opens the box are its own only while it is in front.
    pub fn box_key(
        &self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<BoxKey> {
        let key = BoxKey::of(key, cx)?;
        if key == BoxKey::Toggle {
            return Some(key);
        }
        // With text typed, it takes the text away.
        let typed = self
            .finder()
            .is_some_and(|f| !f.read(cx).typed().is_empty());
        (self.finder_in_front(window, cx) && !(typed && key == BoxKey::Forget)).then_some(key)
    }

    /// Do what [`Self::box_key`] said.
    pub fn press_box_key(&mut self, key: BoxKey, window: &mut Window, cx: &mut Context<Self>) {
        let front = self.finder_in_front(window, cx);
        match (key, self.finder()) {
            (BoxKey::Toggle, _) if front => window.close_dialog(cx),
            (BoxKey::Toggle, _) => self.open_finder(window, cx),
            (_, Some(finder)) if front => {
                let finder = finder.clone();
                finder.update(cx, |finder, cx| finder.key(key, window, cx));
            }
            _ => {}
        }
    }

    /// Close the search box, or open it.
    pub fn toggle_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.press_box_key(BoxKey::Toggle, window, cx);
    }

    /// Whether the box is open with no other dialog over it: a newer one
    /// has the focus.
    fn finder_in_front(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(finder) = self.finder() else {
            return false;
        };
        let focus = finder.read(cx).focus.clone();
        window.has_active_dialog(cx)
            && self.dialog_name().is_some_and(|name| name == DIALOG)
            && focus.contains_focused(window, cx)
    }

    /// Whether the search box may open: not during first run or a model
    /// install.
    pub(crate) fn can_search(&self) -> bool {
        self.first_run.is_none() && self.install.is_none()
    }

    /// Open the search box, empty. Not during first run or a model install,
    /// nor over a dialog: those are answered first.
    pub fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_search() || window.has_active_dialog(cx) {
            return;
        }
        let items = sources::all(self, cx);
        // However it came on screen: a page of Settings can be opened there.
        let here = on_screen(self, cx);
        self.note_opened(here.clone(), cx);
        // It was opened after its app.
        if let Some(shown) = self.finder.sessions.shown.clone() {
            self.note_opened(shown, cx);
        }
        let mut recent = self.finder.memory.recent();
        // It is on screen, as far as the window knows.
        recent.retain(|key| self.finder.sessions.shown.as_ref() != Some(key));
        let habits = self.finder.memory.habits.clone();
        let finder = cx.new(|cx| Finder::new(items, here, recent, habits, window, cx));
        let events = cx.subscribe_in(&finder, window, |shell, _, event, window, cx| match event {
            Event::Chosen(chosen) => shell.go(chosen.clone(), window, cx),
            Event::Forgotten(key) => shell.forget_opened(key, cx),
        });
        let shown = finder.clone();
        self.open_named_dialog(DIALOG, window, cx, move |dialog, window, _| {
            dialog
                .w(tokens::finder_width())
                .margin_top(tokens::finder_top(window.viewport_size().height))
                .entrance(DialogEntrance::None)
                .p_0()
                .close_button(false)
                // Enter is the list's: with nothing found it does nothing.
                .on_ok(|_, _, _| false)
                .child(shown.clone())
        });
        // The dialog takes the focus itself.
        finder.update(cx, |finder, cx| finder.focus_field(window, cx));
        self.finder.open = Some((finder, events));
        self.ask_sessions(window, cx);
    }
}
