// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's search box: one list over every screen, opened by a key,
//! that finds an app, a Settings page or a command of the window and opens
//! or runs it.
//!
//! It is Isonomic UI's command palette in a dialog, so the library puts it
//! above everything, closes it on Escape or a click outside, and gives
//! focus back. What it lists is read when it opens. What apps hold is not
//! in it yet: Home's field asks them.

use ui::component::{Size, WindowExt as _};
use ui::extra::command_palette::{CommandPalette, PaletteCommand, PaletteEvent};
use ui::{
    div, tokens, Action, AppContext as _, Context, FocusHandle, Focusable as _,
    InteractiveElement as _, Keystroke, ParentElement as _, SharedString, Styled as _,
    Subscription, TestSupportExt as _, Window,
};

use crate::settings::nav;
use crate::view::catalog_icon;
use crate::Shell;

/// The name checks know the box's dialog by.
pub const DIALOG: &str = "finder";

/// The key that opens the box and closes it again, on every screen.
#[cfg(target_os = "macos")]
pub const KEY: &str = "cmd-k";
#[cfg(not(target_os = "macos"))]
pub const KEY: &str = "ctrl-k";

/// Something the window can do from anywhere.
pub struct Command {
    pub name: &'static str,
    /// Its icon, by its name in the library's catalog.
    pub icon: &'static str,
    /// Its key, such as `cmd-,`, if it has one.
    pub keys: Option<&'static str>,
    pub action: Box<dyn Action>,
}

/// What a row does. Its id in the palette is its place in the list.
enum Row {
    Tab(SharedString),
    Page(&'static str),
    Command(Box<dyn Action>),
}

/// The box while it is open.
struct Finder {
    /// Everything in the box: what is clicked in it may take the focus
    /// from its field.
    focus: FocusHandle,
    rows: Vec<Row>,
    _events: Subscription,
}

/// The window's commands, and the box once it has been opened.
#[derive(Default)]
pub(crate) struct Slot {
    commands: Vec<Command>,
    open: Option<Finder>,
}

impl Shell {
    /// List `commands` in the search box.
    pub fn offer_commands(&mut self, commands: Vec<Command>) {
        self.finder.commands = commands;
    }

    /// Whether `key` is the box's, whatever has the focus: an app may bind
    /// the same key for itself, and the window's comes first.
    pub fn takes_key(&self, key: &Keystroke) -> bool {
        Keystroke::parse(KEY).is_ok_and(|own| own.key == key.key && own.modifiers == key.modifiers)
    }

    /// Close the search box, or open it.
    pub fn toggle_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.finder_in_front(window, cx) {
            window.close_dialog(cx);
        } else {
            self.open_finder(window, cx);
        }
    }

    /// Whether the box is open with no other dialog over it: a newer one
    /// has the focus.
    fn finder_in_front(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(finder) = &self.finder.open else {
            return false;
        };
        window.has_active_dialog(cx)
            && self.dialog_name().is_some_and(|name| name == DIALOG)
            && finder.focus.contains_focused(window, cx)
    }

    /// Open the search box. Not during first run or a model install, nor
    /// over a dialog: those are answered first.
    pub fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.first_run.is_some() || self.install.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let (rows, listed) = self.finder_rows().into_iter().unzip();
        let palette = cx.new(|cx| {
            let mut palette = CommandPalette::new(listed, window, cx);
            palette.set_width(tokens::finder_width(), cx);
            palette.set_placeholder("Search apps, settings and commands", window, cx);
            palette.set_input_size(Size::Large, cx);
            palette.set_escape_hint(true, cx);
            palette.set_empty_text("Nothing found.", cx);
            palette.set_hold_focus(true, cx);
            palette
        });
        // Escape is the dialog's.
        let events = cx.subscribe_in(&palette, window, |shell, _, event, window, cx| {
            if let PaletteEvent::Run(id) = event {
                shell.run_found(id, window, cx);
            }
        });
        let shown = palette.clone();
        let focus = cx.focus_handle();
        let within = focus.clone();
        self.open_named_dialog(DIALOG, window, cx, move |dialog, _, _| {
            dialog
                .w(tokens::finder_width())
                .p_0()
                .close_button(false)
                // Enter is the palette's: with nothing found it does nothing.
                .on_ok(|_, _, _| false)
                .child(
                    div()
                        .id("finder")
                        .test_support()
                        .track_focus(&within)
                        .w_full()
                        .child(shown.clone()),
                )
        });
        palette.focus_handle(cx).focus(window, cx);
        self.finder.open = Some(Finder {
            focus,
            rows,
            _events: events,
        });
    }

    /// Every row: the apps in rail order, the pages of Settings where it is
    /// offered, then the window's commands.
    fn finder_rows(&self) -> Vec<(Row, PaletteCommand)> {
        let listed = |group: &'static str, name: SharedString, icon: &str| {
            let row = PaletteCommand::new("", group, name);
            match catalog_icon(icon) {
                Some(icon) => row.icon(icon),
                None => row,
            }
        };
        let apps = self.tabs.iter().map(|tab| {
            let row = Row::Tab(tab.id.clone());
            (row, listed("Apps", tab.title.clone(), &tab.icon))
        });
        let pages = nav::pages()
            .filter(|_| self.settings.offered())
            .map(|page| {
                let row = Row::Page(page.key);
                (row, listed("Settings", page.title.into(), page.icon))
            });
        let commands = self.finder.commands.iter().map(|command| {
            let row = listed("Commands", command.name.into(), command.icon);
            let row = match command.keys {
                Some(keys) => row.keys(keys),
                None => row,
            };
            (Row::Command(command.action.boxed_clone()), row)
        });
        let mut rows: Vec<_> = apps.chain(pages).chain(commands).collect();
        for (at, (_, listed)) in rows.iter_mut().enumerate() {
            listed.id = at.to_string().into();
        }
        rows
    }

    /// Close the box and do what the row with `id` says.
    fn run_found(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(finder) = self.finder.open.take() else {
            return;
        };
        window.close_dialog(cx);
        let row = id
            .parse()
            .ok()
            .and_then(|at: usize| finder.rows.into_iter().nth(at));
        // An open drawer shows what belongs to the screen being left, and
        // keeps the tabs' commands waiting.
        if row.is_some() && window.has_active_drawer(cx) {
            window.close_drawer(cx);
        }
        match row {
            Some(Row::Tab(id)) => {
                if let Some(index) = self.tabs.iter().position(|tab| tab.id == id) {
                    self.select(index, window, cx);
                    self.tabs[index].focus.focus(window, cx);
                }
            }
            Some(Row::Page(key)) => {
                self.show_settings_page(key, window, cx);
            }
            // As its key would, once this update is over.
            Some(Row::Command(action)) => {
                window.defer(cx, move |window, cx| window.dispatch_action(action, cx))
            }
            None => {}
        }
    }
}
