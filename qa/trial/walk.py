"""A trial walk through setup and Settings in the running app."""
import os, sys, subprocess, tempfile, base64, platform, re
sys.path.insert(0, os.path.dirname(__file__))
from p import *
APP = os.environ['ISONOMIC_APP']; MAC = platform.system() == 'Darwin'
H = tempfile.mkdtemp(prefix='w-', dir='/tmp'); C = H + '/Capsule'
os.makedirs(C + '/settings'); os.chmod(H, 0o700)
open(C + '/capsule.json', 'w').write('{"format":1,"scratch":true}'); open(C + '/settings/start-at-login-off', 'w')
BAD = []; T0 = time.time()
MOD = 'cmd-'
class S: a = None; p = None
def start():
    s = H + '/port.sock'
    if os.path.exists(s): os.remove(s)
    e = dict(os.environ, ISONOMIC_CAPSULE_DIR=C, ISONOMIC_KEY_STORE='memory', ISONOMIC_UI_AUTOMATION_SOCKET=s, ISONOMIC_UI_AUTOMATION_LOG=H + '/port.jsonl')
    S.p = subprocess.Popen([APP], env=e, stdout=open(H + '/out', 'a'), stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
    S.a = P(s, 90); return S.a
def step(name, f):
    t = time.time()
    try: r = f(); print('OK   %-34s %5.1fs  %s' % (name, time.time() - t, '' if r is None else r), flush=True); return True
    except Exception as e:
        BAD.append(name); print('BAD  %-34s %5.1fs  %s' % (name, time.time() - t, str(e)[:500]), flush=True); return False
def left(): return subprocess.run(['pgrep', '-fl', C], capture_output=True, text=True).stdout
def quit_():
    t = time.time()
    try: S.a.call(call='key', keys='cmd-q')
    except Exception: pass
    S.p.wait(60); up = time.time() - t
    while os.path.exists(C) and lock() and time.time() - t < 90: time.sleep(.2)
    if lock(): raise RuntimeError('the engine still holds the Capsule')
    return 'window %.1fs, engine %.1fs' % (up, time.time() - t)
def lock():
    import fcntl
    try: f = open(C + '/run/engine.lock')
    except OSError: return False
    try: fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB); return False
    except OSError: return True
def kept(): return json.load(open(C + '/settings/apps/isonomic.json'))['settings']
def tab(t): S.a.click(lambda n: n.get('role') == 'Tab' and n.get('name') == t); time.sleep(.7)
def ids(pre): return [n['id'][len(pre):] for n in S.a.nodes() if (n.get('id') or '').startswith(pre)]
def picture(name):
    f = H + '/' + name + '.png'
    try: S.a.call(call='shot', path=f)
    except Exception as e:
        subprocess.run(['screencapture', '-x', f] if MAC else ['import', '-window', 'root', f])
    if MAC: subprocess.run(['sips', '-Z', '1100', '-s', 'format', 'jpeg', '-s', 'formatOptions', '45', f, '--out', f + '.jpg'], capture_output=True)
    else: subprocess.run(['convert', f, '-resize', '1100x', '-quality', '45', f + '.jpg'])
    if os.path.exists(f + '.jpg'):
        b = base64.b64encode(open(f + '.jpg', 'rb').read()).decode()
        print('PIC %s BEGIN' % name)
        for i in range(0, len(b), 4000): print('PIC %s %s' % (name, b[i:i + 4000]))
        print('PIC %s END' % name, flush=True)
def on(b, then, within, n=8):
    a = S.a
    for _ in range(n):
        try: a.call(call='act', action='click', target={'id': b, 'within': [within]})
        except Exception as e: why = e
        end = time.time() + 5
        while time.time() < end:
            m = a.match(then)
            if m and m[0]['state'].get('visible'): time.sleep(2); return
            time.sleep(.2)
    raise RuntimeError('stuck at %s' % b)
# --- setup, staying local
def setup():
    a = start(); a.wait('onboarding-new-account', 60); a.call(call='window', size=[1280, 800])
    on('onboarding-new-account', 'onboarding-terms', 'onboarding'); on('onboarding-accept', 'onboarding-sign-in', 'onboarding-terms')
    print('     sign-in buttons', [(n['id'], 'off' if n['state'].get('disabled') else 'on') for n in a.nodes() if n.get('id') in ('onboarding-email', 'onboarding-wallet', 'onboarding-local')])
    on('onboarding-local', 'onboarding-created', 'onboarding-sign-in'); on('onboarding-next', 'onboarding-models', 'onboarding-created'); time.sleep(2)
def setup_models():
    a = S.a; end = time.time() + 30
    while True:
        sw = [n for n in a.nodes() if n.get('role') == 'Switch' and 'onboarding-models' in n['path']]
        if sw or time.time() > end: break
        time.sleep(.5)
    picture('setup-models')
    r = '%d models, %d can be turned on, %d on' % (len(sw), sum(not n['state'].get('disabled') for n in sw), sum(bool(n['state'].get('checked')) for n in sw))
    for n in sw:
        if n['state'].get('checked'): a.call(call='act', action='click', target={'path': n['path']}); time.sleep(.3)
    return r
