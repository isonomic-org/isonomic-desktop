// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the Connectors page asks of the view: the connections, followed
//! through the engine's `connection` events while the page is shown;
//! adding one from the catalogue or by hand; signing in through the
//! browser; a connection's tools; and removing it. A secret typed for a
//! connection goes to the engine in the call and nowhere else.

use isonomic_proto::connections::{AddConnection, ConnectionState};
use ui::{Context, Task};

use super::data::Loaded;
use super::Settings;

/// The sub-page of one connection.
pub const CONNECTION_PAGE: &str = "connectors/connection";

impl Settings {
    /// Read the connections and follow their changes until the page is
    /// left (`stop_following`).
    pub fn load_connections(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.connectors.asked = true;
        self.read_connections(cx);
        if self.following.is_some() {
            return;
        }
        let Some(mut changes) = engine.connection_changes() else {
            return;
        };
        self.following = Some(cx.spawn(async move |view, cx| {
            // Wakes only when the engine sends a `connection` event.
            while changes.changed().await.is_ok() {
                let latest = changes.borrow_and_update().clone();
                let gone = view
                    .update(cx, |view, cx| {
                        view.connectors.fold(&latest);
                        cx.notify();
                    })
                    .is_err();
                if gone {
                    break;
                }
            }
        }));
    }

    /// Stop following the connections: the page is not shown.
    pub fn stop_following(&mut self) {
        self.following = None;
        self.connectors.asked = false;
    }

    fn read_connections(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.connectors.list_ask += 1;
        let ask = self.connectors.list_ask;
        let list = engine.connections();
        cx.spawn(async move |view, cx| {
            let answer = list.await;
            let _ = view.update(cx, |view, cx| {
                if view.connectors.list_ask == ask {
                    view.connectors.take_list(answer);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Add a connection. `key` names the catalogue entry, or what the
    /// person typed, while it is under way. One that needs a sign-in has
    /// its sign-in page opened in the browser.
    pub fn add_connection(
        &mut self,
        key: String,
        add: AddConnection,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(engine) = self.engine.clone() else {
            return Task::ready(Err(super::engine::NEEDS_UPDATE.to_string()));
        };
        self.connectors.adding.insert(key.clone());
        self.connectors.failed = None;
        cx.notify();
        let added = engine.add_connection(add);
        cx.spawn(async move |view, cx| {
            let answer = added.await;
            let outcome = answer.as_ref().map(|_| ()).map_err(Clone::clone);
            let _ = view.update(cx, |view, cx| {
                view.connectors.adding.remove(&key);
                match answer {
                    Ok(connection) => {
                        let needs = connection.state == ConnectionState::NeedsSignIn;
                        let id = connection.id.clone();
                        if let Loaded::Ready(list) = &mut view.connectors.list {
                            list.retain(|c| c.id != id);
                            list.push(connection);
                        }
                        if needs {
                            view.sign_in(id, cx);
                        }
                        view.read_connections(cx);
                    }
                    Err(why) => view.connectors.failed = Some((key, why)),
                }
                cx.notify();
            });
            outcome
        })
    }

    /// Start signing in to the connection `id`: its page opens in the
    /// browser, and the outcome comes back as a `connection` event.
    pub fn sign_in(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.connectors.signing_in.insert(id.clone()) {
            return;
        }
        self.connectors.failed = None;
        cx.notify();
        let started = engine.sign_in(&id);
        cx.spawn(async move |view, cx| {
            let answer = started.await;
            let _ = view.update(cx, |view, cx| {
                view.connectors.signing_in.remove(&id);
                match answer {
                    Ok(page) => cx.open_url(&page),
                    Err(why) => view.connectors.failed = Some((id, why)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Open the sub-page of the connection `id` and read its tools.
    pub fn open_connection(&mut self, id: String, cx: &mut Context<Self>) {
        self.connectors.open = Some(id.clone());
        self.connectors.tools = Loaded::Waiting;
        self.connectors.failed = None;
        self.selection.update(cx, |selection, cx| {
            selection.open_sub_page(CONNECTION_PAGE, cx)
        });
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let tools = engine.tools(&id);
        cx.spawn(async move |view, cx| {
            let answer = tools.await;
            let _ = view.update(cx, |view, cx| {
                if view.connectors.open.as_deref() == Some(id.as_str()) {
                    view.connectors.tools = Loaded::from(answer);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Remove the connection `id`; on success go back to the list.
    pub fn remove_connection(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.connectors.removing.insert(id.clone()) {
            return;
        }
        self.connectors.failed = None;
        cx.notify();
        let remove = engine.remove_connection(&id);
        cx.spawn(async move |view, cx| {
            let answer = remove.await;
            let _ = view.update(cx, |view, cx| {
                view.connectors.removing.remove(&id);
                match answer {
                    Ok(()) => {
                        view.connectors.removed.insert(id.clone());
                        if let Loaded::Ready(list) = &mut view.connectors.list {
                            list.retain(|c| c.id != id);
                        }
                        if view.connectors.open.as_deref() == Some(id.as_str()) {
                            view.connectors.open = None;
                            view.selection.update(cx, |selection, cx| {
                                selection.back(cx);
                            });
                        }
                        view.read_connections(cx);
                    }
                    Err(why) => view.connectors.failed = Some((id, why)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// What Catalog's search and category hold.
    pub fn filter_connectors(&mut self, search: Option<String>, category: Option<String>) {
        if let Some(search) = search {
            self.connectors.search = search;
        }
        if let Some(category) = category {
            self.connectors.category = category;
        }
    }

    /// What the Connectors page shows, as last read.
    pub fn connectors_data(&self) -> &super::data::ConnectorsData {
        &self.connectors
    }
}
