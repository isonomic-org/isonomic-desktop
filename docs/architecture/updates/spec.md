# In-app updates: spec

The window keeps itself up to date. It looks for a later release, downloads it in the background, checks it, and then shows a button at the bottom left of the window; a click relaunches into the new version. macOS, Linux and Windows.

## What the person sees

- **Nothing**, while the window is up to date or cannot reach the feed.
- **A button at the foot of the rail**, bottom left, above the gear. It is one of the rail's icon buttons, so its name is its accessibility label and, with the version after it, its tooltip ("Relaunch to update: Isonomic 0.9.1 (231)"):
  - "Update available" while the new version is being downloaded and checked. It shows as busy and does nothing when clicked.
  - "Relaunch to update" once the new version is verified and ready, marked with a dot. A click relaunches into it.
- **A notice on Home** ("Update not installed") when the folder Isonomic is installed in cannot be written, a download cannot be kept on this machine, fails its check or cannot be unpacked, or the relaunch cannot replace the installed copy. It says which version and why, blocks nothing, and the window goes on running the version it started with. It is there while what it says holds. It goes when a release is staged, when a relaunch begins (a problem a check finds after that is logged only), when the folder it says cannot be written can be written again, and when a check reads a feed that no longer has the release it is about for this machine (nothing later than what runs, the release withdrawn, or another one in its place); a failed click's stays while the staged release is still on offer. A check that could not read the feed changes nothing. Network trouble is not said: the next check tries again.
- **A passing message over the window** when a click on "Relaunch to update" fails, with the same words as the notice, on whichever tab is open. Every failed click is said, also one that fails exactly as the one before. Only a failed click is: the updater counts failed clicks and keeps the last one's own words with the count (`State::failed_clicks`, `State::click_answer`), so the click is answered in its words even when a check has changed Home's notice before the window saw it, and the button coming back and the reason arrive as one change. A problem a check finds in the background is Home's notice only, whether or not a click came before it. A click on a button that is out of date (nothing is ready any more, the staged copy withdrawn since the button was drawn) does nothing and says nothing; the button goes.

## When it checks

Ten seconds after the window opens, then every six hours while it runs (the window stays resident when closed). The six hours are by the clock on the wall, not time spent awake: the window looks at the clock once a minute, so a computer that slept past the time checks within a minute of waking.

## What is not downloaded twice

A release is downloaded only when it can be put to use:

- **The install folder is tried first.** Before a download the window makes its staging folder and writes to it, and writes in each folder the swap will move (the app on macOS, each folder of the installed copy elsewhere: a folder moved to another parent is changed itself). If it cannot (a standard account and an app in `/Applications`, a folder owned by another account), nothing is downloaded and Home says the release is available but cannot be installed here. The window says it once while it stays open and tries the folder again at every check.
- **A refused release is left alone for a day.** A download whose size or SHA-256 is wrong, that is longer than the feed lists (it is stopped there), that cannot be unpacked, or whose app signature does not verify is noted in the Capsule's `updates` folder (`refused.json`: the release, its SHA-256, when, why). That release is not downloaded again for 24 hours, by this window or the next launch, and nothing more is said about it. After a day it is tried once more. A release with another SHA-256 is not held back.
- **A staged release is never downloaded again**, at later checks or later launches.
- **A copy this machine could not keep is not a refused release.** When the download checks out but the staging folder cannot be written or the disk fills while it is unpacked (the unpacking tool says so, or the folder can no longer be written), Home says the release is available but cannot be installed here. Nothing is noted: the next check downloads it again.
- **A download that never arrived is not a refused release.** When the file cannot be written in the Capsule's `updates` folder, or the server sends the window to another server for it, Home says the release "could not be downloaded" and why. Nothing is noted: the next check tries again, and says it again only if the words have changed. A download that ends before the size the feed lists is network trouble: logged, not said, tried again.

## The click and a check in flight

A periodic check can be under way when the person clicks. The click installs what is staged and names it by its own name: a release a check stages while the click waits is offered under its name before the click can take it. From the click on, the relaunch has the staged copy: a check in flight no longer changes what the button shows, downloads nothing more, and stages nothing over the copy being put in place. If the relaunch fails, checks go on as before.

## Where updates come from

One place: the address approved releases are published at, which the release compiles in as `ISONOMIC_UPDATE_URL`. Nothing else is ever read:

- **The update manifest** (`updates.json`, the feed below) and its signature are fetched from that address.
- **Every download is on the same server** (the same scheme, host and port). A signed entry that names another server is not taken, and a redirect to another server is not followed.
- **What was compiled in is not replaced at run time**, the address no more than the key. A release cannot be pointed from its environment at another server.
- **Never from anywhere else.** A build that is not a release has no address and does not update.

