// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Fetching over real HTTPS: a TLS server on this machine's loopback
//! whose certificate the test adds to the ones trusted. The feed, a
//! download, redirects on the same server, a redirect to another server
//! refused, a whole round of the updater, and a server whose certificate
//! is not trusted.
//!
//! One test, because the trusted certificates are named to the whole
//! process before the first fetch. Linux only: the certificate is made
//! with the system's `openssl`.

#![cfg(target_os = "linux")]

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use common::{installed, package, Route, Site, Wire};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use updates::fetch::{FetchError, Http, Source as _};
use updates::Stage;

fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(work)
}

/// A certificate for this machine's loopback, by name and by number, and
/// its key: the two files' paths.
fn certificate(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let (cert, key) = (
        dir.join(format!("{name}.pem")),
        dir.join(format!("{name}.key")),
    );
    let made = Command::new("openssl")
        .args(["req", "-x509", "-nodes", "-days", "2", "-newkey", "ec"])
        .args(["-pkeyopt", "ec_paramgen_curve:prime256v1"])
        .args(["-subj", "/CN=localhost"])
        .args(["-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1"])
        .args(["-addext", "basicConstraints=critical,CA:FALSE"])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .output()
        .expect("openssl makes the test's certificate");
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    (cert, key)
}

/// One TLS connection, closed properly when the answer has been sent.
struct Tls(StreamOwned<ServerConnection, TcpStream>);

impl Read for Tls {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buffer)
    }
}

impl Write for Tls {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl Drop for Tls {
    fn drop(&mut self) {
        self.0.conn.send_close_notify();
        let _ = self.0.flush();
    }
}

/// A server that speaks HTTPS with the certificate at `cert`.
fn https_site((cert, key): &(PathBuf, PathBuf)) -> Site {
    let certs: Vec<_> = CertificateDer::pem_file_iter(cert)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let key = PrivateKeyDer::from_pem_file(key).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap();
    let config = Arc::new(config);
    Site::start_over("https", move |stream| {
        let connection = ServerConnection::new(Arc::clone(&config)).ok()?;
        Some(Box::new(Tls(StreamOwned::new(connection, stream))) as Box<dyn Wire>)
    })
}

#[test]
fn the_feed_and_the_download_are_fetched_over_https_from_a_trusted_server_only() {
    let dir = tempfile::tempdir().unwrap();
    let trusted = certificate(dir.path(), "trusted");
    // The certificate the process trusts, named before the first fetch.
    std::env::set_var("SSL_CERT_FILE", &trusted.0);
    let site = https_site(&trusted);
    assert!(site.base.starts_with("https://127.0.0.1:"));
    let port = site.base.rsplit(':').next().unwrap().to_string();

    // A body, and no more of it than allowed.
    site.serve("/big", Route::Body(vec![7; 5000]));
    let big = format!("{}/big", site.base);
    assert_eq!(block_on(Http.get(big.clone(), 5000)).unwrap().len(), 5000);
    assert_eq!(
        block_on(Http.get(big.clone(), 4999)),
        Err(FetchError::TooLarge)
    );
    assert_eq!(
        block_on(Http.get(format!("{}/none", site.base), 10)),
        Err(FetchError::Status(404))
    );
    let to = dir.path().join("big.bin");
    block_on(Http.download(big, to.clone(), 5000)).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), vec![7; 5000]);

    // A redirect on this server: to a path, to this server by the same
    // scheme, and to its whole address.
    site.serve("/moved", Route::RedirectTo("/big".into()));
    let moved = block_on(Http.get(format!("{}/moved", site.base), 5000));
    assert_eq!(moved.unwrap().len(), 5000);
    site.serve("/files/a", Route::Body(b"there".to_vec()));
    let same = format!("//127.0.0.1:{port}/files/a");
    site.serve("/same", Route::RedirectTo(same.clone()));
    let there = block_on(Http.get(format!("{}/same", site.base), 10));
    assert_eq!(there.unwrap(), b"there");
    assert_eq!(site.asked(&same), 0);
    let whole = format!("{}/files/a", site.base);
    site.serve("/whole", Route::RedirectTo(whole));
    let there = block_on(Http.get(format!("{}/whole", site.base), 10));
    assert_eq!(there.unwrap(), b"there");
    assert_eq!(site.asked("/files/a"), 2);
    // Another server is not followed to, even one whose certificate is
    // trusted: here the same machine under its name.
    for elsewhere in [
        format!("//localhost:{port}/files/a"),
        format!("https://localhost:{port}/files/a"),
        "http://updates.example/a".to_string(),
    ] {
        site.serve("/elsewhere", Route::RedirectTo(elsewhere));
        assert_eq!(
            block_on(Http.get(format!("{}/elsewhere", site.base), 10)),
            Err(FetchError::NotAllowed)
        );
    }
    assert_eq!(site.asked("/files/a"), 2);

    // A whole round: the feed, its signature and the download, the last
    // by a redirect to another folder of the same server.
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let bytes = std::fs::read(&new.archive).unwrap();
    let kept = format!("/files/{}", new.file);
    site.serve(
        &format!("/stable/{}", new.file),
        Route::RedirectTo(format!("//127.0.0.1:{port}{kept}")),
    );
    site.serve(&kept, Route::Body(bytes));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let ready = updater.state().borrow().clone();
    assert_eq!(
        (ready.stage, ready.version.as_str(), ready.problem),
        (Stage::Ready, "0.9.1 (231)", None)
    );
    assert_eq!(site.asked(&kept), 1);

    // A server whose certificate is not one of the trusted: nothing is
    // read from it, and to the updater it is network trouble, not said.
    let stranger = https_site(&certificate(dir.path(), "stranger"));
    stranger.serve("/big", Route::Body(vec![7; 10]));
    assert!(matches!(
        block_on(Http.get(format!("{}/big", stranger.base), 10)),
        Err(FetchError::Network(_))
    ));
    assert_eq!(stranger.asked("/big"), 0);
    let later = package(dir.path(), "0.9.2", "240");
    stranger.release(&later);
    let fooled = stranger.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(fooled.round());
    let after = fooled.state().borrow().clone();
    // The release staged from the trusted server stays on offer.
    assert_eq!(
        (after.stage, after.version.as_str(), after.problem),
        (Stage::Ready, "0.9.1 (231)", None)
    );
    assert_eq!(stranger.asked("/stable/updates.json"), 0);
}
