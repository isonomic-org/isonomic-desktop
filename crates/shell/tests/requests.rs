// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Apps' window requests in the real shell, headless, against the SDK's
//! test engine: opening another app's link, a page of Settings, saving a
//! file and opening files. The system's dialogs are the test platform's,
//! answered as a person would. Each test has a tiny app of its own that
//! keeps what the window hands it.

extern crate ui as gpui;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use isonomic_app::{
    register, App, AppContext, Capabilities, Manifest, MemorySettings, OpenFiles, OpenedFile,
    SaveFile, WindowRequest, WindowRequests as _, MAX_OPENED_FILE,
};
use isonomic_client::Live;
use isonomic_proto::manifest::AgentsAccess;
use isonomic_proto::models::DownloadProgress;
use isonomic_testkit::TestEngine;
use shell::apps::{AppHost, AppState};
use shell::requests::ShellRequests;
use shell::Shell;
use tokio::sync::watch;
#[path = "support/going.rs"]
mod going;
use ui::test::TestWindowExt as _;
use ui::{
    div, AnyView, AnyWindowHandle, AppContext as _, Context, Entity, IntoElement,
    ParentElement as _, Render, TestAppContext, Window, WindowOptions,
};

/// What a probe app was handed: links, and files by their ask's tag.
#[derive(Default)]
struct Handed {
    links: Vec<String>,
    files: Vec<(String, Vec<String>)>,
}

macro_rules! probe {
    // A kit gives it a page of its own in Settings.
    ($name:ident, $id:literal, $handed:ident) => {
        probe!($name, $id, $handed, ["files"]);
    };
    ($name:ident, $id:literal, $handed:ident, $kits:expr) => {
        static $handed: Mutex<Handed> = Mutex::new(Handed {
            links: Vec::new(),
            files: Vec::new(),
        });
        struct $name;
        impl App for $name {
            fn manifest() -> Manifest {
                Manifest {
                    id: $id.into(),
                    name: stringify!($name).into(),
                    version: "0.1.0".into(),
                    icon: "dot".into(),
                    capabilities: Capabilities {
                        agents: Some(AgentsAccess {
                            kits: <[&str]>::iter(&$kits).map(|k| k.to_string()).collect(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    schemas: vec![],
                }
            }
            fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
                app.new(|_| $name).into()
            }
            fn open_link(&mut self, url: &str) -> bool {
                $handed.lock().unwrap().links.push(url.into());
                true
            }
            fn files_opened(&mut self, tag: &str, files: Vec<OpenedFile>, _: &mut Context<Self>) {
                let names = files.into_iter().map(|f| f.name).collect();
                $handed.lock().unwrap().files.push((tag.into(), names));
            }
        }
        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(stringify!($name))
            }
        }
    };
}

probe!(Refused, "com.isonomic.test-refused", REFUSED);
probe!(Linked, "com.isonomic.test-linked", LINKED);
probe!(Paged, "com.isonomic.test-paged", PAGED);
probe!(
    Unpaged,
    "com.isonomic.test-unpaged",
    UNPAGED,
    [] as [&str; 0]
);
probe!(Saver, "com.isonomic.test-saver", SAVER);
probe!(Picker, "com.isonomic.test-picker", PICKER);
probe!(Again, "com.isonomic.test-again", AGAIN);

/// No model is ever asked for here.
struct NoModels;

impl shell::install::ModelSource for NoModels {
    fn installed(&self, _: &str) -> BoxFuture<'static, Result<bool, String>> {
        Box::pin(async { Ok(true) })
    }
    fn download(&self, _: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        Box::pin(futures::stream::empty())
    }
    fn cancel_download(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    requests: Arc<ShellRequests>,
    _engine: TestEngine,
    _runtime: tokio::runtime::Runtime,
}

/// A window with the app `R` mounted, Settings offered, and apps'
/// requests served.
fn open<R: App>(cx: &mut TestAppContext) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let client = engine.client_on(runtime.handle());
    let (requests, queued) = shell::requests::requests();
    let host = AppHost::for_fixture(client, Arc::new(MemorySettings::default()))
        .with_requests(requests.clone());
    let (_, live) = watch::channel(Live::default());
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, cx);
                shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                shell.mount(register::<R>(), host, cx);
                shell.serve_requests(queued, Arc::new(NoModels), cx);
                shell
            })
        })
        .expect("open test window")
    });
    Harness {
        window,
        shell,
        requests,
        _engine: engine,
        _runtime: runtime,
    }
}

