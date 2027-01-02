// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a model's licence limits, in words a person reads before the model
//! is downloaded: setup's model step and Settings > Models both say it. A
//! licence that allows commercial use and sets no conditions or regions
//! limits nothing and says nothing.

use isonomic_proto::models::{Commercial, LicenceTerms};

/// What `terms` limit, or `None` when they limit nothing.
pub fn limits(terms: &LicenceTerms) -> Option<String> {
    let commercial = match terms.commercial {
        Commercial::Yes => None,
        Commercial::Limits => Some("Commercial use is allowed only within its limits."),
        Commercial::No => Some("Commercial use is not allowed."),
        // A word this window doesn't know yet: the licence may limit it.
        _ => Some("It may limit commercial use."),
    };
    let regions = (!terms.excluded_regions.is_empty()).then(|| {
        format!(
            "It grants no rights in {}.",
            terms.excluded_regions.join(", ")
        )
    });
    let conditions = terms.conditions.as_deref().map(str::trim);
    let conditions = conditions.filter(|said| !said.is_empty());
    if commercial.is_none() && regions.is_none() && conditions.is_none() {
        return None;
    }
    let said = [
        commercial.map(str::to_owned),
        conditions.map(str::to_owned),
        regions,
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    Some(format!("The {} licence: {}", terms.name, said.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_licence_that_allows_everything_says_nothing() {
        assert_eq!(
            limits(&LicenceTerms::new("Apache-2.0", Commercial::Yes)),
            None
        );
    }

    #[test]
    fn each_limit_is_said_in_order() {
        let mut terms = LicenceTerms::new("Gemma", Commercial::Limits);
        terms.conditions = Some(" Keep the use policy. ".into());
        terms.excluded_regions = vec!["Nowhere Land".into(), "Elsewhere".into()];
        assert_eq!(
            limits(&terms).as_deref(),
            Some(
                "The Gemma licence: Commercial use is allowed only within its limits. \
                 Keep the use policy. It grants no rights in Nowhere Land, Elsewhere."
            )
        );
    }

    #[test]
    fn a_condition_or_a_region_alone_is_a_limit() {
        let mut terms = LicenceTerms::new("Open", Commercial::Yes);
        terms.excluded_regions = vec!["Nowhere Land".into()];
        assert!(limits(&terms).is_some());
        let mut terms = LicenceTerms::new("Open", Commercial::Yes);
        terms.conditions = Some("Name the maker.".into());
        assert_eq!(
            limits(&terms).as_deref(),
            Some("The Open licence: Name the maker.")
        );
    }

    #[test]
    fn no_commercial_use_and_an_unknown_word_are_limits() {
        let no = LicenceTerms::new("Research", Commercial::No);
        assert!(limits(&no).unwrap().contains("not allowed"));
        let unknown = LicenceTerms::new("New", Commercial::Unrecognized);
        assert!(limits(&unknown).unwrap().contains("may limit"));
    }
}
