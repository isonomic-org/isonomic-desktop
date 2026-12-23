// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window runs on. Most stories run where every frame can be read
//! back ([`crate::paint`]). One that answers the system's file picker or
//! looks at the page the browser was sent to runs on the other context,
//! which has those and no frames to read.

use std::path::PathBuf;
use std::time::Duration;

use ui::{AnyWindowHandle, App, AsyncApp, HeadlessAppContext, TestAppContext};

use crate::paint::{self, Run};

enum Kind {
    Painted(HeadlessAppContext, paint::Frame),
    System(TestAppContext),
    /// The running app has its own.
    App,
}

/// What a story asks for that only a window run here can give.
const NOT_IN_THE_APP: &str = "the running app does not tell";

pub struct Host(Kind);

impl Host {
    pub fn new(system: bool) -> Self {
        Self(match system {
            true => Kind::System(TestAppContext::single()),
            false => {
                let (cx, frame) = paint::context();
                Kind::Painted(cx, frame)
            }
        })
    }

    /// Where a story runs in the app itself.
    pub fn in_the_app() -> Self {
        Self(Kind::App)
    }

    /// The window's context, where the window runs here.
    pub fn app(&mut self) -> Option<AsyncApp> {
        match &mut self.0 {
            Kind::Painted(cx, _) => Some(cx.update(|cx| cx.to_async())),
            Kind::System(cx) => Some(cx.to_async()),
            Kind::App => None,
        }
    }

    /// The words the window's last frame painted, where frames are read.
    pub fn painted(&mut self, window: AnyWindowHandle) -> Result<Option<Vec<Run>>, String> {
        match &mut self.0 {
            Kind::Painted(cx, frame) => cx
                .update(|cx| paint::read(frame, window, cx))
                .map(Some)
                .map_err(|e| e.to_string()),
            Kind::System(_) | Kind::App => Ok(None),
        }
    }

    /// All that the window's last frame drew.
    pub fn look(&mut self, window: AnyWindowHandle) -> Result<String, String> {
        match &mut self.0 {
            Kind::Painted(cx, frame) => cx
                .update(|cx| paint::look(frame, window, cx))
                .map_err(|e| e.to_string()),
            Kind::System(_) => Err("this story runs where frames are not read".into()),
            Kind::App => Err(NOT_IN_THE_APP.into()),
        }
    }

    /// Tell the window that its size changed, as the system does: a window
    /// that is not on a screen only keeps the size it was given.
    pub fn resized(&mut self, window: AnyWindowHandle) -> Result<(), String> {
        let told = |cx: &mut App| window.update(cx, |_, window, cx| window.bounds_changed(cx));
        match &mut self.0 {
            Kind::Painted(cx, _) => cx.update(told),
            Kind::System(cx) => cx.update(told),
            Kind::App => return Err(NOT_IN_THE_APP.into()),
        }
        .map_err(|e| e.to_string())
    }

    pub fn park(&self) {
        match &self.0 {
            Kind::Painted(cx, _) => cx.run_until_parked(),
            Kind::System(cx) => cx.run_until_parked(),
            Kind::App => {}
        }
    }

    pub fn advance(&self, time: Duration) {
        match &self.0 {
            Kind::Painted(cx, _) => cx.advance_clock(time),
            Kind::System(cx) => cx.executor().advance_clock(time),
            // The app's clock is the system's.
            Kind::App => std::thread::sleep(time),
        }
    }

    fn system(&self) -> Result<&TestAppContext, String> {
        match &self.0 {
            Kind::System(cx) => Ok(cx),
            Kind::Painted(..) => Err("this story needs `given: {system: true}`".into()),
            Kind::App => Err(NOT_IN_THE_APP.into()),
        }
    }

    pub fn opened_url(&self) -> Result<Option<String>, String> {
        Ok(self.system()?.opened_url())
    }

    /// Open an empty page, so that the next one opened is seen to be new.
    pub fn forget_url(&self) -> Result<(), String> {
        let cx = self.system()?;
        cx.update(|cx| cx.open_url("about:blank"));
        Ok(())
    }

    /// Answer the system's file picker with `place`, or cancel it.
    pub fn pick(&self, place: Option<PathBuf>) -> Result<(), String> {
        let cx = self.system()?;
        if cx.did_prompt_for_new_path() {
            cx.simulate_new_path_selection(|_| place);
        } else if cx.did_prompt_for_paths() {
            cx.simulate_path_prompt_response(|_| place.map(|place| vec![place]));
        } else {
            return Err("no file picker is open".into());
        }
        Ok(())
    }

    pub fn quit(&mut self) {
        if let Kind::System(cx) = &mut self.0 {
            cx.quit();
        }
    }
}
