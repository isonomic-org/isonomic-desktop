// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Local controls supplied by an installed app. Reading the registration
//! and the settings slots needs neither an open app nor an engine grant.

use isonomic_app::settings::{self, AnySetting, Control, Json, Page, Row};
use isonomic_app::Registration;
use ui::component::button::Button;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::{Disableable as _, Sizable as _};
use ui::{App, Entity, SharedString, WeakEntity};

use crate::apps::{AppState, AppTab};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPage(WeakEntity<AppTab>);

fn supported(id: &str, page: &Page, all: &[&dyn AnySetting]) -> bool {
    if id.is_empty() || all.is_empty() || !settings::check(id, page, all).is_empty() {
        return false;
    }
    // The SDK checks membership by key. Also check the row's scope and
    // control before installing slots or accepting a write by name.
    page.rows().iter().all(|row| {
        if let Row::Act { ask: None, .. } = row {
            return true;
        }
        let Some(setting) = row.setting() else {
            return false;
        };
        setting.scope() == id
            && !matches!(row, Row::With { .. })
            && matches!(setting.control(), Control::Switch | Control::Choice(_))
            && all.iter().any(|s| {
                s.key() == setting.key() && s.control() == setting.control() && !s.checked()
            })
    })
}

fn bind(registration: &Registration, cx: &mut App) -> bool {
    let id = &registration.manifest().id;
    let all = registration.all_settings();
    if !registration
        .settings()
        .is_some_and(|page| supported(id, page, all))
    {
        return false;
    }
    registration.add_settings(cx);
    all.iter()
        .all(|s| settings::named(id, s.key(), cx).is_some_and(|slot| s.accepts(&slot.get_json(cx))))
}

impl OwnPage {
    pub(crate) fn new(
        registration: &Registration,
        tab: &Entity<AppTab>,
        cx: &mut App,
    ) -> Option<Self> {
        bind(registration, cx).then(|| Self(tab.downgrade()))
    }

    pub(super) fn draw(&self, mut page: SettingPage, cx: &mut App) -> SettingPage {
        let Some(tab) = self.0.upgrade() else {
            return page;
        };
        let registration = tab.read(cx).registration().clone();
        let live = AppTab::live_tab(&tab, cx);
        let Some(data) = registration.settings() else {
            return page;
        };
        page = page.description(data.line);
        for group in data.all_groups() {
            let mut section = SettingGroup::new().title(group.title);
            if let Some(note) = group.note {
                section = section.description(note);
            }
            for row in &group.rows {
                if let Some(item) =
                    Self::item(row, live.as_ref(), &registration.manifest().name, cx)
                {
                    section = section.item(item);
                }
            }
            page = page.group(section);
        }
        page
    }

