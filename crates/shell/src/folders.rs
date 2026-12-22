// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The folders the person links to an app: what the app's sessions may
//! read, and change once the person approves each change.
//!
//! Only the window links and unlinks (`permissions.grant` and
//! `permissions.revoke` are the shell's alone): the person picks a folder
//! in the system's folder picker, and the window links it to the app for
//! reading and for changes that ask first. The list is the engine's
//! (`permissions.list`), read again each time the person opens it and after
//! every change. Each "ask first" prompt is the app's own: it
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
use ui::component::{
    Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, WindowExt as _,
};
use ui::prelude::FluentBuilder as _;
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

/// What the folders bar says: how many folders are linked, or only
/// "Folders" before any list has arrived (the engine may hold some).
pub fn bar_label(count: Option<usize>) -> String {
    match count {
        None => "Folders".to_string(),
        Some(0) => "Link a folder".to_string(),
        Some(1) => "1 folder".to_string(),
        Some(n) => format!("{n} folders"),
    }
}

/// One app's linked folders, as the engine holds them.
pub struct Folders {
    app: String,
    name: SharedString,
    client: Client,
    /// `None` until a list has arrived.
    listed: Option<Vec<LinkedFolder>>,
    /// A link, an unlink or a list is under way.
    busy: bool,
    /// The folder picker is open.
    picking: bool,
    /// A folder the person picked while a list was under way: linked once
    /// it is done.
    pending: Option<PathBuf>,
    /// Why the last list failed; cleared by the next list that arrives.
    list_error: Option<String>,
    /// Why the last link, unlink or picker failed; cleared when the person
    /// opens the list or the picker again, or starts another change.
    change_error: Option<String>,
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
            picking: false,
            pending: None,
            list_error: None,
            change_error: None,
        };
        folders.refresh(cx);
        folders
    }

    /// The folders last listed, or none before the first list.
    pub fn listed(&self) -> &[LinkedFolder] {
        self.listed.as_deref().unwrap_or_default()
    }

    /// How many folders the last list held, or `None` before any list.
    pub fn count(&self) -> Option<usize> {
        self.listed.as_ref().map(Vec::len)
    }

    /// What went wrong, in the person's words: the last change's error
    /// first.
    pub fn error(&self) -> Option<&str> {
        self.change_error.as_deref().or(self.list_error.as_deref())
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Read the app's folders from the engine again, unless a link, an
    /// unlink or a list is already under way (each ends with a list).
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let (client, app) = (self.client.clone(), self.app.clone());
        cx.spawn(async move |view, cx| {
            let listed = client.permissions().list(Some(&app)).await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match listed {
                    Ok(held) => {
                        view.listed = Some(held.folders);
                        view.list_error = None;
                    }
                    Err(error) => view.list_error = Some(said(error)),
                }
                if let Some(path) = view.pending.take() {
                    view.link(path, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The person opened the list: say only what is still true, and read
    /// it again (the engine sends no word when a folder becomes
    /// unreachable or is dropped).
    pub fn opened(&mut self, cx: &mut Context<Self>) {
        self.change_error = None;
        self.refresh(cx);
        cx.notify();
    }

    /// "Link a folder…": ask the person which folder, then link it.
    pub fn choose(&mut self, cx: &mut Context<Self>) {
        if self.picking {
            return;
        }
        self.picking = true;
        self.change_error = None;
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Link".into()),
        });
        cx.spawn(async move |view, cx| {
            let answer = asked.await;
            let _ = view.update(cx, |view, cx| {
                view.picking = false;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            view.link(path, cx);
                        }
                    }
                    Ok(Err(error)) => {
                        view.change_error =
                            Some(format!("The folder picker couldn\u{2019}t open ({error})."));
                    }
                    // Cancelled, or the window went away.
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Link `path` to the app: read without asking, and change only after
    /// the person approves each change. A folder already linked for
    /// reading alone is widened to that. Picked while a list is under way,
    /// it is linked once the list is done.
    pub fn link(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.busy {
            self.pending = Some(path);
            return;
        }
        let grant = link_grant(&self.app, &path);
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
        self.change_error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let done = change(client).await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                if let Err(error) = done {
                    view.change_error = Some(said(error));
                }
                view.refresh(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn row(&self, folder: &LinkedFolder, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut text = v_flex()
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
            text = text.child(div().text_sm().text_color(muted).child("Read only"));
        }
        if !folder.reachable {
            text = text.child(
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
            .child(text)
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

/// Link `path` to `app`: read without asking, and change only after the
/// person approves each change. Linking a linked path again sets its
/// access to that. Settings links folders the same way.
pub fn link_grant(app: &str, path: &Path) -> GrantPermission {
    GrantPermission {
        app: app.into(),
        grant: Grantable::Folder(LinkFolder {
            path: path_text(path),
            access: FolderAccess::ReadWrite,
        }),
        session: None,
        expires_at: None,
    }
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
        for (id, alert, error) in [
            ("folders-error", "folders-error-alert", &self.change_error),
            (
                "folders-list-error",
                "folders-list-error-alert",
                &self.list_error,
            ),
        ] {
            if let Some(error) = error {
                body = body.child(
                    div()
                        .id(id)
                        .test_support()
                        .child(Alert::error(alert, error.clone())),
                );
            }
        }
        body = match &self.listed {
            None if !self.busy => body,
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
        if self.list_error.is_some() && !self.busy {
            body = body.child(
                h_flex().child(
                    Button::new("folders-retry")
                        .label("Try again")
                        .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
                ),
            );
        }
        body.child(
            h_flex().child(
                Button::new("folders-link")
                    .primary()
                    .label("Link a folder\u{2026}")
                    .disabled(self.busy || self.picking)
                    .on_click(cx.listener(|view, _, _, cx| view.choose(cx))),
            ),
        )
    }
}

/// The bar below an app offered the files kit: how many folders are
/// linked (or that the first list is still coming), and the button that
/// shows them.
pub fn bar(folders: &ui::Entity<Folders>, name: &str, cx: &mut ui::App) -> impl IntoElement {
    let (count, reading) = {
        let folders = folders.read(cx);
        (folders.count(), folders.is_busy())
    };
    let (folders, title) = (folders.clone(), format!("Folders linked to {name}"));
    // Until the first list arrives the bar says nothing it can't know, and
    // a spinner beside it shows that it is reading. The button stays
    // live: the drawer opens, and says so, whatever the list is doing.
    let reading_first = count.is_none() && reading;
    h_flex()
        .id("folders-bar")
        .test_support()
        .justify_end()
        .gap_2()
        .px_2()
        .py_1()
        .border_t_1()
        .border_color(cx.theme().border)
        .when(reading_first, |bar| {
            bar.child(
                div()
                    .id("folders-bar-reading")
                    .test_support()
                    .child(Spinner::new().small()),
            )
        })
        .child(
            Button::new("folders-open")
                .ghost()
                .small()
                .icon(Icon::new(IconName::Folder))
                .label(bar_label(count))
                .on_click(move |_, window, cx| {
                    folders.update(cx, |folders, cx| folders.opened(cx));
                    let (folders, title) = (folders.clone(), title.clone());
                    window.open_drawer(cx, move |drawer, _, _| {
                        drawer.title(title.clone()).child(folders.clone())
                    });
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::bar_label;

    #[test]
    fn the_bar_says_how_many_folders_are_linked_once_it_knows() {
        assert_eq!(bar_label(None), "Folders");
        assert_eq!(bar_label(Some(0)), "Link a folder");
        assert_eq!(bar_label(Some(1)), "1 folder");
        assert_eq!(bar_label(Some(3)), "3 folders");
    }
}
