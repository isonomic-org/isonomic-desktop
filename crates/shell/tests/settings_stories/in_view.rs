// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What of a control can be seen, where it scrolls.

use serde_json::json;

use crate::tree::{Node, Tree};

/// The part of `node` that shows. What scrolls is seen only inside what
/// holds its viewport, and the port gives the bounds it would have there.
pub fn in_view(tree: &Tree, node: &Node) -> [f64; 4] {
    // The viewport itself has no node, so the nearest one around it counts.
    let held = node.path.match_indices("-viewport/").last();
    let Some((held, _)) = held else {
        return node.bounds;
    };
    let around = |other: &&Node| node.path[..held].starts_with(&format!("{}/", other.path));
    let holder = tree.nodes.iter().filter(around);
    let Some(holder) = holder.max_by_key(|other| other.path.len()) else {
        return node.bounds;
    };
    let ([x, y, w, h], [left, top, width, height]) = (node.bounds, holder.bounds);
    let (from, to) = (x.max(left), (x + w).min(left + width));
    let (start, end) = (y.max(top), (y + h).min(top + height));
    [from, start, (to - from).max(0.), (end - start).max(0.)]
}

#[test]
fn what_scrolls_shows_only_inside_what_holds_it() {
    let tree = |edit: &str| {
        let node = |path: &str, bounds: [f64; 4]| {
            let [x, y, w, h] = bounds;
            json!({"path": path, "bounds": {"x": x, "y": y, "w": w, "h": h}})
        };
        let nodes = [
            node("root/pane", [0., 80., 300., 200.]),
            node(edit, [10., 60., 28., 28.]),
        ];
        Tree::new(&json!({"nodes": nodes}), None)
    };
    let scrolled = tree("root/pane/list/list-viewport/turn/edit");
    assert_eq!(in_view(&scrolled, &scrolled.nodes[1]), [10., 80., 28., 8.]);
    // What lies in nothing that scrolls is seen wherever it is drawn.
    let still = tree("root/pane/list/turn/edit");
    assert_eq!(in_view(&still, &still.nodes[1]), [10., 60., 28., 28.]);
}
