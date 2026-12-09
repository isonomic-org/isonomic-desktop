// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Home's search: one field, and under it what the loaded apps answer.
//!
//! Each change to the field asks [`Shell::search`] again: every loaded app,
//! in rail order (an app not loaded is not asked), and so does Home coming
//! back on screen, since apps load and unload while it is away. Picking a
//! hit hands its link to [`Shell::open_link`], which selects that app and
//! opens it there; a link that names no mounted app opens the app that
//! gave the hit.
//! Nothing here calls the engine; each app answers from what it holds.

use isonomic_app::SearchHit;
use ui::base::v_flex;
use ui::base::PressableExt as _;
use ui::component::input::{Input, InputEvent, InputState};
use ui::component::label::Label;
use ui::component::theme::ActiveTheme as _;
use ui::component::PressTintExt as _;
use ui::component::{Icon, IconName};
use ui::{
    div, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, WeakEntity, Window,
};

use crate::Shell;

pub struct Search {
    shell: WeakEntity<Shell>,
    field: Option<Entity<InputState>>,
    /// What was last asked, trimmed; empty when the field is.
    asked: String,
    /// Each hit with the id of the app that gave it.
    hits: Vec<(SharedString, SearchHit)>,
}

impl Search {
    pub fn new(shell: WeakEntity<Shell>) -> Self {
        Self {
            shell,
            field: None,
            asked: String::new(),
            hits: Vec::new(),
        }
    }

    /// What was last asked.
    pub fn asked(&self) -> &str {
        &self.asked
    }

    /// The hits for it, in rail order.
    pub fn hits(&self) -> &[(SharedString, SearchHit)] {
        &self.hits
    }

    /// Ask every loaded app for `q`. An empty `q` clears the hits.
    pub fn ask(&mut self, q: &str, cx: &mut Context<Self>) {
        self.asked = q.trim().to_string();
        self.hits = if self.asked.is_empty() {
            Vec::new()
        } else {
            let q = self.asked.clone();
            self.shell
                .update(cx, |shell, cx| shell.search(&q, cx))
                .unwrap_or_default()
        };
        cx.notify();
    }

    /// Ask again for what was last asked, once the update that calls this
    /// is over (it may be the shell's own).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = this.update(cx, |search, cx| {
                let q = search.asked.clone();
                search.ask(&q, cx);
            });
        });
    }

    fn open(&mut self, app: &str, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.shell.update(cx, |shell, cx| {
            shell.open_link(link, window, cx) || shell.open_app(app, window, cx)
        });
    }

    fn field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(field) = &self.field {
            return field.clone();
        }
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Search your apps"));
        cx.subscribe_in(
            &field,
            window,
            |search, field, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let q = field.read(cx).value().to_string();
                    search.ask(&q, cx);
                }
            },
        )
        .detach();
        self.field = Some(field.clone());
        field
    }
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = self.field(window, cx);
        let muted = cx.theme().muted_foreground;
        let input = div().id("home-search").test_support().child(
            Input::new(&field)
                .prefix(Icon::from(IconName::Search))
                .cleanable(true),
        );
        let mut page = v_flex().gap_2().child(input);
        if self.asked.is_empty() {
            return page;
        }
        if self.hits.is_empty() {
            return page.child(
                div()
                    .id("search-none")
                    .test_support()
                    .text_sm()
                    .text_color(muted)
                    .child(format!("Nothing found for \u{201c}{}\u{201d}", self.asked)),
            );
        }
        let rows = self.hits.iter().enumerate().map(|(i, (app, hit))| {
            let (app, link) = (app.clone(), hit.link.clone());
            v_flex()
                .id(ElementId::NamedInteger("search-hit".into(), i as u64))
                .test_support()
                .pressable(true)
                .press_tint(cx)
                .py_1()
                .on_click(
                    cx.listener(move |search, _, window, cx| search.open(&app, &link, window, cx)),
                )
                .child(Label::new(hit.title.clone()))
                .children(
                    hit.detail
                        .clone()
                        .map(|detail| div().text_sm().text_color(muted).child(detail)),
                )
        });
        page = page.child(v_flex().id("search-hits").test_support().children(rows));
        page
    }
}