impl Harness {
    /// Let the requests be served, and draw so those that need the
    /// window are answered.
    fn settle(&self, cx: &mut TestAppContext) {
        for _ in 0..2 {
            cx.run_until_parked();
            cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
        cx.run_until_parked();
    }

    fn tab(&self, cx: &mut TestAppContext, id: &str) -> Entity<shell::apps::AppTab> {
        self.shell.read_with(cx, |s, _| s.app(id).cloned()).unwrap()
    }

    /// Wait until the app `id` is built.
    fn built(&self, cx: &mut TestAppContext, id: &str) {
        let tab = self.tab(cx, id);
        isonomic_app::testing::wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    }

    /// The page Settings shows, with its app for an app's page; `None`
    /// while Settings is not on show.
    fn settings_page(&self, cx: &mut TestAppContext) -> Option<String> {
        self.shell.read_with(cx, |s, cx| {
            s.settings()
                .map(|settings| settings.read(cx).page_key(cx).to_string())
        })
    }

    fn notices(&self, cx: &mut TestAppContext) -> Vec<(String, String)> {
        self.shell.read_with(cx, |s, cx| {
            let notices = s.no_tabs().read(cx).notices();
            notices
                .iter()
                .map(|(t, x)| (t.to_string(), x.clone()))
                .collect()
        })
    }
}

fn link(url: &str) -> WindowRequest {
    WindowRequest::OpenLink { url: url.into() }
}

fn settings(page: &str) -> WindowRequest {
    WindowRequest::OpenSettings { page: page.into() }
}

fn save(name: &str, data: &[u8]) -> WindowRequest {
    WindowRequest::SaveFile(SaveFile {
        name: name.into(),
        content_type: "image/png".into(),
        data: data.to_vec(),
    })
}

fn pick(tag: &str, types: &[&str], multiple: bool) -> WindowRequest {
    WindowRequest::OpenFiles(OpenFiles {
        tag: tag.into(),
        types: types.iter().map(|t| t.to_string()).collect(),
        multiple,
    })
}

/// What the SDK does not allow, and what the window does not have, is
/// refused before anything is queued.
#[ui::test]
fn what_the_sdk_does_not_allow_is_refused(cx: &mut TestAppContext) {
    let h = open::<Refused>(cx);
    let app = "com.isonomic.test-refused";
    for refused in [
        link("https://example.com"),
        link("file:///etc/passwd"),
        link("isonomic://"),
        settings("app/com.isonomic.other"),
        settings("app.com-isonomic-other"),
        settings("no-such-page"),
        save("Big.bin", &vec![0; MAX_OPENED_FILE + 1]),
    ] {
        assert!(!h.requests.request(app, refused.clone()), "{refused:?}");
    }
    h.settle(cx);
    assert!(h.settings_page(cx).is_none());
    assert!(!cx.did_prompt_for_new_path());
    assert!(REFUSED.lock().unwrap().links.is_empty());
}

/// A link goes to the app it names, whose tab opens, as one from global
/// search does. A link no app in the lineup takes is refused.
#[ui::test]
fn a_link_opens_the_tab_of_the_app_it_names(cx: &mut TestAppContext) {
    let h = open::<Linked>(cx);
    let (from, to) = ("com.isonomic.chat", "com.isonomic.test-linked");
    // Granted once, then its tab closed: it opens again with no wait.
    going_to(&h, cx, to);
    going::close(cx, h.window, &h.shell, to);
    assert!(!h.shell.read_with(cx, |s, _| s.open_tabs().contains(&to)));
    assert!(h
        .requests
        .request(from, link("isonomic://test-linked/doc/7")));
    h.settle(cx);
    assert_eq!(
        h.shell.read_with(cx, |s, _| s.selected_app().to_string()),
        to
    );
    let tab = h.tab(cx, to);
    assert!(tab.read_with(cx, |tab, _| matches!(tab.state(), AppState::Open(_))));
    assert_eq!(
        LINKED.lock().unwrap().links,
        ["isonomic://test-linked/doc/7"]
    );

    assert!(!h.requests.request(from, link("isonomic://nobody/x")));
    h.settle(cx);
    assert_eq!(LINKED.lock().unwrap().links.len(), 1);
}

/// A page by its key opens Settings there; `app` is the asking app's own
/// page.
#[ui::test]
fn a_settings_page_opens_by_its_key_and_app_is_the_apps_own(cx: &mut TestAppContext) {
    let h = open::<Paged>(cx);
    let app = "com.isonomic.test-paged";
    assert!(h.requests.request(app, settings("models")));
    h.settle(cx);
    assert_eq!(h.settings_page(cx).as_deref(), Some("models"));

    assert!(h.requests.request(app, WindowRequest::open_own_settings()));
    h.settle(cx);
    assert_eq!(
        h.settings_page(cx).as_deref(),
        Some("app/com.isonomic.test-paged")
    );
}

/// An app with no page of its own is refused `app`; the window's pages
/// still open for it.
#[ui::test]
fn an_app_with_no_page_is_refused_its_own(cx: &mut TestAppContext) {
    let h = open::<Unpaged>(cx);
    let app = "com.isonomic.test-unpaged";
    assert!(!h.requests.request(app, WindowRequest::open_own_settings()));
    h.settle(cx);
    assert!(h.settings_page(cx).is_none());
    assert!(UNPAGED.lock().unwrap().links.is_empty());

    assert!(h.requests.request(app, settings("models")));
    h.settle(cx);
    assert_eq!(h.settings_page(cx).as_deref(), Some("models"));
}

/// The save dialog asks where; the file is written there and the window
/// says so. A cancelled save writes nothing and says nothing.
#[ui::test]
fn a_saved_file_is_written_where_the_person_chose(cx: &mut TestAppContext) {
    let h = open::<Saver>(cx);
    let app = "com.isonomic.test-saver";
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("Poster.png");

    assert!(h.requests.request(app, save("../Poster.png", b"cancelled")));
    h.settle(cx);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    h.settle(cx);
    assert!(!place.exists());
    assert!(h.notices(cx).is_empty());

    assert!(h.requests.request(app, save("Poster.png", b"\x89PNG")));
    h.settle(cx);
    let chosen = place.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    h.settle(cx);
    assert_eq!(std::fs::read(&place).unwrap(), b"\x89PNG");
    let said = format!("Saved to {}.", place.display());
    assert_eq!(h.notices(cx), [("Saver".to_string(), said)]);
}

/// Files a person picks are handed to the app with the ask's tag: only
/// the types it reads, none over the limit, and an empty list when they
/// cancel.
#[ui::test]
fn picked_files_are_handed_to_the_app_with_the_asks_tag(cx: &mut TestAppContext) {
    let h = open::<Picker>(cx);
    let app = "com.isonomic.test-picker";
    going_to(&h, cx, app);
    let folder = tempfile::tempdir().unwrap();
    let paths = files(folder.path());

    assert!(h
        .requests
        .request(app, pick("images", &["image/png"], true)));
    h.settle(cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.files && options.multiple && !options.directories);
        Some(paths)
    });
    h.settle(cx);

    assert!(h.requests.request(app, pick("cancelled", &[], false)));
    h.settle(cx);
    cx.simulate_path_prompt_response(|_| None);
    h.settle(cx);

    assert_eq!(
        PICKER.lock().unwrap().files,
        [
            ("images".to_string(), vec!["a.png".to_string()]),
            ("cancelled".to_string(), vec![]),
        ]
    );
}

