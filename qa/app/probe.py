#!/usr/bin/env python3
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
"""Can this machine open the check build and drive it over its port?

  python3 -I qa/app/probe.py <window program> <output folder>

Prints one line a question and writes them to <output>/probe.md. Exits 1 only
when the window cannot be driven at all.
"""
import json, os, pathlib, platform, shutil, socket, subprocess, sys, tempfile, time

program, out = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve()
out.mkdir(parents=True, exist_ok=True)
work = pathlib.Path(tempfile.mkdtemp(prefix="iso", dir="/tmp")).resolve()
capsule = work / "Capsule"
(capsule / "settings").mkdir(parents=True)
(capsule / "capsule.json").write_text('{\n  "format": 1,\n  "scratch": true\n}\n')
(capsule / "settings" / "setup-done").write_text("")
(capsule / "settings" / "start-at-login-off").write_text("")
where = work / "port.sock"
rows = []


def say(question, answer):
    rows.append((question, answer))
    print(f"{question}: {answer}", flush=True)


env = dict(os.environ, ISONOMIC_CAPSULE_DIR=str(capsule), ISONOMIC_KEY_STORE="memory",
           ISONOMIC_SETTINGS="1", ISONOMIC_UI_AUTOMATION_SOCKET=str(where),
           ISONOMIC_UI_AUTOMATION_LOG=str(out / "port.jsonl"))
started = time.monotonic()
errors = open(out / "window.stderr", "w")
app = subprocess.Popen([str(program)], env=env, stdout=errors, stderr=errors)
link = None


class Refused(Exception):
    pass


def call(name, **args):
    link.sendall((json.dumps({"id": name, "call": name, **args}) + "\n").encode())
    line = answers.readline()
    if not line:
        raise Refused("the port closed")
    answer = json.loads(line)
    if not answer["ok"]:
        raise Refused(answer["error"])
    return answer["result"]


def attempt(question, does):
    try:
        say(question, does())
        return True
    except (Refused, OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
        say(question, f"NO: {error}")
        return False


def ids(nodes):
    for node in nodes:
        yield node
        yield from ids(node.get("children", []))


def run(*command):
    ran = subprocess.run(command, capture_output=True, text=True, timeout=60)
    if ran.returncode:
        raise Refused((ran.stderr or ran.stdout).strip()[:300])
    return ran.stdout.strip()


def script(text):
    return run("osascript", "-e", text)


say("machine", f"{platform.platform()} {platform.machine()}")
while time.monotonic() - started < 90 and app.poll() is None:
    try:
        link = socket.socket(socket.AF_UNIX)
        link.connect(str(where))
        break
    except OSError:
        link = None
        time.sleep(0.05)
if link is None:
    say("the port opens", f"NO: exit {app.poll()} after {time.monotonic() - started:.1f} s")
else:
    link.settimeout(60)
    answers = link.makefile()
    say("the port opens", f"yes, {time.monotonic() - started:.2f} s after launch")

works = link is not None
if works:
    works &= attempt("hello", lambda: ", ".join(call("hello")["calls"]))
    attempt("window", lambda: json.dumps(call("window")))

    def tree():
        found = call("tree", texts=True)
        (out / "tree.json").write_text(json.dumps(found, indent=1))
        return f"{found['count']} elements, {len(found['texts'])} texts"
    works &= attempt("tree", tree)

    def click():
        def rail():
            return [n for n in ids(call("tree")["nodes"]) if "ettings" in (n.get("name") or "")]
        found = rail()
        if not found:
            raise Refused("nothing is called Settings")
        before = call("tree")["count"]
        call("act", target={"path": found[0]["path"]}, action="click")
        call("wait", until="idle", limit=15000)
        return f"clicked {found[0]['path']}: {before} elements before, {call('tree')['count']} after"
    works &= attempt("act", click)
    attempt("shot", lambda: json.dumps(call("shot", path=str(out / "shot.png"))))
    attempt("resize", lambda: json.dumps([call("window", size=[900, 700])["content"], call("window", size=[1440, 900])["content"]]))

    def engine():
        for _ in range(60):
            log = capsule / "logs" / "engine.log"
            if log.exists() and log.stat().st_size:
                return "it writes its log: " + log.read_text(errors="replace").splitlines()[0][:160]
            time.sleep(1)
        raise Refused("no engine log after 60 s")
    attempt("the engine starts", engine)

    if sys.platform == "darwin":
        attempt("screen capture by the system", lambda: run("screencapture", "-x", str(out / "screen.png")) or f"{(out / 'screen.png').stat().st_size} bytes")
        target = f'tell application "System Events" to tell (first process whose unix id is {app.pid})'
        attempt("bring to the front", lambda: script(f"{target} to set frontmost to true") or "yes")
        attempt("accessibility read", lambda: script(f"{target}\n get {{role, title, description}} of every UI element of window 1\n end tell")[:300])
        attempt("accessibility read, whole window", lambda: f"{script(f'{target}' + chr(10) + ' count (entire contents of window 1)' + chr(10) + 'end tell')} elements")

        def key():
            focus = call("tree")["focus"]
            seen = set()
            for _ in range(3):
                script('tell application "System Events" to key code 48')
                time.sleep(0.5)
                seen.add(call("tree")["focus"])
            if seen == {focus}:
                raise Refused("Tab was accepted by the system and did not move the focus")
            return f"Tab moved the focus {len(seen)} times"
        attempt("system key press", key)
        attempt("system menu key", lambda: (script(f'{target} to set frontmost to true'), script('tell application "System Events" to keystroke "q" using command down'), app.wait(30), f"Cmd-Q ends it, exit {app.returncode}")[-1])

if app.poll() is None:
    app.terminate()
    try:
        app.wait(15)
    except subprocess.TimeoutExpired:
        app.kill()
logs = capsule / "logs"
if logs.is_dir():
    shutil.copytree(logs, out / "logs", dirs_exist_ok=True)
subprocess.run(["pkill", "-f", str(capsule)], check=False)
with open(out / "probe.md", "w") as table:
    table.write("| Question | Answer |\n| --- | --- |\n")
    for question, answer in rows:
        table.write(f"| {question} | {str(answer).replace('|', '/').replace(chr(10), ' ')} |\n")
sys.exit(0 if works else 1)
