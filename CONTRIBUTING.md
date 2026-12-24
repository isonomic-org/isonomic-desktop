# Contributing to isonomic-desktop

## Design rules

1. **Only the `ui` crate names the component library.** No other crate depends on GPUI or Isonomic UI. Macros that expand to `gpui::` paths use `extern crate ui as gpui;`.
2. **No raw colors, sizes or durations** outside the `ui` crate's tokens and the theme.
3. **No blocking call on GPUI's foreground thread.** Engine calls are async; views subscribe and never poll.
4. **The window knows nothing about processes.** It reaches the engine only through `engine-link` and the SDK.
5. **Docs move with code,** in the same pull request.
6. **Small files.** Every source and doc file stays under 20 KB.
7. **Names.** `ISONOMIC_` for environment variables, `com.isonomic.` for identifiers.

## Pull requests

- Branch from main and open a pull request with one topic. Required checks: "rust / fmt, clippy, test (ubuntu-latest)" and "rust / file sizes and names". macOS runs after merge.
- Before pushing: `cargo fmt --all`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`.
- The SDK and Isonomic UI are sibling checkouts (`../isonomic-sdk`, `../isonomic-ui`). CI checks them out at the commits in `SDK_REF` and `UI_REF` (the SDK's own when this repository has none). Change them in their own repositories and move the pin here.
- On Linux, GPUI needs `libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libasound2-dev libvulkan-dev libx11-xcb-dev libfontconfig-dev libssl-dev`.
- Never commit secrets, keys or tokens. Report a security problem as `SECURITY.md` describes.

## Licence

- This repository is licensed GPL-3.0-or-later. Keep `LICENSE` unmodified, keep `license = "GPL-3.0-or-later"` in every `Cargo.toml`, and start every new source file with `Copyright 2026 Anud Inc.` and `SPDX-License-Identifier: GPL-3.0-or-later`. Keep existing copyright and licence notices.
