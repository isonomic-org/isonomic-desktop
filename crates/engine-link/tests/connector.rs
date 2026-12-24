// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The link reaches the engine where the SDK says the engine listens for
//! the window: its Unix socket on macOS and Linux, its named pipe on Windows.

use engine_link::LinkConfig;

fn config(root: &std::path::Path) -> LinkConfig {
    LinkConfig::resolve(Some(root.as_os_str().to_owned()), None, None, None, 501).unwrap()
}

#[cfg(unix)]
#[tokio::test]
async fn the_connector_reaches_the_windows_socket() {
    let scratch = tempfile::tempdir().unwrap();
    let config = config(scratch.path());
    std::fs::create_dir_all(config.socket.parent().unwrap()).unwrap();
    let listener = tokio::net::UnixListener::bind(&config.socket).unwrap();
    let connect = (config.engine_connector())();
    let (accepted, connected) = tokio::join!(listener.accept(), connect);
    accepted.expect("the engine side saw no connection");
    connected.expect("the link did not connect");
}

#[cfg(windows)]
#[tokio::test]
async fn the_connector_reaches_the_windows_pipe() {
    use tokio::net::windows::named_pipe::ServerOptions;

    let scratch = tempfile::tempdir().unwrap();
    let config = config(scratch.path());
    let name = isonomic_proto::locate::window_pipe(&config.root);
    let server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)
        .unwrap();
    let connect = (config.engine_connector())();
    let (accepted, connected) = tokio::join!(server.connect(), connect);
    accepted.expect("the engine side saw no connection");
    connected.expect("the link did not connect");
}
