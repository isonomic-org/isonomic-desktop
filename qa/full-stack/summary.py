# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
"""The full-stack results as Markdown, the latest verdict of each item.

    summary.py results.jsonl                 the tables
    summary.py --left results.jsonl ids.txt  how many catalogue models
                                             have no verdict yet
"""

import json
import sys


def latest(path):
    items = {}
    try:
        with open(path, encoding="utf-8") as lines:
            for line in lines:
                line = line.strip()
                if line:
                    row = json.loads(line)
                    items[(row["suite"], row["item"])] = row
    except FileNotFoundError:
        pass
    return items


def main(argv):
    if argv[:1] == ["--left"]:
        done = {item for suite, item in latest(argv[1]) if suite == "model"}
        try:
            with open(argv[2], encoding="utf-8") as ids:
                wanted = [i.strip() for i in ids if i.strip()]
        except FileNotFoundError:
            wanted = ["?"]
        print(len([i for i in wanted if i not in done]))
        return
    items = latest(argv[0])
    suites = []
    for suite, _ in items:
        if suite not in suites:
            suites.append(suite)
    for suite in suites:
        rows = [r for (s, _), r in items.items() if s == suite]
        counts = {}
        for r in rows:
            counts[r["verdict"]] = counts.get(r["verdict"], 0) + 1
        tally = ", ".join(f"{n} {v}" for v, n in sorted(counts.items()))
        print(f"### {suite} ({tally})\n")
        print("| Item | Verdict | Seconds | Detail |")
        print("| --- | --- | --- | --- |")
        for r in rows:
            detail = r["detail"].replace("|", "/").replace("\n", " ")
            print(f"| {r['item']} | {r['verdict']} | {r['secs']} | {detail} |")
        print()


if __name__ == "__main__":
    main(sys.argv[1:])
