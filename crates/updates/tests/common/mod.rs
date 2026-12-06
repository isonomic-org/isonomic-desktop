// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the updater's tests share: a server on this machine's loopback
//! that publishes a feed and its downloads, a release archive made the way
//! the release build makes one, and an installed copy to update.

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use updates::feed::{Machine, Version};
use updates::install::{Install, Os};
use updates::{verify, Config, Updater};

/// What the server answers for a path.
#[derive(Clone)]
pub enum Route {
    Body(Vec<u8>),
    RedirectTo(String),
}

/// A server that answers GETs from its routes, and notes each path asked.
pub struct Site {
    pub base: String,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    asked: Arc<Mutex<Vec<String>>>,
    /// The signing key of whoever publishes here.
    pub signing_key: String,
}

impl Site {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes: Arc<Mutex<HashMap<String, Route>>> = Arc::default();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let (served, seen) = (Arc::clone(&routes), Arc::clone(&asked));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                if reader.read_line(&mut request).is_err() {
                    continue;
                }
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok() && !line.trim_end().is_empty() {
                    line.clear();
                }
                let path = request.split(' ').nth(1).unwrap_or("").to_string();
                seen.lock().unwrap().push(path.clone());
                let route = served.lock().unwrap().get(&path).cloned();
                let mut stream = stream;
                let _ = match route {
                    Some(Route::Body(body)) => write!(
                        stream,
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    )
                    .and_then(|()| stream.write_all(&body)),
                    Some(Route::RedirectTo(to)) => write!(
                        stream,
                        "HTTP/1.1 302 Found\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    ),
                    None => write!(
                        stream,
                        "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    ),
                };
            }
        });
        Self {
            base,
            routes,
            asked,
            signing_key: verify::new_signing_key().unwrap(),
        }
    }

    pub fn feed_url(&self) -> String {
        format!("{}/stable/updates.json", self.base)
    }

    pub fn serve(&self, path: &str, route: Route) {
        self.routes.lock().unwrap().insert(path.into(), route);
    }

    /// Publish a signed feed of `entries`.
    pub fn publish(&self, entries: Vec<Value>) {
        let feed = updates::feed::document(entries);
        let signature = verify::sign(&self.signing_key, feed.as_bytes()).unwrap();
        self.serve("/stable/updates.json", Route::Body(feed.into_bytes()));
        self.serve(
            "/stable/updates.json.sig",
            Route::Body(signature.into_bytes()),
        );
    }

    /// Publish `package` beside the feed and list it.
    pub fn release(&self, package: &Package) {
        let bytes = std::fs::read(&package.archive).unwrap();
        self.serve(&format!("/stable/{}", package.file), Route::Body(bytes));
        self.publish(vec![package.manifest.clone()]);
    }

    /// How many times `path` was asked for.
    pub fn asked(&self, path: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|p| *p == path)
            .count()
    }

    /// The updater of a window that runs `current` from `install`.
    pub fn updater(
        &self,
        install: &Install,
        current: (&str, &str),
        capsule: &Path,
    ) -> Arc<Updater> {
        let key = verify::public_key_of(&self.signing_key).unwrap();
        Updater::new(
            Config::new(self.feed_url(), &key).unwrap(),
            Arc::new(updates::fetch::Http),
            install.clone(),
            Version::parse(current.0, current.1).unwrap(),
            linux(),
            &capsule.join("updates"),
        )
    }
}

pub fn linux() -> Machine {
    Machine {
        os: "linux".into(),
        arch: "x86_64".into(),
        system: None,
    }
}

fn program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The files of a Linux release folder for `label`, in `folder`. The
/// "window" writes its label to `opened` beside itself when it is run.
fn release_folder(folder: &Path, label: &str) {
    std::fs::create_dir_all(folder.join("sidecars/database/bin")).unwrap();
    let window = format!("#!/bin/sh\necho '{label}' > \"$(dirname \"$0\")/opened\"\n");
    program(&folder.join("isonomic-desktop"), &window);
    program(
        &folder.join("isonomic-capsule"),
        &format!("#!/bin/sh\n# engine {label}\n"),
    );
    program(
        &folder.join("sidecars/database/bin/server"),
        &format!("#!/bin/sh\n# {label}\n"),
    );
    std::fs::write(folder.join("LICENSE"), "GPL-3.0-or-later\n").unwrap();
}

/// A release download and its manifest.
pub struct Package {
    pub archive: PathBuf,
    pub file: String,
    pub manifest: Value,
}

/// Build the download for `version` and `build` in `dir`, as the release
/// build does: one folder in a `.tar.gz`, and a manifest of its size and
/// SHA-256.
pub fn package(dir: &Path, version: &str, build: &str) -> Package {
    let stem = format!("Isonomic-{version}-{build}-linux-x86_64");
    let stage = dir.join("stage");
    release_folder(&stage.join(&stem), &format!("{version} ({build})"));
    let file = format!("{stem}.tar.gz");
    let archive = dir.join(&file);
    let made = Command::new("tar")
        .arg("-C")
        .arg(&stage)
        .arg("-czf")
        .arg(&archive)
        .arg(&stem)
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::remove_dir_all(&stage).unwrap();
    let manifest = json!({
        "name": "Isonomic",
        "version": version,
        "build": build,
        "file": file,
        "size_bytes": std::fs::metadata(&archive).unwrap().len(),
        "sha256": verify::sha256_file(&archive).unwrap(),
        "os": "linux",
        "architectures": ["x86_64"],
        "engine": true,
        "signed": "none",
    });
    Package {
        archive,
        file,
        manifest,
    }
}

/// An installed copy of `label` in `dir/Isonomic`, with a file of the
/// person's own beside the programs.
pub fn installed(dir: &Path, label: &str) -> Install {
    let folder = dir.join("Isonomic");
    release_folder(&folder, label);
    std::fs::write(folder.join("my-notes.txt"), "mine\n").unwrap();
    Install::find(Os::Linux, &folder.join("isonomic-desktop")).unwrap()
}

/// What the installed window program says it is.
pub fn installed_label(install: &Install) -> String {
    let text = std::fs::read_to_string(install.launch_path()).unwrap();
    let from = text.find("echo '").unwrap() + 6;
    text[from..].split('\'').next().unwrap().to_string()
}
