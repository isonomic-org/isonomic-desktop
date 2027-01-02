// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Two sub-pages of Privacy & permissions: the problem reports kept on
//! this computer, each shown as it would be sent or deleted, and what
//! usage analytics has sent, which is nothing: no sender exists (G9).

use reports::store::Pending;
use ui::assets::IconName;
use ui::base::v_flex;
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use ui::component::theme::ActiveTheme as _;
use ui::component::{Sizable as _, WindowExt as _};
use ui::{
    div, tokens, App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
};

use super::super::data::Loaded;
use super::super::data_privacy::{report_kind, written_at};
use super::super::{ids, states};
use super::privacy::PAGE;
use super::PageInputs;

/// The sub-page of the kept reports.
pub const REPORTS_PAGE: &str = "privacy/reports";
/// The sub-page of what analytics sent.
pub const SENT_PAGE: &str = "privacy/analytics-sent";

/// Said on the analytics sub-page while nothing is sent.
pub const NOTHING_SENT: &str = "Nothing is sent";

fn reports_id() -> SharedString {
    ids::control(PAGE, "reports-kept")
}

fn sent_id() -> SharedString {
    ids::control(PAGE, "analytics-sent")
}

/// A row with a button that opens the sub-page `key`.
fn link(
    inputs: &PageInputs,
    id: SharedString,
    title: &'static str,
    description: String,
    key: &'static str,
) -> SettingItem {
    let selection = inputs.selection.clone();
    let field = SettingField::render(move |_, _, _| {
        let selection = selection.clone();
        Button::new(id.clone())
            .label("Show")
            .small()
            .ghost()
            .on_click(move |_, _, cx| {
                selection.update(cx, |selection, cx| selection.open_sub_page(key, cx));
            })
    });
    SettingItem::new(title, field)
        .description(SharedString::from(description))
        .keywords([title, "Privacy & permissions"])
}

/// The row that opens the kept reports.
pub fn kept_link(inputs: &PageInputs) -> SettingItem {
    let description = match &inputs.privacy.reports {
        Loaded::Ready(list) if list.is_empty() => "None kept.".to_string(),
        Loaded::Ready(list) if list.len() == 1 => "1 kept.".to_string(),
        Loaded::Ready(list) => format!("{} kept.", list.len()),
        _ => "Reports waiting to be sent or deleted.".to_string(),
    };
    link(
        inputs,
        reports_id(),
        "Reports kept on this computer",
        description,
        REPORTS_PAGE,
    )
}

/// The row that opens what analytics sent.
pub fn sent_link(inputs: &PageInputs) -> SettingItem {
    link(
        inputs,
        sent_id(),
        "See what is sent",
        "Everything usage analytics has sent, as it was sent.".to_string(),
        SENT_PAGE,
    )
}

/// The kept reports, newest first, each a row with Show report and Delete.
pub fn reports_page(inputs: &PageInputs) -> SettingPage {
    let page = SettingPage::new("Reports kept on this computer").key(REPORTS_PAGE);
    let id = ids::part(&reports_id(), "list");
    let failed = inputs.privacy.report_failed.clone();
    let rows: Vec<SettingItem> = match &inputs.privacy.reports {
        Loaded::Ready(list) if !list.is_empty() => list
            .iter()
            .rev()
            .enumerate()
            .map(|(ix, report)| report_row(report, (ix == 0).then(|| id.clone()), inputs))
            .collect(),
        list => {
            let list = list.clone();
            let id = id.clone();
            vec![SettingItem::render(move |_, _, _| {
                let shown = match &list {
                    Loaded::Failed(why) => div().child(why.clone()).into_any_element(),
                    Loaded::Ready(_) => states::empty(
                        ids::part(&id, "empty"),
                        IconName::Report,
                        "No reports kept",
                        "Nothing is waiting to be sent.",
                        None,
                    )
                    .into_any_element(),
                    Loaded::Waiting => {
                        states::loading(ids::part(&id, "loading"), "Reports").into_any_element()
                    }
                };
                states::findable(id.clone(), shown)
            })]
        }
    };
    // A delete that failed says why above the list.
    let failed = failed.map(|why| {
        let id = ids::part(&reports_id(), "delete-failed");
        SettingItem::render(move |_, _, _| {
            states::findable(id.clone(), Alert::error("alert", why.clone()))
        })
    });
    page.group(SettingGroup::new().items(failed.into_iter().chain(rows)))
}

/// A report's name in its ids: its file name without `.json`.
fn report_key(report: &Pending) -> String {
    report
        .path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A kept report: what kind it is and when it was written, with Show report
/// and Delete. The first carries the list's id, so the search lands on it.
fn report_row(report: &Pending, list: Option<SharedString>, inputs: &PageInputs) -> SettingItem {
    let base = ids::part(&reports_id(), &report_key(report));
    let when = written_at(report)
        .map(|millis| super::account::day(millis / 1000))
        .unwrap_or_else(|| "Unknown date".to_string());
    let (shown, deleted, view) = (report.clone(), report.clone(), inputs.view.clone());
    let field = SettingField::render(move |_, _, _| {
        let (shown, deleted, view) = (shown.clone(), deleted.clone(), view.clone());
        let show_report = Button::new(ids::part(&base, "show"))
            .label("Show report")
            .small()
            .on_click(move |_, window, cx| show(&shown, window, cx));
        let delete = Button::new(ids::part(&base, "delete"))
            .label("Delete")
            .small()
            .on_click(move |_, _, cx| {
                let report = deleted.clone();
                let _ = view.update(cx, |view, cx| view.delete_report(report, cx));
            });
        states::row_end(
            None,
            list.clone(),
            [show_report.into_any_element(), delete.into_any_element()],
        )
    });
    SettingItem::new(report_kind(report), field).description(when)
}

/// Open the report's exact bytes in a dialog.
fn show(report: &Pending, window: &mut Window, cx: &mut App) {
    let bytes = report.bytes.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let mono = cx.theme().mono_font_family.clone();
        let lines = bytes.lines().map(|line| {
            div()
                .font_family(mono.clone())
                .text_sm()
                .child(SharedString::from(line.to_string()))
        });
        dialog
            .title("Problem report")
            .centered()
            .w(tokens::content_width())
            .child(
                v_flex()
                    .id(ids::part(&reports_id(), "report"))
                    .test_support()
                    .h(tokens::report_bytes_height())
                    .overflow_y_scroll()
                    .children(lines),
            )
            .footer(
                DialogFooter::new().child(
                    Button::new(ids::part(&reports_id(), "done"))
                        .label("Done")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

/// What usage analytics has sent: nothing, since nothing can send.
pub fn sent_page() -> SettingPage {
    let item = SettingItem::render(|_, _, _| {
        let id = ids::part(&sent_id(), "list");
        states::findable(
            id.clone(),
            states::empty(
                ids::part(&id, "empty"),
                IconName::Report,
                NOTHING_SENT,
                "Isonomic sends no usage data.",
                None,
            ),
        )
    });
    SettingPage::new("What is sent")
        .key(SENT_PAGE)
        .group(SettingGroup::new().item(item))
}
