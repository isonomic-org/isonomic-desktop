// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a frame paints, read back without a screen. Every glyph the window
//! paints carries its own character, so the words on show, where they are,
//! their colour and what lies behind them are read from the scene itself,
//! whichever component drew them.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use image::RgbaImage;
use ui::{
    point, px, size, App, AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds,
    DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, HeadlessAppContext, Hsla,
    LineLayout, NoopTextSystem, Pixels, PlatformAtlas, PlatformHeadlessRenderer,
    PlatformTextSystem, RenderGlyphParams, Result, Rgba, ScaledPixels, Scene, ShapedGlyph,
    ShapedRun, Size, TextRenderingMode, TileId,
};

/// Words painted side by side on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    pub bounds: [f64; 4],
    /// Cut off by what it is painted in.
    pub cut: bool,
    /// How far the text stands out from what is behind it, 1 to 21; none
    /// where that is not one plain colour.
    pub contrast: Option<f32>,
    pub size: f64,
    /// Behind a dialog, whose veil is over it.
    pub veiled: bool,
}

/// Fonts are not loaded: each character is as wide as it is, near enough,
/// in the window's own font, and its glyph is the character itself.
struct Characters;

fn width(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | '.' | ',' | '\'' | '|' | ':' | ';' | '!' => 0.27,
        ' ' | 'f' | 't' | 'r' | 'I' | '(' | ')' | '-' | '/' => 0.36,
        'm' | 'w' | 'M' | 'W' | '…' | '—' => 0.87,
        c if c.is_uppercase() => 0.67,
        _ => 0.57,
    }
}

impl PlatformTextSystem for Characters {
    fn add_fonts(&self, _: Vec<Cow<'static, [u8]>>) -> Result<()> {
        Ok(())
    }

    fn all_font_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn font_id(&self, font: &Font) -> Result<FontId> {
        NoopTextSystem.font_id(font)
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        NoopTextSystem.font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        NoopTextSystem.typographic_bounds(font, glyph)
    }

    fn advance(&self, _: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        let c = char::from_u32(glyph.0).unwrap_or(' ');
        Ok(size(width(c) * 1000., 0.))
    }

    fn glyph_for_char(&self, _: FontId, c: char) -> Option<GlyphId> {
        Some(GlyphId(c as u32))
    }

    fn glyph_raster_bounds(&self, glyph: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        let em = f32::from(glyph.font_size) * glyph.scale_factor;
        let wide = width(char::from_u32(glyph.glyph_id.0).unwrap_or(' ')) * em;
        let [wide, tall] = [wide, em * 0.7].map(|side| DevicePixels(side.max(1.) as i32));
        Ok(Bounds {
            origin: point(DevicePixels(0), DevicePixels(-tall.0)),
            size: size(wide, tall),
        })
    }

    fn rasterize_glyph(
        &self,
        _: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        Ok((bounds.size, Vec::new()))
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let metrics = self.font_metrics(FontId(1));
        let mut at = px(0.);
        let glyphs: Vec<ShapedGlyph> = text
            .char_indices()
            .map(|(index, c)| {
                let position = point(at, px(0.));
                at += font_size * width(c);
                ShapedGlyph {
                    id: GlyphId(c as u32),
                    position,
                    index,
                    is_emoji: false,
                }
            })
            .collect();
        let font_id = runs.first().map_or(FontId(1), |run| run.font_id);
        let units = metrics.units_per_em as f32;
        LineLayout {
            font_size,
            width: at,
            ascent: font_size * (metrics.ascent / units),
            descent: font_size * (metrics.descent / units),
            runs: match glyphs.is_empty() {
                true => Vec::new(),
                false => vec![ShapedRun { font_id, glyphs }],
            },
            len: text.len(),
        }
    }

    fn recommended_rendering_mode(&self, _: FontId, _: Pixels) -> TextRenderingMode {
        TextRenderingMode::Grayscale
    }
}

const GLYPHS: u32 = 0;
const PICTURES: u32 = 1;

/// Hands out tiles that name their glyph, and stores nothing.
struct Atlas;

impl PlatformAtlas for Atlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        let (index, id) = match &key {
            AtlasKey::Glyph(glyph) => (GLYPHS, glyph.glyph_id.0),
            _ => (PICTURES, 0),
        };
        Ok(build()?.map(|(size, _)| AtlasTile {
            texture_id: AtlasTextureId {
                index,
                kind: AtlasTextureKind::Monochrome,
            },
            tile_id: TileId(id),
            padding: 0,
            bounds: Bounds {
                origin: point(DevicePixels(0), DevicePixels(0)),
                size,
            },
        }))
    }

    fn remove(&self, _: &AtlasKey) {}
}

type Frame = Arc<Mutex<Vec<Run>>>;

/// Reads each frame it is given in place of drawing it.
struct Reader(Frame);

impl PlatformHeadlessRenderer for Reader {
    fn render_scene_to_image(&mut self, scene: &Scene, _: Size<DevicePixels>) -> Result<RgbaImage> {
        *self.0.lock().unwrap() = runs(scene);
        Ok(RgbaImage::new(1, 1))
    }

    fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> Result<()> {
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        Arc::new(Atlas)
    }
}

/// A context whose windows can be read with [`read`].
pub fn context() -> (HeadlessAppContext, Frame) {
    let frame = Frame::default();
    let kept = Arc::clone(&frame);
    let cx = HeadlessAppContext::with_platform(Arc::new(Characters), Arc::new(()), move || {
        Ok(Some(Box::new(Reader(Arc::clone(&kept))) as Box<_>))
    });
    (cx, frame)
}

