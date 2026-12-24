"""Notices, with the app opened the way a person opens it."""
import os
w2 = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'walk2.py')).read()
exec(w2[:w2.index('\nprint(platform.platform()')])
BUNDLE = APP[:APP.index('.app/') + 4]
class Opened:
    def __init__(s, pid): s.pid = pid
    def poll(s):
        try: os.kill(s.pid, 0); return None
        except OSError: return 0
    def wait(s, t):
        end = time.time() + t
        while s.poll() is None:
            if time.time() > end: raise RuntimeError('still runs')
            time.sleep(.1)
    def terminate(s): os.kill(s.pid, signal.SIGTERM)
def start():
    s = H + '/port.sock'
    if os.path.exists(s): os.remove(s)
    c = ['open', '-n', BUNDLE, '--stdout', H + '/out', '--stderr', H + '/out']
    for k, v in dict(ISONOMIC_CAPSULE_DIR=C, ISONOMIC_KEY_STORE='memory', ISONOMIC_UI_AUTOMATION_SOCKET=s, ISONOMIC_UI_AUTOMATION_LOG=H + '/port.jsonl', RUST_LOG='info').items(): c += ['--env', k + '=' + v]
    subprocess.run(c, check=True); S.a = P(s, 90)
    S.p = Opened(int(subprocess.run(['pgrep', '-n', '-f', 'MacOS/isonomic-desktop'], capture_output=True, text=True).stdout.split()[0])); return S.a
def syslog(tag):
    r = subprocess.run(['log', 'show', '--last', '2m', '--style', 'compact', '--info', '--predicate', '(subsystem == "com.apple.UserNotifications" OR process == "usernoted" OR process == "NotificationCenter") AND eventMessage CONTAINS[c] "isonomic"'], capture_output=True, text=True).stdout
    print('     log %s' % tag); print('\n'.join(l[:330] for l in r.splitlines()[-25:]), flush=True)
def is_open():
    subprocess.run('codesign -dv "%s" 2>&1 | head -8; /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "%s"' % (BUNDLE, BUNDLE), shell=True)
def pend(tag):
    d = C + '/reports/pending'
    print('     pending', tag, [(f, json.load(open(d + '/' + f)).get('message')) for f in sorted(os.listdir(d)) if f.endswith('.json')], [n.get('name') for n in S.a.nodes() if n.get('role') in ('Dialog', 'Heading', 'Label', 'AlertDialog')][:8], flush=True)
def keep():
    a = S.a; seen = []; pend('before'); end = time.time() + 6
    while time.time() < end and (len(seen) < 4 or len(set(seen[-4:])) > 1): b = a.view('report-keep')['bounds']; seen.append((round(b['x']), round(b['y']))); time.sleep(.25)
    print('     the button stood at', seen); a.click('report-keep')
    try: a.gone('report-notice', 8)
    except Exception: pend('after a press'); time.sleep(1); a.click('report-keep'); a.gone('report-notice', 8); raise RuntimeError('a second press was needed')
def by_hand_slow():
    src = w2[w2.index('def by_hand'):w2.index('def notify_buttons')].replace("a.click('report-keep'); a.gone('report-notice', 8)", "keep()")
    g = globals(); exec(src, g); return g['by_hand']()
def big():
    a = S.a; front(); go(a, 'Models'); tab('Available')
    m = next(n['id'] for n in a.nodes() if (n.get('id') or '').startswith('settings.models.available.') and 'moe' in n['id'] and n['id'].endswith('.download'))
    now = lambda: time.strftime('%H:%M:%S'); print('     pressed', m, now()); a.click(m); away(); print('     away', now(), 'still going', bool(ids(m[:-9])), flush=True)
    end = time.time() + 180
    while ids(m[:-9]) and time.time() < end: time.sleep(.2)
    print('     ended', now()); time.sleep(3)
def link_kept():
    a = S.a; front(); time.sleep(2)
    if a.match('report-notice'): print('     the kept report is asked about again'); keep()
    go(a, 'Chat'); a.wait(lambda n: (n.get('id') or '').endswith('.unlink'), 15)
def logged(f, tag):
    def g(): r = f(); syslog(tag); return r
    return g
def login_off():
    open(C + '/settings/start-at-login-off', 'w'); plain(); time.sleep(10); assert not os.path.exists(AG), 'still there'; close()
print(platform.platform(), 'capsule', C); step('the bundle', is_open)
if step('setup to the models step', setup) and step('setup, models', setup_models) and step('setup to Chat', setup_end):
    for name, f in (('Settings opens', gear), ('link a folder to Chat', link), ('report a problem by hand', by_hand_slow), ('quit', quit_), ('open again', again), ('the folder is still linked', link_kept), ('unlink it', unlink), ('quit again', quit_)):
        step(name, f)
if S.p and S.p.poll() is None: S.p.terminate()
print('took %.0fs; bad: %s' % (time.time() - T0, BAD)); print(open(H + '/out').read()[-2500:])
sys.exit(bool(BAD))
