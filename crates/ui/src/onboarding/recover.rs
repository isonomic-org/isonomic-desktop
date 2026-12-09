// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sizes of "Recover your account": a card over the "Get started" screen,
//! with the kit file, the 24 words and the engine's answer.

use isonomic_app::ui::{px, Pixels};

/// The card's width; its height follows what it holds.
pub fn card_width() -> Pixels {
    px(520.)
}

/// The words' field: tall enough for 24 words on a few lines.
pub fn words_height() -> Pixels {
    px(112.)
}
