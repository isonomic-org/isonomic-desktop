// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings in the window: a gear at the foot of the rail (below the
//! update button, when there is one), and the pages in the place of the
//! tabs until a tab is chosen again. Settings keeps its page while the
//! window runs, so it opens where it was left.
//!
//! The window offers Settings once it is told what it is kept in
//! (`offer_settings`), as the app does at every start.

use std::rc::Rc;
use std::sync::Arc;

use futures::Stream;
use isonomic_app::settings::{Keeper, LocalKeeper};
use isonomic_app::{SettingsStore, OWN_PAGE};
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::{Selectable as _, Sizable as _};
use ui::{
    div, tokens, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Styled as _, TestSupportExt as _, Window,
};

use reports::kept::Kept;

use super::app_pages::{key, AppPage, OpenLink};
use super::data_privacy::{InstalledApp, Shortcut};
use super::engine::SettingsEngine;
use super::model::{self, ModelEvent, SaveFailed, SettingsModel};
use super::pages::about::AboutInputs;
use super::pages::appearance;
use super::states::Action;
use super::{icons, nav, Settings};
use crate::menubar::LoginToggle;
use crate::Shell;

/// The window's hold on Settings.
#[derive(Default)]
pub struct Slot {
    store: Option<Arc<dyn SettingsStore>>,
    /// The window's own settings, read when Settings is offered so the
    /// look they choose applies from the start.
    model: Option<Entity<SettingsModel>>,
    view: Option<Entity<Settings>>,
    /// What Settings asks the engine, once offered.
    engine: Option<Arc<dyn SettingsEngine>>,
    /// The login item, where this copy has one.
    login: Option<Arc<dyn LoginToggle>>,
    /// Opens the acknowledgements.
    acknowledgements: Option<Action>,
    /// Whether this copy updates itself.
    updates_on: bool,
    /// The keys the window handles, for Keyboard shortcuts.
    shortcuts: Vec<Shortcut>,
    /// The problem reports the window keeps.
    reports: Option<Arc<Kept>>,
    /// The Capsule folder, for Capsule & storage.
    capsule: Option<std::path::PathBuf>,
    /// Whether the pages stand in the tabs' place.
    pub(crate) shown: bool,
}

impl Slot {
    /// Whether the window offers Settings at all.
    pub(crate) fn offered(&self) -> bool {
        self.store.is_some()
    }
}

impl Shell {
    /// Put the gear on the rail: Settings will keep its values in `store`.
    /// The kept look (mode, text size, motion) is applied once it is read.
    /// The apps' settings are kept there too, each in its own scope.
    pub fn offer_settings(&mut self, store: Arc<dyn SettingsStore>, cx: &mut Context<Self>) {
        let model = cx.new(|cx| SettingsModel::new(Arc::clone(&store), cx));
        cx.subscribe(&model, |_, model, event, cx| {
            // The kept look, and again when a failed save puts it back.
            if matches!(event, ModelEvent::Loaded | ModelEvent::Restored) {
                appearance::apply(&model, cx);
            }
        })
        .detach();
        self.settings.model = Some(model);
        self.keep_app_settings_in(Rc::new(LocalKeeper::new(Arc::clone(&store))), cx);
        self.settings.store = Some(store);
        cx.notify();
    }

    /// Keep the apps' settings in `keeper` from now on: one that can say
    /// that a change could not be kept, and why.
    pub fn keep_app_settings_in(&mut self, keeper: Rc<dyn Keeper>, cx: &mut Context<Self>) {
        isonomic_app::settings::init(keeper, cx);
    }

    /// Saves of the window's own settings that did not reach the disk:
    /// Settings shows the reason and the values last saved, unless a
    /// newer change has overtaken the failure.
    pub fn follow_save_failures(
        &mut self,
        failures: impl Stream<Item = SaveFailed> + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(model) = self.settings.model.clone() {
            model::follow_failures(model, failures, cx);
        }
    }

