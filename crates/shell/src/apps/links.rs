// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Deep links to apps: which app an `isonomic://` link names, what the
//! window log may say of it, and how many wait for an app not built yet.

/// The rail segment of a deep link to the app with `id`: its id's last
/// part, so `isonomic://chat/...` goes to `com.isonomic.chat`.
pub fn link_segment(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// The segment a deep link names, if it is an `isonomic://` link.
/// `None` too for one longer than [`LINK_MAX`]: no app is handed it.
pub fn link_target(url: &str) -> Option<&str> {
    if url.len() > LINK_MAX {
        return None;
    }
    let rest = url.strip_prefix("isonomic://")?;
    let segment = rest.split(['/', '?', '#']).next()?;
    (!segment.is_empty()).then_some(segment)
}

/// What the window log may say of a link no app opens: the app it names
/// when that is a plain short name, never the rest. A link comes from
/// outside (any page or program can send one) and a problem report can
/// quote the log.
pub fn link_label(url: &str) -> &str {
    match link_target(url) {
        Some(name)
            if name.len() <= LINK_NAME_MAX
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
        {
            name
        }
        Some(_) => "an unusual name",
        None => "nothing",
    }
}

/// The longest link an app is handed, in bytes. A link comes from outside
/// and is kept while its app is built, so its size has an end too.
pub const LINK_MAX: usize = 4096;

/// The longest app name [`link_label`] repeats.
const LINK_NAME_MAX: usize = 32;

/// How many links wait for an app that is not built yet. Links come from
/// outside, so the list has an end.
pub const PENDING_LINKS_MAX: usize = 8;

/// Add `url` to the links waiting for an app: the newest
/// [`PENDING_LINKS_MAX`] are kept, the oldest dropped.
pub(super) fn keep_link(pending: &mut Vec<String>, url: &str) {
    if pending.len() >= PENDING_LINKS_MAX {
        let extra = pending.len() + 1 - PENDING_LINKS_MAX;
        pending.drain(..extra);
    }
    pending.push(url.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_names_the_app_a_link_asks_for_and_nothing_else() {
        assert_eq!(link_label("isonomic://chat/thread/41?key=secret"), "chat");
        assert_eq!(link_label("isonomic://my-app2"), "my-app2");
        // Anything that is not a plain short name is not repeated.
        assert_eq!(link_label("isonomic://Secret@host/x"), "an unusual name");
        assert_eq!(link_label("isonomic://a%0Ab/x"), "an unusual name");
        let long = format!("isonomic://{}/x", "a".repeat(LINK_NAME_MAX + 1));
        assert_eq!(link_label(&long), "an unusual name");
        assert_eq!(link_label("isonomic://"), "nothing");
        assert_eq!(link_label("https://chat/x"), "nothing");
    }

    #[test]
    fn a_link_past_the_longest_names_no_app() {
        let fits = format!("isonomic://chat/{}", "a".repeat(LINK_MAX - 16));
        assert_eq!(fits.len(), LINK_MAX);
        assert_eq!(link_target(&fits), Some("chat"));
        let long = format!("{fits}a");
        assert_eq!(link_target(&long), None);
        assert_eq!(link_label(&long), "nothing");
    }

    #[test]
    fn waiting_links_have_an_end_and_the_newest_stay() {
        let mut pending = Vec::new();
        for n in 0..PENDING_LINKS_MAX + 3 {
            keep_link(&mut pending, &format!("isonomic://chat/{n}"));
        }
        assert_eq!(pending.len(), PENDING_LINKS_MAX);
        assert_eq!(pending[0], "isonomic://chat/3");
        let last = format!("isonomic://chat/{}", PENDING_LINKS_MAX + 2);
        assert_eq!(pending.last(), Some(&last));
    }
}
