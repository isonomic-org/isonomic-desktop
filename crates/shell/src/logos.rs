// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The marks beside the rows of the models' and the connectors' lists,
//! in onboarding and in Settings: each in its 40-point box, at three
//! pixels to a point. Where they come from is in
//! `assets/onboarding/README.md`.

use std::sync::{Arc, OnceLock};

use ui::{Image, ImageFormat};

use crate::workspace::MakerMark;

macro_rules! logos {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../../assets/onboarding/logos/", $name, ".png")).as_slice()),)*]
    };
}

const LOGOS: [(&str, &[u8]); 34] = logos![
    "qwen",
    "mistral",
    "gemma",
    "microsoft",
    "hugging-face",
    "openai",
    "linear",
    "figma",
    "github",
    "zapier",
    "notion",
    "loom",
    "mailchimp",
    "dropbox",
    "jira",
    "confluence",
    "airtable",
    "sentry",
    "stripe",
    "cloudflare",
    "vercel",
    "supabase",
    "asana",
    "webflow",
    "intercom",
    "square",
    "paypal",
    "gmail",
    "google-drive",
    "google-docs",
    "google-calendar",
    "box",
    "hubspot",
    "zoom",
];

/// The logo kept as `name`. Each is read once and kept, so a row shows
/// the same picture every time it is drawn.
pub fn named(name: &str) -> Option<Arc<Image>> {
    static READ: OnceLock<Vec<Arc<Image>>> = OnceLock::new();
    let index = LOGOS.iter().position(|(kept, _)| *kept == name)?;
    let read = READ.get_or_init(|| {
        LOGOS
            .iter()
            .map(|(_, png)| Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec())))
            .collect()
    });
    Some(read[index].clone())
}

/// The logo of a model's maker: only where the maker granted it and it
/// is kept here. Otherwise the row draws the maker's first letter.
pub fn maker(maker: Option<&MakerMark>) -> Option<Arc<Image>> {
    maker
        .filter(|maker| maker.granted)
        .and_then(|maker| named(&maker.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalogue_logo_is_kept() {
        for connector in &crate::connectors::CONNECTORS {
            if let Some(logo) = connector.logo {
                assert!(named(logo).is_some(), "{logo}");
            }
        }
        let mark = |id: &str, granted| MakerMark {
            id: id.into(),
            name: "Maker".into(),
            granted,
        };
        assert!(maker(Some(&mark("qwen", true))).is_some());
        assert!(maker(Some(&mark("qwen", false))).is_none(), "not granted");
        assert!(maker(Some(&mark("no-logo-kept", true))).is_none());
        assert!(maker(None).is_none());
    }
}
