// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The folders the person links to an app: what the app's sessions may
//! read, and change once the person approves each change.
//!
//! Only the window links and unlinks (`permissions.grant` and
//! `permissions.revoke` are the shell's alone): the person picks a folder
//! in the system's folder picker, and the window links it to the app for
//! reading and for changes that ask first. The list is the engine's
//! (`permissions.list`), read again after every change, so it always shows
//! what the engine holds. Each "ask first" prompt is the app's own: it
//! shows the engine's approval in its conversation.

use std::path::{Path, PathBuf};

use isonomic_client::Client;
use isonomic_proto::manifest::Manifest;
use isonomic_proto::permissions::{
    FolderAccess, GrantPermission, Grantable, LinkFolder, LinkedFolder, Revocable, FILES_KIT,
};
use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::label::Label;
use ui::component::spinner::Spinner;
use ui::component::theme::ActiveTheme as _;
use ui::component::{Disableable as _, Sizable as _, StyledExt as _};
use ui::{
    div, Context, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions,
    Render, SharedString, Styled as _, TestSupportExt as _, Window,
};

use crate::workspace::engine::said;

/// Whether an app's manifest lets it be offered the files kit, so the
/// window offers to link folders to it.
pub fn offered(manifest: &Manifest) -> bool {
    manifest
        .capabilities
        .agents
        .as_ref()
        .is_some_and(|agents| agents.names_kit(FILES_KIT))
}

/// One app's linked folders, as the engine holds them.
pub struct Folders {
    app: String,
    name: SharedString,
    client: Client,
    /// `None` until the first list arrives.
    listed: Option<Vec<LinkedFolder>>,
    /// A link, an unlink or a list is under way.
    busy: bool,
    /// What went wrong last, in the person's words.
    error: Option<String>,
}

impl Folders {
    /// `client` is the shell's own: only it may link and unlink.
    pub fn new(app: &str, name: &str, client: Client, cx: &mut Context<Self>) -> Self {
        let mut folders = Self {
            app: app.to_string(),
            name: name.to_string().into(),
            client,
            listed: None,
            busy: false,
            error: None,
        };
        folders.refresh(cx);
        folders
    }

    /// The folders last listed, or none before the first list.
    pub fn listed(&self) -> &[LinkedFolder] {
        self.listed.as_deref().unwrap_or_default()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Read the app's folders from the engine again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        let (client, app) = (self.client.clone(), self.app.clone());
        cx.spawn(async move |view, cx| {
            let listed = client.permissions().list(Some(&app)).await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match listed {
                    Ok(held) => view.listed = Some(held.folders),
                    Err(error) => view.error = Some(said(error)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// "Link a folder…": ask the person which folder, then link it.
    pub fn choose(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Link".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = view.update(cx, |view, cx| view.link(path, cx));
                }
            }
        })
        .detach();
    }

    /// Link `path` to the app: read without asking, and change only after
    /// the person approves each change. Linking a folder that is already
    /// linked keeps it as it is.
    pub fn link(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let grant = GrantPermission {
            app: self.app.as_str().into(),
            grant: Grantable::Folder(LinkFolder {
                path: path_text(&path),
                access: FolderAccess::ReadWrite,
            }),
            session: None,
            expires_at: None,
        };
        self.start(cx, async move |client: Client| {
            client.permissions().grant(grant).await.map(|_| ())
        });
    }

    /// Unlink the folder with this id: the app's next read or change in it
    /// is refused.
    pub fn unlink(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (app, id) = (self.app.clone(), id.to_string());
        self.start(cx, async move |client: Client| {
            client
                .permissions()
                .revoke(&app, Revocable::Folder(id))
                .await
        });
    }

    /// Run one change on the engine, then list again.
    fn start<F>(&mut self, cx: &mut Context<Self>, change: F)
    where
        F: AsyncFnOnce(Client) -> Result<(), isonomic_client::ClientError> + 'static,
    {
        self.busy = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let done = change(client).await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                if let Err(error) = done {
                    view.error = Some(said(error));
                }
                view.refresh(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn row(&self, folder: &LinkedFolder, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut said = v_flex()
            .min_w_0()
            .flex_1()
            .child(Label::new(folder.name.clone()).font_semibold())
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .truncate()
                    .child(SharedString::from(folder.path.clone())),
            );
        if folder.access == FolderAccess::Read {
            said = said.child(div().text_sm().text_color(muted).child("Read only"));
        }
        if !folder.reachable {
            said = said.child(
                div()
                    .id(SharedString::from(format!(
                        "folder-unreachable-{}",
                        folder.id
                    )))
                    .test_support()
                    .text_sm()
                    .text_color(muted)
                    .child("Can\u{2019}t be reached now"),
            );
        }
        let id = folder.id.clone();
        h_flex()
            .id(SharedString::from(format!("folder-{}", folder.id)))
            .test_support()
            .gap_2()
            .py_2()
            .child(said)
            .child(
                Button::new(SharedString::from(format!("folder-unlink-{}", folder.id)))
                    .small()
                    .label("Unlink")
                    .disabled(self.busy)
                    .on_click(cx.listener(move |view, _, _, cx| view.unlink(&id, cx))),
            )
    }
}

/// The path as the engine takes it.
fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl Render for Folders {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut body = v_flex().id("folders").test_support().gap_3().child(
            div()
                .text_sm()
                .text_color(muted)
                .child(SharedString::from(format!(
                    "{} can read the files in these folders. Before it changes, adds or \
                     moves a file, it asks you.",
                    self.name
                ))),
        );
        if let Some(error) = &self.error {
            body = body.child(
                div()
                    .id("folders-error")
                    .test_support()
                    .child(Alert::error("folders-error-alert", error.clone())),
            );
        }
        body = match &self.listed {
            None => body.child(
                h_flex()
                    .id("folders-reading")
                    .test_support()
                    .gap_2()
                    .text_color(muted)
                    .child(Spinner::new().small())
                    .child("Reading linked folders"),
            ),
            Some(folders) if folders.is_empty() => body.child(
                div()
                    .id("folders-none")
                    .test_support()
                    .text_color(muted)
                    .child("No folders linked yet."),
            ),
            Some(folders) => {
                let rows: Vec<_> = folders.iter().map(|f| self.row(f, cx)).collect();
                body.child(v_flex().id("folders-list").test_support().children(rows))
            }
        };
        body.child(
            h_flex().child(
                Button::new("folders-link")
                    .primary()
                    .label("Link a folder\u{2026}")
                    .loading(self.busy)
                    .disabled(self.busy)
                    .on_click(cx.listener(|view, _, _, cx| view.choose(cx))),
            ),
        )
    }
}
