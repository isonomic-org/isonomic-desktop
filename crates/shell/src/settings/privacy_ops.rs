// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Privacy & permissions asks of the view: what each app holds
//! (`permissions.list`), read when the page is shown and again after each
//! change; linking a folder through the system's picker and unlinking it;
//! web access on and off; revoking a remembered approval, or all of them.
//! Every change waits for the engine's answer, then reads the app again.

use isonomic_proto::permissions::{GrantPermission, Grantable, Revocable};
use ui::{Context, PathPromptOptions};

use super::data::Loaded;
use super::data_privacy::WEB_KIT;
use super::pages::privacy;
use super::Settings;

/// The sub-page of one app's permissions.
pub const APP_PAGE: &str = "privacy/app";

impl Settings {
    /// Read what every app holds.
    pub fn load_privacy(&mut self, cx: &mut Context<Self>) {
        self.privacy.asked = true;
        let apps: Vec<String> = self.apps.iter().map(|app| app.id.clone()).collect();
        for app in apps {
            self.read_held(app, cx);
        }
    }

    /// Read what `app` holds. Only the answer to the latest ask for an
    /// app is kept, so an answer that comes late never shows an older
    /// state.
    pub fn read_held(&mut self, app: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let ask = {
            let asks = self.privacy.asks.entry(app.clone()).or_default();
            *asks += 1;
            *asks
        };
        if matches!(self.privacy.held.get(&app), Some(Loaded::Failed(_))) {
            // Retried: wait again rather than show the old failure.
            self.privacy.held.insert(app.clone(), Loaded::Waiting);
            cx.notify();
        }
        let listed = engine.app_permissions(&app);
        cx.spawn(async move |view, cx| {
            let answer = listed.await;
            let _ = view.update(cx, |view, cx| {
                if view.privacy.asks.get(&app) == Some(&ask) {
                    view.privacy.held.insert(app, Loaded::from(answer));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Open the permissions of `app`, from any page.
    pub fn open_app_permissions(&mut self, app: String, cx: &mut Context<Self>) {
        if self.page(cx) != privacy::PAGE {
            self.open(privacy::PAGE, cx);
        }
        self.privacy.open = Some(app.clone());
        self.privacy.failed = None;
        self.selection
            .update(cx, |selection, cx| selection.open_sub_page(APP_PAGE, cx));
        self.read_held(app, cx);
    }

    /// "Link a folder": ask the person which folder in the system's
    /// picker, then link it to `app`.
    pub fn choose_folder(&mut self, app: String, cx: &mut Context<Self>) {
        if !self.privacy.busy.insert("link".into()) {
            return;
        }
        self.privacy.failed = None;
        cx.notify();
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Link".into()),
        });
        cx.spawn(async move |view, cx| {
            let answer = asked.await;
            let _ = view.update(cx, |view, cx| {
                view.privacy.busy.remove("link");
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            view.link_folder(app, &path, cx);
                        }
                    }
                    Ok(Err(error)) => {
                        view.privacy.failed =
                            Some(format!("The folder picker couldn\u{2019}t open ({error})."));
                    }
                    // Cancelled, or the window went away.
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Link `path` to `app`, for reading and for changes that ask first.
    pub fn link_folder(&mut self, app: String, path: &std::path::Path, cx: &mut Context<Self>) {
        let grant = crate::folders::link_grant(&app, path);
        self.grant(app, "link".into(), grant, cx);
    }

    /// Turn web access on or off for `app`. Off records a no, so the app
    /// does not ask again.
    pub fn set_web(&mut self, app: String, on: bool, cx: &mut Context<Self>) {
        if on {
            let grant = GrantPermission {
                app: app.as_str().into(),
                grant: Grantable::Kit(WEB_KIT.into()),
                session: None,
                expires_at: None,
            };
            self.grant(app, WEB_KIT.into(), grant, cx);
        } else {
            self.revoke(app, WEB_KIT.into(), Revocable::Kit(WEB_KIT.into()), cx);
        }
    }

    /// Unlink the folder `id` from `app`: its next read there is refused.
    pub fn unlink_folder(&mut self, app: String, id: String, cx: &mut Context<Self>) {
        self.revoke(app, id.clone(), Revocable::Folder(id), cx);
    }

    /// Forget the remembered approval `id` of `app`: the next such call
    /// asks again.
    pub fn revoke_approval(&mut self, app: String, id: String, cx: &mut Context<Self>) {
        self.revoke(app, id.clone(), Revocable::Approval(id), cx);
    }

    fn grant(&mut self, app: String, key: String, grant: GrantPermission, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.privacy.busy.insert(key.clone()) {
            return;
        }
        self.privacy.failed = None;
        cx.notify();
        let granted = engine.grant(grant);
        cx.spawn(async move |view, cx| {
            let answer = granted.await;
            let _ = view.update(cx, |view, cx| {
                view.privacy.busy.remove(&key);
                if let Err(why) = answer {
                    view.privacy.failed = Some(why);
                }
                // What the app holds now: any read still under way is older.
                view.read_held(app, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn revoke(&mut self, app: String, key: String, what: Revocable, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.privacy.busy.insert(key.clone()) {
            return;
        }
        self.privacy.failed = None;
        cx.notify();
        let revoked = engine.revoke(&app, what);
        cx.spawn(async move |view, cx| {
            let answer = revoked.await;
            let _ = view.update(cx, |view, cx| {
                view.privacy.busy.remove(&key);
                if let Err(why) = answer {
                    view.privacy.failed = Some(why);
                }
                view.read_held(app, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Forget every remembered approval of every app: each app is listed
    /// again first, so none is missed, and each approval revoked in turn.
    pub fn clear_approvals(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if self.privacy.clearing {
            return;
        }
        self.privacy.clearing = true;
        self.privacy.clear_failed = None;
        cx.notify();
        let apps: Vec<String> = self.apps.iter().map(|app| app.id.clone()).collect();
        let listed: Vec<_> = apps
            .iter()
            .map(|app| (app.clone(), engine.app_permissions(app)))
            .collect();
        cx.spawn(async move |view, cx| {
            let mut failed = None;
            for (app, held) in listed {
                let held = match held.await {
                    Ok(held) => held,
                    Err(why) => {
                        failed = Some(why);
                        continue;
                    }
                };
                let ids: Vec<String> = super::data_privacy::always(&held)
                    .into_iter()
                    .map(|approval| approval.id.clone())
                    .collect();
                for id in ids {
                    if let Err(why) = engine.revoke(&app, Revocable::Approval(id)).await {
                        failed = Some(why);
                    }
                }
            }
            let _ = view.update(cx, |view, cx| {
                view.privacy.clearing = false;
                view.privacy.clear_failed = failed;
                for app in apps {
                    view.read_held(app, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// What Privacy & permissions shows, as last read.
    pub fn privacy_data(&self) -> &super::data_privacy::PrivacyData {
        &self.privacy
    }
}
