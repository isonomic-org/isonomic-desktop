// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Isonomic Desktop: the window. Finds or starts the engine, opens the
//! shell, and owns the menu bar icon. Closing the window hides it; Quit
//! stops the engine in order, then the window.

extern crate ui as gpui;

mod automation;
mod commands;
mod data_view;
mod engine_notices;
#[cfg(test)]
mod keys_tests;
mod one_copy;
mod parts;
mod problems;
mod self_check;
mod setup;
#[cfg(all(unix, feature = "test-sign-in"))]
mod test_version;
mod updates;
mod window_settings;
mod window_size;

use std::sync::Arc;

use engine_link::settings::FileSettings;
use engine_link::{EngineLink, LinkConfig};
use futures::StreamExt as _;
use isonomic_app::SettingsStore;
use parts::{app_crates, first_party, notices, report_sender, AtLogin, CapsuleSettings, Starts};
use setup::FirstRunSetup;
use shell::apps::{lineup, AppHost, LINEUP};
use shell::finder::SettingsSearch;
use shell::menubar::LoginToggle;
use shell::onboarding::backend::Backend;
use shell::onboarding::engine::EngineBackend;
use shell::tabs::SettingsTabs;
use shell::{lifecycle, menubar, Shell};
use ui::AppContext as _;

ui::actions!(
    isonomic,
    [
        Quit,
        Hide,
        Acknowledgements,
        OpenSettings,
        NextTab,
        PreviousTab,
        CloseTab,
        Find,
        KeyboardShortcuts,
        GetModel,
        NewChat,
        UseLight,
        UseDark,
        MatchSystem,
        ForgetRecent,
        ForgetHabits
    ]
);

