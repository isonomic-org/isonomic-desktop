// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the feed is and whose signature it must carry.
//!
//! A release sets `ISONOMIC_UPDATE_URL` (the feed's address: where
//! approved releases are published, and nowhere else) and
//! `ISONOMIC_UPDATE_KEY` (the signer's public key) when it compiles the
//! window. Each is read at run time only by a build that compiled none
//! of it in, as a test build does. What was compiled in is never replaced
//! at run time, so a release updates from the one place it was built for
//! and trusts only the key it was built with. Without an
//! address and a key, nothing is checked and nothing is fetched.

use crate::verify::PublicKey;

/// The environment variables a release compiles in, and a test build may
/// set at run time instead.
pub const ENV_URL: &str = "ISONOMIC_UPDATE_URL";
pub const ENV_KEY: &str = "ISONOMIC_UPDATE_KEY";

/// Where the feed is and whose signature it must carry.
#[derive(Clone)]
pub struct Config {
    pub url: String,
    pub key: PublicKey,
}

impl Config {
    /// What this build is configured with. `None` without an address
    /// that may be reached and a key: an unsigned feed is never read.
    pub fn configured() -> Option<Self> {
        let env = |name: &str| std::env::var(name).ok();
        Self::choose(
            (env(ENV_URL), env(ENV_KEY)),
            (
                option_env!("ISONOMIC_UPDATE_URL"),
                option_env!("ISONOMIC_UPDATE_KEY"),
            ),
        )
    }

    /// The address and key to use, from the run-time variables and what
    /// the release compiled in.
    ///
    /// Each of the two on its own: the compiled one whenever there is
    /// one, the run-time one only where none was compiled. So a release,
    /// which compiles both, cannot be pointed from its environment at
    /// another server, or at a feed someone else signed.
    fn choose(
        run_time: (Option<String>, Option<String>),
        compiled: (Option<&str>, Option<&str>),
    ) -> Option<Self> {
        let set = |value: Option<String>| value.filter(|v| !v.is_empty());
        let built = |value: Option<&str>| set(value.map(String::from));
        let url = built(compiled.0).or_else(|| set(run_time.0))?;
        let key = built(compiled.1).or_else(|| set(run_time.1))?;
        Self::new(url, &key)
    }

    /// `None` for a key that is not one, an address that may not be
    /// reached, and an address that names no file: the signature and the
    /// downloads are looked for beside the feed's file, and beside a bare
    /// `https://host` there is nowhere to look.
    pub fn new(url: String, key: &str) -> Option<Self> {
        let key = PublicKey::from_hex(key)?;
        // A fragment is never sent to a server.
        let url = url.split('#').next().unwrap_or_default().to_string();
        if !names_a_file(&url) {
            reports::log::line("updates are off: the feed's address names no file");
            return None;
        }
        reports::send::allowed(&url).then_some(Self { url, key })
    }
}

/// Whether `url` has a server and, after it, a path that ends in a file
/// name (`https://host/updates.json`, with or without a query).
fn names_a_file(url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let rest = rest.split('?').next().unwrap_or_default();
    rest.split_once('/').is_some_and(|(server, path)| {
        !server.is_empty() && !path.is_empty() && !path.ends_with('/')
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify;

    const URL: &str = "https://updates.example/stable/updates.json";

    fn key(seed: u8) -> String {
        let signing = verify::hex(&[seed; 32]);
        verify::public_key_of(&signing).unwrap()
    }

    #[test]
    fn updates_need_an_address_and_a_key_and_what_was_compiled_always_wins() {
        let (ours, theirs) = (key(1), key(2));
        let some = |text: &str| Some(text.to_string());
        let chosen = |run_time: (Option<String>, Option<String>), compiled| {
            Config::choose(run_time, compiled).map(|c| (c.url, c.key))
        };
        let ours_key = PublicKey::from_hex(&ours).unwrap();
        let theirs_key = PublicKey::from_hex(&theirs).unwrap();

        // A release: what it compiled in.
        let release = (Some(URL), Some(ours.as_str()));
        assert_eq!(
            chosen((None, None), release),
            Some((URL.into(), ours_key.clone()))
        );
        // Pointed elsewhere at run time, it still reads only its own
        // address and trusts only its own key.
        let local = "http://127.0.0.1:8000/updates.json";
        assert_eq!(
            chosen((some(local), some(&theirs)), release),
            Some((URL.into(), ours_key.clone()))
        );
        // A build that compiled a key and no address takes the address
        // it is told, and still only its own key.
        assert_eq!(
            chosen((some(local), some(&theirs)), (None, Some(ours.as_str()))),
            Some((local.into(), ours_key))
        );
        // A test build compiled nothing and is told both when it runs.
        assert_eq!(
            chosen((some(local), some(&theirs)), (None, None)),
            Some((local.into(), theirs_key))
        );
        // No key, no address, a bad key or a plain-HTTP address: off.
        assert!(chosen((some(URL), None), (None, None)).is_none());
        assert!(chosen((None, some(&theirs)), (None, Some(""))).is_none());
        assert!(chosen((some(URL), some("abcd")), (None, None)).is_none());
        let plain = "http://updates.example/updates.json";
        assert!(chosen((some(plain), some(&theirs)), (None, None)).is_none());
        // An address that names no file, where a signature and a
        // download could only be looked for on another server: off.
        for bare in [
            "https://updates.example",
            "https://updates.example?x=1",
            "https://updates.example#top",
            "https://updates.example/",
            "https://updates.example/stable/",
            "https://updates.example/stable/?x=/updates.json",
            "https:///updates.json",
            "updates.example/updates.json",
        ] {
            assert!(Config::new(bare.into(), &theirs).is_none(), "{bare}");
        }
        assert!(Config::new("https://updates.example/updates.json".into(), &theirs).is_some());
        // A query is kept, a fragment is not.
        let config = Config::new(format!("{URL}?channel=beta#top"), &theirs).unwrap();
        assert_eq!(config.url, format!("{URL}?channel=beta"));
    }
}
