// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Providers against the SDK's in-memory engine over the real client: add
//! and remove a provider, with the engine's refusal shown as written; test a
//! provider and count what was sent to it; forget a removed provider's test.

extern crate ui as gpui;

use isonomic_proto::connections::ConnectionSecret;
use isonomic_proto::providers::ProviderState;
use isonomic_proto::usage::ModelUsage;
use shell::settings::data::{Loaded, Tested};
use shell::settings::dialogs::add_provider;
use shell::settings::pages::{models, providers};
use shell::settings::Settings;
use ui::TestAppContext;

#[path = "support/settings_engine.rs"]
mod settings_engine;

use settings_engine::open;

#[ui::test]
fn a_provider_is_added_refused_in_the_engines_words_and_removed(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let providers = |cx: &mut TestAppContext| {
        h.view.read_with(cx, |v, _| {
            v.models_data()
                .providers
                .ready()
                .cloned()
                .expect("providers read")
        })
    };
    assert!(providers(cx).is_empty());

    // The dialog asks for a key before sending; a call without one that
    // reaches the engine anyway is refused in the engine's words.
    let blank = add_provider::call("Lab", 0, "https://lab.example/v1", " ");
    assert_eq!(blank.err(), Some("Enter the provider's API key."));
    let mut refused = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
    refused.secret = ConnectionSecret::new("");
    let task = h.view.update(cx, |v, cx| v.add_provider(refused, cx));
    cx.run_until_parked();
    let answer = cx.foreground_executor().block_test(task);
    assert_eq!(answer, Err("A provider needs a key.".to_string()));

    let add = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
    let task = h.view.update(cx, |v, cx| v.add_provider(add, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
    cx.run_until_parked();
    let added = providers(cx);
    assert_eq!(added.len(), 1);
    // The first provider turns "Only this device" off, and the page says so.
    let only_here = |cx: &mut TestAppContext| {
        let read = |v: &Settings, _: &_| v.models_data().only_here.ready().copied();
        h.view.read_with(cx, read)
    };
    assert_eq!(only_here(cx), Some(false));

    h.view
        .update(cx, |v, cx| v.remove_provider(added[0].id.clone(), cx));
    cx.run_until_parked();
    assert!(providers(cx).is_empty());
}

#[ui::test]
fn a_provider_is_tested_and_says_what_was_sent_to_it(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let add = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
    let task = h.view.update(cx, |v, cx| v.add_provider(add, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
    let id = h.view.read_with(cx, |v, _| {
        v.models_data().providers.ready().expect("providers read")[0]
            .id
            .clone()
    });

    // What was sent to its models, every app's together; not another's.
    for (app, model, input) in [(None, "chat", 1_200), (Some("chat"), "chat", 34)] {
        h.engine.models().add_usage(ModelUsage {
            app: app.map(str::to_string),
            model: format!("{id}/{model}"),
            replies: 1,
            input_tokens: input,
            ..ModelUsage::default()
        });
    }
    h.engine.models().add_usage(ModelUsage {
        model: "elsewhere/chat".into(),
        input_tokens: 99,
        ..ModelUsage::default()
    });
    h.view.update(cx, |v, cx| v.load_models(cx));
    cx.run_until_parked();
    let sent = h.view.read_with(cx, |v, _| v.models_data().sent(&id));
    assert_eq!(sent, Loaded::Ready(1_234));
    assert_eq!(providers::sent_words(1_234), "Sent: 1,234 tokens");
    assert_eq!(providers::sent_words(1), "Sent: 1 token");

    // A test that passes, then one the provider fails, in its words: the
    // row shows the provider as the try left it.
    let test = |cx: &mut TestAppContext| {
        h.view.update(cx, |v, cx| v.test_provider(id.clone(), cx));
        let running = h
            .view
            .read_with(cx, |v, _| v.models_data().testing.contains(&id));
        assert!(running, "the row waits for the answer");
        cx.run_until_parked();
        h.view.read_with(cx, |v, _| {
            let data = v.models_data();
            assert!(data.testing.is_empty());
            let state = data.providers.ready().expect("providers read")[0].state;
            (data.tested[&id].clone(), state)
        })
    };
    assert_eq!(test(cx), (Tested::Passed, ProviderState::Ready));
    h.engine.models().fail_provider(&id, "The key was refused.");
    let failed = Tested::Failed("The key was refused.".into());
    assert_eq!(test(cx), (failed, ProviderState::Failed));
    h.engine.models().recover_provider(&id);
    assert_eq!(test(cx), (Tested::Passed, ProviderState::Ready));

    // A provider the engine does not have is refused in its words.
    h.view
        .update(cx, |v, cx| v.test_provider("gone".into(), cx));
    cx.run_until_parked();
    let gone = h
        .view
        .read_with(cx, |v, _| v.models_data().tested["gone"].clone());
    assert!(matches!(gone, Tested::Failed(why) if !why.is_empty()));
}

/// A removed provider takes how its test went along: one added again is
/// untested. What was sent is the engine's own total and stays.
#[ui::test]
fn a_removed_provider_is_forgotten(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let add = |cx: &mut TestAppContext| {
        let add = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
        let task = h.view.update(cx, |v, cx| v.add_provider(add, cx));
        cx.run_until_parked();
        assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
        h.view.read_with(cx, |v, _| {
            v.models_data().providers.ready().expect("providers read")[0]
                .id
                .clone()
        })
    };
    let id = add(cx);
    h.engine.models().add_usage(ModelUsage {
        model: format!("{id}/chat"),
        replies: 1,
        input_tokens: 500,
        ..ModelUsage::default()
    });
    h.engine.models().add_usage(ModelUsage {
        model: "elsewhere/chat".into(),
        input_tokens: 99,
        ..ModelUsage::default()
    });
    h.view.update(cx, |v, cx| v.load_models(cx));
    h.view.update(cx, |v, cx| v.test_provider(id.clone(), cx));
    cx.run_until_parked();
    let known = h.view.read_with(cx, |v, _| {
        let data = v.models_data();
        (data.tested.get(&id).cloned(), data.sent(&id))
    });
    assert_eq!(known, (Some(Tested::Passed), Loaded::Ready(500)));

    h.view.update(cx, |v, cx| v.remove_provider(id.clone(), cx));
    cx.run_until_parked();
    let tested = |cx: &mut TestAppContext, id: &str| {
        h.view
            .read_with(cx, |v, _| v.models_data().tested.get(id).cloned())
    };
    assert_eq!(tested(cx, &id), None);
    // Another provider's usage stays.
    let elsewhere = h
        .view
        .read_with(cx, |v, _| v.models_data().sent("elsewhere"));
    assert_eq!(elsewhere, Loaded::Ready(99));

    let again = add(cx);
    assert_eq!(tested(cx, &again), None);
}
