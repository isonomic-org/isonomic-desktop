# Desktop QA in CI

`.github/workflows/desktop-qa.yml` runs the window's tests and its UI checks:
nightly on every machine, by hand for the packages you name, and on pull
requests for the packages they change. It follows Isonomic UI's component QA
and shares its machines and results bucket.

| File | What it does |
| --- | --- |
| `plan.sh` | The workflow's plan: whether to run, the packages and the machines. Reads every page of a pull request's changed files. |
| `plan.py` | Picks the packages a list of changed paths touches, and the registered machines. |
| `run.sh` | One machine's run: `cargo test`, the onboarding and Settings screenshot tests, and on a prepared Mac the app's self-check. Writes `status.md`. |
| `store.sh` | Copies a job's output to the private results bucket under `runs/desktop/`. |
| `machines.json` | The shared CI machines. Only entries marked `"registered": true` get jobs. |
| `add-runner.sh` | Adds this repository's runner next to a machine's existing one. |
| `bootstrap-mac.sh` | First-boot set-up of a new CI Mac, with `add-runner.sh` put in at launch. |
| `store-role-trust.json`, `store-role-policy.json` | The role jobs on GitHub's machines assume to write results: this repository only, write only, `runs/desktop/` only. |

## What runs where

| Event | Packages | Machines |
| --- | --- | --- |
| Nightly, 02:00 UTC | the workspace | every registered machine; GitHub's Linux or Windows machine for an OS with none registered |
| By hand | the ones named, default all | every registered machine; GitHub's Linux and Windows machines too with "hosted" ticked |
| Pull request | the ones it changed; all for a pin, lock file or manifest change; none for docs | the first registered machine |
| Pull request that changes the QA set-up | the workspace | every registered machine |

A pull request never runs on GitHub's own Linux or Windows machines. The
repository is private, so they use paid Actions minutes (Windows counts
double) from a fixed monthly budget; the registered machines cost none. With
no machine registered, a pull request's QA run tests nothing and says so in
its plan. Only the short Plan and Report jobs use GitHub's Linux machine.

GitHub's macOS machines are never used: they cost about ten times as much,
and the CI Macs do that job.

A pull request's changed files are read page by page and counted against
the pull request's own total. If the list comes back short (it stops at a
fixed number of files), the run tests the workspace on every registered
machine.

## Set-up, as it stands

1. **Results bucket.** The existing private bucket `isonomic-ui-parity`, public
   access blocked. Its rule deletes everything under `runs/` after 90 days, so
   `runs/desktop/` is covered with no new rule.
2. **Write role.** `isonomic-desktop-qa-store` trusts the account's existing CI
   identity provider for this repository only (both subject formats) and may
   write only `runs/desktop/*`. The workflow names it by default; the
   repository variable `ISONOMIC_QA_STORE_ROLE` overrides it. Jobs on the CI machines
   can also use the machines' own instance role.
3. **Machines.** The machines that already run Isonomic UI's checks:
   `mac2-m1`, `mac-m4`, `linux-x64`, `linux-arm64` and `windows-x64`. Each gets a
   second runner for this repository (`add-runner.sh`), then its entry in
   `machines.json` is set to `"registered": true`. The runner token in
   `isonomic-parity/github-runner-pat` covers this repository. The Linux
   machines have the window's build libraries. On a Mac the runner is loaded
   by root into the user's session (`launchctl bootstrap`), or as a system
   daemon under the user's name where nobody has logged in. The Linux
   runners restart themselves and have 16 GB of swap, so a large link waits
   instead of being stopped for memory. `mac1-intel` (the Intel Mac) was set
   up at launch by `bootstrap-mac.sh`, proved green, then released to save
   its daily cost; relaunch it with that script for an Intel run. The script
   stops at the first failed step: `/var/log/isonomic-bootstrap.done` means
   the whole set-up finished, `/var/log/isonomic-bootstrap.failed` names the
   line that did not.
4. **Deploy keys.** The jobs use the same secrets as the `ci` workflow:
   `SDK_DEPLOY_KEY`, `UI_DEPLOY_KEY`, `CHAT_DEPLOY_KEY`, `HARNESS_DEPLOY_KEY`.
   The harness key is kept in the job's temporary folder, never in the
   machine's own SSH settings.

## Not covered yet

- **A Linux machine with a GPU** (`linux-gpu`) waits on the account's GPU
  quota, which is 0 until the open increase request is granted. Until then
  the screenshot tests skip themselves on Linux, where no renderer starts
  without a GPU.
- **The self-check on a Mac** needs the engine repository checked out next to
  this one and model files named by `ISONOMIC_QA_MODELS` on the machine. The
  run says so in its table until both exist.

## What results look like

`runs/desktop/<date>/<run>-<attempt>/<machine>/` holds `status.md`, one log per
step and `shots/` (the screenshots). The report job adds `index.md`, every
machine's table together, and shows it in the run's summary.
