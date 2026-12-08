# Verification: the window against the whole real stack

The plan for `crates/shell/tests/full_stack` and `qa/full-stack/run.sh`. Results are entries in [status.md](status.md) and its history files.

## What it proves

The path a new person takes runs through the window's own code against the real engine, its services and real models, with nothing standing in:

1. **Services.** The engine starts through the window's engine link on a new Capsule. Each service it reports is healthy, and so are the hardware profile and the recommended model. Quit stops the engine and leaves nothing of it running.
2. **Onboarding.** The window's `EngineBackend` keeps the terms, makes the Isonomic ID, exports the recovery kit, marks it saved, lists the catalogue with its fit labels, keeps the choices at Finish and fetches the first model through the window's download path. Then Chat answers its first question, as a turn of Chat's `chat` preset under Chat's own grant.
3. **Models.** Every model in the engine's catalogue, smallest first, one at a time:
   - fetched through the window's download path, checksum included;
   - a chat model is asked once straight through the model gateway, then once as a Chat turn on that model, whose answer has to be right;
   - an embedding model returns embeddings;
   - then the model is removed, so a disk smaller than the catalogue still sees each model.
4. **Memory.** On a Capsule of its own:
   - a fact said earlier in a conversation is recalled;
   - after an engine restart, the conversation is kept and still recalls the fact;
   - an app's rows (its schema in the database) and its files are still there after the restart;
   - the Isonomic ID is the same after the restart;
   - the default embedding model ranks a near meaning above an unrelated one.
5. **Connectors.** Every row of the window's connector catalogue is connected the way its row connects it:
   - **Custom row, with a tool server on this computer**, driven all the way. A Chat turn reads through `connection_read`, and its answer uses what the server returned. A second turn acts through `connection_act`, which asks for approval. The approval is granted as the person grants it (the window mints the user-action token), and the server receives the call. Then the connection is removed.
   - **Browser sign-in rows** reach the `needs_sign_in` state and an https sign-in page.
   - **Token rows** given a wrong token are refused in plain words.
   - With a real token in `ISONOMIC_QA_TOKEN_<KEY>` (key upper-cased, `-` as `_`), a token row is taken to its tools and one Chat turn.
   - Rows listed as coming soon are named.
   - A row whose server is another app's own server on this computer is not run where that app does not exist.

## Verdicts

Each checked item is one line in `$ISONOMIC_QA_OUT/results.jsonl`: suite, item, `PASS`, `FAIL` or `BLOCKED`, detail and seconds. `BLOCKED` means the item could not be run on this machine, and the detail says why:
- not enough disk or memory for that model;
- an account a person has to sign in to;
- a feature the engine does not have yet.

A suite's test fails when it recorded a `FAIL`. `qa/full-stack/summary.py` turns the file into Markdown tables, keeping the latest verdict of each item.

## Running it

The engine (`isonomic-capsule`, built with `--release` for the models suite: a debug build checks downloads at about a tenth of the speed) and its services directory, laid out as the engine's `sidecars.json` names it:

```
ISONOMIC_QA_ENGINE=<engine binary> ISONOMIC_QA_BUNDLE=<services dir> qa/full-stack/run.sh
```

- Suites run in order (`services onboarding models memory connectors`), or name some. Each runs in the foreground under `timeout` (`ISONOMIC_QA_LIMIT`, 1800 s).
- The models suite stops taking new models after `ISONOMIC_QA_BUDGET_SECS` (1500), and `run.sh` runs it again until every catalogue model has a verdict, up to `ISONOMIC_QA_ROUNDS` times.
- A model whose run reached the time limit is failed on the next run, not tried again. `ISONOMIC_QA_MODELS` picks models by id, `ISONOMIC_QA_REDO` repeats ones already judged.
- `ISONOMIC_QA_KEEP` names models to keep installed (by default the default chat model, which the memory and connector suites use), or is `none`.
- `ISONOMIC_QA_OUT` (default `/tmp/isonomic-qa`) holds the shared Capsule, the results, each suite's log and `summary.md`.
- Off macOS the suites run the Capsule as a scratch Capsule with its keys in memory (`ISONOMIC_KEY_STORE=memory`), since there is no key store the engine can use there.
- On a Mac the login keychain is used, so run it as a person who can unlock it.
- The database refuses to run as root.

On macOS, from this repository with the engine checked out next to it:

```
(cd ../isonomic-capsule && cargo build --release --bin isonomic-capsule && cargo xtask fetch-sidecars) && \
ISONOMIC_QA_ENGINE=../isonomic-capsule/target/release/isonomic-capsule \
ISONOMIC_QA_BUNDLE=../isonomic-capsule/sidecars qa/full-stack/run.sh
```

Paste back `/tmp/isonomic-qa/summary.md`.

Windows: the suites are Unix-only for now (the test compiles to nothing there). The engine's named pipe is reached by the link, but the services have no Windows build in `sidecars.json`.

## Not covered

- The window's drawn screens: the onboarding and Settings screenshot tests and the Mac self-check cover those.
- Signing in to remote connector accounts, which needs a person.
- A long-term memory store outside conversations, which the engine does not have yet.
