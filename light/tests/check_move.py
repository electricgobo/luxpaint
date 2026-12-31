"""One engine whose things are moved one after the other, against a fresh engine for each room: the light must be the same, only sooner. Run from the project's folder."""
import json,subprocess,sys,time,copy,numpy as np
eng=sys.argv[1] if len(sys.argv)>1 else 'target/release/engine'; room=json.load(open('examples/4 Museum.json')); sh=json.loads(subprocess.run([eng,'shape','examples/4 Museum.json'],capture_output=True).stdout); n=len(sh['patches']); F=sh['faces']; e=np.zeros(n,np.float32)
for f,g in zip(F,F[1:]):
    if f['name'] in('west','north'): e[f['start']:g['start']]=300
d=(e>0).astype(np.float32)
class E:
    def __init__(s,room): s.t=time.time(); s.w=subprocess.Popen([eng],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,env={'LUXPAINT_ROOM':json.dumps(room),'BUSY':'1'}); s.get(); s.ready=time.time()-s.t
    def get(s): h=json.loads(s.w.stdout.readline()); return h,np.frombuffer(s.w.stdout.read(4*h['floats']),np.float32) if h.get('floats') else None
    def move(s,room): s.t=time.time(); s.w.stdin.write(json.dumps({'room':room}).encode()+b'\n'); s.w.stdin.flush(); s.get(); s.ready=time.time()-s.t
    def ask(s,plan,data):
        data=np.concatenate(data).astype(np.float32); s.w.stdin.write(json.dumps({'id':1,'floats':len(data),'rules':[],'detail':1,'loosen':False,'plan':plan}).encode()+b'\n'+data.tobytes()); s.w.stdin.flush()
        while True:
            h,m=s.get()
            if h.get('stage')=='final' or h['kind']=='failed': s.all=time.time()-s.t; return h,m
a=E(room); h,m=a.ask([],[e,d]); plan=json.loads(h['plan']); print('first: room %.2f, light %.2f s'%(a.ready,a.all))
def step(what,r):
    a.move(r); h,m=a.ask(plan,[e,d,e,d]); b=E(r); g,k=b.ask(plan,[e,d,e,d]); b.w.kill(); off=abs(m-k)
    assert h['plan']==g['plan'] and off.max()<.01,'the light differs'
    print('%-22s kept: room %.2f, light %.2f s | fresh: room %.2f, light %.2f s | same lamps %s, off at most %.4f, mean %.6f of %.1f lx'%(what,a.ready,a.all,b.ready,b.all,h['plan']==g['plan'],off.max(),off.mean(),k.max()))
r=copy.deepcopy(room); T=r['things']; get=lambda s: next(t for t in T if t['shape']==s)
print({t['shape'] for t in T}); p=get('person'); p['x']+=.3; p['y']+=.4; step('person',r)
q=get('painting'); q['y']+=.35; step('painting',r)
p['deg']=p.get('deg',0)+40; step('person turned',r)
i=next((t for t in T if t['shape'] not in('person','painting')),None); i['x']+=.25; step(i['shape'],r)
q['w']*=1.02; step('painting wider',r)
a.w.kill()
