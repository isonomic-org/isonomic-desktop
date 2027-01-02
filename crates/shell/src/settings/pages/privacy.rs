// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Privacy & permissions: what stays on this computer, what each app may
//! reach (on its own page, `app_page`), remembered approvals, problem
//! reports and usage analytics, and what is kept where. What an app holds
//! is the engine's (`permissions.*`); problem reports are the window's own.
//!
//! "Only this device" is left out, as the design has no such control; its
//! Models row and the summary's link to it are drawn only by tests. No
//! analytics sender exists (G9): the switch is saved, off by default, and
//! nothing is sent.

use std::rc::Rc;
use ui::assets::IconName;

use reports::settings::Mode;
use ui::base::v_flex;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::setting::{SettingField, SettingItem, SettingPage};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::segmented_switcher::{Segment, SegmentedSwitcher};
use ui::prelude::FluentBuilder as _;
use ui::Axis;
use ui::{IntoElement, ParentElement as _, SharedString, Styled as _};

use super::super::data::Loaded;
use super::super::dialogs::confirm;
use super::super::engine::NEEDS_UPDATE;
use super::super::{ids, states};
use super::general::switch;
use super::{privacy_reports, slug, PageInputs};
use crate::workspace::engine::OLDER_ENGINE;

pub const PAGE: &str = "privacy";

/// Usage analytics: off unless the person turns it on.
pub const ANALYTICS: &str = "privacy.analytics";

/// Said under the page's title.
pub const LINE: &str =
    "What your apps may reach, what leaves this computer, and what is kept where.";

/// The section with a row for each app.
pub const APPS: &str = "What each app can reach";

/// Said under What each app can reach.
pub const BY_APP: &str = "Open an app to change what it can reach.";

/// Said first on the page.
pub const SUMMARY: &str = "Everything stays on this computer unless you turn something on below.";

/// What usage analytics would send, and what never.
pub const COLLECTED: &str = "Which features are used and how often, the app version and the \
     system version. Never your chats, files, memory, prompts, keys or anything you type.";

/// Said under What is kept where while no account is signed in.
pub const NO_ACCOUNT: &str = "You are not signed in. Everything you keep stays on this computer.";

/// What is kept where, once signed in: where, then what.
pub const KEPT_WHERE: [(&str, &str); 3] = [
    (
        "On this computer only",
        "Display name and picture, the names of your computers, chats, files, memory, \
         provider and connector keys.",
    ),
    (
        "On the Isonomic chain, in public",
        "The account address, that its keys changed and when, the public keys, and a linked \
         wallet\u{2019}s address. No name, email, device model or content.",
    ),
    (
        "With Isonomic\u{2019}s sign-in service",
        "The email address and the account address it points to. Deleted when you close the \
         account.",
    ),
];

/// The control first on the page, for tests.
pub const FIRST: &str = "summary";

/// The choices for problem reports, in order.
pub const MODES: [(Mode, &str); 3] = [
    (Mode::Ask, "Ask each time"),
    (Mode::Always, "Send automatically"),
    (Mode::Never, "Never send"),
];

/// The section of problem reports and usage analytics.
pub const REPORTS: &str = "Reports and analytics";

/// The section of what is kept where.
pub const KEPT: &str = "What is kept where";

/// The rows of the section `title`, or `None` when it is not this page's.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let items = match title {
        "Summary" => vec![summary(inputs)],
        APPS => by_app(inputs),
        "Remembered approvals" => vec![clear_approvals(inputs)],
        REPORTS => vec![
            report_mode(inputs),
            privacy_reports::kept_link(inputs),
            switch(
                &inputs.model,
                "Share anonymous usage data to help improve Isonomic",
                COLLECTED,
                ANALYTICS,
                false,
            )
            .keywords(["Usage analytics", "Privacy & permissions"]),
            privacy_reports::sent_link(inputs),
        ],
        KEPT => kept_where(inputs),
        _ => return None,
    };
    Some(items)
}

/// The sub-pages under Privacy & permissions.
pub fn with_sub_pages(page: SettingPage, inputs: &PageInputs) -> SettingPage {
    page.sub_page(privacy_reports::reports_page(inputs))
        .sub_page(privacy_reports::sent_page())
}

/// A button that opens the page `key`.
fn go_to(
    view: &ui::WeakEntity<super::super::Settings>,
    id: SharedString,
    label: &'static str,
    key: &'static str,
) -> Button {
    let view = view.clone();
    Button::new(id)
        .label(label)
        .small()
        .on_click(move |_, _, cx| {
            let _ = view.update(cx, |view, cx| view.open(key, cx));
        })
}

