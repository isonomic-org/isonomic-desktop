// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What became of each story: a line for each in
//! `target/settings-stories/results.tsv`, and a table by page in the check's
//! own summary. No story is left out of either: one that did not run says
//! why.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use crate::story::{Story, HERE};

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// It ran and held. The checks that need a painted picture are named.
    Passed(Vec<String>),
    /// It ran, and the row it checks is off with its reason, as it should
    /// be until the engine can do it.
    NotAvailable,
    /// It ran, and the row it checks is dimmed with its "Later" word.
    Later,
    Failed(String),
    /// It ran and failed, as it is known to.
    Known(String),
    /// It cannot run yet.
    Blocked(String),
    /// It runs in the real app, on a Mac.
    Mac,
}

const COLUMNS: [&str; 7] = [
    "Passed",
    "Not available yet",
    "Later",
    "Failed",
    "Known problem",
    "Blocked",
    "Needs a Mac",
];

impl Outcome {
    /// The outcome of a story that held.
    pub fn held(story: &Story, unchecked: Vec<String>) -> Self {
        let tagged = |tag: &str| story.tags.iter().any(|own| own == tag);
        if tagged("not-available") {
            Self::NotAvailable
        } else if tagged("later") {
            Self::Later
        } else {
            Self::Passed(unchecked)
        }
    }

    /// The outcome of a story that is not run here, if it is not.
    pub fn unrun(story: &Story) -> Option<Self> {
        if let Some(why) = &story.blocked {
            return Some(Self::Blocked(why.clone()));
        }
        (story.layer != HERE).then_some(Self::Mac)
    }

    fn column(&self) -> usize {
        match self {
            Self::Passed(_) => 0,
            Self::NotAvailable => 1,
            Self::Later => 2,
            Self::Failed(_) => 3,
            Self::Known(_) => 4,
            Self::Blocked(_) => 5,
            Self::Mac => 6,
        }
    }

    fn more(&self) -> String {
        match self {
            Self::Passed(unchecked) if unchecked.is_empty() => String::new(),
            Self::Passed(unchecked) => format!("not checked here: {}", unchecked.join(", ")),
            Self::Failed(why) | Self::Known(why) | Self::Blocked(why) => why.clone(),
            _ => String::new(),
        }
    }
}

/// Where the results and the windows of failed stories go.
pub fn folder() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let target = target.unwrap_or_else(|| crate::story::root().join("../target"));
    target.join("settings-stories")
}

fn table(title: &str, results: &[(Story, Outcome)]) -> String {
    let mut pages: BTreeMap<&str, [usize; COLUMNS.len()]> = BTreeMap::new();
    let mut whole = [0; COLUMNS.len()];
    for (story, outcome) in results {
        pages.entry(&story.page).or_default()[outcome.column()] += 1;
        whole[outcome.column()] += 1;
    }
    let mut text = format!("### {title}\n\n| Page |");
    for column in COLUMNS {
        let _ = write!(text, " {column} |");
    }
    text.push_str("\n|---|");
    text.push_str(&"--:|".repeat(COLUMNS.len()));
    for (page, counts) in pages.iter().chain([(&"**All**", &whole)]) {
        let _ = write!(text, "\n| {page} |");
        for count in counts {
            let _ = write!(text, " {count} |");
        }
    }
    text.push_str("\n\n");
    let listed = |title: &str, column: usize, text: &mut String| {
        let list: Vec<_> = results
            .iter()
            .filter(|(_, outcome)| outcome.column() == column)
            .collect();
        if list.is_empty() {
            return;
        }
        let _ = write!(
            text,
            "<details><summary>{title}: {}</summary>\n\n",
            list.len()
        );
        for (story, outcome) in list {
            let why = outcome.more().replace('\n', " ");
            let _ = writeln!(text, "- `{}`: {}. {why}", story.id, story.title);
        }
        text.push_str("\n</details>\n\n");
    };
    listed("Failed", 3, &mut text);
    listed("Known problems", 4, &mut text);
    listed("Blocked", 5, &mut text);
    text
}

pub fn write(title: &str, results: &[(Story, Outcome)]) -> std::io::Result<()> {
    let folder = folder();
    std::fs::create_dir_all(&folder)?;
    let mut lines = String::from("page\tstory\toutcome\tmore\ttitle\n");
    for (story, outcome) in results {
        let more = outcome.more().replace(['\n', '\t'], " ");
        let column = COLUMNS[outcome.column()];
        let _ = writeln!(
            lines,
            "{}\t{}\t{column}\t{more}\t{}",
            story.page, story.id, story.title
        );
    }
    std::fs::write(folder.join("results.tsv"), lines)?;
    let table = table(title, results);
    std::fs::write(folder.join("summary.md"), &table)?;
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)?;
        file.write_all(table.as_bytes())?;
    }
    Ok(())
}
