// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What onboarding does on our web page: signing in, and adding a passkey.
//! Each opens the page in the browser and waits for the engine to say that
//! the person is done there; the page returns nothing to the window. One
//! page is waited for at a time, and a late answer to an earlier one is
//! known by its number.

use std::sync::Arc;

use futures::future::{select, Either};
use ui::{AppContext as _, Context};

use super::calls::{NO_ANSWER, WAIT};
use super::Onboarding;
use crate::settings::account_port::{AccountPort, SignInWith, WebPage, BAD_PAGE};
use crate::settings::engine::Answer;

/// What a page is open for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    SignIn(SignInWith),
    Passkey,
}

/// Something under way on the web page, and the page, once the engine gave
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub what: For,
    pub page: Option<WebPage>,
}

impl Onboarding {
    /// What is under way in the browser, if anything is.
    pub fn waiting(&self) -> Option<&Waiting> {
        self.waiting.as_ref()
    }

    /// Open the page that `begun` answers with, and wait there with
    /// `finish` until the person is done. `done` is told the end and which
    /// ask it was for, even when nothing waits for that one any more.
    pub(super) fn open_page<T: Send + 'static>(
        &mut self,
        (what, begun): (For, Answer<WebPage>),
        finish: fn(&dyn AccountPort, String) -> Answer<T>,
        done: fn(&mut Self, u64, T, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        self.waiting = Some(Waiting { what, page: None });
        self.page_ask += 1;
        self.trouble = None;
        cx.notify();
        let ask = self.page_ask;
        let accounts = Arc::clone(&self.accounts);
        let wait = Box::pin(cx.background_executor().timer(WAIT));
        cx.spawn(async move |view, cx| {
            let page = match select(begun, wait).await {
                Either::Left((Ok(page), _)) if page.is_secure() => Ok(page),
                Either::Left((Ok(page), _)) => {
                    // Said at once, however long the engine takes to forget.
                    cx.background_spawn(accounts.web_cancel(page.id)).detach();
                    Err(BAD_PAGE.to_owned())
                }
                Either::Left((Err(said), _)) => Err(said),
                Either::Right((_, begun)) => {
                    // Should it still begin, nobody is waiting for it.
                    cx.spawn(async move |_| {
                        if let Ok(page) = begun.await {
                            let _ = accounts.web_cancel(page.id).await;
                        }
                    })
                    .detach();
                    let _ = view.update(cx, |view, cx| {
                        view.page_failed(ask, NO_ANSWER.to_owned(), cx)
                    });
                    return;
                }
            };
            let page = match page {
                Ok(page) => page,
                Err(said) => {
                    let _ = view.update(cx, |view, cx| view.page_failed(ask, said, cx));
                    return;
                }
            };
            let wanted = view.update(cx, |view, cx| {
                let wanted = view.page_ask == ask;
                if let (true, Some(waiting)) = (wanted, &mut view.waiting) {
                    cx.open_url(&page.url);
                    waiting.page = Some(page.clone());
                    cx.notify();
                }
                wanted
            });
            if !matches!(wanted, Ok(true)) {
                // Cancelled before the page was here.
                let _ = accounts.web_cancel(page.id).await;
                return;
            }
            let ended = finish(&*accounts, page.id.clone()).await;
            if ended.is_err() {
                // The page may still be open: finishing it there after all
                // must do nothing behind the person's back.
                cx.background_spawn(accounts.web_cancel(page.id)).detach();
            }
            let _ = view.update(cx, |view, cx| match ended {
                Ok(end) => {
                    if view.page_ask == ask {
                        view.waiting = None;
                        view.trouble = None;
                        cx.activate(true);
                    }
                    done(view, ask, end, cx);
                    cx.notify();
                }
                Err(said) => view.page_failed(ask, said, cx),
            });
        })
        .detach();
    }

    fn page_failed(&mut self, ask: u64, said: String, cx: &mut Context<Self>) {
        if self.page_ask == ask && self.waiting.take().is_some() {
            self.troubled(said);
            cx.activate(true);
            cx.notify();
        }
    }

    /// "Open the page again": the browser's tab was closed, say.
    pub fn open_page_again(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.waiting.as_ref().and_then(|w| w.page.as_ref()) {
            cx.open_url(&page.url);
        }
    }

    /// "Cancel" while the page is open: the engine forgets the attempt, so
    /// that finishing it later in the browser does nothing.
    pub fn cancel_page(&mut self, cx: &mut Context<Self>) {
        let Some(waiting) = self.waiting.take() else {
            return;
        };
        self.page_ask += 1;
        if let Some(page) = waiting.page {
            let cancelled = self.accounts.web_cancel(page.id);
            cx.spawn(async move |_, _| {
                if let Err(said) = cancelled.await {
                    reports::log::line(&format!("onboarding: page not cancelled: {said}"));
                }
            })
            .detach();
        }
        cx.notify();
    }
}
