// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's one bar, across the top: the window's own buttons, back,
//! forward and the sidebar, the open tabs with the plus after them, then
//! search, Settings and the person's picture at the far end.
//!
//! Back, forward and the sidebar are drawn, and wait: an app does not yet
//! tell the window where it is or whether its sidebar is open.

use isonomic_app::Attention;
use ui::base::h_flex;
use ui::component::badge::Badge;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::key_hint::KeyHint;
use ui::component::{Disableable as _, Icon, Selectable as _, Sizable as _, TitleBar};
use ui::{
    div, tokens, AnyElement, Context, InteractiveElement as _, IntoElement, Keystroke,
    ParentElement as _, Styled as _, TestSupportExt as _,
};

use crate::settings::icons;
use crate::Shell;

impl Shell {
    /// The bar. While first run or a model install stands in for the tabs
    /// it holds only the window's own buttons.
    pub(crate) fn bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let bar = TitleBar::new();
        if self.first_run.is_some() || self.install.is_some() {
            return bar.child(div().id("window-bar").test_support());
        }
        bar.child(
            h_flex()
                .id("window-bar")
                .test_support()
                .size_full()
                .gap_2()
                .child(self.going())
                .child(div().flex_1().min_w_0().h_full().child(self.strip(cx)))
                .child(self.bar_end(cx)),
        )
    }

    /// Back, forward and the sidebar: off until an app can answer them.
    fn going(&self) -> impl IntoElement {
        let off = |id: &'static str, icon: &str, label: &'static str| {
            placed(
                id,
                bar_button(id, label).icon(icons::icon(icon)).disabled(true),
            )
        };
        h_flex()
            .flex_shrink_0()
            .gap_1()
            .child(off("back-button", "arrow-left", "Back"))
            .child(off("forward-button", "arrow-right", "Forward"))
            .child(off("sidebar-button", "panel-left", "Toggle sidebar"))
    }

    /// Search, Settings and the person's picture, with the update button
    /// before them while an update is on its way.
    fn bar_end(&self, cx: &Context<Self>) -> impl IntoElement {
        let key = Keystroke::parse(crate::finder::KEY).map(|key| KeyHint::format(&key));
        let search = bar_button("search-button", "Search")
            .icon(Icon::from(ui::assets::IconName::Search))
            .tooltip(format!("Search ({})", key.unwrap_or_default()))
            .disabled(!self.can_search())
            .on_click(cx.listener(|shell, _, window, cx| shell.open_finder(window, cx)));
        let mut end: Vec<AnyElement> = self.update_button(cx).into_iter().collect();
        end.push(placed("search-button", search));
        if self.settings.offered() {
            // Settings stands in for every tab: the gear shows it is open.
            let gear = bar_button("settings-button", "Settings")
                .selected(self.settings.shown)
                .icon(icons::icon("settings"))
                .on_click(cx.listener(|shell, _, window, cx| shell.show_settings(window, cx)));
            end.push(placed("settings-button", gear));
            end.push(self.profile(cx));
        }
        h_flex().flex_shrink_0().gap_2().pr_2().children(end)
    }

    /// The person's picture, as Account keeps it; a press opens Account.
    fn profile(&self, cx: &Context<Self>) -> AnyElement {
        let avatar = self
            .settings_model()
            .map(|model| crate::settings::account_avatar(model.read(cx)).small());
        let open = cx.listener(|shell, _, window, cx| {
            shell.show_settings_page(crate::settings::ACCOUNT_PAGE, window, cx)
        });
        let profile = bar_button("profile-button", "Account")
            .px_0()
            .children(avatar)
            .on_click(open);
        placed("profile-button", profile)
    }
}

/// A button in the bar: one size and look for all of them, named for a
/// screen reader and in its tooltip.
pub(crate) fn bar_button(id: &'static str, label: impl Into<ui::SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .small()
        .size(tokens::bar_button())
        .tooltip(label.clone())
        .accessibility_label(label)
}

/// A bar button, or what wraps it, in its findable place: `bar-<name>`
/// for `<name>-button`.
pub(crate) fn placed(id: &'static str, button: impl IntoElement) -> AnyElement {
    let place = format!("bar-{}", id.trim_end_matches("-button"));
    div()
        .id(ui::SharedString::from(place))
        .test_support()
        .child(button)
        .into_any_element()
}

/// `child` with a badge when `asked` asks for the person, findable as
/// `attention-<id>`; as it is otherwise.
pub(crate) fn marked(asked: Attention, id: &str, child: impl IntoElement) -> AnyElement {
    let badge = match asked {
        Attention::None | Attention::Count(0) => return child.into_any_element(),
        Attention::Count(n) => Badge::new().count(n as usize),
        _ => Badge::new().dot(),
    };
    div()
        .id(ui::SharedString::from(format!("attention-{id}")))
        .test_support()
        .child(badge.child(child))
        .into_any_element()
}