    fn item(
        row: &Row,
        live: Option<&Entity<AppTab>>,
        name: &str,
        cx: &mut App,
    ) -> Option<SettingItem> {
        if let Row::Act {
            id,
            title,
            button,
            note,
            ask: None,
            ..
        } = *row
        {
            // Keep the note and click on one view, even if the tab is
            // unloaded and rebuilt between drawing and clicking.
            let target = live.and_then(|tab| {
                tab.update(cx, |state, cx| {
                    state.settings_call(cx, |app, cx| {
                        (
                            (tab.downgrade(), app.view().entity_id()),
                            app.row_note(id, cx),
                        )
                    })
                })
            });
            let (target, line) = match target {
                Some((target, line)) => (
                    Some(target),
                    line.unwrap_or_else(|| note.unwrap_or_default().into()),
                ),
                None => (None, format!("Open {name} to use this action.")),
            };
            let field = SettingField::render(move |_, _, cx| {
                let tab = target.clone().filter(|(weak, view)| {
                    weak.upgrade().is_some_and(|tab| {
                        matches!(tab.read(cx).state(), AppState::Open(app) if app.view().entity_id() == *view)
                    })
                });
                Button::new(id)
                    .label(button)
                    .small()
                    .disabled(tab.is_none())
                    .on_click(move |_, window, cx| {
                        let Some((tab, view)) = &tab else { return };
                        let _ = tab.update(cx, |tab, cx| {
                            tab.settings_call(cx, |app, cx| {
                                if app.view().entity_id() == *view {
                                    app.run_act(id, window, cx);
                                }
                            });
                        });
                    })
            });
            return Some(SettingItem::new(title, field).description(SharedString::from(line)));
        }
        let setting = row.setting()?;
        let slot = settings::named(setting.scope(), setting.key(), cx)?;
        let title = setting.title();
        let item = match setting.control() {
            Control::Switch => SettingItem::new(
                title,
                SettingField::switch(
                    move |cx| slot.get_json(cx).as_bool().unwrap_or_default(),
                    move |value, cx| {
                        let _ = slot.set_json(&Json::Bool(value), cx);
                    },
                ),
            ),
            Control::Choice(values) => SettingItem::new(
                title,
                SettingField::dropdown(
                    values
                        .iter()
                        .map(|&(key, label)| (key.into(), label.into()))
                        .collect(),
                    move |cx| {
                        SharedString::from(
                            slot.get_json(cx).as_str().unwrap_or_default().to_owned(),
                        )
                    },
                    move |value, cx| {
                        let _ = slot.set_json(&Json::String(value.to_string()), cx);
                    },
                ),
            ),
            _ => return None,
        };
        Some(
            item.description(SharedString::from(
                slot.failed(cx).unwrap_or(setting.help()).to_owned(),
            ))
            .keywords(setting.words().iter().copied()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use settings::{Group, Setting};

    const ID: &str = "com.example.notes";
    const WRAP: Setting<bool> = Setting::new("wrap", "Wrap lines", || true).scope(ID);
    const OTHER: Setting<bool> = Setting::new("wrap", "Wrap lines", || true).scope("other");

    fn page(rows: Vec<Row>) -> Page {
        Page::new("Notes").group(Group::new("Writing", rows))
    }

    #[test]
    fn a_missing_registration_page_never_installs_slots() {
        struct Empty;
        impl isonomic_app::App for Empty {
            fn manifest() -> isonomic_app::Manifest {
                isonomic_app::Manifest {
                    id: ID.into(),
                    name: "Notes".into(),
                    version: "1.0.0".into(),
                    icon: "notes".into(),
                    capabilities: Default::default(),
                    schemas: vec![],
                }
            }
            fn build(_: isonomic_app::AppContext, _: &mut ui::Window, _: &mut App) -> ui::AnyView {
                unreachable!("reading settings must not build the app")
            }
            fn all_settings() -> &'static [&'static dyn AnySetting] {
                const ALL: &[&dyn AnySetting] = &[&WRAP];
                ALL
            }
        }
        ui::TestAppContext::single().update(|cx| {
            assert!(!bind(&isonomic_app::register::<Empty>(), cx));
            assert!(settings::named(ID, WRAP.key, cx).is_none());
        });
    }

    #[test]
    fn local_controls_require_valid_backing_in_the_apps_scope() {
        let valid = page(vec![Row::switch(&WRAP)]);
        assert!(supported(ID, &valid, &[&WRAP]));
        assert!(!supported(ID, &valid, &[]));
        assert!(!supported(ID, &valid, &[&OTHER]));
        assert!(!supported(ID, &page(vec![Row::switch(&OTHER)]), &[&WRAP]));
        assert!(!supported(
            ID,
            &page(vec![Row::switch(&WRAP), Row::switch(&WRAP)]),
            &[&WRAP]
        ));
        assert!(!supported(ID, &page(vec![]), &[]));
    }

    #[test]
    fn an_action_alone_cannot_create_a_page_or_bypass_a_confirmation() {
        let act = Row::act("count", "Count notes", "Count");
        assert!(!supported(ID, &page(vec![act.clone()]), &[]));
        assert!(supported(
            ID,
            &page(vec![Row::switch(&WRAP), act.clone()]),
            &[&WRAP]
        ));
        assert!(!supported(
            ID,
            &page(vec![
                Row::switch(&WRAP),
                act.ask("Continue?", "Confirm", "Continue")
            ]),
            &[&WRAP]
        ));
    }
}
