// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Recover your account" over a backend that can refuse: "Recover" waits
//! for a kit file and exactly 24 words; a refusal is said and changes
//! nothing; a restored ID goes on to the terms as a new account does.

extern crate ui as gpui;

use std::sync::Arc;

use shell::onboarding::backend::Sample;
use shell::onboarding::recover::{Recover, Step, NO_NEW_KIT, SPENDS};
use shell::onboarding::{self, Onboarding};
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};

const REFUSED: &str = "These words don\u{2019}t open this recovery kit.";

struct Run {
    window: AnyWindowHandle,
    view: Entity<Onboarding>,
    sample: Arc<Sample>,
    folder: tempfile::TempDir,
}

impl Run {
    /// Onboarding settled, with "Recover your account" open.
    fn open(cx: &mut TestAppContext) -> Run {
        let sample = Arc::new(Sample::default());
        let backend = Arc::clone(&sample);
        let (window, view) = cx.update(|cx| {
            ui::init(cx);
            let options = onboarding::window_options(cx);
            ui::open_window(options, cx, |_, cx| {
                cx.new(|cx| Onboarding::over(backend, cx))
            })
            .expect("open test window")
        });
        let run = Run {
            window,
            view,
            sample,
            folder: tempfile::tempdir().unwrap(),
        };
        run.view.update(cx, |view, cx| view.skip(cx));
        run.click(cx, "onboarding-recover");
        assert!(run.shown(cx, "recover"));
        run
    }