    /// The window's own settings, once Settings is offered.
    pub fn settings_model(&self) -> Option<&Entity<SettingsModel>> {
        self.settings.model.as_ref()
    }

    /// Be light, dark or as the system is from now on, where Settings is
    /// offered to keep the choice.
    pub fn use_mode(&mut self, mode: ui::appearance::Mode, cx: &mut Context<Self>) {
        if let Some(model) = &self.settings.model {
            appearance::use_mode(model, mode, cx);
        }
    }

    /// Let Settings turn the login item on and off (General, Engine).
    pub fn offer_settings_login(&mut self, login: Arc<dyn LoginToggle>) {
        self.settings.login = Some(login);
    }

    /// What About's Acknowledgements row opens.
    pub fn offer_acknowledgements(&mut self, open: impl Fn(&mut Window, &mut ui::App) + 'static) {
        self.settings.acknowledgements = Some(Rc::new(open));
    }

    /// Say that this copy updates itself, so About shows where updates
    /// stand rather than that they are not set up.
    pub fn set_updates_on(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.updates_on = on;
        self.tell_settings_about(cx);
    }

    /// Give Settings what About shows from the window.
    pub(crate) fn tell_settings_about(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.settings.view.clone() else {
            return;
        };
        let about = AboutInputs {
            updates_on: self.settings.updates_on,
            status: self.update_status().clone(),
            relaunch: self
                .relaunch_action()
                .map(|act| Rc::new(move |_: &mut Window, cx: &mut ui::App| act(cx)) as Action),
            acknowledgements: self.settings.acknowledgements.clone(),
        };
        view.update(cx, |view, cx| view.set_about(about, cx));
    }

    /// The keys the window handles, listed on Keyboard shortcuts.
    pub fn offer_settings_shortcuts(&mut self, shortcuts: Vec<Shortcut>) {
        self.settings.shortcuts = shortcuts;
    }

    /// The problem reports the window keeps, listed and set on Privacy &
    /// permissions.
    pub fn offer_settings_reports(&mut self, kept: Arc<Kept>) {
        self.settings.reports = Some(kept);
    }

    /// The Capsule folder, shown and measured on Capsule & storage.
    pub fn offer_settings_capsule(&mut self, capsule: std::path::PathBuf) {
        self.settings.capsule = Some(capsule);
    }

    /// The apps on the rail, in rail order, as their manifests name them.
    fn installed_apps(&self, cx: &ui::App) -> Vec<InstalledApp> {
        self.tabs
            .iter()
            .filter_map(|tab| tab.app.as_ref())
            .map(|app| InstalledApp::from_manifest(app.read(cx).registration().manifest()))
            .collect()
    }

    /// The apps' own pages, in rail order.
    pub(crate) fn app_pages(&self, cx: &ui::App) -> Vec<AppPage> {
        let apps = self.tabs.iter().filter_map(|tab| tab.app.as_ref());
        apps.filter_map(|app| {
            let page = AppPage::of(app.read(cx).registration())?;
            Some(AppPage {
                tab: Some(app.clone()),
                ..page
            })
        })
        .collect()
    }

    /// Let Settings ask `engine` for what the engine knows. Given before
    /// Settings is first shown.
    pub fn offer_settings_engine(&mut self, engine: Arc<dyn SettingsEngine>) {
        self.settings.engine = Some(engine);
    }

