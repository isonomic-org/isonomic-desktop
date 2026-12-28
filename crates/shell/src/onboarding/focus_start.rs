// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keys reach nothing until something has the focus, so a person without a
//! pointer could not pass first use. Each time another screen comes on, the
//! keyboard's focus starts on its first control: Tab, Return and Space then
//! work from the first screen to the last. Opening the email field keeps
//! the screen, and the field takes the focus itself; connecting a wallet
//! starts on its card's first button.

use ui::{Context, Window};

use super::Onboarding;

/// Which screen is on: the terms pressed for, the sign-in step, the later
/// step and whether it is being left, signed in, recovering, and a wallet
/// being connected, once it was said whether it has an account.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Screen {
    terms: bool,
    sign_in: bool,
    step: Option<(usize, bool)>,
    signed_in: bool,
    recovering: bool,
    wallet: Option<bool>,
}

impl Onboarding {
    fn screen(&self) -> Screen {
        Screen {
            terms: self.terms.is_some(),
            sign_in: self.sign_in_on.is_some(),
            step: self.flow.map(|flow| (flow.step, flow.back)),
            signed_in: self.signed_in.is_some(),
            recovering: self.recovering.is_some(),
            wallet: self.wallet.as_ref().map(|flow| flow.purpose.is_some()),
        }
    }

    /// At each draw: once another screen is on, and drawn, its first
    /// control takes the focus.
    pub(super) fn focus_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let screen = self.screen();
        if self.screen_on == Some(screen) {
            return;
        }
        self.screen_on = Some(screen);
        // The welcome, the terms, the later steps and the sign-in step once
        // signed in have a main button, which takes it; the sign-in step
        // otherwise starts on its first control, the email address.
        let main = !screen.sign_in || screen.step.is_some() || screen.signed_in;
        let start = self.start.clone();
        // Once this draw is over: its frame holds the new screen's controls.
        window.defer(cx, move |window, cx| {
            window.blur(cx);
            match main {
                true => window.focus(&start, cx),
                false => window.focus_next(cx),
            }
        });
    }
}
