// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The measures of one run, kept as `perf.tsv` and held against an earlier
//! run's.

use std::collections::HashMap;
use std::path::PathBuf;

/// A measure this much over the earlier one fails.
const WORSE: f64 = 1.2;
const HEAD: &str = "measure\tsize\tvalue\tratio";

struct Line {
    measure: &'static str,
    /// How many times it was done, or for how many seconds.
    size: usize,
    value: f64,
    limit: Option<f64>,
}

pub struct Sheet {
    lines: Vec<Line>,
    before: HashMap<String, f64>,
}

fn read(text: &str) -> HashMap<String, f64> {
    let line = |line: &str| {
        let mut parts = line.split('\t');
        let measure = parts.next()?.to_string();
        Some((measure, parts.nth(1)?.parse().ok()?))
    };
    text.lines().skip(1).filter_map(line).collect()
}

impl Sheet {
    pub fn new() -> Self {
        let before = std::env::var_os("ISONOMIC_PERF_BEFORE").map(PathBuf::from);
        let before = before.and_then(|path| std::fs::read_to_string(path).ok());
        Self {
            lines: Vec::new(),
            before: before.map(|text| read(&text)).unwrap_or_default(),
        }
    }

    /// Held against the earlier run.
    pub fn add(&mut self, measure: &'static str, size: usize, value: f64) {
        self.push(measure, size, value, None);
    }

    /// Held against `limit`, whatever it was before.
    pub fn limit(&mut self, measure: &'static str, size: usize, value: f64, limit: f64) {
        self.push(measure, size, value, Some(limit));
    }

    fn push(&mut self, measure: &'static str, size: usize, value: f64, limit: Option<f64>) {
        self.lines.push(Line {
            measure,
            size,
            value,
            limit,
        });
    }

    fn wrong(&self) -> Vec<String> {
        let wrong = |line: &Line| {
            let (measure, value) = (line.measure, line.value);
            if let Some(limit) = line.limit {
                let over = value > limit;
                return over.then(|| format!("{measure}: {value:.2}, and {limit} at most"));
            }
            let before = *self.before.get(measure)?;
            (value > before * WORSE).then(|| format!("{measure}: {value:.1}, and {before} before"))
        };
        self.lines.iter().filter_map(wrong).collect()
    }

    /// Keep the measures, and say which are wrong.
    pub fn write(&self) -> Vec<String> {
        let mut text = String::from(HEAD);
        for line in &self.lines {
            let before = self.before.get(line.measure).filter(|n| **n > 0.);
            let ratio = before.map_or("-".into(), |before| format!("{:.2}", line.value / before));
            let (measure, size, value) = (line.measure, line.size, line.value);
            text += &format!("\n{measure}\t{size}\t{value:.2}\t{ratio}");
        }
        println!("{text}");
        let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let folder = target.unwrap_or(root).join("qa");
        let kept = std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(folder.join("perf.tsv"), text + "\n"));
        let mut wrong = self.wrong();
        wrong.extend(kept.err().map(|e| format!("perf.tsv: {e}")));
        wrong
    }
}

#[test]
fn a_measure_a_fifth_worse_is_wrong_and_one_within_it_is_not() {
    let sheet = |value| Sheet {
        lines: vec![Line {
            measure: "start",
            size: 1,
            value,
            limit: None,
        }],
        before: read("measure\tsize\tvalue\tratio\nstart\t1\t100.00\t-\n"),
    };
    assert!(sheet(119.).wrong().is_empty());
    assert_eq!(sheet(121.).wrong(), ["start: 121.0, and 100 before"]);
}

#[test]
fn a_limit_holds_whatever_was_before() {
    let mut sheet = Sheet {
        lines: Vec::new(),
        before: read("measure\tsize\tvalue\tratio\ngrew\t1\t60.00\t-\n"),
    };
    sheet.limit("grew", 1, 50., 50.);
    assert!(sheet.wrong().is_empty());
    sheet.limit("grew", 1, 50.1, 50.);
    assert_eq!(sheet.wrong().len(), 1);
}