    fn card(&self, cx: &mut TestAppContext) -> Entity<Recover> {
        self.view
            .read_with(cx, |view, _| view.recovering().cloned())
            .expect("the card is open")
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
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

    /// A kit file with `content`, read as "Choose kit file…" would.
    fn kit_file(&self, cx: &mut TestAppContext, content: &[u8]) {
        let path = self.folder.path().join("Isonomic Recovery Kit.txt");
        std::fs::write(&path, content).unwrap();
        let card = self.card(cx);
        card.update(cx, |card, cx| card.use_kit_file(path, cx));
        cx.run_until_parked();
    }

    /// Type `text` into the words' field, as the keyboard would.
    fn type_words(&self, cx: &mut TestAppContext, text: &str) {
        self.click(cx, "recover-words");
        cx.simulate_input(self.window, text);
        cx.run_until_parked();
    }

    fn restores(&self) -> usize {
        let calls = self.sample.calls();
        calls.iter().filter(|c| *c == "restore_kit").count()
    }
}

fn words(n: usize) -> String {
    vec!["ribbon"; n].join(" ")
}

#[ui::test]
fn recover_waits_for_a_kit_file_and_24_words(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    let card = run.card(cx);
    // Nothing yet: pressing does nothing and asks nothing.
    run.click(cx, "recover-restore");
    assert_eq!(run.restores(), 0);

    // A file that is no kit is refused before the engine is asked.
    run.kit_file(cx, &[0xff, 0xfe, 0x00]);
    assert!(card.read_with(cx, |c, _| c.kit_name().is_none()));
    assert!(run.shown(cx, "recover-trouble"));

    run.kit_file(cx, b"ISONOMIC RECOVERY KIT\n...");
    assert_eq!(
        card.read_with(cx, |c, _| c.kit_name().map(str::to_owned)),
        Some("Isonomic Recovery Kit.txt".to_owned())
    );
    // One word short: still waiting, and says how many.
    run.type_words(cx, &words(23));
    assert!(!card.read_with(cx, |c, cx| c.ready(cx)));
    run.click(cx, "recover-restore");
    assert_eq!(run.restores(), 0);
    run.type_words(cx, " ribbon");
    assert!(card.read_with(cx, |c, cx| c.ready(cx)));

    // A later file that is no kit replaces the good one: nothing to send.
    run.kit_file(cx, b"");
    assert!(card.read_with(cx, |c, _| c.kit_name().is_none()));
    assert!(!card.read_with(cx, |c, cx| c.ready(cx)));
}

#[ui::test]
fn a_refusal_is_said_and_changes_nothing(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    let card = run.card(cx);
    run.kit_file(cx, b"ISONOMIC RECOVERY KIT\n...");
    run.type_words(cx, &words(24));
    assert!(run.shown(cx, "recover-spends"), "said before it is used");
    run.sample.refuse("restore_kit", REFUSED);
    run.click(cx, "recover-restore");
    assert_eq!(run.restores(), 1);
    assert_eq!(
        card.read_with(cx, |c, _| c.trouble().map(str::to_owned)),
        Some(REFUSED.to_owned())
    );
    assert_eq!(card.read_with(cx, |c, _| c.step().clone()), Step::Ready);
    // The file and the words stay for another try; onboarding stays put.
    assert!(card.read_with(cx, |c, cx| c.ready(cx)));
    assert!(run.view.read_with(cx, |v, _| v.terms_now().is_none()));

    // Tried again once the engine would take it: the ID is back.
    run.sample.recover();
    run.click(cx, "recover-restore");
    assert_eq!(run.restores(), 2);
    assert!(matches!(
        card.read_with(cx, |c, _| c.step().clone()),
        Step::Restored
    ));
    assert!(run.shown(cx, "recover-note"));
    // Nothing asks for a new kit to be saved: there is nowhere to do it.
    for says in [SPENDS, NO_NEW_KIT] {
        assert!(says.contains("only copy of your keys"));
        assert!(says.contains("are set aside"));
        assert!(!says.contains("Save") && !says.contains("save one"));
    }
    // The spent words are off the screen.
    assert!(card.read_with(cx, |c, cx| c.typed(cx)).is_err());
}

#[ui::test]
fn a_restored_id_goes_on_to_the_terms(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.kit_file(cx, b"ISONOMIC RECOVERY KIT\n...");
    run.type_words(cx, &words(24));
    run.click(cx, "recover-restore");
    run.click(cx, "recover-continue");
    assert!(run.view.read_with(cx, |v, _| v.recovering().is_none()));
    assert!(!run.shown(cx, "recover"));
    assert!(run.view.read_with(cx, |v, _| v.terms_now().is_some()));
    // The later steps speak of a recovered account, not a new one, also
    // after declining the terms and starting again.
    assert!(run.view.read_with(cx, |v, _| v.restored()));
    run.view.update(cx, |view, cx| view.skip_terms(cx));
    run.click(cx, "onboarding-decline");
    run.view.update(cx, |view, cx| view.skip_rewind(cx));
    run.click(cx, "onboarding-new-account");
    assert!(run.view.read_with(cx, |v, _| v.terms_now().is_some()));
    assert!(run.view.read_with(cx, |v, _| v.restored()));
}

#[ui::test]
fn a_new_account_is_not_a_recovered_one(cx: &mut TestAppContext) {
    let run = Run::open(cx);
    run.click(cx, "recover-back");
    run.click(cx, "onboarding-new-account");
    assert!(run.view.read_with(cx, |v, _| v.terms_now().is_some()));
    assert!(!run.view.read_with(cx, |v, _| v.restored()));
}

/// The real backend over the SDK's in-memory engine: a kit exported there
/// is taken back with its words, and refused, saying so, with a word
/// wrong or with a damaged file.
#[test]
fn the_engine_backend_takes_a_kit_back_or_says_why_not() {
    use isonomic_app::MemorySettings;
    use isonomic_proto::identity::RecoveryWords;
    use shell::onboarding::backend::Backend as _;
    use shell::onboarding::engine::EngineBackend;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { isonomic_testkit::TestEngine::new() });
    let client = engine.client_on(runtime.handle());
    let backend = EngineBackend::new(client.clone(), Arc::new(MemorySettings::default()), None);
    let kit = runtime.block_on(client.kit_export(true)).unwrap();
    let words = kit.words.reveal().to_vec();

    // One word wrong: the words no longer add up.
    let mut wrong = words.clone();
    wrong[23] = words[0].clone();
    let refused = runtime.block_on(backend.restore_kit(kit.kit.clone(), RecoveryWords::new(wrong)));
    let said = refused.unwrap_err();
    assert!(!said.is_empty() && !said.contains("Engine("), "{said}");

    let damaged =
        runtime.block_on(backend.restore_kit("{}".into(), RecoveryWords::new(words.clone())));
    assert!(damaged.unwrap_err().contains("recovery kit"));

    let restored = runtime
        .block_on(backend.restore_kit(kit.kit.clone(), RecoveryWords::new(words)))
        .unwrap();
    assert_eq!(restored.id, kit.id);
    assert!(!restored.note.is_empty());
}
