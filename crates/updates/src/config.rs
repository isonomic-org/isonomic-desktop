// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the feed is and whose signature it must carry.
//!
//! A release sets `ISONOMIC_UPDATE_URL` (the feed's address: where
//! approved releases are published, and nowhere else) and
//! `ISONOMIC_UPDATE_KEY` (the signer's public key) when it compiles the
//! window; a test build that compiled neither may set the same names
//! when it runs. What was compiled in is never replaced at run time, so
//! a release updates from the one place it was built for. Without an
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
    /// The compiled one of each whenever there is one. A run-time value
    /// counts only in a build that compiled none, so a release cannot be
    /// pointed from its environment at another server, or at a feed
    /// someone else signed.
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

    pub fn new(url: String, key: &str) -> Option<Self> {
        let key = PublicKey::from_hex(key)?;
        // A fragment is never sent to a server.
        let url = url.split('#').next().unwrap_or_default().to_string();
        reports::send::allowed(&url).then_some(Self { url, key })
    }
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
        // A query is kept, a fragment is not.
        let config = Config::new(format!("{URL}?channel=beta#top"), &theirs).unwrap();
        assert_eq!(config.url, format!("{URL}?channel=beta"));
    }
}
