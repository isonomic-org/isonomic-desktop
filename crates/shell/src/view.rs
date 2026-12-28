// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the shell draws: the window's bar across the top ([`crate::bar`]),
//! and under it the selected tab, first run, a model install or Settings.

use ui::base::v_flex;
use ui::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use ui::component::theme::ActiveTheme as _;
use ui::component::Icon;
use ui::{
    div, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, TestSupportExt as _, Window,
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

/// The kit's empty state, centred in what it fills and findable as `id`:
/// the catalog icon `icon` when there is one, `title`, and `description`.
pub(crate) fn empty_state(
    id: impl Into<SharedString>,
    icon: &str,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> impl IntoElement {
    let mut header = EmptyHeader::new();
    if let Some(icon) = catalog_icon(icon) {
        header = header.media(
            EmptyMedia::new()
                .with_variant(EmptyMediaVariant::Icon)
                .child(Icon::from(icon)),
        );
    }
    let header = header
        .title(EmptyTitle::new().child(title.into()))
        .description(EmptyDescription::new().child(description.into()));
    div()
        .id(id.into())
        .test_support()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(Empty::new().header(header))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Notices wait until first run is over; a dialog opens outside the draw.
        if let Some(reports) = self.reports.clone().filter(|_| self.first_run.is_none()) {
            if self.reports_due {
                self.reports_due = false;
                window.defer(cx, move |window, cx| {
                    reports.update(cx, |r, cx| r.review(window, cx));
                });
            }
        }
        self.listen_for_tab(window, cx);
        self.answer_window_asks(window, cx);
        if self.first_run.is_none() {
            self.tell_update_failure(window, cx);
        }
        let alerts = match self.first_run {
            Some(_) => None,
            None => {
                let no_tabs = self.no_tabs.read(cx);
                no_tabs.alerts(&self.no_tabs).map(|a| a.into_any_element())
            }
        };
        let theme = cx.theme();
        let shown = match (&self.first_run, &self.install) {
            (Some(first_run), _) => first_run.clone().into_any_element(),
            (None, Some(install)) => install.clone().into_any_element(),
            (None, None) => self.shown(),
        };
        // The keyboard starts on what is shown, and keys reach the window
        // from there.
        let of = self.open[self.selected].of;
        v_flex()
            .id("shell")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(self.bar(cx))
            // Notices and problems, over a tab or "No tabs open" alike.
            .children(alerts)
            .child(
                div()
                    .id("tab-host")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    // The keyboard's place sits inside, unseen by the test
                    // port, so the host never claims the focus of a control
                    // in the app that doesn't report its own.
                    .child(
                        div()
                            .track_focus(&self.listed[of].focus)
                            .size_full()
                            .child(shown),
                    ),
            )
    }
}
