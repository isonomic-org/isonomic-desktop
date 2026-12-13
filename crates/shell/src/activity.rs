// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Activity: what each app is waiting on the person for, and what the
//! person has let it do.
//!
//! For every app that runs assistant conversations, the tab shows the
//! approvals waiting for an answer (`approvals.list`), which the person can
//! allow or deny here, and what the app holds (`permissions.list`): its
//! tool kits, switched on or off here, the approvals the person chose to
//! remember, each of which can be ended, and how many folders are linked
//! (linked and unlinked from the app's folders bar). Everything is read
//! from the engine when the tab is opened, after every change, and on
//! Refresh; the engine sends no word when these change.
//!
//! A decision made here is the window's own: it mints the person's token
//! for that one approval (`approvals.user_action`) at the moment they
//! press, and decides with it.

use isonomic_client::{Client, ClientError};
use isonomic_proto::agents::kits::{Effect, Remember};
use isonomic_proto::agents::{DecisionInput, PendingApproval};
use isonomic_proto::manifest::Manifest;
use isonomic_proto::permissions::{
    GrantPermission, Grantable, KitState, Permissions, RememberedApproval, Revocable,
};
use isonomic_proto::ErrorCode;
use ui::{AppContext as _, Context, Entity, SharedString, Window};

use crate::workspace::engine::said;
use crate::{Shell, Tab};

/// The Activity tab's id in the rail.
pub const ACTIVITY_TAB: &str = "activity";

/// One app, as Activity last read it.
pub struct AppActivity {
    pub id: String,
    pub name: SharedString,
    /// What it holds; `None` until the first list arrives.
    pub held: Option<Permissions>,
    /// Approvals waiting for the person, oldest first.
    pub waiting: Vec<PendingApproval>,
    /// Why the last read failed.
    pub error: Option<String>,
    /// The engine does not know the app yet: it was never opened, so it
    /// holds nothing.
    pub unopened: bool,
}

/// Every app's approvals and permissions.
pub struct Activity {
    /// The shell's own client: only it may grant, revoke and decide for
    /// any app.
    client: Client,
    apps: Vec<AppActivity>,
    /// A read is under way.
    reading: bool,
    /// Read again once the read under way is done.
    again: bool,
    /// A change is under way.
    changing: bool,
    /// Why the last change failed; cleared by the next change.
    change_error: Option<String>,
}

/// Whether Activity has anything to show for an app: only apps that run
/// assistant conversations can hold kits, folders or approvals.
pub fn tracked(manifest: &Manifest) -> bool {
    manifest.capabilities.agents.is_some()
}

/// The engine has never granted the app.
fn unknown(error: &ClientError) -> bool {
    matches!(error, ClientError::Engine(wire) if wire.code == ErrorCode::NotFound)
}

/// What an effect means, in the person's words.
pub fn effect_label(effect: &Effect) -> String {
    match effect {
        Effect::ReadsPrivateData => "Read your private data".into(),
        Effect::IngestsUntrustedContent => "Read content from outside".into(),
        Effect::ActsOutward => "Act outside this Mac".into(),
        Effect::ExecutesCode => "Run code".into(),
        Effect::ModifiesData => "Change files".into(),
        Effect::Other(other) => other.replace('_', " "),
    }
}

/// What a remembered approval allows, in one line.
pub fn approval_label(approval: &RememberedApproval) -> String {
    let what = approval
        .effect
        .as_ref()
        .map(effect_label)
        .unwrap_or_else(|| "An approval".into());
    match &approval.scope {
        Some(scope) => format!("{what} in {}", scope.label),
        None => what,
    }
}

/// How long a remembered approval lasts.
pub fn remember_label(remember: &Remember) -> &'static str {
    match remember {
        Remember::Session => "For one conversation",
        Remember::Always => "Until you end it",
        Remember::Once => "This once",
        Remember::Other(_) => "Kept",
    }
}

/// A kit's name as the person reads it.
pub fn kit_label(kit: &str) -> String {
    match kit {
        "web" => "The web".into(),
        other => format!("The \u{201c}{other}\u{201d} tools"),
    }
}