/// Why "Only this device" is off while the engine does not keep it.
pub const ONLY_HERE_NOT_YET: &str =
    "This needs an engine update, so Models can\u{2019}t turn it on yet.";

fn summary(inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    // The design has no "Only this device" control, so the button to it is
    // drawn only where the Models row is (`show_left_out`).
    let left_out = inputs.left_out;
    // Models' switch can be turned on only once the engine has said what it
    // keeps; until then the button would lead to a row that is off.
    let off: Option<SharedString> = match &inputs.models.only_here {
        _ if inputs.engine.is_none() => Some("This window was opened without the engine.".into()),
        Loaded::Failed(why) if why == NEEDS_UPDATE || why == OLDER_ENGINE => {
            Some(ONLY_HERE_NOT_YET.into())
        }
        Loaded::Failed(why) => Some(format!("Couldn\u{2019}t be read: {why}").into()),
        _ => None,
    };
    SettingItem::render(move |_, window, cx| {
        let id = ids::control(PAGE, "summary.only-this-device");
        let open = go_to(&view, id.clone(), "Only this device", "models");
        let open = match off.clone() {
            None => open.into_any_element(),
            Some(why) => states::why(
                ids::part(&id, "why"),
                open.disabled(true),
                "Only this device",
                why,
                window,
                cx,
            )
            .into_any_element(),
        };
        states::findable(
            ids::control(PAGE, FIRST),
            v_flex()
                .w_full()
                .gap_2()
                .child(states::note("summary", SUMMARY).icon(IconName::Security))
                .when(left_out, |this| this.child(open)),
        )
    })
    .keywords(
        ["Summary", "Privacy & permissions"]
            .into_iter()
            .chain(left_out.then_some("Only this device")),
    )
}

fn by_app(inputs: &PageInputs) -> Vec<SettingItem> {
    let apps: Vec<_> = inputs
        .apps
        .iter()
        .filter(|app| app.has_permissions())
        .collect();
    if apps.is_empty() {
        let id = ids::section(PAGE, APPS);
        return vec![SettingItem::render(move |_, _, _| {
            states::empty(
                id.clone(),
                IconName::Apps,
                "No apps",
                "No app here can be given your folders or the web.",
                None,
            )
        })
        .keywords(["What each app can reach", "Privacy & permissions"])];
    }
    apps.into_iter()
        .enumerate()
        .map(|(ix, app)| {
            let description = match inputs.privacy.held.get(&app.id) {
                None | Some(Loaded::Waiting) if inputs.engine.is_some() && !inputs.offline => {
                    "Reading what it holds\u{2026}".to_string()
                }
                Some(Loaded::Ready(held)) => super::super::data_privacy::summary(held),
                Some(Loaded::Failed(why)) => why.clone(),
                _ => "Shown once the engine is running.".to_string(),
            };
            let failed = matches!(inputs.privacy.held.get(&app.id), Some(Loaded::Failed(_)))
                && inputs.engine.is_some()
                && !inputs.offline;
            let (view, id) = (inputs.view.clone(), app.id.clone());
            let row = ids::control(PAGE, &format!("app.{}", slug(&id)));
            let keywords = [
                app.name.as_str(),
                "What each app can reach",
                "Privacy & permissions",
            ];
            let name = SharedString::from(app.name.clone());
            let description = SharedString::from(description);
            if !failed {
                // A row that opens the app's page, with the library's chevron.
                return SettingItem::link(name, move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.open_app_page(&id, cx));
                })
                .id(row)
                .description(description)
                .keywords(keywords);
            }
            // The engine's words are the row's description.
            let field = SettingField::render(move |_, _, _| {
                let (view, id) = (view.clone(), id.clone());
                let button = Button::new(ids::part(&row, "retry"))
                    .label("Retry")
                    .small()
                    .on_click(move |_, _, cx| {
                        let id = id.clone();
                        let _ = view.update(cx, |view, cx| view.read_held(id, cx));
                    });
                if ix == 0 {
                    states::findable(ids::section(PAGE, APPS), button).into_any_element()
                } else {
                    button.into_any_element()
                }
            });
            SettingItem::new(name, field)
                .description(description)
                .keywords(keywords)
        })
        .collect()
}

