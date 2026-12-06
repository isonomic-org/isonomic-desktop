# In-app updates: spec

The window keeps itself up to date. It looks for a later release, downloads it in the background, checks it, and then shows a button at the bottom left of the window; a click relaunches into the new version. macOS, Linux and Windows.

## What the person sees

- **Nothing**, while the window is up to date or cannot reach the feed.
- **A button at the foot of the rail**, bottom left, above the gear. It is one of the rail's icon buttons, so its name is its tooltip and its accessibility label:
  - "Update available" while the new version is being downloaded and checked. It shows as busy and does nothing when clicked.
  - "Relaunch to update" once the new version is verified and ready, marked with a dot. A click relaunches into it.
- **A notice on Home** ("Update not installed") when a download fails its check, cannot be unpacked, or the relaunch cannot replace the installed copy. It says which version and why, blocks nothing, and the window goes on running the version it started with. Network trouble is not said: the next check tries again.

## When it checks

Ten seconds after the window opens, then every six hours while it runs (the window stays resident when closed).

## Which builds update

Only a build that has all of:

- a feed address and the signer's public key (`ISONOMIC_UPDATE_URL`, `ISONOMIC_UPDATE_KEY`), compiled in by the release, or set at run time for a test build. A key that was compiled in is never replaced at run time;
- a build number (`ISONOMIC_BUILD_NUMBER` at compile time); a build from a source tree has none;
- an installed shape: the app bundle on macOS, a release folder (the programs with `LICENSE` beside them) on Linux and Windows.

A self-check run and an app opened from its disk image without being moved do not update.

## The feed

One JSON document, `updates.json`, published with the downloads:

```json
{
  "feed": 1,
  "releases": [
    {
      "name": "Isonomic",
      "version": "0.9.1",
      "build": "231",
      "file": "Isonomic-0.9.1-231-linux-x86_64.tar.gz",
      "size_bytes": 45812345,
      "sha256": "<64 hex digits>",
      "os": "linux",
      "architectures": ["x86_64"]
    }
  ]
}
```

- **An entry is a release manifest**: the JSON file the release build already writes beside each download, unchanged. The Mac's manifest names no system; it gains `"os": "macos"`.
- **Optional fields:** `url` (where the file is, when it is not beside the feed), `minimum_macos`. Unknown fields are ignored and an entry that cannot be read is skipped, so a later feed can say more.
- **Which entry is taken:** the newest one for this system and architecture whose version, then build number, is later than what runs, and whose minimum system this machine meets. Never an older or equal one.
- **`updates.json.sig`**, beside it: the Ed25519 signature of the feed's exact bytes, in hex.
- **Made by** `cargo xtask update-feed <folder>...` from the release artifacts' folders; it signs when `ISONOMIC_UPDATE_SIGNING_KEY` is set. `cargo xtask update-key <file>` makes a key pair.

## What is checked before the button shows

1. The feed's signature, with the key the build carries. An unsigned or changed feed is not read, and nothing is downloaded.
2. The download's size, while it arrives: never more bytes than the feed lists.
3. The file on disk: its size and SHA-256 against the signed feed.
4. The unpacked copy: it holds the window's program; on macOS the app's code signature verifies.

Addresses are HTTPS (plain HTTP only to this machine, for a test server); a redirect is followed only to an address that is itself allowed.

## How the new version takes the old one's place

| System | Download | Replaced |
| --- | --- | --- |
| macOS | disk image | the app bundle, whole, under the name and in the folder it has |
| Linux | `.tar.gz` holding one folder | every item that folder holds: window, engine, services, licences |
| Windows | `.zip` holding one folder | the same |

- **Staged in the background:** unpacked into `.isonomic-update/new`, beside the app on macOS and inside the folder elsewhere, so it is on the same disk. A staged release survives a quit and is offered again at the next launch without a second download.
- **Swapped at the click:** each installed item is renamed into `.isonomic-update/old` and the new one into its place. Renames only. If one fails, those done are undone and Home says so.
- **Relaunch:** the window starts a small waiter, then quits as Quit does, which stops the engine in order. The waiter opens the installed copy once the old window's process has ended, so the new window never meets the old engine on its way down.
- **Cleaned at the next launch:** `.isonomic-update` is removed.

## Where the code is

- `crates/updates`: the feed, fetching, verifying, staging, swapping and the waiter. It names no interface library.
- `crates/shell/src/updates.rs`: the button and the notice. It knows a status and what a click calls, nothing else.
- `bin/isonomic-desktop/src/updates.rs`: joins the two.
