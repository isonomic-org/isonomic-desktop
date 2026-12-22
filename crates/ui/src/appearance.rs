// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the window looks, as the person chose it: light, dark or the
//! system's mode, the size of interface text, and whether motion is
//! reduced. Everything is written to the library's theme and its motion
//! preference, never to styles of the window's own.
//!
//! The choices are words (`"dark"`, `"large"`) so they can be kept as
//! they are; anything unknown takes the default.

use isonomic_app::ui::base::{set_reduce_motion_preference, ReduceMotionPreference};
use isonomic_app::ui::component::theme::{Theme, ThemeMode};
use isonomic_app::ui::{px, App, Global, Pixels, Subscription, Window, WindowAppearance};

/// Light, dark, or whatever the system is set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Light,
    Dark,
    #[default]
    System,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Light, Mode::Dark, Mode::System];

    /// The word it is kept as.
    pub fn key(self) -> &'static str {
        match self {
            Mode::Light => "light",
            Mode::Dark => "dark",
            Mode::System => "system",
        }
    }

    /// What the person reads.
    pub fn label(self) -> &'static str {
        match self {
            Mode::Light => "Light",
            Mode::Dark => "Dark",
            Mode::System => "Match system",
        }
    }

    /// The mode kept as `key`, or the default.
    pub fn parse(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|mode| mode.key() == key)
            .unwrap_or_default()
    }

    /// The theme's mode, given what the system shows now.
    pub fn theme_mode(self, system: WindowAppearance) -> ThemeMode {
        match self {
            Mode::Light => ThemeMode::Light,
            Mode::Dark => ThemeMode::Dark,
            Mode::System => match system {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
                WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
            },
        }
    }
}

/// How large interface text is, around the library's own size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextSize {
    Small,
    #[default]
    Default,
    Large,
    Larger,
}

impl TextSize {
    pub const ALL: [TextSize; 4] = [
        TextSize::Small,
        TextSize::Default,
        TextSize::Large,
        TextSize::Larger,
    ];

    pub fn key(self) -> &'static str {
        match self {
            TextSize::Small => "small",
            TextSize::Default => "default",
            TextSize::Large => "large",
            TextSize::Larger => "larger",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextSize::Small => "Small",
            TextSize::Default => "Default",
            TextSize::Large => "Large",
            TextSize::Larger => "Larger",
        }
    }

    pub fn parse(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|size| size.key() == key)
            .unwrap_or_default()
    }

    /// The text size for this choice, from the library's own `base`.
    pub fn size(self, base: Pixels) -> Pixels {
        let step = match self {
            TextSize::Small => -1.,
            TextSize::Default => 0.,
            TextSize::Large => 1.,
            TextSize::Larger => 2.,
        };
        base + px(2. * step)
    }
}

/// Reduce motion: as the system says, or the person's own choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Motion {
    #[default]
    System,
    Reduce,
    Allow,
}

impl Motion {
    fn preference(self) -> ReduceMotionPreference {
        match self {
            Motion::System => ReduceMotionPreference::System,
            Motion::Reduce => ReduceMotionPreference::Reduce,
            Motion::Allow => ReduceMotionPreference::Allow,
        }
    }
}

/// Every choice about how the window looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Appearance {
    pub mode: Mode,
    pub text: TextSize,
    pub motion: Motion,
}

/// What is applied now, and the library's own text size before any
/// choice changed it.
struct Applied {
    appearance: Appearance,
    base_text: Pixels,
}

impl Global for Applied {}

/// Apply `appearance` to the theme and the motion preference, in every
/// window. Called on each change and once the kept choices are read.
pub fn apply(appearance: Appearance, cx: &mut App) {
    if !cx.has_global::<Applied>() {
        let base_text = Theme::global(cx).font_size;
        cx.set_global(Applied {
            appearance,
            base_text,
        });
    }
    cx.global_mut::<Applied>().appearance = appearance;
    apply_theme(cx);
    set_reduce_motion_preference(appearance.motion.preference(), cx);
}

/// The choices applied now; the defaults before any are.
pub fn applied(cx: &App) -> Appearance {
    cx.try_global::<Applied>()
        .map(|applied| applied.appearance)
        .unwrap_or_default()
}

/// Whether motion is reduced now, by the person's choice or the system's.
pub fn motion_reduced(cx: &App) -> bool {
    cx.reduce_motion()
}

/// Mode then text size: changing the mode loads the mode's theme, which
/// carries the library's text size.
fn apply_theme(cx: &mut App) {
    let Some(applied) = cx.try_global::<Applied>() else {
        return;
    };
    let (appearance, base_text) = (applied.appearance, applied.base_text);
    let mode = appearance.mode.theme_mode(cx.window_appearance());
    Theme::change(mode, None, cx);
    let size = appearance.text.size(base_text);
    if Theme::global(cx).font_size != size {
        Theme::update(cx, |theme| theme.font_size = size);
    }
}

/// Follow the system's light or dark mode in `window` while the person
/// chose to match it. Keep the subscription for as long as the window.
pub fn follow_system(window: &mut Window) -> Subscription {
    window.observe_window_appearance(|_, cx| {
        if applied(cx).mode == Mode::System {
            apply_theme(cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_kept_as_words_and_unknown_words_take_the_default() {
        for mode in Mode::ALL {
            assert_eq!(Mode::parse(mode.key()), mode);
        }
        for size in TextSize::ALL {
            assert_eq!(TextSize::parse(size.key()), size);
        }
        assert_eq!(Mode::parse("sepia"), Mode::System);
        assert_eq!(TextSize::parse(""), TextSize::Default);
    }

    #[test]
    fn match_system_follows_what_the_system_shows() {
        assert_eq!(
            Mode::System.theme_mode(WindowAppearance::Dark),
            ThemeMode::Dark
        );
        assert_eq!(
            Mode::System.theme_mode(WindowAppearance::VibrantLight),
            ThemeMode::Light
        );
        assert_eq!(
            Mode::Light.theme_mode(WindowAppearance::Dark),
            ThemeMode::Light
        );
    }

    #[test]
    fn text_sizes_step_around_the_library_s_own() {
        let base = px(14.);
        assert_eq!(TextSize::Default.size(base), base);
        assert!(TextSize::Small.size(base) < base);
        assert!(TextSize::Larger.size(base) > TextSize::Large.size(base));
    }
}
