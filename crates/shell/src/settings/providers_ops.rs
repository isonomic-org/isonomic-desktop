// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the Providers tab asks of the view beyond the list itself: testing
//! a connected provider again with the key the engine keeps, and reading
//! what remote models used, so each row says what was sent to it.

use ui::Context;

use super::data::{Loaded, Tested};
use super::Settings;

impl Settings {
    /// Read what remote models used, every app's.
    pub(super) fn read_usage(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.models.usage_ask += 1;
        let ask = self.models.usage_ask;
        let usage = engine.usage();
        cx.spawn(async move |view, cx| {
            let answer = usage.await;
            let _ = view.update(cx, |view, cx| {
                if view.models.usage_ask == ask {
                    view.models.usage = Loaded::from(answer);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Test the provider `id`: the engine lists its models again. The row
    /// waits for the answer, then says how it went; the provider is shown
    /// as the try left it.
    pub fn test_provider(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.models.testing.insert(id.clone()) {
            return;
        }
        self.models.tested.remove(&id);
        cx.notify();
        let test = engine.test_provider(&id);
        cx.spawn(async move |view, cx| {
            let answer = test.await;
            let _ = view.update(cx, |view, cx| {
                view.models.testing.remove(&id);
                if let (Ok(now), Loaded::Ready(listed)) = (&answer, &mut view.models.providers) {
                    for provider in listed.iter_mut().filter(|p| p.id == now.id) {
                        *provider = now.clone();
                    }
                }
                view.models.tested.insert(id, Tested::from_answer(answer));
                cx.notify();
            });
        })
        .detach();
    }
}
