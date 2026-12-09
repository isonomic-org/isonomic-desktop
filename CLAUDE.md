# isonomic-desktop

The Isonomic window: a GPUI app with a rail of app icons on the left. `docs/PROGRESS.md` says where the work stands. The architecture documentation is maintained outside this repository.

## Rules

1. **Only the `ui` crate names the component library.** No other crate depends on GPUI or Isonomic UI. Macros that expand to `gpui::` paths use `extern crate ui as gpui;`.
2. **No raw colors, sizes or durations** outside the `ui` crate's tokens and the theme.
3. **No blocking call on GPUI's foreground thread.** Engine calls are async; views subscribe and never poll.
4. **The window knows nothing about processes.** It reaches the engine only through `engine-link` and the SDK.
5. **Docs move with code.** Update `docs/PROGRESS.md` when what the window does changes, and the README when how to build, test or release it changes, in the same pull request. Record every deviation from the intended design or the linked issue in the pull request's description.
6. **Small files.** Every source and doc file stays under 20 KB.
7. **Names.** `ISONOMIC_` for environment variables, `com.isonomic.` for identifiers. No other product, repo or account name anywhere.
8. **macOS first, Intel and Apple Silicon.** The 2020 Intel MacBook Pro is the test machine.

## Workflow

- One change per branch and pull request, branched from main. Required checks: "rust / fmt, clippy, test (ubuntu-latest)" and "rust / file sizes and names"; macOS runs after merge.
- Before pushing: `cargo fmt --all`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`.
- The SDK and Isonomic UI are sibling checkouts (`../isonomic-sdk`, `../isonomic-ui`). CI checks them out at the commit in `SDK_REF` and at the commit in `UI_REF` (the SDK's own when this repository has none). Change them in their own repositories and move the pin here.
- On Linux, GPUI needs: `libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libasound2-dev libvulkan-dev libx11-xcb-dev libfontconfig-dev libssl-dev`.
- Changes to the session event schema or the SDK wire interface need the maintainer's review.

## Public repository

- Everything pushed is visible to anyone. Only collaborators can open pull requests. Never commit secrets, keys, tokens or private notes.
- Describe every change by what it does in the product.
- In code, comments, commits, branches, issues and pull requests, never name a third-party product or company, another AI system, or an older product name; no attribution lines of any kind.
- Licensed GPL-3.0-or-later: keep LICENSE at the root unmodified, keep `license = "GPL-3.0-or-later"` in every Cargo.toml, and start every new source file with `Copyright 2026 Anud Inc.` and `SPDX-License-Identifier: GPL-3.0-or-later`. Never remove an existing copyright or licence notice. Never rename or delete a repository.
