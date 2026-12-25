"""What needs the system itself: pickers, a linked folder, diagnostics, notices, start at login."""
import os
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'walk.py')).read()
exec(src[:src.index('\nllm = ')])
import signal
def osa(s, t=40):
    r = subprocess.run(['osascript', '-e', s], capture_output=True, text=True, timeout=t)
    if r.returncode: raise RuntimeError('osascript: ' + r.stderr.strip()[:300])
    return r.stdout.strip()
def screen(name):
    f = H + '/' + name + '.png'; subprocess.run(['screencapture', '-x', f])
    subprocess.run(['sips', '-Z', '1100', '-s', 'format', 'jpeg', '-s', 'formatOptions', '45', f, '--out', f + '.jpg'], capture_output=True)
    if os.path.exists(f + '.jpg'):
        b = base64.b64encode(open(f + '.jpg', 'rb').read()).decode(); print('PIC %s BEGIN' % name)
        for i in range(0, len(b), 4000): print('PIC %s %s' % (name, b[i:i + 4000]))
        print('PIC %s END' % name, flush=True)
def ours(): return S.p.pid
def front(): osa('tell application "System Events" to set frontmost of (first process whose unix id is %d) to true' % ours()); time.sleep(.6)
def away(): osa('tell application "Finder" to activate'); time.sleep(1)
def panel(path=None, name=None, pic=None):
    """Answer the system's open or save panel."""
    time.sleep(2); front()
    if pic: screen(pic)
    if path:
        osa('tell application "System Events" to keystroke "g" using {command down, shift down}'); time.sleep(1.5)
        osa('tell application "System Events" to keystroke "%s"' % path); time.sleep(1.5); osa('tell application "System Events" to key code 36'); time.sleep(1.5)
    osa('tell application "System Events" to key code 36'); time.sleep(2)
SAVE = H + '/Saved here'; LINK = H + '/Linked'
for d in (SAVE, LINK): os.makedirs(d)
open(LINK + '/plan.txt', 'w').write('a plan')
real = lambda p: os.path.realpath(p)
def folder():
    a = S.a; go(a, 'General'); find('settings.general.files-folder.change'); a.click('settings.general.files-folder.change'); panel(SAVE, pic='picker'); time.sleep(1); picture('general')
    k = kept().get('general.files_folder') or kept(); assert isinstance(k, str) and real(k) == real(SAVE), k
def cancelled():
    a = S.a; go(a, 'General'); find('settings.general.files-folder.change'); a.click('settings.general.files-folder.change'); time.sleep(2); front(); osa('tell application "System Events" to key code 53'); time.sleep(1.5)
    assert real(kept()['general.files_folder']) == real(SAVE)
def diagnostics():
    a = S.a; go(a, 'Engine'); b = 'settings.engine.diagnostics.button'; find(b); a.click(b); panel(pic='save-panel'); time.sleep(2); picture('engine-saved')
    got = os.listdir(SAVE); assert got, 'nothing saved in the chosen folder'; t = open(SAVE + '/' + got[0]).read(); return '%s, %d bytes, starts %r' % (got, len(t), t[:80])
def words_out():
    word(); a = S.a; b = lambda n: (n.get('id') or '').startswith('settings.dictionary.export'); find(b); a.click(b); panel(); time.sleep(1); got = [f for f in os.listdir(SAVE)]; assert len(got) == 2, got; return got
def link():
    a = S.a; go(a, 'Chat'); b = lambda n: (n.get('id') or '').endswith('.link-folder'); find(b); a.click(b); panel(LINK, pic='link-panel'); time.sleep(2); picture('chat-linked')
    r = [n['id'] for n in a.nodes() if '.folders.' in (n.get('id') or '')]; assert any(i.endswith('.unlink') for i in r), r; return r
def link_kept():
    go(S.a, 'Chat'); S.a.wait(lambda n: (n.get('id') or '').endswith('.unlink'), 15)
def unlink():
    a = S.a; b = lambda n: (n.get('id') or '').endswith('.unlink'); a.click(b); time.sleep(1.5)
    c = [n for n in a.nodes() if (n.get('id') or '').endswith('dialog.confirm')]
    if c: a.click(lambda n: (n.get('id') or '').endswith('dialog.confirm')); time.sleep(1)
    a.gone(b, 10); assert os.path.exists(LINK + '/plan.txt')
def by_hand():
    a = S.a; go(a, 'About & updates'); b = lambda n: (n.get('name') or '').startswith('Report a problem'); find(b); front(); a.click(b); a.wait('report-by-hand', 8); time.sleep(.6); a.type("It didn't open the list"); picture('by-hand'); a.click('report-by-hand-next'); a.wait('report-notice', 8); picture('by-hand-notice'); a.click('report-show'); a.wait('report-bytes', 8); time.sleep(.5); picture('by-hand-bytes'); a.click('report-back'); time.sleep(.6); a.click('report-keep'); a.gone('report-notice', 8)
    d = C + '/reports/pending'; f = os.listdir(d); t = json.load(open(d + '/' + f[-1])); return f, t['description'], t['kind']
