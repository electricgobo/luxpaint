"""The same rooms and lamps in Radiance (Lawrence Berkeley National Laboratory) and in our engine, compared place by place.

  python light/tests/compare_radiance.py room.json name [patches] [ambient divisions]
Radiance is only run, nothing of it is built in. It lies in .tools/radiance/radiance (6.0 patch 4, macOS arm64, from github.com/LBNL-ETA/Radiance, not in git).
Five of the seven lamps of `engine light`: both spots, the line, the pendant, the uplight. Our strips are a formula for a wall and no lamp Radiance could have, so they are left out.
Every lamp is a real small thing there: a ball of 1 cm with the same candela in every direction, or a glowing band 2 cm wide. Both sides only share the room and the candela.
Patches are drawn by chance, large areas more often; each is asked at four places. Patches partly hidden in something are left out and counted.
"""
import json, math, os, pathlib, subprocess, sys, tempfile, numpy as np
HERE = pathlib.Path(__file__).resolve().parents[2]; RAD = HERE / ".tools/radiance/radiance"; LUM = np.array([0.2126, 0.7152, 0.0722])
env = {**os.environ, "PATH": f"{RAD}/bin:{os.environ['PATH']}", "RAYPATH": f"{RAD}/lib"}
room, name = sys.argv[1], sys.argv[2]; many = int(sys.argv[3]) if len(sys.argv) > 3 else 300; rays = sys.argv[4] if len(sys.argv) > 4 else "1024"
dir = pathlib.Path(tempfile.mkdtemp()); engine = str(HERE / "target/release/engine")
shape = json.loads(subprocess.run([engine, "shape", room], capture_output=True, check=True).stdout); W, D, H = shape["size"]
subprocess.run([engine, "light", room, dir / "ours.bin"], check=True, capture_output=True)
P = shape["patches"]; n = len(P); mid, nor, eu, ev = (np.array([p[k] for p in P]) for k in range(4)); area = np.array([p[4] for p in P]); usable, cut, tri = (np.array([p[k] for p in P]) for k in (5, 6, 7))
ours = np.fromfile(dir / "ours.bin", np.float32).reshape(7, 4 * n); direct = ours[:, :n]; total = ours[:, n:].reshape(7, n, 3)

num = lambda v: " ".join(f"{x:.6g}" for x in v); rad = []
for k, f in enumerate(shape["faces"]):
    c, u, v = (np.array(f[a]) for a in ("corner", "u", "v")); rad.append(f"void plastic m{k} 0 0 5 {num(f['rgb'])} 0 0")
    if f["form"] == "Ball": rad.append(f"m{k} sphere f{k} 0 0 4 {num(c)} {np.linalg.norm(u):.6g}"); continue
    q = [c, c + u, c + v] if f["form"] == "Triangle" else [c, c + u, c + u + v, c + v]; rad.append(f"m{k} polygon f{k} 0 0 {3 * len(q)} " + " ".join(num(x) for x in q))
(dir / "lamp.cal").write_text("{ candela of our lamps; D is where the ray goes, so the light comes the other way }\n"
    "ang = Acos(-(Dx*A1 + Dy*A2 + Dz*A3));\nclip(x) = if(x, if(1 - x, x, 1), 0);\ncrisp = 1000 * clip((A4 - ang) / (A4 * 0.52));\ngentle = 1000 * clip(1 - (ang/A4)*(ang/A4))^2;\npend = 200 * (A4 + (1 - A4) * 4 * clip(Dz));\n")
R = 0.01
def ball(what, at, axis, c):
    a = np.array(axis, float); a /= np.linalg.norm(a); g = 1 / (math.pi * R * R)
    return f"void brightfunc p 2 {what} {dir}/lamp.cal 0 4 {num(a)} {c}\np light l 0 0 3 {g} {g} {g}\nl sphere s 0 0 4 {num(at)} {R}\n"
