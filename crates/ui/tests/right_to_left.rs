// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A Hebrew or Arabic paragraph wraps in reading order: each row runs from
//! right to left and no two letters are drawn on top of each other. Shaped
//! with each system's real text drawing, since the test text system never
//! reorders.
//!
//! Its own `main`, with no test harness: macOS gives its text drawing only to
//! the main thread.

use std::sync::Arc;

use desktop_ui::{px, PlatformTextSystem, TestApp, TextStyle, WindowTextSystem};

/// A font the system ships with Hebrew and Arabic letters.
const FONT: &str = if cfg!(target_os = "linux") {
    "DejaVu Sans"
} else {
    "Arial"
};

#[cfg(target_os = "linux")]
fn text_system() -> Arc<dyn PlatformTextSystem> {
    Arc::new(gpui_wgpu::CosmicTextSystem::new(FONT))
}

/// A headless platform draws no text there, so this takes a windowed one's.
#[cfg(not(target_os = "linux"))]
fn text_system() -> Arc<dyn PlatformTextSystem> {
    gpui_platform::current_platform(false).text_system()
}

/// The byte index and left edge of every glyph, row by row.
fn rows(text: &'static str) -> Vec<Vec<(usize, f32)>> {
    let app = TestApp::with_text_system(text_system());
    let style = TextStyle {
        font_family: FONT.into(),
        ..Default::default()
    };
    let lines = WindowTextSystem::new(app.text_system().clone())
        .shape_text(
            text.into(),
            px(16.),
            &[style.to_run(text.len())],
            Some(px(120.)),
            None,
        )
        .expect("shaped");
    let line = &lines[0];
    let mut rows = vec![Vec::new()];
    for (run_ix, run) in line.unwrapped_layout.runs.iter().enumerate() {
        for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
            let wraps = line
                .wrap_boundaries
                .iter()
                .any(|at| (at.run_ix, at.glyph_ix) == (run_ix, glyph_ix));
            if wraps {
                rows.push(Vec::new());
            }
            let x = f32::from(glyph.position.x);
            rows.last_mut().expect("a row").push((glyph.index, x));
        }
    }
    rows
}

fn reads_right_to_left(text: &'static str) {
    let rows = rows(text);
    assert!(rows.len() > 1, "the paragraph wraps: {rows:?}");
    for row in &rows {
        // No two glyphs share a place.
        let mut edges: Vec<f32> = row.iter().map(|glyph| glyph.1).collect();
        edges.sort_by(f32::total_cmp);
        assert!(
            edges.windows(2).all(|pair| pair[1] - pair[0] > 0.5),
            "letters are drawn on top of each other: {row:?}"
        );
        // The first character read is drawn right of the last.
        let first = row.iter().min_by_key(|glyph| glyph.0).expect("a glyph");
        let last = row.iter().max_by_key(|glyph| glyph.0).expect("a glyph");
        assert!(
            first.0 == last.0 || first.1 > last.1,
            "the row runs right to left: {row:?}"
        );
    }
}

fn main() {
    // Hebrew, then Arabic.
    reads_right_to_left("שלום לכולם זוהי פסקה ארוכה מספיק כדי לגלוש לשורה נוספת");
    reads_right_to_left("مرحبا بالجميع هذه فقرة طويلة بما يكفي لتمتد إلى سطر آخر");
    println!("Hebrew and Arabic paragraphs wrap in reading order");
}
