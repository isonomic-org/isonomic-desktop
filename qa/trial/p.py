"""Work the running app over its port: p.py <socket> then lines of commands on stdin."""
import json,socket,sys,time
class P:
    def __init__(s,path,t=60):
        s.path=path; end=time.time()+t
        while True:
            try:
                s.k=socket.socket(socket.AF_UNIX); s.k.settimeout(60); s.k.connect(path); break
            except OSError:
                if time.time()>end: raise
                time.sleep(.1)
        s.f=s.k.makefile('rw')
    def raw(s,**k):
        s.f.write(json.dumps(k)+'\n'); s.f.flush(); l=s.f.readline()
        if not l: raise RuntimeError('gone')
        return json.loads(l)
    def call(s,**k):
        r=s.raw(**k)
        if not r.get('ok'): raise RuntimeError(str(r.get('error'))[:400])
        return r.get('result')
    def nodes(s,texts=True):
        out=[]
        def w(ns,d):
            for n in ns: n['d']=d; out.append(n); w(n.get('children') or [],d+1)
        w(s.call(call='tree',texts=texts)['nodes'],0); return out
    def match(s,key,ns=None):
        """id, or Role:Name, or a function"""
        ns=ns or s.nodes()
        if callable(key): return [n for n in ns if key(n)]
        if key[0]=='=': key=key[1:]; f=lambda n:n.get('id')==key
        elif ':' in key:
            r,_,nm=key.partition(':'); f=lambda n:n.get('role')==r and (n.get('name') or '')==nm
        else: f=lambda n:n.get('id')==key
        return [n for n in ns if f(n)]
    def wait(s,key,t=30):
        end=time.time()+t
        while True:
            m=s.match(key)
            if m: return m[0]
            if time.time()>end: raise RuntimeError('never there: %s'%(key,))
            time.sleep(.2)
    def gone(s,key,t=30):
        end=time.time()+t
        while s.match(key):
            if time.time()>end: raise RuntimeError('still there: %s'%(key,))
            time.sleep(.2)
    def size(s):
        c=s.call(call='window')['content']; return c['w'],c['h']
    def view(s,key):
        w,h=s.size()
        for _ in range(60):
            ns=s.nodes(); m=s.match(key,ns)
            if not m: raise RuntimeError('not there: %s'%(key,))
            n=m[0]; b=n['bounds']; mid=b['y']+b['h']/2
            if n['state'].get('visible') and 0<mid<h: return n
            near=[o for o in ns if o['state'].get('visible') and 0<o['bounds']['y']+o['bounds']['h']/2<h]
            def share(o):
                c=0
                for a,z in zip(o['path'].split('/'),n['path'].split('/')):
                    if a!=z: break
                    c+=1
                return c
            o=max(near,key=share)
            s.call(call='act',action='scroll',target={'path':o['path']},delta=[0,240 if mid<h/2 else -240]); s.idle()
        raise RuntimeError('never in view: %s'%(key,))
    def idle(s):
        s.raw(call='wait',until='idle',limit=4000)
    def click(s,key,t=30):
        s.wait(key,t); n=s.view(key)
        s.call(call='act',action='click',target={'path':n['path']}); s.idle(); return n
    def key(s,k): s.call(call='key',keys=k); s.idle()
    def type(s,t): s.call(call='type',text=t); s.idle()
    def shot(s,f):
        try: s.call(call='shot',path=f)
        except RuntimeError as e: print('no picture',e)
    def page(s,title):
        if not s.match(lambda n:n.get('role')=='TreeItem'): s.click('Button:Settings'); s.wait(lambda n:n.get('role')=='TreeItem')
        s.click('TreeItem:'+title); time.sleep(.6)
    def words(s,skip=('TreeItem',)):
        """what is drawn, without the sidebar"""
        o=[]
        for n in s.nodes():
            if n.get('role') in skip: continue
            nm=n.get('name'); st=n['state']; i=n.get('id') or ''
            if nm or n.get('value'):
                f=''.join(c for c,k in (('x','checked'),('D','disabled'),('.','visible')) if st.get(k))
                o.append('%s%s [%s] %s%s'%('  '*0,i[-60:],n.get('role') or '',(nm or '')[:200],(' = '+str(n['value'])[:120]) if n.get('value') else '')+(' {%s}'%f if f else ''))
        return '\n'.join(o)
def go(a,title):
    tree=lambda n:n.get('role')=='TreeItem'
    if not a.match(tree): a.click('Button:Settings'); a.wait(tree)
    _,h=a.size(); up=True
    for i in range(70):
        ns=a.nodes(); m=a.match('TreeItem:'+title,ns)
        if m:
            b=m[0]['bounds']; y=b['y']+b['h']/2
            if m[0]['state'].get('visible') and 90<y<h-20:
                a.call(call='act',action='click',target={'path':m[0]['path']}); a.idle(); time.sleep(.7); return
            d=200 if y<=90 else -200
        else: d=6000 if i==0 else -300
        t=[n for n in ns if tree(n) and n['state'].get('visible') and 100<n['bounds']['y']<h-40]
        a.call(call='act',action='scroll',target={'path':t[len(t)//2]['path']},delta=[0,d]); a.idle()
    raise RuntimeError('no page '+title)
def mine(a):
    for n in a.nodes():
        d=n.get('id') or ''
        if d.startswith('settings.') or (n.get('role') in('Switch','Button','Tab','TextInput') and not d.startswith(('rail-','caret','tab-close','strip'))):
            if d.endswith('.why'): continue
            print('  ',d[-60:],n.get('role') or '',repr((n.get('name') or '')[:90]),'DIS' if n['state'].get('disabled') else '','on' if n['state'].get('checked') else '')
