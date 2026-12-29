// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Onboarding over a backend that can refuse: a refusal is said under the
//! step's buttons and the step can be tried again; and "Finish setup" hands over what was chosen and fetches the
//! models switched on.

extern crate ui as gpui;

use std::sync::Arc;

use shell::onboarding::backend::{Memory, Sample, SAMPLE_ID, SIGN_IN_PAGE};
use shell::onboarding::{self, Onboarding};
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, ElementId, Entity, TestAppContext};

const REFUSED: &str = "The key store did not let Isonomic save your ID. Unlock it and try again.";

struct Run {
    window: AnyWindowHandle,
    view: Entity<Onboarding>,
    sample: Arc<Sample>,
}

impl Run {
    fn open(cx: &mut TestAppContext) -> Run {
        let sample = Arc::new(Sample::default().with_login(false));
        let backend = Arc::clone(&sample);
        let (window, view) = cx.update(|cx| {
            ui::init(cx);
            let options = onboarding::window_options(cx);
            ui::open_window(options, cx, |_, cx| {
                cx.new(|cx| Onboarding::over(backend, cx))
            })
            .expect("open test window")
        });
        Run {
            window,
            view,
            sample,
        }
    }

    fn click(&self, cx: &mut TestAppContext, id: impl Into<ElementId>) {
        let id = id.into();
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn shown(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|element| element.visible())
        })
        .unwrap()
    }

    fn skip(&self, cx: &mut TestAppContext) {
        self.view.update(cx, |view, cx| view.skip_flow(cx));
        cx.run_until_parked();
    }

    /// To "Sign in to Isonomic".
    fn to_sign_in(&self, cx: &mut TestAppContext) {
        self.view.update(cx, |view, cx| view.skip(cx));
        self.click(cx, "onboarding-new-account");
        self.view.update(cx, |view, cx| view.skip_terms(cx));
        self.click(cx, "onboarding-accept");
        self.view.update(cx, |view, cx| view.skip_signing(cx));
        self.view.update(cx, |view, cx| view.skip_sign_in(cx));
        cx.run_until_parked();
    }

    /// From there, staying local, to "Choose your AI models".
    fn to_models(&self, cx: &mut TestAppContext) {
        self.click(cx, "onboarding-local");
        self.skip(cx);
        self.click(cx, "onboarding-next");
        self.skip(cx);
    }
}

#[ui::test]
fn accepting_keeps_the_terms_and_staying_local_makes_the_id(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.to_sign_in(cx);
    assert!(run.sample.calls().contains(&"accept_terms".to_owned()));
    assert_eq!(run.view.read_with(cx, |view, _| view.id()), None);
    run.click(cx, "onboarding-local");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
    assert_eq!(
        run.view.read_with(cx, |view, _| view.id()).as_deref(),
        Some(SAMPLE_ID)
    );
}

#[ui::test]
fn a_refused_id_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.to_sign_in(cx);
    run.sample.refuse("create_account", REFUSED);
    run.click(cx, "onboarding-local");
    // The screen stays, with what the engine said.
    assert!(run.shown(cx, "onboarding-sign-in"));
    assert_eq!(
        run.view.read_with(cx, |view, _| view.trouble()).as_deref(),
        Some(REFUSED)
    );
    run.skip(cx);
    assert!(!run.shown(cx, "onboarding-created"));

    run.sample.recover();
    run.click(cx, "onboarding-local");
    assert_eq!(run.view.read_with(cx, |view, _| view.trouble()), None);
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
}