fn main() {
    #[cfg(all(unix, feature = "test-sign-in"))]
    {
        test_version::use_own_capsule();
        test_version::use_hosted_sign_in();
    }
    let config = LinkConfig::from_environment().unwrap_or_else(|error| {
        eprintln!("[isonomic-desktop] fatal: {error}");
        std::process::exit(1);
    });
    // Before the link and the event loop: a missing Capsule is created, so
    // the engine starts in it and first run knows it is new.
    let capsule = config.capsule();
    let launch_links: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| arg.starts_with("isonomic://"))
        .collect();
    let state = capsule.prepare().unwrap_or_else(|error| {
        eprintln!("[isonomic-desktop] fatal: cannot create the Capsule: {error}");
        std::process::exit(1);
    });
    // Before anything else starts: a second copy hands over to the first.
    let held = one_copy::claim(&config.root, config.user_id, &launch_links);
    // Before the link and before the event loop: a missing engine is then
    // started through the agent, and nothing here blocks a frame.
    // A self-check runs in a scratch Capsule: it must never install or
    // change the person's own login agent, so it runs without one.
    let check = self_check::mode();
    // Problem reports: the window log, the panic hook, the hang watchdog
    // and the crash-loop guard, before anything else can fail.
    let problems = problems::start(&config.root, app_crates(), check.is_some());
    let (report_context, beat, safe) = (
        Arc::clone(&problems.context),
        problems.beat.clone(),
        problems.safe,
    );
    let guard = Arc::new(problems.guard);
    // Opened from the disk image or Downloads without being moved: macOS
    // runs it from a path that changes every launch, so no login agent may
    // point at it, and the person is asked to move it. Nor may one point at
    // an app a test drives, or be taken away by it.
    let translocated = std::env::current_exe()
        .map(|exe| engine_link::translocated(&exe))
        .unwrap_or(false);
    let agent = if check.is_some() || translocated || automation::asked() {
        None
    } else {
        config.login_agent().map(Arc::new)
    };
    if let Some(agent) = &agent {
        match agent.sync() {
            Ok(change) => reports::log::line(&format!("start at login: {change:?}")),
            Err(error) => reports::log::line(&format!("start at login not set up: {error}")),
        }
    }
    // Read before the event loop; later writes run on their own thread.
    let settings = FileSettings::open(&config.root).unwrap_or_else(|error| {
        eprintln!("[isonomic-desktop] fatal: cannot read app settings: {error}");
        std::process::exit(1);
    });
    let save_failures = settings.failures(shell::settings::APP, shell::settings::KEY);
    let file_settings = Arc::new(CapsuleSettings(settings));
    let settings: Arc<dyn SettingsStore> = file_settings.clone();
    // The window's own settings: Quit waits for them.
    let saves = window_settings::Saves::default();
    // A self-check clicks through the window; no notice may cover it.
    let notices_root = config.root.clone();
    let size_root = config.root.clone();
    let remembered = window_size::load(&config.root);
    let kept = check
        .is_none()
        .then(|| Arc::new(reports::kept::Kept::in_capsule(&config.root)));
    let link = EngineLink::start(config, agent.clone()).unwrap_or_else(|error| {
        eprintln!("[isonomic-desktop] fatal: {error}");
        std::process::exit(1);
    });
    // The link owns the connection: it lives for the whole process.
    let link: &'static EngineLink = Box::leak(Box::new(link));

    // Isonomic UI's icons are embedded in its asset source, which the app
    // registers: without it every icon draws nothing.
    let app = ui::application().with_assets(ui::assets::AllAssets);
    // Dock icon clicked while the window is hidden.
    app.on_reopen(lifecycle::show);
    // Deep links (isonomic://...) arrive outside the app's context; they
    // are queued here and handed to the shell once its window is open.
    let (links, mut opened_links) = futures::channel::mpsc::unbounded::<String>();
    if check.is_none() {
        for url in &launch_links {
            let _ = links.unbounded_send(url.clone());
        }
    }
    if let Some(held) = held {
        held.serve(links.clone());
    }
    app.on_open_urls(move |urls| {
        for url in urls {
            let _ = links.unbounded_send(url);
        }
    });
    app.run(move |cx| {
        ui::init(cx);
        #[cfg(all(unix, feature = "test-sign-in"))]
        test_version::serve(&size_root, cx);
        let client = link.client().clone();

        // Also when the system ends the app: the Dock's Quit, logging out.
        lifecycle::stop_engine_at_exit(client.clone(), Arc::new(Starts(link)), cx);

        commands::bind_keys(cx);
        let quit_client = client.clone();
        let quit_guard = Arc::clone(&guard);
        let quit_settings = Arc::clone(&settings);
        let quit_window = window_settings::QuitWindow::default();
        let asks_in = quit_window.clone();
        // Every quit waits briefly for the last changes to settings.
        let (quit_saves, quit_file) = (saves.clone(), Arc::clone(&file_settings));
        lifecycle::before_quit(
            move |cx| window_settings::saved_in(&quit_saves, &quit_file, cx),
            cx,
        );
        let quit = move |cx: &mut ui::App| {
            // A clean quit is a good launch.
            quit_guard.survived();
            lifecycle::quit(quit_client.clone(), cx)
        };
        #[cfg(all(unix, feature = "test-sign-in"))]
        test_version::serve_start_over(&size_root, &quit_window, quit.clone(), cx);
        cx.on_action(move |_: &Quit, cx| {
            window_settings::quit(quit_settings.as_ref(), &quit_window, quit.clone(), cx)
        });
        parts::keep_time(beat, Arc::clone(&guard), cx);
        cx.on_action(|_: &Hide, cx| lifecycle::hide(cx));
        commands::set_menus(cx);

        // A new person meets the onboarding window first; the app's window
        // opens when they start. A self-check drives the app's window by
        // its ids, so it goes straight there.
        let onboard = check.is_none() && !state.set_up;
        // Onboarding works over the engine, the Capsule's settings and
        // the login agent.
        let onboarding = onboard.then(|| {
            let login = agent
                .clone()
                .map(|agent| Arc::new(AtLogin(agent)) as Arc<dyn LoginToggle>);
            let (settings, done) = (Arc::clone(&settings), capsule.clone());
            let set_up = Arc::new(move || drop(done.mark_set_up()));
            Arc::new(EngineBackend::new(client.clone(), settings, login).marking_set_up(set_up))
                as Arc<dyn Backend>
        });
        let open_app = move |cx: &mut ui::App| {
            let options = lifecycle::window_options(cx, remembered);
            let live = client.live();
            // Settings live in the Capsule until the engine stores them.
            // Apps' window requests (installing a model) queue here until the
            // shell exists to serve them.
            let (requests, queued) = shell::requests::requests();
            let host = if check.is_some() && self_check::scratch_build() {
                AppHost::for_fixture
            } else {
                AppHost::new
            };
            let host = host(client.clone(), Arc::clone(&settings)).with_requests(requests);
            let request_client = client.clone();
            let host_client = client.clone();
            let profile_client = client.clone();
            let data_client = client.clone();
            let search_client = client.clone();
            let (window, shell) = ui::open_window(options, cx, |window, cx| {
                lifecycle::hide_on_close(window, cx);
                cx.new(|cx| {
                    // The size the person leaves the window at is the next one.
                    let sizes = window_size::Keeper::start(&size_root);
                    cx.observe_window_bounds(window, move |_, window, _| {
                        sizes.keep(window.bounds().size)
                    })
                    .detach();
                    let mut shell = Shell::new(live, cx);
                    // Edits in the Data tab are kept in the engine.
                    shell.keep_data_in(Arc::new(shell::data_store::EngineTables::new(data_client)));
                    window_settings::offer(
                        &mut shell,
                        &settings,
                        request_client.clone(),
                        agent.clone(),
                        kept.clone(),
                        window,
                        cx,
                    );
                    // Capsule & storage shows and measures it.
                    shell.offer_settings_capsule(size_root.clone());
                    let file = Arc::clone(&file_settings);
                    window_settings::watch_saves(&mut shell, save_failures, file, &saves, cx);
                    window_settings::on_close(Arc::clone(&settings), window, cx);
                    shell.serve_requests(queued, Arc::new(request_client), cx);
                    let problems = link.problems();
                    shell
                        .no_tabs()
                        .update(cx, |no_tabs, cx| no_tabs.follow_problems(problems, cx));
                    if translocated {
                        shell.no_tabs().update(cx, |no_tabs, cx| {
                            no_tabs.add_notice(
                                "Move Isonomic to Applications",
                                "Move Isonomic to the Applications folder and open it from there. \
                             Until then it can't start at login."
                                    .into(),
                                cx,
                            )
                        });
                    }
                    if safe {
                        // The crash-loop guard: no app this time, and the window says why.
                        shell.no_tabs().update(cx, |no_tabs, cx| {
                            let notice = problems::SAFE_NOTICE.into();
                            no_tabs.add_notice(problems::SAFE_TITLE, notice, cx)
                        });
                    } else {
                        shell.mount_lineup(lineup(&LINEUP, first_party()), &host, cx);
                        shell.load_at_start(&more_apps::at_start(), window, cx);
                        let kept_tabs = Arc::new(SettingsTabs(Arc::clone(&settings)));
                        shell.keep_tabs_in(kept_tabs, window, cx);
                    }
                    shell.find_sessions(search_client.agents(), commands::session_link);
                    shell.keep_search_in(Arc::new(SettingsSearch(Arc::clone(&settings))));
                    if let Some(kept) = kept.clone() {
                        shell.watch_reports(kept, cx);
                        if let Some(reports) = shell.reports() {
                            let writer = Arc::clone(&report_context);
                            reports.update(cx, |r, _| r.write_with(writer));
                            // Send is offered only when the build has a destination.
                            if let Some(sender) = report_sender() {
                                let host = sender.destination().host().to_string();
                                reports.update(cx, |r, cx| r.send_with(Arc::new(sender), host, cx));
                            }
                        }
                        shell.review_on_status(profile_client.live(), cx);
                        let id_client = profile_client.clone();
                        shell.report_identity(
                            Box::pin(async move {
                                let mut live = id_client.live();
                                let _ = live.wait_for(|live| live.connected).await;
                                shell::first_run::identity_from(&id_client).await
                            }),
                            cx,
                        );
                    }
                    shell.send_notices(profile_client.live(), window, cx);
                    if check.is_none() && !translocated {
                        updates::start(&size_root, link.client().clone(), guard.clone(), cx);
                    }
                    let tab_context = Arc::clone(&report_context);
                    shell.on_tab_change(move |id| {
                        if let Ok(mut tab) = tab_context.tab.lock() {
                            *tab = Some(id.to_string());
                        }
                    });
                    // The hardware profile caps how many apps stay loaded.
                    let profile_client = profile_client.clone();
                    let profile_context = Arc::clone(&report_context);
                    shell.follow_profile(
                        Box::pin(async move {
                            // Ask once the engine is connected.
                            let mut live = profile_client.live();
                            let _ = live.wait_for(|live| live.connected).await;
                            let profile = profile_client.profile().await;
                            if let Ok(p) = &profile {
                                problems::profile_known(
                                    &profile_context,
                                    &p.profile,
                                    p.total_memory_bytes,
                                );
                            }
                            profile.map(|p| p.profile).map_err(|e| e.to_string())
                        }),
                        cx,
                    );
                    if onboard {
                        // Onboarding was the setup: no first run after it.
                        cx.background_spawn(async move {
                            let _ = capsule.mark_set_up();
                        })
                        .detach();
                    } else if !state.set_up {
                        let setup = FirstRunSetup {
                            client: host_client,
                            capsule,
                        };
                        shell.start_first_run(Arc::new(setup), state.created, cx);
                    }
                    shell
                })
            })
            .expect("failed to open the window");
            automation::start(window, cx);
            // Keyboard focus starts on the tab on screen (or first run).
            let _ = window.update(cx, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.focus_start(window, cx))
            });
            // "Show developer tabs" (Advanced) opens both with their samples
            // where their environment variables name nothing.
            let developer = window_settings::developer_tabs(settings.as_ref());
            parts::preview_from_env(window, shell.clone(), developer, cx);
            data_view::from_env(window, shell.clone(), developer, cx);
            // After onboarding comes Chat, once its engine is connected.
            if onboard {
                let (chat, mut live) = (shell.clone(), client.live());
                cx.spawn(async move |cx| {
                    let _ = live.wait_for(|live| live.connected).await;
                    let _ = cx.update_window(window, |_, window, cx| {
                        chat.update(cx, |shell, cx| {
                            shell.open_link("isonomic://chat/new", window, cx);
                        })
                    });
                })
                .detach();
            }
            cx.on_action(move |_: &Acknowledgements, cx| {
                lifecycle::show(cx);
                cx.spawn(async move |cx| {
                    let notices = cx.background_spawn(async { notices() }).await;
                    let _ = cx.update_window(window, |_, window, cx| {
                        shell::acknowledgements::open(notices, window, cx)
                    });
                })
                .detach();
            });
            commands::on_shell_keys(window, &shell, cx);
            shell.update(cx, |shell, _| commands::offer(shell));
            // What the engine said at start that the person should see.
            let notice_shell = shell.clone();
            let notice_client = client.clone();
            cx.spawn(async move |cx| {
                let mut live = notice_client.live();
                let _ = live.wait_for(|live| live.connected).await;
                let found = cx
                    .background_spawn(async move { engine_notices::unseen(&notices_root) })
                    .await;
                if let Some(message) = found {
                    notice_shell.update(cx, |shell, cx| {
                        shell.no_tabs().update(cx, |no_tabs, cx| {
                            no_tabs.add_notice(engine_notices::SET_ASIDE_TITLE, message, cx)
                        })
                    });
                }
            })
            .detach();
            let link_shell = shell.clone();
            cx.spawn(async move |cx| {
                while let Some(url) = opened_links.next().await {
                    let _ = cx.update_window(window, |_, window, cx| {
                        lifecycle::show(cx);
                        if url == one_copy::SHOW {
                            return;
                        }
                        let handled =
                            link_shell.update(cx, |shell, cx| shell.open_link(&url, window, cx));
                        if !handled {
                            let name = shell::apps::link_label(&url);
                            reports::log::line(&format!("no app opens a link to {name}"));
                        }
                    });
                }
            })
            .detach();

            if let Some(mode) = check {
                self_check::start(mode, window, shell, client, launch_links, cx);
                return;
            }
            *asks_in.borrow_mut() = Some(window);
            if window_settings::menu_bar(settings.as_ref()) {
                let login = agent.map(|agent| Arc::new(AtLogin(agent)) as Arc<dyn LoginToggle>);
                menubar::install(client, link.client().live(), login, cx);
            }
        };
        match onboarding {
            Some(backend) => {
                shell::onboarding::open(cx, backend, open_app);
                if let Some(first) = cx.windows().first() {
                    automation::start(*first, cx);
                }
            }
            None => open_app(cx),
        }
    });
}