## Which builds update

Only a build that has all of:

- a feed address and the signer's public key (`ISONOMIC_UPDATE_URL`, `ISONOMIC_UPDATE_KEY`), compiled in by the release. Each is read at run time only where the build compiled none of it in, as a test build does: what was compiled in is never replaced at run time. The address names the feed's file (`https://host/folder/updates.json`): one with no path, or that ends in a slash, turns updates off, since the signature and the downloads are looked for beside that file;
- a build number (`ISONOMIC_BUILD_NUMBER` at compile time); a build from a source tree has none;
- an installed shape: the app bundle on macOS, a release folder (the programs with `LICENSE` beside them) on Linux and Windows.

A self-check run and an app opened from its disk image without being moved do not update.

## The feed

The signed update manifest: one JSON document, `updates.json`, published with the downloads:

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
- **Optional fields:** `url` (where the file is, when it is not beside the feed: a full address or a path such as `/releases/<id>/<file>` on the feed's server; another folder of the same server, never another server), `minimum_macos`. Unknown fields are ignored and an entry that cannot be read is skipped, so a later feed can say more.
- **Which entry is taken:** the newest one for this system and architecture whose version, then build number, is later than what runs, and whose minimum system this machine meets. Never an older or equal one.
- **`updates.json.sig`**, beside it: the Ed25519 signature of the feed's exact bytes, in hex. Its address is the feed's with `.sig` after the path: a query on the feed's address is sent with both (`updates.json?x=1` and `updates.json.sig?x=1`), and a fragment with neither.
- **Made by** `cargo xtask update-feed <folder>...` from the release artifacts' folders; it signs when `ISONOMIC_UPDATE_SIGNING_KEY` is set. `cargo xtask update-key <file>` makes a key pair.

## What is checked before the button shows

1. The feed's signature, with the key the build carries. An unsigned or changed feed is not read, and nothing is downloaded.
2. The download's size, while it arrives: never more bytes than the feed lists.
3. The file on disk: its size and SHA-256 against the signed feed.
4. The unpacked copy: it is a folder of its own, not a link, and holds the window's program; on macOS the app's code signature verifies.

Only after all four does the button say "Relaunch to update".

Addresses are HTTPS (plain HTTP only to this machine, for a test server), with the system's trusted certificates. A redirect is followed, up to five times, only on the server that was asked: a path (which takes the place of the path and query asked, also when the address had a query and no path), or that same server named in full or as `//host/path`.

## How the new version takes the old one's place

| System | Download | Replaced |
| --- | --- | --- |
| macOS | disk image | the app bundle, whole, under the name and in the folder it has |
| Linux | `.tar.gz` holding one folder | every item that folder holds: window, engine, services, licences |
| Windows | `.zip` holding one folder | the same |

- **Staged in the background:** unpacked into `.isonomic-update/next` and checked, then made `.isonomic-update/new`; on macOS the folder is beside the app and carries its name (`.isonomic-update-Isonomic`), elsewhere it is inside the folder, so it is on the same disk. A release that fails its checks leaves one staged before it as it was. A staged release survives a quit and is offered again at the next launch without a second download.
- **On offer while it is listed:** a staged release stays the button, and can be clicked, while a later one downloads. Once a check reads a feed that no longer lists it for this machine (withdrawn, or another build in its place), it is removed and not offered.
- **Swapped at the click:** each installed item is renamed into `old` in that folder and the new one into its place. Renames only. If one fails, those done are undone and Home says so. A swap that is cut short (the window killed, the power lost) is put back at the next launch, before anything is cleaned, and the release stays staged. A second click while the first is on its way does nothing.
- **Relaunch:** the window starts a small waiter, stops the engine in order as Quit does, and quits once the engine has stopped, however long that takes (Quit from the menu meanwhile quits as usual). The engine is asked again every 20 seconds while it is still connected, whether it has not stopped or has not answered, and each such wait is a line in the window's log. An engine that is not connected at the click is waited for 20 seconds, since the link may be reconnecting, and stopped if it comes; after that it is taken as not running. The waiter opens the installed copy once the old window's process has ended, so the new window never meets the old engine on its way down.
- **Not installed:** an app opened from a mounted volume (`/Volumes`), such as its disk image, or run by the system from a place of its own because it was never moved, does not update.
- **Cleaned at the next launch:** the working folder is removed.

## Where the code is

- `crates/updates`: the feed, fetching, verifying, staging, swapping and the waiter. It names no interface library.
- `crates/shell/src/updates.rs`: the button and the notice. It knows a status and what a click calls, nothing else.
- `bin/isonomic-desktop/src/updates.rs`: joins the two.
