#!/usr/bin/env python3
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
"""Pick what the desktop QA workflow tests.

  plan.py changed < paths      the packages a pull request touched, one line
  plan.py machines [--pr]      the machines in machines.json that are registered,
                               as a JSON list (with --pr, only the first)

`changed` prints the package names separated by spaces, `all` when a shared
file changed (the workspace manifest, the lock file, a pin, assets) or the QA
set-up itself changed, or nothing when no package changed. Docs alone never
start a run.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MACHINES = Path(__file__).resolve().parent / "machines.json"

# Folders that hold one package each.
PACKAGE_DIRS = ["crates/ui", "crates/engine-link", "crates/shell", "crates/reports",
                "crates/device3d", "bin/isonomic-desktop", "xtask"]
# Files every package builds against, and the QA set-up itself.
SHARED = re.compile(
    r"^(Cargo\.toml|Cargo\.lock|SDK_REF|CHAT_REF|UI_REF|rust-toolchain(\.toml)?|assets/.*"
    r"|qa/ci/.*|\.github/workflows/desktop-qa\.yml|\.github/actions/siblings/.*)$"
)
NAME = re.compile(r'^name\s*=\s*"([^"]+)"', re.M)


def package_name(folder: str) -> str:
    text = (ROOT / folder / "Cargo.toml").read_text(encoding="utf-8")
    m = NAME.search(text)
    return m[1] if m else Path(folder).name


def changed(paths: list[str]) -> str:
    out: list[str] = []
    for p in paths:
        if SHARED.match(p):
            return "all"
        for d in PACKAGE_DIRS:
            if p.startswith(d + "/") and not p.endswith(".md"):
                name = package_name(d)
                if name not in out:
                    out.append(name)
    return " ".join(out)


def machines(pr: bool) -> str:
    listed = json.loads(MACHINES.read_text(encoding="utf-8"))
    ready = [m for m in listed if m.get("registered")]
    return json.dumps(ready[:1] if pr else ready)


def main() -> int:
    args = sys.argv[1:]
    if args[:1] == ["changed"]:
        print(changed(sys.stdin.read().split()))
    elif args[:1] == ["machines"]:
        print(machines("--pr" in args))
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
