# Stories

What a person does in the window, step by step, and what must hold after. `settings/` holds the stories of every Settings page, a folder a page, several stories a file. `app/` holds those of the windows around it: first use and sign-in, the main window's bar, No tabs open and its search, Chat, updates, and every page at every size; `app/v1/` is the whole first day, from the first window to finding a chat again. A story points at things by the ids listed in `qa/inventory/`, or by role and name; never by a place on the screen.

## Run them

```
cargo test -p shell --test settings_stories
STORIES=models,general.x cargo test -p shell --test settings_stories the_stories
```

`STORIES` runs only the stories whose id holds one of the words, or whose page is one; a word that finds none is an error. `SHOW=1` writes down what the window showed at the end of each. The results are in `target/settings-stories/`: `results.tsv` has a line for every story, `summary.md` a table by page (on GitHub it is the check's own summary), and `windows/` what a failed story showed.

They run on every pull request, in the workspace's tests, on GitHub's Linux machines.

## Run them in the app

The stories tagged `smoke` also run in the running app: the check build, in its real window, over its real engine, started for each story in a Capsule of its own. A story begins once the engine answers, and the engine is gone when it ends. On Linux run them as an ordinary user, since the engine's database refuses root, and under `xvfb-run` where there is no screen.

```
packaging/ci/prepare.sh --engine      # once: the pinned checkouts, beside this one
export ISONOMIC_APP=$(qa/app/build.sh | tail -1)
cargo test -p shell --all-features --test settings_stories the_smoke_stories_hold_in_the_app -- --ignored
```

`STORIES` chooses others. The same steps are played, over the same port. Three things differ:

- The story's `store` is on the disk before the app starts, and `backend: store` reads the app's own file. The rest of the fixture belongs to a stand-in: a story that gives one something, or tells one what to do, is refused.
- A page is reached as a person reaches it: the gear, the sidebar, the tab. What a step or a check names is scrolled to first, since the window is no taller than its screen.
- A check only a stand-in or the headless renderer can answer (engine calls, painted colours, words no component reports, the text in a field) is passed over and listed as unchecked, and so is that a word is nowhere.

First use has a test of its own there, from the first screen to Chat, staying local, and a second start:

```
ISONOMIC_APP=... cargo test -p shell --all-features --test first_use_in_the_app --test quit_in_the_app -- --ignored --nocapture
```

So has a start on a busy computer, where the app stands still for seven seconds as it begins: `--test slow_start_in_the_app`. The first press on the window has to work, with no problem report about the start in its way.

Typing into a field that a page keeps as it is typed, such as Display name, does not work over the port yet, so no story tagged `smoke` does it.

`.github/workflows/app-stories.yml` runs them every night on GitHub's macOS (Apple Silicon and Intel) and Linux machines; the run's summary has the table, and its artifact what a failed story left: a picture of the window, the port's log and the app's. `crates/app-driver` starts and works the app, and is not tied to Settings or to this app's window.

## Measuring a local check build on Linux or macOS

This optional test starts and quits the check build and its engine with a new temporary Capsule for each start. It measures startup, Settings navigation, idle CPU, memory, open files and child processes. Run it on a test machine with `ISONOMIC_APP` set as above. It is ignored by default.

```
cargo test -p shell --all-features --test stress -- --ignored --exact the_app_lasts --nocapture
```

`ISONOMIC_STRESS_STARTS` defaults to 10 and `ISONOMIC_STRESS_MINUTES` to 5. The output at `target/qa/perf.tsv` records the measure, sample size, value and ratio to the optional file named by `ISONOMIC_PERF_BEFORE`. Use a baseline from the same machine and configuration. Each measure with a fixed limit is checked against that limit. Other measures fail if they exceed the baseline by more than 20 percent.

The open file count and idle CPU are for the window process. The child memory total includes all its descendants.

## Layers

| Layer | Runs | Over |
| --- | --- | --- |
| `l1` (when none is given) | here, headless | a scripted engine, account service and settings store |
| `l2` | in the check build on a Mac | the real engine or a local stand-in for a service |
| `l3` | in the check build on a Mac | the system's own pickers, keys and accessibility tree |

Stories of `l2` and `l3` are listed as "Needs a Mac". Their steps are written, and the runner for them comes with the Mac. The check build (`cargo xtask bundle --check-build`) opens the port they need when `ISONOMIC_UI_AUTOMATION_SOCKET` names a socket.

## A story

```yaml
- id: storage.flow.example
  title: What it shows, in one sentence
  covers: {settings.storage.models: [known]}
  given: {engine: {models: []}}
  steps:
  - open: settings/storage
  - act: {click: settings.storage.models}
  - wait: {until: idle}
  - expect: {text: {target: settings.storage.models, contains: None}}
  backend:
  - engine_calls: reads
```

- `covers` names the inventory ids and the states a story shows. Every id in the inventory needs a story, and a test says which has none.
- `fixture` names a file in `qa/fixtures/app` or `qa/fixtures/settings` (`defaults` when absent); `given` is laid over it.
- A fixture's `window` is Settings on its own when absent, `whole` for the main window, or `first-use`. `tabs: [chat]` mounts Chat, for the plus to open, and `hello` the SDK's smallest app, over an engine in memory that `restart` keeps.
- `sizes: all` runs the story once at each of seven sizes, as `id@w1` to `id@w7` (`SIZES` in `story.rs`): from 720 by 600 with the largest text to 3440 by 1440. A fault of some sizes only is marked in `known_at: {w2: {why, fails}}`.
- `given: {system: true}` runs the story where the file picker and the browser are answered. No painted words are read there.
- In a text check, `contains: "$CAPSULE"` looks for the full path of the story’s Capsule folder.
- `backend` holds what must be true behind the window: calls made, settings kept, files written, a secret kept nowhere.
- Tags `later` and `not-available` mark a story of a row that is off, so the table counts it apart; such a story has to check that it is `disabled`.

A target is an id, or a map of `role`, `name`, `text` and `within`. `text` is whole words, on one line as it is painted. In any text, `$token-1`, `$browser-1`, `$open-1` and `$soon-1` stand for the first catalogue entry that takes a token, signs in through the browser, needs neither, or comes later; `.name` and `.about` after one give its words. `$command` is the key shortcuts are held with, ⌘ on a Mac.

| Verb | Does |
| --- | --- |
| `open` | shows a page by its route, `{route, of}` for a page about one thing. `window` is the main window as it is, which takes over once first use is done; `first-use/<step>` presses its way to `terms`, `sign-in`, `id`, `models`, `integrations` or `finish` |
| `act` | `click`, `double`, `right`, `hover`, `press`, `release`, `scroll`, `focus` |
| `key`, `type` | presses keys, types text where the focus is |
| `wait` | `{until: idle, present, absent or focused, target}` |
| `expect` | everything in `expect.rs`, `looks.rs` and `behind.rs` |
| `window` | theme, size, text size, reduced motion |
| `engine` | `stop`, `start`, or what it holds from now on |
| `fake` | `hold`, `release`, `fail`, `answer` a call; a download's or a connection's next event. `fail: settings.save` refuses saving the window's own settings, as a full disk would |
| `model` | what Chat's model does next: `{says: words}`, `{hangs: true}` until it is stopped, or `{missing: id}` to take it off the computer, with `refuses: words` for a download that fails; script replies after the download |
| `pick` | answers the file picker |
| `double_every` | `{on: [routes], in: id, but: [ids]}`: presses every button of those pages twice at once, each in a window of its own; it fails when something is asked for twice in the same words |
| `paste` | `{text, times}`: pastes repeated text on the simulated clipboard, up to 16,000,000 bytes |
| `forget_url` | puts an empty page in the place of the last one opened, so that opening the same page again is seen |
| `play_out` | lets first use's motion end, which runs on the system's clock; `resend-wait` ends the wait for another code |
| `updates` | the state of updates: `{stage, version, problem, click_failed, unchecked}`; `unchecked: true` is a last check that could not read the feed |
| `resize_through` | `{from, to, by, expect}`: resizes the window a little at a time and back, with the checks made at every size |
| `pass` | lets seconds go by |
| `restart` | closes the window and opens it on the same settings |
| `tab_through`, `scroll_through` | goes through all of a page. `scroll_through: {in, moves: true}` fails when there is nothing to scroll. `tab_through: {in, from}` starts from a control, and Tab may not leave `in` |
| `scroll_through: {in, expect}` | the same, with the checks made at every stop; every control has to come into view |

A link row does not say when it has the focus. `tab_through` only counts that as many stops say nothing as there are such rows, and other controls' stops can make up the number. `link_rows.rs` is what shows About's five are Tab stops: it presses Enter on each.

## Breaking it on purpose

`qa/break-it.yaml` lists the ways a person or their computer can upset the window, with the stories that try each, or why none does. A test checks that those stories exist and run. `qa/charters/` holds what to try by hand, or by a program that explores; what it finds counts once a story shows it.

## A story that does not hold

- `known: {why, fails}` marks a fault of the window: what is wrong, and what the story's failure says today. The story still runs and the table counts it. The run fails once the story holds, so the mark is taken away with the fault, and it fails when the story breaks in any other way.
- `blocked: <why>` marks a story that cannot run. It starts with "Not built" (the inventory does not list the control as built; a test fails once it does), "Not drawn" (the control is there, this state of it is not) or "Not here" (a headless run cannot show it).
