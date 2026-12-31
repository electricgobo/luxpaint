"""Collects the licence texts of all Rust packages in the app: cargo metadata | licences.py <file>. Same texts are written once.
Packages that come without a file get the text from their project's own page, kept in licence-texts/rust."""
import json, pathlib, sys
HERE = pathlib.Path(__file__).parent / "licence-texts/rust"; EGUI = ("ecolor", "eframe", "egui", "emath", "epaint")
def kept(name):
    """The files for a package that has none. dispatch only says "MIT" in its readme; it is by the author of the first objc2."""
    if name.startswith(("objc", "block2", "dispatch2")): return ["objc2", "objc2-MIT"]
    if name.startswith(EGUI): return ["egui"]
    return {"dispatch": ["objc2-MIT"], "accesskit": ["accesskit", "accesskit-chromium"], "profiling": ["profiling"], "spirv": ["spirv"]}.get(name, [])

m = json.load(sys.stdin); used = {n["id"] for n in m["resolve"]["nodes"]}; texts = {}; bare = []
for p in sorted(m["packages"], key=lambda p: p["name"]):
    if p["id"] not in used or p["name"] in ("luxpaint", "light"): continue
    name = f'{p["name"]} {p["version"]} ({p["license"]})'; found = [f for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()) if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE"))]
    if not found: found = [HERE / f"{f}.txt" for f in kept(p["name"])]
    found += sorted(pathlib.Path(p["manifest_path"]).parent.glob("fonts/*.txt"))
    for f in found: texts.setdefault(f.read_text(errors="replace").strip(), []).append(name)
    if not found: bare.append(name)
out = ["\n".join(names) + "\n\n" + text for text, names in texts.items()]
if bare: sys.exit("no licence text for: " + ", ".join(bare))
pathlib.Path(sys.argv[1]).write_text(("\n\n" + "=" * 80 + "\n\n").join(out)); print(len(used) - 1, "packages,", len(texts), "texts,", len(bare), "without a file")
