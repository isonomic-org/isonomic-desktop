// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The update button at the foot of the rail, bottom left of the window.
//!
//! | The update is | The button | Named |
//! | --- | --- | --- |
//! | being downloaded and checked | busy, not clickable | "Update available" |
//! | verified and ready | marked with a dot | "Relaunch to update" |
//! | being relaunched into | busy | "Relaunch to update" |
//!
//! With nothing newer there is no button. Its name is its accessibility
//! label and, with the version after it, its tooltip.
//!
//! Something that went wrong is a notice on Home for as long as it holds:
//! it stops nothing, and the window goes on running the version it
//! started with. A click that fails is also said where the person is, in
//! a passing message over whichever tab is open, every time it fails:
//! the button never just goes busy and comes back.
//!
//! The shell knows nothing of feeds, downloads or files: the window tells
//! it the status ([`Shell::set_update`]) and what a click does
//! ([`Shell::on_relaunch`]).

use std::rc::Rc;

use ui::component::badge::Badge;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::notification::Notification;
use ui::component::{Icon, Sizable as _, WindowExt as _};
use ui::{
    div, tokens, AnyElement, App, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, TestSupportExt as _, Window,
};

use crate::Shell;

/// The button's name while an update is on its way.
pub const AVAILABLE: &str = "Update available";
/// The button's name once a click opens the new version.
pub const RELAUNCH: &str = "Relaunch to update";
/// The title of Home's notice when an update went wrong.
pub const PROBLEM_TITLE: &str = "Update not installed";

/// How far an update has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateStage {
    /// Nothing newer: no button.
    #[default]
    None,
    /// A newer version is being downloaded and checked.
    Available,
    /// It is verified: a click relaunches into it.
    Ready,
    /// The click has been made.
    Relaunching,
}

/// What the window knows about updates.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateStatus {
    pub stage: UpdateStage,
    /// The newer version, as the tooltip names it.
    pub version: String,
    /// What went wrong and still holds, in words for the person.
    pub problem: Option<String>,
    /// How many problems have been said so far: the same words under a
    /// higher count are a failure that happened again.
    pub problems: u64,
    /// How many clicks on "Relaunch to update" have failed so far. When
    /// it has moved, the problem answers a click and is said over the
    /// window; whoever sets the status knows which problems do.
    pub failed_clicks: u64,
    /// The words of the last failed click: what is said over the window
    /// when `failed_clicks` moves, whatever `problem` says by then.
    pub click_answer: Option<String>,
    /// The last check could not read the feed, so whether this is the
    /// latest version is not known.
    pub unchecked: bool,
}

impl UpdateStatus {
    /// The button's name, when there is a button.
    pub fn label(&self) -> Option<&'static str> {
        match self.stage {
            UpdateStage::None => None,
            UpdateStage::Available => Some(AVAILABLE),
            UpdateStage::Ready | UpdateStage::Relaunching => Some(RELAUNCH),
        }
    }
}

/// What a click on "Relaunch to update" does.
type Relaunch = Rc<dyn Fn(&mut App)>;

/// The window's hold on updates.
#[derive(Default)]
pub struct Slot {
    status: UpdateStatus,
    relaunch: Option<Relaunch>,
    /// A failed click's words, to say over the window at the next draw.
    to_tell: Option<String>,
}

impl Shell {
    /// What a click on "Relaunch to update" does.
    pub fn on_relaunch(&mut self, relaunch: impl Fn(&mut App) + 'static) {
        self.updates.relaunch = Some(Rc::new(relaunch));
    }

    /// Show `status`: the button follows its stage and Home's notice
    /// follows its problem, there while the problem holds and gone with
    /// it. A problem that answers a click (the count of failed clicks
    /// has moved) is also said over the window, each time, the same
    /// words or not, whatever was shown in between, and in the click's
    /// own words even when a check has said something else since. A
    /// problem found in the background never is, whether or not a click
    /// came before it.
    pub fn set_update(&mut self, status: UpdateStatus, cx: &mut Context<Self>) {
        if status == self.updates.status {
            return;
        }
        let shown = &self.updates.status;
        let said = status.problems != shown.problems;
        if said || status.problem != shown.problem {
            let problem = status.problem.clone();
            self.home.update(cx, |home, cx| {
                home.replace_notice(PROBLEM_TITLE, problem, cx)
            });
        }
        if status.failed_clicks != shown.failed_clicks {
            self.updates.to_tell = status.click_answer.clone();
        }
        let ready = status.stage == UpdateStage::Ready && shown.stage != UpdateStage::Ready;
        self.updates.status = status;
        if ready {
            let version = self.updates.status.version.clone();
            self.tell_update_ready(&version, cx);
        }
        self.tell_settings_about(cx);
        cx.notify();
    }

    /// What a click on "Relaunch to update" does, once the window said.
    pub(crate) fn relaunch_action(&self) -> Option<Relaunch> {
        self.updates.relaunch.clone()
    }

    /// Say a failed click over the window. Called from the draw, which
    /// has the window; the message itself opens after it.
    pub(crate) fn tell_update_failure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.updates.to_tell.take() else {
            return;
        };
        window.defer(cx, move |window, cx| {
            window.push_notification(Notification::warning(text).title(PROBLEM_TITLE), cx);
        });
    }

    /// The status on show.
    pub fn update_status(&self) -> &UpdateStatus {
        &self.updates.status
    }

    /// The button, when there is an update to show.
    pub(crate) fn update_button(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let status = &self.updates.status;
        let label = status.label()?;
        let ready = status.stage == UpdateStage::Ready;
        let mut button = Button::new("rail-button-update")
            .ghost()
            .small()
            .size(tokens::rail_button())
            .loading(!ready)
            .tooltip(format!("{label}: Isonomic {}", status.version))
            .accessibility_label(label);
        if let Some(icon) = crate::view::catalog_icon("update-now") {
            button = button.icon(Icon::from(icon));
        }
        if ready {
            if let Some(relaunch) = self.updates.relaunch.clone() {
                button = button.on_click(cx.listener(move |_, _, _, cx| relaunch(cx)));
            }
        }
        let marked = match ready {
            true => Badge::new().dot().child(button).into_any_element(),
            false => button.into_any_element(),
        };
        Some(
            div()
                .id("rail-update")
                .test_support()
                .child(marked)
                .into_any_element(),
        )
    }
}