def setup_end():
    on('onboarding-next', 'onboarding-links', 'onboarding-models'); on('onboarding-next', 'onboarding-finish', 'onboarding-links')
    S.a.call(call='act', action='click', target={'id': 'onboarding-next', 'within': ['onboarding-finish']}); time.sleep(6)
    S.a = P(H + '/port.sock', 60); S.a.wait('Button:Send', 60); picture('chat')
# --- Settings
PAGES = ['General', 'Appearance', 'Keyboard shortcuts', 'Notifications', 'Account', 'Devices & sync', 'Models', 'Compute', 'Connectors', 'Memory', 'Skills', 'Dictionary', 'Privacy & permissions', 'Installed apps', 'Capsule & storage', 'Backups', 'Engine', 'Advanced', 'About & updates', 'Chat']
def find(k):
    # Rows below the window's edge are not in the tree until scrolled to.
    a = S.a
    for _ in range(25):
        if a.match(k): return a.wait(k)
        w, h = a.size(); t = [n for n in a.nodes() if n['state'].get('visible') and n['bounds']['x'] > 300 and n['bounds']['w'] > 5 and 130 < n['bounds']['y'] < h - 40]
        a.call(call='act', action='scroll', target={'path': t[len(t) // 2]['path']}, delta=[0, -200]); a.idle()
    return a.wait(k, 2)
def pages():
    for x in PAGES: go(S.a, x)
    return len(PAGES)
def gear(): S.a.click('Button:Settings'); S.a.wait(lambda n: n.get('role') == 'TreeItem', 5)
def shown(x): 
    def f(): go(S.a, x); time.sleep(1); picture(x.split()[0].lower())
    return f
def toggles():
    a = S.a; r = 0
    for pg, names in (('General', ['Confirm before quitting', 'Show Isonomic in the menu bar', 'Keep Isonomic running when the window is closed']), ('Notifications', ['Downloads finished or failed', 'Chat', 'Play a sound']), ('Appearance', ['Reduce motion']), ('Privacy & permissions', [])):
        go(a, pg)
        for n in names:
            k = 'Switch:' + n; b = find(k)['state'].get('checked')
            for want in (not b, b):
                a.click(k); time.sleep(.5)
                if bool(a.wait(k)['state'].get('checked')) != bool(want): raise RuntimeError('%s did not turn' % n)
            r += 1
    return '%d switches' % r
def dark(): go(S.a, 'Appearance'); tab('Dark'); t = S.a.call(call='window')['theme']; assert t == 'dark', t
def word():
    a = S.a; go(a, 'Dictionary'); a.click('settings.dictionary.add'); time.sleep(.8); a.type('Isonomic'); a.click('settings.dictionary.entry-dialog.save'); a.wait('settings.dictionary.word-0', 6)
def download():
    a = S.a; go(a, 'Models'); tab('Available'); m = 'settings.models.available.nomic-embed-text-v1-5-q4'; a.click(m + '.download'); seen = set(); end = time.time() + 180
    while time.time() < end:
        got = [i for i in ids(m)]; seen.update(got)
        if not got: break
        time.sleep(.4)
    tab('Installed'); picture('installed'); a.wait('settings.models.installed.nomic-embed-text-v1-5-q4', 20); return sorted(seen)
def cancel():
    a = S.a; go(a, 'Models'); tab('Available'); m = 'settings.models.available.gemma-4-e4b-it-qat-q4-0'; a.click(m + '.download'); time.sleep(3); i = ids(m); picture('downloading'); a.click(m + '.cancel'); a.wait(m + '.download', 20); return i
def remove():
    a = S.a; go(a, 'Models'); tab('Installed'); b = 'settings.models.installed.nomic-embed-text-v1-5-q4'; print('    ', ids(b)); a.click(b + '.remove'); time.sleep(.7); a.click(lambda n: (n.get('id') or '').endswith('dialog.confirm')); a.gone(b, 20)
def storage(): go(S.a, 'Capsule & storage'); time.sleep(1); picture('storage')
def provider(key, good):
    def f():
        a = S.a; go(a, 'Models'); tab('Providers'); D = 'settings.models.add-provider-dialog'
        a.click('settings.models.providers.add'); time.sleep(.8)
        def field(nm, t): n = a.wait(lambda n: n.get('role') in ('TextInput', 'PasswordInput') and n.get('name') == nm, 8); a.click(lambda m: m['path'] == n['path']); a.type(t)
        field('Name', 'Demo'); field('Address', 'http://127.0.0.1:8177/v1'); field('API key', key); a.click(D + '.confirm')
        if good: a.wait('settings.models.providers.demo', 15)
        else: a.wait(D + '.refused', 15); a.click(D + '.cancel'); a.gone(D, 5)
    return f
def provider_kept(): go(S.a, 'Models'); tab('Providers'); S.a.wait('settings.models.providers.demo', 20)
def provider_gone(): a = S.a; a.click('settings.models.providers.demo.remove'); time.sleep(.7); a.click(lambda n: (n.get('id') or '').endswith('dialog.confirm')); a.gone('settings.models.providers.demo', 10)
def connector():
    a = S.a; go(a, 'Connectors'); tab('Catalog'); a.click('settings.connectors.catalog.stripe.connect'); time.sleep(6); tab('Connected'); time.sleep(1); picture('connected'); return ids('settings.connectors.connected.')
def engine():
    a = S.a; go(a, 'Engine'); s = ids('settings.engine.service.'); a.click('settings.engine.restart.button'); time.sleep(.6); a.click('settings.engine.restart-dialog.confirm'); time.sleep(2); a.wait('settings.engine.service.postgres', 90); picture('engine'); return s
def again():
    start(); S.a.wait('Button:Settings', 60); assert not S.a.match('onboarding'), 'setup came again'
def held():
    k = kept(); assert k.get('appearance.mode') == 'dark', k; assert k.get('dictionary.words'), k; assert S.a.call(call='window')['theme'] == 'dark'; go(S.a, 'Dictionary'); S.a.wait('settings.dictionary.word-0', 10)
def reset(): a = S.a; go(a, 'Advanced'); find('settings.advanced.reset'); a.click('settings.advanced.reset'); time.sleep(.6); a.click('settings.advanced.reset-dialog.confirm'); time.sleep(1.5); return sorted(kept())
def answer():
    a = S.a; go(a, 'Models'); tab('Available'); m = 'settings.models.available.qwen3-5-0-8b-q4-k-m'
    last = lambda: (lambda n: (round(n['bounds']['x']), round(n['bounds']['y']), n['state'].get('visible')))(a.match(m + '.download')[0]); before = last(); w, h = a.size()
    t = [n for n in a.nodes() if n['state'].get('visible') and n['bounds']['x'] > 300 and n['bounds']['w'] > 5 and 130 < n['bounds']['y'] < h - 40]
    [a.call(call='act', action='scroll', target={'path': t[len(t) // 2]['path']}, delta=[0, -400]) for _ in range(12)]; a.idle(); time.sleep(.5); picture('scrolled')
    print('     scrolling moves the list: the last row from y=%s to y=%s, window %sx%s' % (before, last(), w, h), flush=True)
    if not a.match(m + '.download') or True:
        n = a.wait(lambda n: n.get('role') in ('TextInput', 'SearchInput') and n['bounds']['x'] > 300, 8); a.click(lambda q: q['path'] == n['path']); a.type('0.8B'); time.sleep(1)
    print('     the chat model', m, [i for i in ids('settings.models.available.') if i.endswith('.download')], flush=True)
    a.click(m + '.download'); end = time.time() + 600
    while ids(m) and time.time() < end: time.sleep(1)
    a.click('rail-button-com.isonomic.chat'); time.sleep(2)
    n = a.wait(lambda n: n.get('role') in ('TextInput', 'TextArea', 'MultilineTextInput') and n['bounds']['w'] > 300); a.click(lambda m: m['path'] == n['path']); a.type('Say hello in one word.'); time.sleep(.5); a.click('Button:Send'); t0 = time.time()
    while time.time() - t0 < 420 and (a.match('Button:Stop') or a.match(lambda n: n.get('name') == 'Thinking')): time.sleep(2)
    picture('answer'); words = [n.get('name') for n in a.nodes() if n.get('name') and n['bounds']['x'] > 300]
    assert not a.match('Button:Stop'), 'no answer in %.0fs' % (time.time() - t0)
    return 'answered in %.0fs: %s' % (time.time() - t0, words[:14])
llm = subprocess.Popen([sys.executable, os.path.dirname(os.path.abspath(__file__)) + '/llm.py'])
print(platform.platform(), 'capsule', C)
go_on = step('setup to the models step', setup) and step('setup, models', setup_models) and step('setup to Chat', setup_end)
if go_on:
    for name, f in (('Settings opens at the first press', gear), ('every page opens', pages), ('Models page', shown('Models')), ('Compute page', shown('Compute')), ('switches', toggles), ('dark', dark), ('a dictionary word', word), ('download a model', download), ('cancel a download', cancel), ('storage', storage), ('a provider with a wrong key', provider('bad-key', False)), ('a provider', provider('good-key', True)), ('connect a tool', connector), ('restart the engine', engine), ('a provider after a restart', provider_kept), ('quit', quit_), ('open again', again), ('kept over a restart', held), ('provider kept, then removed', lambda: (provider_kept(), provider_gone()) and None), ('remove a model', remove), ('reset all settings', reset)):
        if os.environ.get('NO_NET') and name in ('download a model', 'cancel a download', 'remove a model'): continue
        step(name, f)
    if os.environ.get('ANSWER'): step('a local answer in Chat', answer)
step('quit at the end', quit_)
llm.terminate()
print('took %.0fs; bad: %s' % (time.time() - T0, BAD))
print(open(H + '/out').read()[-1500:])
for f in ('window.log', 'engine.log'):
    try: print('==', f); print(open(C + '/logs/' + f).read()[-1800:])
    except OSError: pass
sys.exit(bool(BAD))