fn clear_approvals(inputs: &PageInputs) -> SettingItem {
    let count = inputs.privacy.remembered().len();
    let busy = inputs.privacy.clearing;
    let usable = inputs.engine.is_some() && !inputs.offline;
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let view = view.clone();
        Button::new(ids::control(PAGE, "clear-approvals"))
            .label("Clear all\u{2026}")
            .small()
            .danger()
            .loading(busy)
            .disabled(busy || !usable)
            .on_click(move |_, window, cx| {
                let view = view.clone();
                confirm::open(
                    ids::control(PAGE, "clear-approvals-dialog"),
                    "Clear all remembered approvals?",
                    "Your apps ask again the next time they need something you allowed before.",
                    "Clear all",
                    Rc::new(move |_, cx| {
                        let _ = view.update(cx, |view, cx| view.clear_approvals(cx));
                    }),
                    window,
                    cx,
                );
            })
    });
    let description = match (&inputs.privacy.clear_failed, count) {
        (Some(why), _) => why.clone(),
        (None, 0) => "None remembered. Each app\u{2019}s own are on its page.".to_string(),
        (None, n) => {
            format!("{n} remembered. Every app will ask again each time. You confirm first.")
        }
    };
    SettingItem::new("Clear all remembered approvals", field)
        .description(SharedString::from(description))
        .keywords(["Remembered approvals", "Clear", "Privacy & permissions"])
}

/// What is kept where: a row for each place, or that nothing leaves this
/// computer while no account is signed in, then a way to Account.
fn kept_where(inputs: &PageInputs) -> Vec<SettingItem> {
    // Signing in needs the engine's account calls (G5); only the
    // scripted account port signs in until then.
    let said: Vec<(&str, &str)> = match inputs.account.signed_in() {
        Some(_) => KEPT_WHERE.to_vec(),
        None if inputs.account.sign_out_pending => {
            vec![(
                "Sign-out pending",
                super::super::account_port::SIGN_OUT_PENDING,
            )]
        }
        None => vec![("Not signed in", NO_ACCOUNT)],
    };
    let view = inputs.view.clone();
    let open = SettingItem::link("Open Account", move |_, cx| {
        let _ = view.update(cx, |view, cx| view.open("account", cx));
    })
    .id(ids::control(PAGE, "open-account"))
    .keywords(["Account", "Privacy & permissions"]);
    said.into_iter()
        .enumerate()
        .map(|(ix, (title, body))| {
            // The first row carries the section's id, so tests read it.
            let id = (ix == 0).then(|| ids::control(PAGE, "your-account"));
            let field = SettingField::render(move |_, _, _| match id.clone() {
                Some(id) => states::findable(id, ui::div()).into_any_element(),
                None => ui::div().into_any_element(),
            });
            SettingItem::new(title, field).description(body).keywords([
                title,
                "What is kept where",
                "Your account",
            ])
        })
        .chain(std::iter::once(open))
        .collect()
}

fn report_mode(inputs: &PageInputs) -> SettingItem {
    let now = inputs.privacy.report_mode;
    let usable = inputs.reports_kept;
    let view = inputs.view.clone();
    let field = SettingField::render(move |_, _, _| {
        let selected = MODES
            .iter()
            .position(|(mode, _)| Some(*mode) == now)
            .unwrap_or(0);
        let segments = MODES
            .iter()
            .map(|(_, label)| Segment::new(*label).disabled(!usable))
            .collect();
        let view = view.clone();
        let id = ids::control(PAGE, "reports");
        let switcher = SegmentedSwitcher::new(ids::part(&id, "segments"), segments, selected)
            .label("Problem reports")
            .on_select(move |ix, _, cx| {
                if let Some((mode, _)) = MODES.get(ix) {
                    let _ = view.update(cx, |view, cx| view.set_report_mode(*mode, cx));
                }
            });
        states::findable(id, switcher)
    });
    let description = match (&inputs.privacy.report_failed, usable) {
        (Some(why), _) => why.clone(),
        (None, false) => "This copy of Isonomic keeps no problem reports.".to_string(),
        (None, true) => {
            "When Isonomic or an app stops, a report can help fix it. It never holds your \
             chats or files."
                .to_string()
        }
    };
    // The choices stand under their words, so they fit a narrow window.
    SettingItem::new("Problem reports", field)
        .layout(Axis::Vertical)
        .description(SharedString::from(description))
        .keywords(["Problem reports", "Privacy & permissions"])
}