x0, x1, y, z = W / 2 - 1.2, W / 2 + 1.2, D / 2, H - 0.5; g = 300 / 0.02
lamps = {0: ("narrow spot", ball("crisp", (W * .4, D * .45, H - .1), (.1, .2, -1), math.radians(18))), 1: ("wide spot, tilted", ball("gentle", (W * .6, D * .6, H - .1), (.55, -.3, -1), math.radians(30))),
    3: ("line", f"void light l 0 0 3 {g} {g} {g}\nl polygon s 0 0 12 {num([x0, y - .01, z, x0, y + .01, z, x1, y + .01, z, x1, y - .01, z])}\n"), 4: ("pendant", ball("pend", (W * .35, D * .3, H - 1.2), (0, 0, -1), .5)), 5: ("uplight", ball("crisp", (W * .8, D * .2, .1), (0, 0, 1), math.radians(25)))}

ok = usable & ~cut; pick = np.random.default_rng(1).choice(n, min(many, int(ok.sum())), replace=False, p=area * ok / (area * ok).sum()); lift = nor[pick] * 1e-3
spots = [(-.25, -.25), (.25, -.25), (-.25, .25), (.25, .25)]; ask = np.stack([mid[pick] + lift + (np.where(tri[pick], .4, 1)[:, None] * (eu[pick] * a + ev[pick] * b)) for a, b in spots], 1); on = np.hstack([ask.reshape(-1, 3), np.repeat(nor[pick], 4, 0)])
text = "\n".join(num(r) for r in on) + "\n"; result = {}
for k, (what, lamp) in lamps.items():
    (dir / f"{k}.rad").write_text("\n".join(rad) + "\n" + lamp); oct = subprocess.run(["oconv", "-f", f"{k}.rad"], cwd=dir, env=env, capture_output=True, check=True).stdout; (dir / f"{k}.oct").write_bytes(oct)
    def trace(*more): return np.array(subprocess.run(["rtrace", "-h", "-I", "-ov", "-ds", ".02", "-dt", "0", "-dc", "1", "-dj", "0", "-n", "2", *more, f"{k}.oct"], cwd=dir, env=env, input=text, capture_output=True, text=True, check=True).stdout.split(), float).reshape(-1, 4, 3).mean(1) @ LUM
    theirs = trace("-ab", "10", "-aa", "0", "-ad", rays, "-as", "0", "-lr", "-12", "-lw", "1e-5"); first = trace("-ab", "0"); mine, mine1 = total[k][pick] @ LUM, direct[k][pick]
    # what bounces is compared by itself too: it is what an engine has to work out, the direct light is nearly a formula
    off = np.abs(mine - theirs) / np.maximum(theirs, .05 * theirs.mean()); result[what] = dict(mean=mine.mean() / theirs.mean() - 1, bounced=(mine - mine1).mean() / (theirs - first).mean() - 1, direct=mine1.mean() / max(first.mean(), 1e-9) - 1, typical=float(np.median(off)), nine=float(np.quantile(off, .9)), worst=float(off.max()))
    if os.environ.get("WHERE"):      # the places furthest off: which surface, where, both numbers, direct and all
        name_of = lambda k: next(f["name"] for f in shape["faces"][::-1] if f["start"] <= k)
        for j in np.argsort(-off)[:int(os.environ["WHERE"])]: print(f"    {name_of(pick[j]):14} at {num(mid[pick[j]]):28} radiance {first[j]:8.2f} {theirs[j]:8.2f}   ours {mine1[j]:8.2f} {mine[j]:8.2f}")
    r = result[what]; print(f"{name:12} {what:18} radiance {theirs.mean():7.2f} lx  ours {mine.mean():7.2f} lx  {r['mean']:+6.1%}   direct {r['direct']:+6.1%}  bounced {r['bounced']:+6.1%}   one place: half within {r['typical']:.1%}, nine in ten within {r['nine']:.1%}, worst {r['worst']:.0%}", flush=True)
print(f"{name:12} left out: {(area * (usable & cut)).sum() / (area * usable).sum():.1%} of the surface, partly hidden")
