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
//! row says. What apps hold is not in it yet: Home's field asks them.

mod open;
mod rows;
mod sources;
mod view;

use find::Habits;
use ui::component::dialog::DialogEntrance;
use ui::component::WindowExt as _;
use ui::{
    tokens, Action, AppContext as _, Context, Entity, Keystroke, ParentElement as _, Styled as _,
    Subscription, Window,
};

use crate::Shell;
pub use view::Finder;

/// The name checks know the box's dialog by.
pub const DIALOG: &str = "finder";

/// The key that opens the box and closes it again, on every screen.
#[cfg(target_os = "macos")]
pub const KEY: &str = "cmd-k";
#[cfg(not(target_os = "macos"))]
pub const KEY: &str = "ctrl-k";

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
    open: Option<(Entity<Finder>, Subscription)>,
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
        (key == BoxKey::Toggle || self.finder_in_front(window, cx)).then_some(key)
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

    /// Open the search box, empty. Not during first run or a model install,
    /// nor over a dialog: those are answered first.
    pub fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.first_run.is_some() || self.install.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let items = sources::all(self);
        let on_screen = sources::on_screen(self, cx);
        let habits = Habits::new([0; 32]);
        let finder = cx.new(|cx| Finder::new(items, on_screen, habits, window, cx));
        let chosen = cx.subscribe_in(
            &finder,
            window,
            |shell, _, view::Chosen(target), window, cx| shell.go(target.clone(), window, cx),
        );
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
        self.finder.open = Some((finder, chosen));
    }
}