/// An app unloaded while the person picks is built again, and then
/// takes the files.
#[ui::test]
fn an_unloaded_app_is_built_again_to_take_its_files(cx: &mut TestAppContext) {
    let h = open::<Again>(cx);
    let app = "com.isonomic.test-again";
    going_to(&h, cx, app);
    let folder = tempfile::tempdir().unwrap();
    let paths = files(folder.path());

    assert!(h.requests.request(app, pick("notes", &[".txt"], false)));
    h.settle(cx);
    let tab = h.tab(cx, app);
    tab.update(cx, |tab, cx| tab.unload(cx));
    assert!(!tab.read_with(cx, |tab, _| tab.is_loaded()));
    // One file, as an ask for one allows: the note.
    cx.simulate_path_prompt_response(move |_| Some(vec![paths[1].clone()]));
    h.settle(cx);
    h.built(cx, app);
    assert_eq!(
        AGAIN.lock().unwrap().files,
        [("notes".to_string(), vec!["b.txt".to_string()])]
    );
}

/// Go to the app's tab and wait until it is built, as a person who uses
/// it has.
fn going_to(h: &Harness, cx: &mut TestAppContext, id: &str) {
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |s, cx| s.open_app(id, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
    h.built(cx, id);
}

/// A picture, a note, and a picture over the limit (sparse, so it takes no
/// room), in `folder`.
fn files(folder: &std::path::Path) -> Vec<PathBuf> {
    let (png, txt, big) = (
        folder.join("a.png"),
        folder.join("b.txt"),
        folder.join("big.png"),
    );
    std::fs::write(&png, b"\x89PNG").unwrap();
    std::fs::write(&txt, b"note").unwrap();
    let file = std::fs::File::create(&big).unwrap();
    file.set_len(MAX_OPENED_FILE as u64 + 1).unwrap();
    vec![png, txt, big]
}

probe!(Denied, "com.isonomic.test-denied", DENIED);

/// A chosen folder is not a file. Refusing it must leave its contents
/// alone and make the failure visible in the window.
#[ui::test]
fn a_refused_destination_leaves_nothing_behind(cx: &mut TestAppContext) {
    let h = open::<Denied>(cx);
    let dir = tempfile::tempdir().unwrap();
    let chosen = dir.path().join("Poster.png");
    std::fs::create_dir(&chosen).unwrap();
    let kept = chosen.join("original");
    std::fs::write(&kept, b"original").unwrap();
    assert!(h
        .requests
        .request("com.isonomic.test-denied", save("Poster.png", b"new")));
    h.settle(cx);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(move |_| Some(chosen));
    h.settle(cx);
    assert_eq!(std::fs::read(kept).unwrap(), b"original");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    let notes = h.notices(cx);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].0, "Denied");
    assert!(notes[0].1.starts_with("Could not save the file"));
}

