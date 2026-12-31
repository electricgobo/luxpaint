"""A small bright spot in the museum lights everything else: the shadows it throws, against the slow way that looks in 4096 directions from each place. Run from the project's folder.

  python light/tests/check_shadows.py [engine] [picture.png]      any Python with numpy; Pillow for the picture (ours above, the slow way below; west wall and floor)
"""
import json,subprocess,sys,tempfile,numpy as np
np.seterr(all='ignore')
eng=sys.argv[1] if len(sys.argv)>1 else 'target/release/engine'; room='examples/4 Museum.json'; dir=tempfile.mkdtemp()
sh=json.loads(subprocess.run([eng,'shape',room],capture_output=True,check=True).stdout); P=sh['patches']; F=sh['faces']; n=len(P); mid=np.array([p[0] for p in P]); nor=np.array([p[1] for p in P]); ok=np.array([p[5] for p in P]); area=np.array([p[4] for p in P])
r=np.hypot((mid[:,0]-1.5)/.6,(mid[:,2]-1.95)/.9); d=np.where((mid[:,1]>13.9)&(nor[:,1]<-.9)&ok,np.clip((1-r)*4,0,1)*1000,0).astype(np.float32); d.tofile(dir+'/d')
def ask(what,slow):
    print(subprocess.run([what,'truth',room,dir+'/d',dir+'/a',dir+'/b' if slow else '-','west','floor'],capture_output=True,text=True,check=True).stderr.strip()); return np.fromfile(dir+'/a',np.float32)
got=ask(eng,True); true=np.fromfile(dir+'/b',np.float32); start={f['name']:f['start'] for f in F}; at=0; pics=[]
for name,nxt in(('west','east'),('floor','ceiling')):
    k=np.arange(start[name],start[nxt]); g,t=got[at:at+len(k)],true[at:at+len(k)]; at+=len(k); o=ok[k]; off=np.abs(g-t)[o]/t[o].mean()
    print('%-6s mean %.2f, slow way %.2f lx (%+.1f %%); off by, in parts of the mean: half within %.1f %%, 95 of 100 within %.1f %%, worst %.0f %%'%(name,g[o].mean(),t[o].mean(),(g[o].mean()/t[o].mean()-1)*100,np.median(off)*100,np.quantile(off,.95)*100,off.max()*100))
    first=np.linalg.norm(mid[k]-mid[k[0]],axis=1); u=mid[k[1]]-mid[k[0]]; row=int(np.argmax(np.abs((mid[k]-mid[k[0]])@(u/np.linalg.norm(u)))))+1; pics.append([np.where(o,v,0).reshape(-1,row) for v in(g,t)])
if len(sys.argv)>2:
    from PIL import Image
    w,f=pics; f=[np.rot90(x) for x in f]; high=max(np.quantile(x[1],.98) for x in pics); rows=[]
    for i in(0,1):
        a,b=w[i][::-1],f[i][::-1]; W=max(a.shape[1],b.shape[1]); rows.append(np.vstack([np.pad(x,((1,1),(0,W-x.shape[1]))) for x in(a,b)]))
    im=np.clip(np.vstack(rows)/high,0,1)**(1/2.2)*255; Image.fromarray(im.astype(np.uint8)).resize((im.shape[1]*6,im.shape[0]*6),0).save(sys.argv[2])
