"""Makes app/people.json from the scans in people/original (Loïc Norgeot, CC BY 4.0, see license.txt there): picks the ten
standing people, simplifies each to 640 triangles, turns them to the front, gives them a real height and sorts the triangles so
that halves lie close together. Run from the project folder:
/Applications/Blender.app/Contents/MacOS/Blender --background --factory-startup --python people/make.py"""
import bpy, json, numpy as np
from pathlib import Path
HERE = Path(__file__).resolve().parent; O = str(HERE / "original") + "/"; WANT = 640
# number in the scan, turn to the front, height in metres
WHO = [("06", 180, 1.70), ("03", 0, 1.72), ("04", 270, 1.74), ("14", 225, 1.70), ("05", 90, 1.80), ("10", 90, 1.80), ("01", 270, 1.68), ("12", 0, 1.70), ("09", 70, 1.68), ("07", 90, 1.70)]


def load():
    g=json.load(open(O+"scene.gltf")); B=open(O+"scene.bin","rb").read(); out=[]
    def acc(i):
        a=g["accessors"][i]; v=g["bufferViews"][a["bufferView"]]; n={"SCALAR":1,"VEC2":2,"VEC3":3,"VEC4":4}[a["type"]]; t={5126:"<f4",5125:"<u4",5123:"<u2"}[a["componentType"]]
        size=np.dtype(t).itemsize*n; step=v.get("byteStride",size); o=v.get("byteOffset",0)+a.get("byteOffset",0)
        return np.stack([np.frombuffer(B,t,n,o+k*step) for k in range(a["count"])]) if step!=size else np.frombuffer(B,t,a["count"]*n,o).reshape(-1,n)
    def walk(i,M):
        n=g["nodes"][i]; L=np.eye(4)
        if "matrix" in n: L=np.array(n["matrix"],float).reshape(4,4).T
        else:
            S=np.diag([*n.get("scale",[1,1,1]),1]); x,y,z,w=n.get("rotation",[0,0,0,1]); R=np.eye(4); R[:3,:3]=[[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]]; T=np.eye(4); T[:3,3]=n.get("translation",[0,0,0]); L=T@R@S
        M=M@L
        if "mesh" in n:
            for p in g["meshes"][n["mesh"]]["primitives"]:
                if p.get("mode",4)!=4: continue
                P=acc(p["attributes"]["POSITION"]).astype(float); P=P@M[:3,:3].T+M[:3,3]; I=acc(p["indices"]).ravel() if "indices" in p else np.arange(len(P)); out.append((n.get("name") or g["meshes"][n["mesh"]].get("name"), P[I].reshape(-1,3,3)))
        for c in n.get("children",[]): walk(c,M)
    for r in g["scenes"][g.get("scene",0)]["nodes"]: walk(r,np.eye(4))
    return out
def parts(T):
    key={}; idx=np.array([key.setdefault(tuple(p),len(key)) for p in np.round(T.reshape(-1,3)/np.ptp(T.reshape(-1,3),0).max(),5).tolist()]).reshape(-1,3); up=list(range(len(key)))
    def f(a):
        while up[a]!=a: up[a]=up[up[a]]; a=up[a]
        return a
    for a,b,c in idx: up[f(a)]=f(b); up[f(b)]=f(c)
    r=np.array([f(a) for a in idx[:,0]]); return [T[r==k] for k in np.unique(r)]


def simplify(T):
    key = {}; I = [key.setdefault(tuple(p), len(key)) for p in np.round(T.reshape(-1, 3), 4).tolist()]
    F = [f for f in np.array(I).reshape(-1, 3).tolist() if len(set(f)) == 3]; m = bpy.data.meshes.new("p"); m.from_pydata(list(key), [], F); m.validate()
    o = bpy.data.objects.new("p", m); bpy.context.collection.objects.link(o); mod = o.modifiers.new("d", "DECIMATE"); mod.use_collapse_triangulate = True; r = WANT / len(m.polygons)
    for _ in range(6):
        mod.ratio = r; e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); e.calc_loop_triangles(); n = len(e.loop_triangles)
        if WANT - 2 <= n <= WANT: break
        r *= (WANT - .5) / n
    V = np.array([v.co[:] for v in e.vertices]); return np.array([V[list(t.vertices)] for t in e.loop_triangles])


def order(T):
    if len(T) <= 8: return T
    c = T.mean(1); T = T[np.argsort(c[:, np.argmax(np.ptp(c, axis=0))], kind="stable")]; h = len(T) // 2; return np.concatenate([order(T[:h]), order(T[h:])])


def middle(T): q = T.reshape(-1, 3); return T - [*((q.min(0) + q.max(0)) / 2)[:2], q[:, 2].min()]


scans = {name[:2]: T for name, T in load()}; out = []
for k, yaw, tall in WHO:
    T = max(parts(scans[k]), key=len); T = simplify(middle(np.stack([T[..., 0], -T[..., 2], T[..., 1]], -1)) / 100)
    a = np.radians(yaw); T = middle(T @ np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1]]).T); T = (T * tall / np.ptp(T[..., 2])).round(4)
    T = order(T[np.linalg.norm(np.cross(T[:, 1] - T[:, 0], T[:, 2] - T[:, 0]), axis=1) > 2e-7]); out.append(T.ravel().tolist()); print("person", k, len(T))
(HERE.parent / "app" / "people.json").write_text(json.dumps(out, separators=(",", ":")))