#[ui::test]
fn finishing_keeps_the_choices_and_fetches_the_models_switched_on(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.to_sign_in(cx);
    run.to_models(cx);
    // The design's sample has its first and sixth models on: the second
    // is switched on too.
    run.click(cx, ("onboarding-switch", 16 + 1usize));
    run.click(cx, "onboarding-next");
    run.skip(cx);
    // Nothing is connected until asked for: the second connector signs
    // in through the browser.
    run.click(cx, ("onboarding-connect", 1usize));
    run.click(cx, "onboarding-next");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-finish"));
    run.click(cx, ("onboarding-switch", 48usize));
    run.click(cx, "onboarding-next");
    cx.run_until_parked();

    let choices = run.sample.choices().expect("the choices are kept");
    assert!(choices.start_at_login, "switched on in the last step");
    assert_eq!(
        choices.models,
        ["qwen3.5-4b", "mistral-small-4", "qwen3.5-0.8b"]
    );
    assert_eq!(choices.integrations, ["linear"]);
    let calls = run.sample.calls();
    for model in &choices.models {
        assert!(calls.contains(&format!("download {model}")), "{model}");
    }
    // Every model switched on is fetched, and the connector is added and
    // its sign-in page opened.
    assert!(calls.contains(&"connect linear".to_owned()));
    assert!(calls.contains(&"sign in sample-1".to_owned()));
    assert_eq!(cx.opened_url(), Some(format!("{SIGN_IN_PAGE}sample-1")));
}

#[ui::test]
fn a_token_connector_asks_for_its_token_first_and_never_signs_in(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.to_sign_in(cx);
    run.to_models(cx);
    run.click(cx, "onboarding-next");
    run.skip(cx);
    // The first connector takes a pasted token: "Connect" shows its field.
    run.click(cx, ("onboarding-connect", 0usize));
    assert!(run
        .view
        .read_with(cx, |view, _| view.choices().integrations.is_empty()));
    cx.update_window(run.window, |_, window, cx| {
        run.view
            .update(cx, |view, cx| view.type_for(0, "token-7f3a", window, cx))
    })
    .unwrap();
    assert_eq!(
        run.view
            .read_with(cx, |view, _| view.choices().integrations),
        ["github"]
    );
    run.click(cx, "onboarding-next");
    run.skip(cx);
    run.click(cx, "onboarding-next");
    cx.run_until_parked();
    let calls = run.sample.calls();
    assert!(calls.contains(&"connect github".to_owned()));
    assert!(!calls.iter().any(|call| call.starts_with("sign in")));
    assert!(!calls.iter().any(|call| call.contains("token-7f3a")));
    let kept = run.sample.choices().expect("the choices are kept");
    assert!(!format!("{kept:?}").contains("token-7f3a"));
}

#[ui::test]
fn a_mac_short_of_memory_fetches_no_model(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.sample.with_memory(Memory::Short {
        has: 8 << 30,
        needs: 16 << 30,
    });
    run.to_sign_in(cx);
    run.to_models(cx);
    assert!(run.shown(cx, "onboarding-models"));
    // No switch is on, and none can be put on.
    run.click(cx, ("onboarding-switch", 16usize));
    assert!(run
        .view
        .read_with(cx, |view, _| view.choices().models.is_empty()));
    for _ in 0..3 {
        run.click(cx, "onboarding-next");
        run.skip(cx);
    }
    cx.run_until_parked();
    assert!(!run
        .sample
        .calls()
        .iter()
        .any(|call| call.starts_with("download")));
}

/// A later model that fails is said too, and setup still ends.
#[ui::test]
fn a_later_model_that_fails_is_said(cx: &mut TestAppContext) {
    let says = failed_download(cx, "The file did not match its checksum.");
    assert!(
        says.ends_with("wasn\u{2019}t downloaded: The file did not match its checksum."),
        "{says}"
    );
}

#[ui::test]
fn offline_setup_explains_how_to_retry_without_a_url(cx: &mut TestAppContext) {
    let says = failed_download(
        cx,
        "error sending request for url (https://x.example/m.gguf)",
    );
    assert!(
        says.contains("Check the connection and try again."),
        "{says}"
    );
    assert!(!says.contains("https://"), "{says}");
}

fn failed_download(cx: &mut TestAppContext, reason: &'static str) -> String {
    let run = Run::open(cx);
    run.to_sign_in(cx);
    run.to_models(cx);
    run.sample.refuse("download qwen3.5-0.8b", reason);
    run.click(cx, "onboarding-next");
    run.skip(cx);
    run.click(cx, "onboarding-next");
    run.skip(cx);
    run.click(cx, "onboarding-next");
    cx.run_until_parked();
    let says = run.view.read_with(cx, |view, _| view.setting_up_says());
    says.expect("setup says something")
}
