// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where everything in Settings is: the six headed sections of the sidebar,
//! their pages in order, each page's key, its tabs and its sections, and
//! the keys kept for the pages that come later.
//!
//! A page is opened from anywhere by its key (`Settings::open`). A page
//! that cannot apply is left out of the sidebar, never greyed.

/// One page of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// The page's key: stable, what the rest of the window opens it by.
    pub key: &'static str,
    pub title: &'static str,
    /// The library's icon beside the title, by its file's name.
    pub icon: &'static str,
    /// The tabs under the page's title; none for a page of one view.
    pub tabs: &'static [&'static str],
    /// The page's sections, in order. On a page with tabs each section is
    /// on the tab `on_tab` gives it, or on every tab when `on_tab` is empty.
    pub sections: &'static [&'static str],
    /// The tab of each section, where the page has tabs and the sections
    /// are split between them: `None` for a section on every tab.
    pub on_tab: &'static [Option<usize>],
    /// Whether the page shows what the engine knows, so that it says so
    /// when the engine is not running.
    pub engine: bool,
}

/// A headed section of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub pages: &'static [Page],
}

const fn page(
    key: &'static str,
    title: &'static str,
    icon: &'static str,
    sections: &'static [&'static str],
    engine: bool,
) -> Page {
    Page {
        key,
        title,
        icon,
        tabs: &[],
        sections,
        on_tab: &[],
        engine,
    }
}

const fn tabbed(
    base: Page,
    tabs: &'static [&'static str],
    on_tab: &'static [Option<usize>],
) -> Page {
    Page {
        tabs,
        on_tab,
        ..base
    }
}

/// The sidebar, in order.
pub const SECTIONS: &[Section] = &[
    Section {
        title: "General",
        pages: &[
            page(
                "general",
                "General",
                "settings",
                &["Startup", "Window", "Language & region", "Files", "Power"],
                false,
            ),
            page(
                "appearance",
                "Appearance",
                "color-palette",
                &["Theme", "Text", "Motion", "Contrast", "Reset"],
                false,
            ),
            tabbed(
                page(
                    "keyboard-shortcuts",
                    "Keyboard shortcuts",
                    "keyboard",
                    &["Shortcuts", "Global keys", "Reset"],
                    false,
                ),
                // App tabs wait for apps to report their keys to the engine.
                &["All", "Window"],
                &[],
            ),
            page(
                "notifications",
                "Notifications",
                "notification",
                &["System", "What to notify", "Per app", "Style"],
                false,
            ),
        ],
    },
    Section {
        title: "You",
        pages: &[
            page(
                "account",
                "Account",
                "user-avatar",
                &[
                    "Sign in",
                    "Account",
                    "Sign-in methods",
                    "Computers",
                    "Your data",
                    "Profile",
                    "This computer\u{2019}s identity",
                    "Recovery kit",
                    "Danger zone",
                ],
                true,
            ),
            page(
                "devices",
                "Devices & sync",
                "devices",
                &[
                    "This computer",
                    "Computers in this account",
                    "Other devices",
                    "Sync",
                    "Network",
                    "History",
                ],
                true,
            ),
        ],
    },
    Section {
        title: "Intelligence",
        pages: &[
            tabbed(
                page(
                    "models",
                    "Models",
                    "machine-learning",
                    &[
                        "On this computer",
                        "Installed",
                        "Available",
                        "Providers",
                        "Defaults",
                    ],
                    true,
                ),
                &["Installed", "Available", "Providers"],
                // The kit draws the tabs in the page's header, so "On this
                // computer" is the first card of Installed.
                &[Some(0), Some(0), Some(1), Some(2), Some(0)],
            ),
            tabbed(
                page(
                    "compute",
                    "Compute",
                    "chip",
                    &[
                        "Devices",
                        "This device",
                        "Running here",
                        "Flow",
                        "On this device",
                        "Sharing",
                        "Inspector",
                    ],
                    true,
                ),
                &["Hardware", "Flow", "List"],
                &[
                    Some(0),
                    Some(0),
                    Some(0),
                    Some(1),
                    Some(2),
                    Some(2),
                    Some(0),
                ],
            ),
            tabbed(
                page(
                    "connectors",
                    "Connectors",
                    "plug",
                    &["Connected", "Catalog", "Custom"],
                    true,
                ),
                &["Connected", "Catalog", "Custom"],
                &[Some(0), Some(1), Some(2)],
            ),
            page(
                "memory",
                "Memory",
                "cognitive",
                &[
                    "Switches",
                    "What Isonomic knows",
                    "Per app",
                    "Data",
                    "Notes",
                ],
                true,
            ),
            page(
                "skills",
                "Skills",
                "build-tool",
                &["Saved skills", "Add a skill"],
                true,
            ),
            page(
                "dictionary",
                "Dictionary",
                "book",
                &["Words", "Suggestions", "Import and export", "Notes"],
                false,
            ),
        ],
    },
    Section {
        title: "Privacy & safety",
        pages: &[page(
            "privacy",
            "Privacy & permissions",
            "security",
            &[
                "Summary",
                "What each app can reach",
                "Remembered approvals",
                "Your account",
                "Screen and sound",
                "Problem reports",
                "Usage analytics",
                "Activity",
            ],
            true,
        )],
    },
    Section {
        title: "Apps & data",
        pages: &[
            page(
                "apps",
                "Installed apps",
                "apps",
                &["Installed", "Updates", "Open files with", "Store"],
                false,
            ),
            page(
                "storage",
                "Capsule & storage",
                "data-base",
                &[
                    "This computer",
                    "What takes space",
                    "By app",
                    "Location",
                    "Clean up",
                    "Protection",
                    "Your data",
                ],
                true,
            ),
            page(
                "backups",
                "Backups",
                "data-backup",
                &[
                    "Automatic backups",
                    "Status",
                    "Snapshots",
                    "Restore",
                    "Cloud copy",
                ],
                true,
            ),
        ],
    },
    Section {
        title: "System",
        pages: &[
            page(
                "engine",
                "Engine",
                "cpu",
                &["Services", "Startup", "Performance", "Diagnostics"],
                false,
            ),
            page(
                "advanced",
                "Advanced",
                "settings-adjust",
                &[
                    "Developer",
                    "Local API",
                    "Catalogs",
                    "Network",
                    "Model tuning",
                    "Reset",
                ],
                false,
            ),
            page(
                "about",
                "About & updates",
                "information",
                &["Version", "Updates", "Legal", "Help"],
                false,
            ),
        ],
    },
];

