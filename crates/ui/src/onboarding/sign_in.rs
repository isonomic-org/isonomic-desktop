// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sizes, places, colours and timings of onboarding's fourth screen, the
//! ways to sign in. What it shares with the third screen
//! (the sidebar, the stepper, the footer and its buttons) is in `terms`.

use isonomic_app::ui::{rgb, Hsla};

/// The ID card, lying where the next step's wallet will: its box is as the
/// next step draws it, in the middle of the sidebar. It is drawn on a
/// canvas this many times its width, so that it isn't cut off as it turns
/// over, and turns over this often on its way in.
pub const CARD_CENTRE: (f32, f32) = (200., 524.);
pub const CARD_WIDE: f32 = 106.25;
pub const CARD_CANVAS: f32 = 1.5;
pub const TURNS: f32 = 1.;

/// The content: 784 wide, 48 in from the sidebar and 40 down.
pub const CONTENT: (f32, f32, f32) = (48., 40., 784.);
/// The heading's column is 560 in the design; 8 more here, so that a
/// line that just fits there isn't broken.
pub const HEAD: f32 = 568.;
pub const HEAD_GAP: f32 = 10.;
pub const GAP: f32 = 24.;
/// The card of the ways to sign in.
pub const CARD_PAD: (f32, f32) = (20., 16.);
pub const CARD_CORNER: f32 = 8.;
pub const CAPTION: (f32, f32) = (11., 16.);
pub const ROW_PAD: f32 = 12.;
pub const ROW_GAP: f32 = 12.;
pub const ROW_TITLE: (f32, f32) = (14., 20.);
pub const ROW_TEXT: (f32, f32) = (13., 20.);
pub const ROW_WIDE: f32 = 440.;
/// The mark in a row's tile, and the spinner that takes its place.
pub const ROW_ICON: f32 = 22.;
/// A field under a row starts where the row's words do.
pub const FIELD_IN: f32 = super::steps::LOGO + ROW_GAP;
/// What went wrong.
pub fn wrong() -> Hsla {
    rgb(0xb91c1c).into()
}
pub fn faint() -> Hsla {
    rgb(0x6b7280).into()
}

/// The order of events, in seconds from the end of the signing. One thing
/// at a time.
pub mod at {
    /// The next panel slides over the last from the right, and the
    /// stepper's words change under way.
    pub const SLIDE: f32 = 0.7;
    pub const WORDS_CHANGE: f32 = 0.3;
    /// The ID card turns over as it comes out from under the panel.
    pub const CARD_FLIES: f32 = SLIDE - 0.1;
    pub const FLIGHT: f32 = 1.;
    /// The dotted line comes back.
    pub const DOTS_SHOW: f32 = CARD_FLIES + FLIGHT - 0.1;
    pub const DOTS_FADE: f32 = 0.4;
    /// Nothing but the dots moves after this.
    pub const END: f32 = DOTS_SHOW + DOTS_FADE + 0.1;
}
