// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The link's engine starts, and their end. The link starts an engine
//! whenever none answers, and an engine that has just been asked to stop
//! answers nobody: a window that quits has to say so first, or the link
//! starts another one behind it.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::Launcher;

/// A launcher that can be told to start nothing more.
pub struct Starts {
    launcher: Arc<dyn Launcher>,
    over: AtomicBool,
    /// Held through a start, so a stop comes before it or after it, never
    /// in the middle.
    turn: Mutex<()>,
}

impl Starts {
    pub fn new(launcher: Arc<dyn Launcher>) -> Self {
        Self {
            launcher,
            over: AtomicBool::new(false),
            turn: Mutex::new(()),
        }
    }

    /// Start nothing from now on. Returns at once.
    pub fn no_more(&self) {
        self.over.store(true, Ordering::SeqCst);
    }

    /// Start nothing from now on, and tell the engine that was started to
    /// stop in order without a connection to ask it on. Blocks: call it off
    /// the foreground thread.
    pub fn stop_started(&self) {
        self.no_more();
        // A start that was under way has ended once the turn is ours.
        let _turn = self.turn.lock().expect("start lock");
        self.launcher.stop();
    }
}

impl Launcher for Starts {
    fn launch(&self) -> io::Result<()> {
        let _turn = self.turn.lock().expect("start lock");
        if self.over.load(Ordering::SeqCst) {
            return Err(io::Error::other("the window is quitting"));
        }
        self.launcher.launch()
    }
}
