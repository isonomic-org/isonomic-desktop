#!/usr/bin/env python3
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
"""Pick what the desktop QA workflow tests.

  plan.py changed < paths      the packages a list of changed paths touches
  plan.py machines             the machines named in ISONOMIC_QA_MACHINES

`changed` prints the package names separated by spaces, `all` when a shared
file changed (the workspace manifest, the lock file, a pin, assets) or the QA
set-up itself changed, or nothing when no package changed. Docs alone never
start a run.

`machines` checks the variable and prints it as one line of JSON: a list of
`{"name": ..., "os": "linux" | "macos" | "windows", "labels": [...]}`. An
empty or missing variable is an empty list.
"""
from __future__ import annotations

import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Folders that hold one package each.
PACKAGE_DIRS = ["crates/ui", "crates/engine-link", "crates/shell", "crates/reports",
                "crates/device3d", "crates/more-apps", "crates/find", "bin/isonomic-desktop",
                "xtask"]
# Files every package builds against, and the QA set-up itself.
SHARED = re.compile(
    r"^(Cargo\.toml|Cargo\.lock|SDK_REF|CHAT_REF|UI_REF|rust-toolchain(\.toml)?|assets/.*"
    r"|qa/ci/.*|\.github/workflows/desktop-qa\.yml|\.github/actions/siblings/.*)$"
)
NAME = re.compile(r'^name\s*=\s*"([^"]+)"', re.M)
# What a package or machine name may be: it reaches other steps' commands.
WORD = re.compile(r"^[A-Za-z0-9_-]+$")
SYSTEMS = ("linux", "macos", "windows")


def package_name(folder: str) -> str:
    text = (ROOT / folder / "Cargo.toml").read_text(encoding="utf-8")
    m = NAME.search(text)
    name = m[1] if m else Path(folder).name
    if not WORD.match(name):
        raise SystemExit(f"{folder}/Cargo.toml: not a package name: {name!r}")
    return name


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


def machines() -> str:
    text = os.environ.get("ISONOMIC_QA_MACHINES", "").strip()
    listed = json.loads(text) if text else []
    if not isinstance(listed, list):
        raise SystemExit("ISONOMIC_QA_MACHINES is not a list")
    out = []
    for m in listed:
        ok = (
            isinstance(m, dict)
            and isinstance(m.get("name"), str)
            and WORD.match(m["name"])
            and m.get("os") in SYSTEMS
            and isinstance(m.get("labels"), list)
            and m["labels"]
            and all(isinstance(x, str) and WORD.match(x) for x in m["labels"])
        )
        if not ok:
            raise SystemExit("ISONOMIC_QA_MACHINES: an entry needs a name, an os and labels")
        out.append({"name": m["name"], "os": m["os"], "labels": m["labels"]})
    return json.dumps(out)


def main() -> int:
    args = sys.argv[1:]
    if args[:1] == ["changed"]:
        print(changed(sys.stdin.read().split()))
    elif args[:1] == ["machines"]:
        print(machines())
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
