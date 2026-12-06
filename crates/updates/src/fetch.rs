// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Fetching over HTTPS: the feed and its signature into memory, a download
//! onto disk. Plain HTTP is allowed to this machine only, for a local test
//! server. A redirect is followed a few times, and only on the server
//! that was asked: updates come from one place ([`server`]). The
//! certificates trusted are the system's.

use std::future::Future;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use http_body_util::{BodyExt as _, Empty};
use hyper::body::{Bytes, Incoming};
use hyper::{header, Request, Response};
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;

/// How long the server may take to answer, and to send each further part.
pub const STALL_LIMIT: Duration = Duration::from_secs(60);
/// How many redirects are followed.
pub const MAX_REDIRECTS: usize = 5;

/// Why a fetch failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// Not HTTPS, not an address at all, or a redirect to another server.
    NotAllowed,
    /// No answer, or the connection broke: worth trying again later.
    Network(String),
    /// The server answered with this status.
    Status(u16),
    /// More bytes than the caller allows.
    TooLarge,
    /// The file could not be written.
    Disk(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAllowed => write!(f, "the address is not one updates may come from"),
            Self::Network(what) => write!(f, "{what}"),
            Self::Status(code) => write!(f, "the server answered {code}"),
            Self::TooLarge => write!(f, "the server sent more than expected"),
            Self::Disk(what) => write!(f, "the file could not be written: {what}"),
        }
    }
}

pub type Fetching<T> = Pin<Box<dyn Future<Output = Result<T, FetchError>> + Send>>;

/// Where updates come from. The window's is [`Http`]; tests script one.
pub trait Source: Send + Sync + 'static {
    /// The body at `url`, when it is no larger than `limit` bytes.
    fn get(&self, url: String, limit: u64) -> Fetching<Vec<u8>>;
    /// Write the body at `url` to the file `to`, which may hold up to
    /// `limit` bytes. The file is whole or absent, never half written.
    fn download(&self, url: String, to: PathBuf, limit: u64) -> Fetching<()>;
}

/// The window's source: one GET per call.
pub struct Http;

impl Source for Http {
    fn get(&self, url: String, limit: u64) -> Fetching<Vec<u8>> {
        Box::pin(async move {
            let mut bytes = Vec::new();
            read(&url, limit, |part| {
                bytes.extend_from_slice(part);
                Ok(())
            })
            .await?;
            Ok(bytes)
        })
    }

    fn download(&self, url: String, to: PathBuf, limit: u64) -> Fetching<()> {
        Box::pin(async move {
            let part = partial(&to);
            let disk = |error: std::io::Error| FetchError::Disk(error.kind().to_string());
            let mut file = std::fs::File::create(&part).map_err(disk)?;
            let written = read(&url, limit, |bytes| file.write_all(bytes).map_err(disk)).await;
            let kept = written
                .and_then(|()| file.sync_all().map_err(disk))
                .and_then(|()| std::fs::rename(&part, &to).map_err(disk));
            if kept.is_err() {
                let _ = std::fs::remove_file(&part);
            }
            kept
        })
    }
}

/// The file a download is written to until it is whole.
fn partial(to: &Path) -> PathBuf {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    to.with_file_name(name)
}

/// GET `url` and hand each part of the body to `take`, up to `limit` bytes.
async fn read(
    url: &str,
    limit: u64,
    mut take: impl FnMut(&[u8]) -> Result<(), FetchError>,
) -> Result<(), FetchError> {
    let mut body = open(url).await?.into_body();
    let mut total = 0u64;
    loop {
        let frame = match tokio::time::timeout(STALL_LIMIT, body.frame()).await {
            Err(_) => return Err(FetchError::Network("the download stalled".into())),
            Ok(None) => return Ok(()),
            Ok(Some(Err(_))) => return Err(FetchError::Network("the connection broke".into())),
            Ok(Some(Ok(frame))) => frame,
        };
        if let Some(bytes) = frame.data_ref() {
            total += bytes.len() as u64;
            if total > limit {
                return Err(FetchError::TooLarge);
            }
            take(bytes)?;
        }
    }
}

/// The answer to a GET of `url`, after its redirects: a 2xx.
async fn open(url: &str) -> Result<Response<Incoming>, FetchError> {
    let connector = hyper_rustls::HttpsConnectorBuilder::new()
        .with_native_roots()
        .map_err(|error| FetchError::Network(format!("no root certificates: {}", error.kind())))?
        .https_or_http()
        .enable_http1()
        .build();
    let client: Client<_, Empty<Bytes>> = Client::builder(TokioExecutor::new()).build(connector);
    let mut url = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        if !reports::send::allowed(&url) {
            return Err(FetchError::NotAllowed);
        }
        let request = Request::get(&url)
            .header(
                header::USER_AGENT,
                concat!("isonomic-desktop/", env!("CARGO_PKG_VERSION")),
            )
            .body(Empty::new())
            .map_err(|_| FetchError::NotAllowed)?;
        let response = match tokio::time::timeout(STALL_LIMIT, client.request(request)).await {
            Err(_) => return Err(FetchError::Network("the server did not answer".into())),
            Ok(Err(error)) if error.is_connect() => {
                return Err(FetchError::Network("could not connect".into()))
            }
            Ok(Err(_)) => return Err(FetchError::Network("the connection failed".into())),
            Ok(Ok(response)) => response,
        };
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        if !status.is_redirection() {
            return Err(FetchError::Status(status.as_u16()));
        }
        let to = response
            .headers()
            .get(header::LOCATION)
            .and_then(|to| to.to_str().ok())
            .ok_or(FetchError::Status(status.as_u16()))?;
        url = redirected(&url, to).ok_or(FetchError::NotAllowed)?;
    }
    Err(FetchError::Network("too many redirects".into()))
}