/// Where a kit stands, in words.
pub fn kit_state_label(state: KitState) -> &'static str {
    match state {
        KitState::On => "On",
        KitState::Off => "Off",
        KitState::NotAsked => "Not asked yet",
        _ => "Unknown",
    }
}

impl Activity {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            apps: Vec::new(),
            reading: false,
            again: false,
            changing: false,
            change_error: None,
        }
    }

    /// Follow the app of `manifest`, if it can hold anything.
    pub fn track(&mut self, manifest: &Manifest, cx: &mut Context<Self>) {
        if !tracked(manifest) || self.apps.iter().any(|a| a.id == manifest.id) {
            return;
        }
        self.apps.push(AppActivity {
            id: manifest.id.clone(),
            name: manifest.name.clone().into(),
            held: None,
            waiting: Vec::new(),
            error: None,
            unopened: false,
        });
        cx.notify();
    }

    pub fn apps(&self) -> &[AppActivity] {
        &self.apps
    }

    pub fn is_reading(&self) -> bool {
        self.reading
    }

    pub fn is_changing(&self) -> bool {
        self.changing
    }

    /// Why the last change failed.
    pub fn change_error(&self) -> Option<&str> {
        self.change_error.as_deref()
    }

    /// How many approvals wait for the person, across apps.
    pub fn waiting(&self) -> usize {
        self.apps.iter().map(|a| a.waiting.len()).sum()
    }

    /// Read every app's approvals and permissions from the engine again.
    /// Asked while a read is under way, it reads once more after it.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.reading {
            self.again = true;
            return;
        }
        self.reading = true;
        let client = self.client.clone();
        let ids: Vec<String> = self.apps.iter().map(|a| a.id.clone()).collect();
        cx.spawn(async move |view, cx| {
            let mut read = Vec::with_capacity(ids.len());
            for id in ids {
                let held = client.permissions().list(Some(&id)).await;
                let waiting = client.agents().approvals(Some(&id)).await;
                read.push((id, held, waiting));
            }
            let _ = view.update(cx, |view, cx| {
                view.reading = false;
                for (id, held, waiting) in read {
                    let Some(app) = view.apps.iter_mut().find(|a| a.id == id) else {
                        continue;
                    };
                    app.error = None;
                    app.unopened = false;
                    match held {
                        Ok(held) => app.held = Some(held),
                        Err(error) if unknown(&error) => {
                            app.held = None;
                            app.unopened = true;
                        }
                        Err(error) => app.error = Some(said(error)),
                    }
                    match waiting {
                        Ok(waiting) => app.waiting = waiting,
                        Err(error) if unknown(&error) => app.waiting.clear(),
                        Err(error) => app.error = app.error.take().or(Some(said(error))),
                    }
                }
                if std::mem::take(&mut view.again) {
                    view.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The person answered a waiting approval here: mint their token for
    /// it, then decide.
    pub fn decide(&mut self, waiting: &PendingApproval, allow: bool, cx: &mut Context<Self>) {
        let (session, approval) = (waiting.session.clone(), waiting.request.approval.clone());
        self.start(cx, async move |client: Client| {
            let agents = client.agents();
            let token = agents.user_action(&session, &approval, None).await?;
            let decision = if allow {
                DecisionInput::Allow
            } else {
                DecisionInput::Deny
            };
            agents
                .decide(&session, &approval, decision, Some(&token))
                .await
        });
    }

    /// End a remembered approval: the app asks again next time.
    pub fn forget(&mut self, app: &str, approval: &str, cx: &mut Context<Self>) {
        let (app, id) = (app.to_string(), approval.to_string());
        self.start(cx, async move |client: Client| {
            client
                .permissions()
                .revoke(&app, Revocable::Approval(id))
                .await
        });
    }

    /// Turn a kit on or off for an app.
    pub fn switch_kit(&mut self, app: &str, kit: &str, on: bool, cx: &mut Context<Self>) {
        let (app, kit) = (app.to_string(), kit.to_string());
        self.start(cx, async move |client: Client| {
            let permissions = client.permissions();
            if on {
                let grant = GrantPermission {
                    app: app.as_str().into(),
                    grant: Grantable::Kit(kit),
                    session: None,
                    expires_at: None,
                };
                permissions.grant(grant).await.map(|_| ())
            } else {
                permissions.revoke(&app, Revocable::Kit(kit)).await
            }
        });
    }

    /// Run one change on the engine, then read again. One at a time:
    /// while one runs, the tab says so and disables every control that
    /// changes something, so a second press cannot reach here; one that
    /// does anyway is dropped rather than queued behind a change whose
    /// outcome may make it moot.
    fn start<F>(&mut self, cx: &mut Context<Self>, change: F)
    where
        F: AsyncFnOnce(Client) -> Result<(), ClientError> + 'static,
    {
        if self.changing {
            return;
        }
        self.changing = true;
        self.change_error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let done = change(client).await;
            let _ = view.update(cx, |view, cx| {
                view.changing = false;
                if let Err(error) = done {
                    view.change_error = Some(said(error));
                }
                view.refresh(cx);
            });
        })
        .detach();
        cx.notify();
    }
}

impl Shell {
    /// Add the Activity tab, reading through `client` (the shell's own),
    /// for every app mounted now and later.
    pub fn offer_activity(&mut self, client: Client, cx: &mut Context<Self>) -> Entity<Activity> {
        if let Some(activity) = self.activity.clone() {
            return activity;
        }
        let manifests: Vec<Manifest> = self
            .tabs
            .iter()
            .filter_map(|tab| tab.app.as_ref())
            .map(|app| app.read(cx).registration().manifest().clone())
            .collect();
        let activity = cx.new(|cx| {
            let mut activity = Activity::new(client);
            for manifest in &manifests {
                activity.track(manifest, cx);
            }
            activity
        });
        cx.observe(&activity, |_, _, cx| cx.notify()).detach();
        self.activity = Some(activity.clone());
        self.tabs.push(Tab {
            id: ACTIVITY_TAB.into(),
            title: "Activity".into(),
            icon: "activity".into(),
            focus: cx.focus_handle(),
            view: activity.clone().into(),
            app: None,
        });
        cx.notify();
        activity
    }

    /// The Activity tab's content, once offered.
    pub fn activity(&self) -> Option<&Entity<Activity>> {
        self.activity.as_ref()
    }

    /// Bring Activity on screen, reading it again.
    pub fn open_activity(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.tabs.iter().position(|t| t.id == ACTIVITY_TAB) else {
            return false;
        };
        if index == self.selected {
            self.activity_shown(cx);
        } else {
            self.select(index, window, cx);
        }
        true
    }

    /// Activity came on screen: read it again.
    pub(crate) fn activity_shown(&mut self, cx: &mut Context<Self>) {
        if let Some(activity) = &self.activity {
            activity.update(cx, |activity, cx| activity.refresh(cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use isonomic_proto::agents::kits::{Scope, ScopeKind};

    #[test]
    fn a_remembered_approval_reads_as_what_and_where() {
        let mut approval = RememberedApproval {
            id: "a-1".into(),
            effect: Some(Effect::ModifiesData),
            scope: Some(Scope {
                kind: ScopeKind::Folder,
                id: "folder-1".into(),
                label: "Design".into(),
            }),
            remember: Remember::Always,
            session: None,
        };
        assert_eq!(approval_label(&approval), "Change files in Design");
        approval.effect = None;
        approval.scope = None;
        assert_eq!(approval_label(&approval), "An approval");
        assert_eq!(remember_label(&Remember::Session), "For one conversation");
        assert_eq!(remember_label(&Remember::Other("x".into())), "Kept");
    }

    #[test]
    fn newer_effects_and_kits_still_read() {
        let newer = Effect::Other("rewrites_history".into());
        assert_eq!(effect_label(&newer), "rewrites history");
        assert_eq!(kit_label("web"), "The web");
        assert_eq!(kit_label("mail"), "The \u{201c}mail\u{201d} tools");
        assert_eq!(kit_state_label(KitState::NotAsked), "Not asked yet");
        assert_eq!(kit_state_label(KitState::Unrecognized), "Unknown");
    }
}