/// Keys kept for the pages that come later. None of them is in the
/// sidebar yet, and nothing else may take their keys.
pub const LATER: &[&str] = &["wallet", "organization", "voice", "automations", "sandbox"];

/// The page Settings opens on.
pub const FIRST: &str = "general";

/// Every page, in the sidebar's order.
pub fn pages() -> impl Iterator<Item = &'static Page> {
    SECTIONS.iter().flat_map(|section| section.pages.iter())
}

/// The page called `key`.
pub fn find(key: &str) -> Option<&'static Page> {
    pages().find(|page| page.key == key)
}

/// Where a page is in the sidebar's order, counted from 0.
pub fn index(key: &str) -> Option<usize> {
    pages().position(|page| page.key == key)
}

impl Page {
    /// The tab the section at `ix` is on, for a page with tabs; `None` when
    /// it shows on every tab.
    pub fn tab_of(&self, ix: usize) -> Option<usize> {
        self.on_tab.get(ix).copied().flatten()
    }
}

/// The design's window: the pages on an inset panel in a centred column, a
/// flat sidebar, and the search key at the end of the search field.
pub fn window(window: ui::component::setting::Settings) -> ui::component::setting::Settings {
    window
        .panel(true)
        .column_width(ui::component::setting::SETTINGS_COLUMN_WIDTH)
        .flat_sidebar(true)
        .search_hint(|_, _| {
            use ui::ParentElement as _;
            ui::div().children(super::search_key::hint())
        })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_sidebar_has_nineteen_pages_in_six_sections_in_order() {
        let titles: Vec<_> = SECTIONS.iter().map(|section| section.title).collect();
        assert_eq!(
            titles,
            [
                "General",
                "You",
                "Intelligence",
                "Privacy & safety",
                "Apps & data",
                "System"
            ]
        );
        let keys: Vec<_> = pages().map(|page| page.key).collect();
        assert_eq!(
            keys,
            [
                "general",
                "appearance",
                "keyboard-shortcuts",
                "notifications",
                "account",
                "devices",
                "models",
                "compute",
                "connectors",
                "memory",
                "skills",
                "dictionary",
                "privacy",
                "apps",
                "storage",
                "backups",
                "engine",
                "advanced",
                "about"
            ]
        );
    }

    #[test]
    fn keys_are_unique_and_none_takes_a_later_page_s() {
        let mut seen = HashSet::new();
        for page in pages() {
            assert!(seen.insert(page.key), "{} twice", page.key);
            assert!(!LATER.contains(&page.key), "{} is kept for later", page.key);
            assert!(!page.sections.is_empty(), "{} has no sections", page.key);
        }
        assert_eq!(find(FIRST).map(|page| page.title), Some("General"));
        assert_eq!(index("about"), Some(18));
        assert_eq!(find("wallet"), None);
    }

    #[test]
    fn a_section_split_between_tabs_names_a_tab_the_page_has() {
        for page in pages() {
            if page.tabs.is_empty() {
                assert!(page.on_tab.is_empty(), "{}", page.key);
                continue;
            }
            assert!(
                page.on_tab.is_empty() || page.on_tab.len() == page.sections.len(),
                "{}",
                page.key
            );
            for tab in page.on_tab.iter().flatten() {
                assert!(*tab < page.tabs.len(), "{}", page.key);
            }
            // Every tab shows something.
            for tab in 0..page.tabs.len() {
                let shown =
                    (0..page.sections.len()).any(|ix| page.tab_of(ix).is_none_or(|on| on == tab));
                assert!(shown, "{} tab {tab}", page.key);
            }
        }
    }
}
