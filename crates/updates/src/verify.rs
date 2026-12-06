// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What makes an update trusted before it is offered.
//!
//! - **The feed is signed.** `<feed url>.sig` holds an Ed25519 signature
//!   of the feed's exact bytes, in hex. The window carries the public key
//!   and reads a feed only after [`PublicKey::verify`] passes.
//! - **The download is hashed.** The signed feed names each download's
//!   size and SHA-256; [`archive`] checks the file on disk against both.
//!
//! So a download is taken only if the holder of the signing key listed it,
//! whatever server or network it came through.

use std::io::Read as _;
use std::path::Path;

use ring::rand::SecureRandom as _;
use ring::signature::{Ed25519KeyPair, KeyPair as _, UnparsedPublicKey, ED25519};
use sha2::{Digest, Sha256};

use crate::feed::Release;

/// Bytes as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hex as bytes; `None` unless it is whole pairs of hex digits.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// The key a feed's signature is checked with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);

impl PublicKey {
    /// A key from its 64 hex digits.
    pub fn from_hex(text: &str) -> Option<Self> {
        Some(Self(unhex(text)?.try_into().ok()?))
    }

    /// Whether `signature` (hex) is this key's signature of `message`.
    pub fn verify(&self, message: &[u8], signature: &str) -> Result<(), String> {
        let signature = unhex(signature).ok_or("the signature is not hex")?;
        UnparsedPublicKey::new(&ED25519, &self.0)
            .verify(message, &signature)
            .map_err(|_| "the signature does not match".to_string())
    }
}

fn pair(seed: &str) -> Result<Ed25519KeyPair, String> {
    let seed = unhex(seed).ok_or("the signing key is not hex")?;
    Ed25519KeyPair::from_seed_unchecked(&seed)
        .map_err(|_| "the signing key is not 32 bytes".to_string())
}

/// A new signing key (its 32-byte seed, in hex). Kept by whoever
/// publishes releases, never in a repository or a build.
pub fn new_signing_key() -> Result<String, String> {
    let mut seed = [0u8; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut seed)
        .map_err(|_| "no random numbers from the system".to_string())?;
    Ok(hex(&seed))
}

/// The public key (hex) of a signing key: what a build carries.
pub fn public_key_of(signing_key: &str) -> Result<String, String> {
    Ok(hex(pair(signing_key)?.public_key().as_ref()))
}

/// The signature (hex) of `message`, as `<feed url>.sig` holds it.
pub fn sign(signing_key: &str, message: &[u8]) -> Result<String, String> {
    Ok(hex(pair(signing_key)?.sign(message).as_ref()))
}

/// The SHA-256 of a file, in hex.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hex(&hash.finalize()));
        }
        hash.update(&buffer[..read]);
    }
}

/// Whether the file at `path` is the download `release` names: the same
/// size and the same SHA-256.
pub fn archive(path: &Path, release: &Release) -> Result<(), String> {
    let size = std::fs::metadata(path)
        .map_err(|error| format!("the download cannot be read: {}", error.kind()))?
        .len();
    if size != release.size {
        return Err(format!(
            "the download is {size} bytes, not the {} the release lists",
            release.size
        ));
    }
    let hash = sha256_file(path)
        .map_err(|error| format!("the download cannot be read: {}", error.kind()))?;
    if hash != release.sha256 {
        return Err("the download's SHA-256 is not the one the release lists".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_verifies_only_with_its_signers_key_and_exact_bytes() {
        let signing = new_signing_key().unwrap();
        let key = PublicKey::from_hex(&public_key_of(&signing).unwrap()).unwrap();
        let feed = b"{\"feed\": 1, \"releases\": []}\n";
        let signature = sign(&signing, feed).unwrap();
        assert_eq!(key.verify(feed, &signature), Ok(()));
        // The file may end with a newline.
        assert_eq!(key.verify(feed, &format!("{signature}\n")), Ok(()));
        // One byte changed, another signer, or no signature at all.
        assert!(key
            .verify(b"{\"feed\": 1, \"releases\": [] }\n", &signature)
            .is_err());
        let other = new_signing_key().unwrap();
        assert!(key.verify(feed, &sign(&other, feed).unwrap()).is_err());
        assert!(key.verify(feed, "").is_err());
        assert!(key.verify(feed, "<html>not found</html>").is_err());
    }

    #[test]
    fn a_known_key_signs_as_the_standard_says() {
        // RFC 8032, test 1: the empty message.
        let seed = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
        assert_eq!(
            public_key_of(seed).unwrap(),
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );
        assert!(sign(seed, b"").unwrap().starts_with("e5564300c360ac72"));
        assert!(PublicKey::from_hex("abcd").is_none());
        assert!(sign("abcd", b"").is_err());
    }

    fn release(size: u64, sha256: &str) -> Release {
        let entry = serde_json::json!({
            "name": "Isonomic", "version": "0.9.1", "build": "230",
            "file": "a.tar.gz", "size_bytes": size, "sha256": sha256,
            "os": "linux", "architectures": ["x86_64"],
        });
        let feed = crate::feed::document(vec![entry]);
        crate::feed::Feed::parse(feed.as_bytes()).unwrap().releases[0].clone()
    }

    #[test]
    fn a_download_must_have_the_listed_size_and_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.tar.gz");
        std::fs::write(&path, b"test").unwrap();
        let hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        assert_eq!(sha256_file(&path).unwrap(), hash);
        assert_eq!(archive(&path, &release(4, hash)), Ok(()));
        assert!(archive(&path, &release(5, hash))
            .unwrap_err()
            .contains("bytes"));
        let wrong = hash.replace('9', "8");
        assert!(archive(&path, &release(4, &wrong))
            .unwrap_err()
            .contains("SHA-256"));
        // Same size, other bytes.
        std::fs::write(&path, b"tesT").unwrap();
        assert!(archive(&path, &release(4, hash)).is_err());
        assert!(archive(&dir.path().join("missing"), &release(4, hash)).is_err());
    }
}