/// The server `url` is on: its scheme, host and port, as far as the path,
/// query or fragment. `None` for what is not an address.
pub fn server(url: &str) -> Option<&str> {
    let host_from = url.find("://")? + 3;
    let end = url[host_from..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |end| host_from + end);
    (end > host_from).then(|| &url[..end])
}

/// Whether two addresses are on the same server: the same scheme, host
/// and port, as written. Updates come from one place: the feed, its
/// signature, every download and every redirect stay on it.
pub fn same_server(a: &str, b: &str) -> bool {
    match (server(a), server(b)) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// Where a redirect from `url` to `location` leads. Only ever somewhere
/// on the server that was asked:
///
/// - a path (`/v2/a`): that path, in place of the path and query asked;
/// - the same server named in full (`https://updates.example/a`), or
///   without its scheme (`//updates.example/a`): there.
///
/// Another server, and anything else, is not followed.
fn redirected(url: &str, location: &str) -> Option<String> {
    let from = server(url)?;
    if let Some(rest) = location.strip_prefix("//") {
        let scheme_end = url.find("://")?;
        let to = format!("{}://{rest}", &url[..scheme_end]);
        return same_server(url, &to).then_some(to);
    }
    if location.starts_with('/') {
        return Some(format!("{from}{location}"));
    }
    // A scheme, not a "://" somewhere later in a relative address.
    let (scheme, _) = location.split_once("://")?;
    let named = !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    (named && same_server(url, location)).then(|| location.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redirect_leads_only_somewhere_on_the_server_that_was_asked() {
        let from = "https://updates.example/stable/updates.json";
        assert_eq!(
            redirected(from, "/v2/a").as_deref(),
            Some("https://updates.example/v2/a")
        );
        // The same server, named in full or without its scheme.
        assert_eq!(
            redirected(from, "https://updates.example/a").as_deref(),
            Some("https://updates.example/a")
        );
        assert_eq!(
            redirected(from, "//Updates.Example/a").as_deref(),
            Some("https://Updates.Example/a")
        );
        // Another server, another port or another scheme: not followed.
        assert_eq!(redirected(from, "https://files.example/a"), None);
        assert_eq!(redirected(from, "//files.example/a"), None);
        assert_eq!(redirected(from, "https://updates.example:8443/a"), None);
        assert_eq!(redirected(from, "http://updates.example/a"), None);
        assert_eq!(redirected(from, "https://updates.example.other/a"), None);
        assert_eq!(redirected(from, "https://updates.example@other/a"), None);
        assert_eq!(
            redirected("http://127.0.0.1:8000/a", "//localhost:8000/b"),
            None
        );
        // An address inside a path's query is not where the redirect leads.
        assert_eq!(
            redirected(from, "/a?next=https://other.example/b").as_deref(),
            Some("https://updates.example/a?next=https://other.example/b")
        );
        assert_eq!(redirected(from, "a"), None);
        assert_eq!(redirected(from, "a?next=https://other.example/b"), None);
        assert_eq!(redirected(from, "://files.example/a"), None);
    }

    #[test]
    fn a_path_takes_the_place_of_whatever_followed_the_server() {
        // A path, a query with no path, a fragment, or nothing at all.
        for asked in [
            "https://updates.example",
            "https://updates.example/",
            "https://updates.example?x=1",
            "https://updates.example?next=/b/c",
            "https://updates.example#top",
            "https://updates.example/stable/updates.json?x=1#top",
        ] {
            assert_eq!(
                redirected(asked, "/a").as_deref(),
                Some("https://updates.example/a"),
                "{asked}"
            );
        }
        assert_eq!(
            server("https://updates.example:8443?x=1"),
            Some("https://updates.example:8443")
        );
        assert_eq!(server("https://"), None);
        assert_eq!(server("updates.example/a"), None);
        assert!(same_server(
            "https://updates.example?x=1",
            "https://UPDATES.example/a"
        ));
        assert!(!same_server("https://a.example/x", "https://b.example/x"));
        assert!(!same_server("nonsense", "nonsense"));
    }

    #[test]
    fn a_download_is_written_beside_itself_until_whole() {
        assert_eq!(
            partial(Path::new("/x/a.tar.gz")),
            Path::new("/x/a.tar.gz.part")
        );
    }
}
