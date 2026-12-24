// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the shell draws: the rail of apps down the left, the strip of
//! open tabs, and the selected tab, first run, a model install or Settings beside it.

use isonomic_app::Attention;
use ui::base::{h_flex, v_flex};
use ui::component::badge::Badge;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::theme::ActiveTheme as _;
use ui::component::{Icon, Selectable as _, Sizable as _};
use ui::{
    div, tokens, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
};

use crate::Shell;

/// The icon a manifest names, when Isonomic UI's catalog has it.
pub(crate) fn catalog_icon(name: &str) -> Option<ui::assets::IconName> {
    let path = format!("icons/{name}.svg");
    ui::assets::IconName::ALL
        .iter()
        .copied()
        .find(|icon| icon.path().as_ref() == path)
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.listen_for_tab(window, cx);
        if let Some(first_run) = &self.first_run {
            return div().id("shell").size_full().child(first_run.clone());
        }
        // Notices wait until first run is over; a dialog opens outside the draw.
        if let Some(reports) = self.reports.clone().filter(|_| self.reports_due) {
            self.reports_due = false;
            window.defer(cx, move |window, cx| {
                reports.update(cx, |r, cx| r.review(window, cx));
            });
        }
        self.tell_update_failure(window, cx);
        // A rail button that takes keyboard focus is scrolled into view,
        // which GPUI and Isonomic UI don't do on their own.
        let focused = self
            .tabs
            .iter()
            .position(|tab| tab.focus.is_focused(window));
        if focused.is_some() && focused != self.rail_followed {
            if let Some(index) = focused {
                self.rail_scroll.scroll_to_item(index);
                window.refresh();
            }
        }
        self.rail_followed = focused;
        let theme = cx.theme();
        let rail_items: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let selected = index == self.selected;
                let attention = tab
                    .app
                    .as_ref()
                    .map_or(Attention::None, |app| app.read(cx).attention());
                // An icon-only button, named by its tooltip; the tab order
                // follows the rail.
                // The design's collapsed rail: 28 px ghost icon buttons.
                let mut button = Button::new(SharedString::from(format!("rail-button-{}", tab.id)))
                    .ghost()
                    .small()
                    .size(tokens::rail_button())
                    .selected(selected && !self.settings.shown)
                    .tooltip(tab.title.clone())
                    .accessibility_label(tab.title.clone())
                    .track_focus(&tab.focus)
                    .on_click(
                        cx.listener(move |shell, _, window, cx| shell.select(index, window, cx)),
                    );
                button = match catalog_icon(&tab.icon) {
                    Some(icon) => button.icon(Icon::from(icon)),
                    // No such icon: the app's initial stands in.
                    None => button.label(tab.title.chars().take(1).collect::<String>()),
                };
                let marked = match attention {
                    Attention::None => button.into_any_element(),
                    Attention::Dot => div()
                        .id(SharedString::from(format!("attention-{}", tab.id)))
                        .test_support()
                        .child(Badge::new().dot().child(button))
                        .into_any_element(),
                    Attention::Count(n) => div()
                        .id(SharedString::from(format!("attention-{}", tab.id)))
                        .test_support()
                        .child(Badge::new().count(n as usize).child(button))
                        .into_any_element(),
                };
                div()
                    .id(SharedString::from(format!("rail-{}", tab.id)))
                    .test_support()
                    .child(marked)
            })
            .collect();

        h_flex()
            .id("shell")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .id("rail")
                    .test_support()
                    .w(tokens::rail_width())
                    .h_full()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .py_3()
                    .px_2()
                    .overflow_y_scroll()
                    .track_scroll(&self.rail_scroll)
                    .bg(theme.sidebar)
                    .border_r_1()
                    .border_color(theme.sidebar_border)
                    .children(rail_items)
                    .children(self.rail_foot(cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.strip(cx))
                    .child(
                        div()
                            .id("tab-host")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_hidden()
                            .child(match &self.install {
                                Some(install) => install.clone().into_any_element(),
                                None => self.shown(),
                            }),
                    ),
            )
    }
}