/// An app cannot choose the folder. After a failed change the save
/// dialog uses the last saved folder until the person chooses Retry.
#[ui::test]
fn app_save_follows_the_restored_and_retried_folder(cx: &mut TestAppContext) {
    use shell::settings::{ids, pages::general};

    let h = open::<Saver>(cx);
    let old = tempfile::tempdir().unwrap();
    let next = tempfile::tempdir().unwrap();
    let app = "com.isonomic.test-saver";
    let opened_in = |cx: &mut TestAppContext, expected: &std::path::Path| {
        assert!(h
            .requests
            .request(app, save("wrong/place/Poster.png", b"cancelled")));
        h.settle(cx);
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|folder| {
            assert_eq!(folder, expected);
            None
        });
        h.settle(cx);
        assert!(h.notices(cx).is_empty());
        assert!(!expected.join("Poster.png").exists());
    };
    h.settle(cx);
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            shell.show_settings_page(general::PAGE, window, cx)
        })
    })
    .unwrap();
    h.settle(cx);
    let view = h
        .shell
        .read_with(cx, |shell, _| shell.settings().cloned())
        .unwrap();
    let model = view.read_with(cx, |view, _| view.model().clone());
    view.update(cx, |view, cx| view.choose_files_folder(cx));
    cx.simulate_path_prompt_response(|_| Some(vec![next.path().to_path_buf()]));
    h.settle(cx);
    model.update(cx, |model, cx| {
        model.write_failed(
            Some(serde_json::json!({ general::FILES_FOLDER: old.path() })),
            "Read-only file system".into(),
            cx,
        );
    });
    h.settle(cx);
    opened_in(cx, old.path());
    cx.update_window(h.window, |_, window, cx| {
        let id = ids::control(general::PAGE, "files-folder");
        window.click(ids::part(&id, "retry"), cx);
    })
    .unwrap();
    h.settle(cx);
    opened_in(cx, next.path());
}
