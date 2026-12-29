# Desktop QA in CI

`.github/workflows/desktop-qa.yml` runs the window's tests and its UI checks:
nightly for the whole workspace, and by hand for the packages you name.

| File | What it does |
| --- | --- |
| `plan.sh` | The workflow's plan: whether to run, the packages and the machines. |
| `plan.py` | Picks the packages a list of changed paths touches, and reads the list of machines. |
| `run.sh` | One machine's run: `cargo test`, the onboarding and Settings screenshot tests, and on a prepared Mac the app's self-check. Writes `status.md`. |
| `xtask/src/qa_plan.rs` | The plan's tests, part of `cargo test`: package choice, the machines, plain names only, and the workflow's shape. |

## What runs when

| Event | Packages |
| --- | --- |
| Nightly, 02:00 UTC | the workspace |
| By hand, `all` (the default) | the workspace |
| By hand, package names | those packages |
| By hand, `changed` | the packages the chosen branch changed against main; the workspace for a pin, lock file, manifest, asset or QA set-up change; nothing for docs alone |

The workflow does not start on pull requests. To test a branch before it
merges, run the workflow by hand on that branch with `changed`.

## Where it runs

The repository variable `ISONOMIC_QA_MACHINES` lists the machines, as JSON:

```json
[{"name": "example", "os": "linux", "labels": ["example"]}]
```

`os` is `linux`, `macos` or `windows`; `labels` are the labels a job asks
for. Every run uses every machine listed. For Linux or Windows with no
machine listed, GitHub's own machine runs instead; by hand, "hosted" adds
both. GitHub's macOS machines are not used here; they run the check build's stories (`app-stories.yml`, see `qa/stories/README.md`). With the variable unset, the
nightly run uses GitHub's Linux and Windows machines only.

The jobs use the same secrets as the `ci` workflow: `SDK_DEPLOY_KEY`,
`UI_DEPLOY_KEY`, `CHAT_DEPLOY_KEY`, `HARNESS_DEPLOY_KEY`. Each key is kept
in the job's temporary folder.

## Extra steps

A job can run steps kept outside this repository
(`.github/actions/extra-steps`): one before the run and one after it, given
the run's output folder and name. They run only when the repository variable
`ISONOMIC_QA_EXTRA_REPO` and the secret `ISONOMIC_QA_EXTRA_KEY` are set, and
they never fail a run.

## Not covered yet

- **Screenshots on Linux:** the screenshot tests skip themselves where no
  renderer starts, which needs a GPU on Linux.
- **The self-check on a Mac** needs the engine repository checked out next to
  this one and model files named by `ISONOMIC_QA_MODELS` on the machine. The
  run says so in its table until both exist.

## What results look like

Each machine's run artifact holds `status.md`, one log per step and `shots/`
(the screenshots), kept for 7 days. The Report job shows every machine's
table together in the run's summary.

## Mac cell boot check

For a manual Desktop QA run, opt in on one Intel Mac and one Apple Silicon
Mac by setting `ISONOMIC_QA_CELLS` in each runner's environment to the
absolute path of its prepared Cells checkout. Use distinct machine names
and native runner labels. Each Mac needs virtualization support, matching
guest images, a signed helper and a native `target/release/cellctl`.
Use the same Cells revision on both machines.

Run Desktop QA by hand with both machines listed. Check both machine
reports for a passing cell boot row, one for `x86_64` and one for `arm64`.
Each artifact includes `cell-boot.log` and the smoke report when produced.
A missing row means the boot was not exercised. A failed command fails
that machine's job. Pushes and nightly runs do not start cells.