def notify_buttons():
    return osa('''tell application "System Events"
 set o to ""
 repeat with p in (processes whose name is "NotificationCenter" or name is "UserNotificationCenter")
  repeat with w in windows of p
   repeat with e in (entire contents of w)
    try
     set o to o & (class of e as text) & "|" & (description of e as text) & "|" & (value of e as text) & linefeed
    on error
     try
      set o to o & (class of e as text) & "|" & (description of e as text) & linefeed
     end try
    end try
   end repeat
  end repeat
 end repeat
 return o
end tell''', 60)
def notice(content, pic):
    def f():
        a = S.a; front(); go(a, 'Notifications')
        k = 'Switch:Show content in notifications'; n = find(k)
        if bool(n['state'].get('checked')) != content: a.click(k); time.sleep(.5)
        go(a, 'Models'); tab('Available'); m = 'settings.models.available.nomic-embed-text-v1-5-q4'; a.click(m + '.download'); away(); end = time.time() + 180
        while ids(m) and time.time() < end: time.sleep(.5)
        time.sleep(3); screen(pic)
        try: print('     center:', notify_buttons().replace('\n', ' / ')[:900])
        except Exception as e: print('     center:', str(e)[:300])
    return f
def allow():
    r = osa('''tell application "System Events"
 repeat with p in (processes whose name is "NotificationCenter" or name is "UserNotificationCenter")
  repeat with w in windows of p
   repeat with e in (entire contents of w)
    try
     repeat with x in actions of e
      if description of x is "Allow" then
       perform x
       return "allowed by its action"
      end if
     end repeat
     if class of e is button and (name of e is "Allow" or description of e is "Allow") then
      click e
      return "allowed by its button"
     end if
    end try
   end repeat
  end repeat
 end repeat
 return "no Allow found"
end tell''', 90); time.sleep(3); screen('after-allow'); return r
def model_off():
    front(); remove()
def press_notice():
    r = osa('''tell application "System Events"
 repeat with p in (processes whose name is "NotificationCenter")
  repeat with w in windows of p
   repeat with e in (entire contents of w)
    try
     if (subrole of e is "AXNotificationCenterAlert") or (subrole of e is "AXNotificationCenterBanner") then
      perform action "AXPress" of e
      return "pressed"
     end if
    end try
   end repeat
  end repeat
 end repeat
 return "no notice found"
end tell''', 90); time.sleep(3); screen('after-press'); return r, S.a.call(call='window')
# --- start at login: the app as a person opens it, with no port
AG = os.path.expanduser('~/Library/LaunchAgents/com.isonomic.engine.plist'); DOM = 'gui/%d/com.isonomic.engine' % os.getuid()
def listed(): return subprocess.run(['launchctl', 'print', DOM], capture_output=True, text=True)
def plain():
    e = dict(os.environ, ISONOMIC_CAPSULE_DIR=C, ISONOMIC_KEY_STORE='memory')
    for k in list(e):
        if k.startswith('ISONOMIC_UI'): del e[k]
    S.p = subprocess.Popen([APP], env=e, stdout=open(H + '/out', 'a'), stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
def close():
    front(); osa('tell application "System Events" to keystroke "q" using command down'); S.p.wait(60); end = time.time() + 40
    while lock() and time.time() < end: time.sleep(.3)
    assert not lock(), 'the engine still runs'
def login_on():
    os.remove(C + '/settings/start-at-login-off'); plain(); time.sleep(15); assert os.path.exists(AG), 'no login item'
    p = listed(); assert p.returncode == 0, p.stderr; screen('opened-plain'); close(); assert listed().returncode == 0, 'gone after quitting'
    return [l.strip() for l in listed().stdout.splitlines() if 'state =' in l or 'last exit' in l][:3]
def login_starts():
    assert not lock(); r = subprocess.run(['launchctl', 'kickstart', DOM], capture_output=True, text=True); assert r.returncode == 0, r.stderr; end = time.time() + 40
    while not lock() and time.time() < end: time.sleep(.3)
    assert lock(), 'the engine did not start'; w = subprocess.run(['pgrep', '-f', 'MacOS/isonomic-desktop'], capture_output=True, text=True).stdout.split(); assert not w, 'a window opened'
    return 'the engine runs, no window'
def login_window():
    plain(); time.sleep(12); assert S.p.poll() is None; assert lock(); close()
def login_off():
    open(C + '/settings/start-at-login-off', 'w'); plain(); time.sleep(10); assert not os.path.exists(AG), 'still there'; assert listed().returncode != 0, 'still loaded'; close()
print(platform.platform(), 'capsule', C)
if step('setup to the models step', setup) and step('setup, models', setup_models) and step('setup to Chat', setup_end):
    for name, f in (('Settings opens', gear), ('choose where files are saved', folder), ('the picker, cancelled', cancelled), ('save diagnostics there', diagnostics), ('export the words there', words_out), ('link a folder to Chat', link), ('report a problem by hand', by_hand),
                    ('first notice', notice(False, 'first-notice')), ('allow notices', allow), ('remove the model', model_off), ('a notice without content', notice(False, 'notice-plain')), ('remove the model again', model_off), ('a notice with content', notice(True, 'notice-content')), ('press the notice', press_notice),
                    ('quit', quit_), ('open again', again), ('the folder is still linked', link_kept), ('unlink it', unlink), ('quit again', quit_),
                    ('start at login turns on', login_on), ('the login item starts the engine', login_starts), ('the window joins that engine', login_window), ('start at login turns off', login_off)):
        if not step(name, f) and S.a and not name.startswith(('quit', 'start at', 'the login', 'the window')):
            try: screen('bad-' + re.sub(r'\W+', '-', name))
            except Exception: pass
            try: osa('tell application "System Events" to key code 53')
            except Exception: pass
if S.p and S.p.poll() is None: S.p.terminate()
print('took %.0fs; bad: %s' % (time.time() - T0, BAD)); print(open(H + '/out').read()[-1500:])
for f in ('window.log', 'engine.log'):
    try: print('==', f); print(open(C + '/logs/' + f).read()[-1800:])
    except OSError: pass
sys.exit(bool(BAD))
