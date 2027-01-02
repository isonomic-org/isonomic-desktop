// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The single re-export of the component library.
//!
//! The library is Isonomic UI, reached through the SDK (`isonomic_app::ui`)
//! at the commit in this repo's `UI_REF` (the SDK's when there is none).
//! Every other crate in this repo depends on `ui` and nothing else for its
//! interface: no crate names GPUI or Isonomic UI directly.
//!
//! GPUI's macros expand to paths that start with `gpui::`. A crate that uses
//! them (`#[ui::test]`, derives) adds `extern crate ui as gpui;` at its root;
//! that is an alias for this crate, not a dependency on GPUI.

/// Isonomic UI's extra components, such as the wordmark.
pub use isonomic_app::extra;
pub use isonomic_app::ui::*;
/// The editor apps embed, drawn with this library and its theme.
pub use isonomic_editor as editor;
/// Views: documents drawn live as the library's components.
pub use views_gpui as views;

/// Grid: tables of data drawn, scrolled and selected with this library.
pub mod grid {
    /// Tables, columns, values and queries.
    pub use grid_core as data;
    /// Delimited text in and out of tables.
    pub use grid_formats as formats;
    pub use grid_gpui::*;
    /// Cells, selections and undo.
    pub use grid_interact as interact;
}

pub mod appearance;
pub mod data_edits;
pub mod data_table;
pub mod logo;
pub mod motion;
pub mod onboarding;
pub mod preview;

/// Layout sizes used by the shell. No view contains a raw size or color:
/// colors come from the theme, sizes from here or from the spacing scale.
pub mod tokens {
    use isonomic_app::ui::{px, size, Pixels, Size};

    /// Size of the main window when it first opens: the design's 1440 × 900,
    /// fitted to the screen when that is smaller.
    pub fn window_size() -> Size<Pixels> {
        size(px(1440.), px(900.))
    }

    /// The smallest the main window can be made: half of a 1440-wide
    /// screen, so it stands beside another app.
    pub fn window_minimum() -> Size<Pixels> {
        size(px(720.), px(600.))
    }

    /// How wide a slider is at the end of a settings row.
    pub fn setting_slider_width() -> Pixels {
        px(300.)
    }

    /// The widest a page of text and controls grows, so lines stay
    /// readable on a wide window.
    pub fn content_width() -> Pixels {
        px(640.)
    }

    /// Height of the scrolling block that shows a problem report's bytes.
    pub fn report_bytes_height() -> Pixels {
        px(360.)
    }

    /// How long after an engine status change the window looks at the
    /// kept problem reports again: the engine writes a report after its
    /// own watch sees the failure, so the file can follow the status.
    pub fn report_rescan_delay() -> std::time::Duration {
        std::time::Duration::from_secs(3)
    }

    /// How long the window's size has to stay the same before it is
    /// written down, so a drag writes the file once.
    pub fn window_size_settle() -> std::time::Duration {
        std::time::Duration::from_millis(400)
    }

    /// A button in the window's bar, square: the design's 28 px ghost icon
    /// button.
    pub fn bar_button() -> Pixels {
        px(28.)
    }

    /// The wordmark's size on first run.
    pub fn wordmark_size() -> Pixels {
        px(20.)
    }

    /// First run's card: the design's onboarding card is 600 wide.
    pub fn card_width() -> Pixels {
        px(600.)
    }

    /// The least width of the bar that shows how far a download is.
    pub fn download_bar_width() -> Pixels {
        px(80.)
    }

    /// Width of the window's search box.
    pub fn finder_width() -> Pixels {
        px(640.)
    }

    /// How far down a window of `height` the search box begins.
    pub fn finder_top(height: Pixels) -> Pixels {
        height * 0.14
    }

    /// The most height its list takes in a window of `height`.
    pub fn finder_list_height(height: Pixels) -> Pixels {
        px(420.).min(height * 0.6)
    }

    /// Diameter of a status dot.
    pub fn status_dot() -> Pixels {
        px(8.)
    }

    /// Colors of the menu bar status light, as RGBA bytes. The menu bar icon
    /// is drawn outside GPUI, so it cannot read the theme.
    pub mod light {
        pub const HEALTHY: [u8; 4] = [52, 199, 89, 255];
        pub const STARTING: [u8; 4] = [255, 179, 0, 255];
        pub const DEGRADED: [u8; 4] = [255, 69, 58, 255];
        pub const STOPPED: [u8; 4] = [142, 142, 147, 255];
    }
}