    /// Show Settings in the place of the tabs, where it has been offered,
    /// on the page it was left on (General the first time).
    pub fn show_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.bring_settings(cx);
    }

    fn bring_settings(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.settings.store.clone() else {
            return;
        };
        let engine = self.settings.engine.clone();
        let model = self.settings.model.clone();
        let login = self.settings.login.clone();
        let shortcuts = self.settings.shortcuts.clone();
        let kept = self.settings.reports.clone();
        let capsule = self.settings.capsule.clone();
        let fresh = self.settings.view.is_none();
        let view = self
            .settings
            .view
            .get_or_insert_with(|| {
                cx.new(|cx| {
                    let mut view = match model {
                        Some(model) => Settings::with_model(model, engine, cx),
                        None => Settings::new(store, engine, cx),
                    };
                    if let Some(login) = login {
                        view.use_login(login, cx);
                    }
                    view.set_shortcuts(shortcuts, cx);
                    if let Some(kept) = kept {
                        view.use_reports(kept, cx);
                    }
                    if let Some(capsule) = capsule {
                        view.set_capsule(capsule, cx);
                    }
                    view
                })
            })
            .clone();
        if fresh {
            self.tell_settings_about(cx);
        }
        let installed = self.installed_apps(cx);
        let shell = cx.entity().downgrade();
        let open: OpenLink = Rc::new(move |link, window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.open_link(link, window, cx));
        });
        let pages = self.app_pages(cx).into_iter().map(|page| AppPage {
            open_link: Some(Rc::clone(&open)),
            ..page
        });
        let pages = pages.collect();
        view.update(cx, |view, cx| {
            view.set_apps(installed, cx);
            view.set_app_pages(pages, cx);
            view.refresh(cx);
        });
        self.settings.shown = true;
        cx.notify();
    }

    /// Show Settings open on the page called `key`.
    pub fn show_settings_page(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_settings_tab(key, None, window, cx);
    }

    /// The same, on the page's tab at `tab`.
    pub fn show_settings_tab(
        &mut self,
        key: &str,
        tab: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_settings(window, cx);
        if let Some(view) = self.settings.view.clone() {
            view.update(cx, |view, cx| view.open_on(key, tab, cx));
        }
    }

    /// The app `app` asked for the Settings page `page`: its own when that
    /// is [`OWN_PAGE`]. Nothing is shown when there is no such page.
    pub(crate) fn app_asked_for_settings(&mut self, app: &str, page: &str, cx: &mut Context<Self>) {
        let own = page == OWN_PAGE;
        let there = match own {
            true => self.app_pages(cx).iter().any(|page| page.id == app),
            false => nav::find(page).is_some(),
        };
        if !there {
            return;
        }
        self.bring_settings(cx);
        let key = if own { key(app) } else { page.to_owned() };
        if let Some(view) = self.settings.view.clone() {
            view.update(cx, |view, cx| view.open(&key, cx));
        }
    }

    /// Tell Settings that a tab took its place.
    pub(crate) fn settings_hidden(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = &self.settings.view {
            view.update(cx, |view, _| view.hidden());
        }
    }

    /// Settings, while it is on show.
    pub fn settings(&self) -> Option<&Entity<Settings>> {
        self.settings.view.as_ref().filter(|_| self.settings.shown)
    }

    /// The foot of the rail: the space that pushes it down, the update
    /// button while there is an update, and the gear where Settings has
    /// been offered.
    pub(crate) fn rail_foot(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut foot: Vec<AnyElement> = self.update_button(cx).into_iter().collect();
        if self.settings.offered() {
            let gear = Button::new("rail-button-settings")
                .ghost()
                .small()
                .size(tokens::rail_button())
                .selected(self.settings.shown)
                .icon(icons::icon("settings"))
                .tooltip("Settings")
                .accessibility_label("Settings")
                .on_click(cx.listener(|shell, _, window, cx| shell.show_settings(window, cx)));
            let gear = div().id("rail-settings").test_support().child(gear);
            foot.push(gear.into_any_element());
        }
        if !foot.is_empty() {
            foot.insert(0, div().flex_1().into_any_element());
        }
        foot
    }

    /// What stands beside the rail: Settings, or the chosen tab.
    pub(crate) fn shown(&self) -> AnyElement {
        match self.settings() {
            Some(settings) => settings.clone().into_any_element(),
            None => self.tabs[self.selected].view.clone().into_any_element(),
        }
    }
}