/// What the window's last frame painted.
pub fn read(frame: &Frame, window: ui::AnyWindowHandle, cx: &mut App) -> Result<Vec<Run>> {
    window.update(cx, |_, window, _| window.render_to_image())??;
    Ok(frame.lock().unwrap().clone())
}

struct Glyph {
    c: char,
    bounds: Bounds<ScaledPixels>,
    cut: bool,
    color: Hsla,
    order: u32,
}

fn sides(bounds: &Bounds<ScaledPixels>) -> [f32; 4] {
    let (at, size) = (bounds.origin, bounds.size);
    [
        at.x.0,
        at.y.0,
        at.x.0 + size.width.0,
        at.y.0 + size.height.0,
    ]
}

fn middle(bounds: &Bounds<ScaledPixels>) -> ui::Point<ScaledPixels> {
    let [left, top, right, bottom] = sides(bounds);
    point(
        ScaledPixels((left + right) / 2.),
        ScaledPixels((top + bottom) / 2.),
    )
}

/// The painted text of `scene`, without what something opaque covers or
/// what is scrolled out of sight.
fn runs(scene: &Scene) -> Vec<Run> {
    let mut glyphs: Vec<Glyph> = Vec::new();
    for sprite in &scene.monochrome_sprites {
        let c = char::from_u32(sprite.tile.tile_id.0).unwrap_or(' ');
        if sprite.tile.texture_id.index != GLYPHS || sprite.color.a < 0.05 {
            continue;
        }
        let at = middle(&sprite.bounds);
        let covered = scene.quads.iter().any(|quad| {
            let solid = quad.background.as_solid().is_some_and(|c| c.a > 0.95);
            solid
                && quad.order > sprite.order
                && quad.bounds.contains(&at)
                && quad.content_mask.bounds.contains(&at)
        });
        if covered || !sprite.content_mask.bounds.contains(&at) {
            continue;
        }
        let [own, mask] = [&sprite.bounds, &sprite.content_mask.bounds].map(sides);
        let cut = own[0] + 1. < mask[0] || own[2] > mask[2] + 1.;
        glyphs.push(Glyph {
            c,
            bounds: sprite.bounds,
            cut,
            color: sprite.color,
            order: sprite.order,
        });
    }
    // Line by line, each from its left.
    glyphs.sort_by(|a, b| {
        let [a, b] = [a, b].map(|glyph| sides(&glyph.bounds));
        (a[3], a[0]).partial_cmp(&(b[3], b[0])).expect("a place")
    });
    let mut runs: Vec<Vec<Glyph>> = Vec::new();
    for glyph in glyphs {
        let own = sides(&glyph.bounds);
        let joins = runs.last().and_then(|run| run.last()).is_some_and(|last| {
            let last = sides(&last.bounds);
            let tall = last[3] - last[1];
            // One line of one size, with no more than a space between.
            (own[3] - last[3]).abs() < 1.
                && (own[3] - own[1] - tall).abs() < 1.
                && own[0] - last[2] < tall * 0.5
        });
        match runs.last_mut() {
            Some(run) if joins => run.push(glyph),
            _ => runs.push(vec![glyph]),
        }
    }
    let runs = runs.into_iter().map(|run| finished(run, scene));
    runs.filter(|run| !run.text.trim().is_empty()).collect()
}

fn finished(run: Vec<Glyph>, scene: &Scene) -> Run {
    // Test windows have two device pixels to one.
    let scale = 2.;
    let [first, last] = [&run[0], &run[run.len() - 1]].map(|glyph| sides(&glyph.bounds));
    let at = middle(&run[0].bounds);
    let mut behind: Vec<_> = scene
        .quads
        .iter()
        .filter(|quad| quad.order <= run[0].order)
        .filter(|quad| quad.bounds.contains(&at) && quad.content_mask.bounds.contains(&at))
        .filter(|quad| !quad.background.is_transparent())
        .collect();
    behind.sort_by_key(|quad| quad.order);
    let ground = behind.iter().try_fold(None, |below, quad| {
        let top = quad.background.as_solid()?;
        Some(Some(match below {
            _ if top.a > 0.99 => Rgba::from(top),
            Some(below) => mixed(Rgba::from(top), below),
            None => return None,
        }))
    });
    let contrast = ground.flatten().map(|ground| {
        let ink = mixed(Rgba::from(run[0].color), ground);
        let [a, b] = [ink, ground].map(luminance);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    });
    let veiled = scene.quads.iter().any(|quad| {
        let [w, h] = [quad.bounds.size.width.0, quad.bounds.size.height.0];
        let clear = quad
            .background
            .as_solid()
            .is_some_and(|c| c.a > 0. && c.a < 0.95);
        // As large as the smallest window.
        quad.order > run[0].order && clear && w >= 800. * scale && h >= 600. * scale
    });
    Run {
        veiled,
        text: run.iter().map(|glyph| glyph.c).collect(),
        bounds: [first[0], first[1], last[2] - first[0], first[3] - first[1]]
            .map(|side| f64::from(side / scale)),
        cut: run.iter().any(|glyph| glyph.cut),
        contrast,
        size: f64::from((first[3] - first[1]) / scale / 0.7),
    }
}

fn mixed(top: Rgba, below: Rgba) -> Rgba {
    let mix = |top: f32, below: f32, a: f32| top * a + below * (1. - a);
    Rgba {
        r: mix(top.r, below.r, top.a),
        g: mix(top.g, below.g, top.a),
        b: mix(top.b, below.b, top.a),
        a: 1.,
    }
}

/// As the contrast rule of WCAG 2 measures it.
fn luminance(color: Rgba) -> f32 {
    let linear = |c: f32| match c <= 0.03928 {
        true => c / 12.92,
        false => ((c + 0.055) / 1.055).powf(2.4),
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}
