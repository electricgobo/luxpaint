//! Models from other programs: reads OBJ, STL and glTF (as text or .glb), turns them upright, guesses the unit, closes what has no back
//! and cuts large triangles, because each one holds a single value of light. Only the shape is taken, no colours, pictures or animation.
use glam::{DMat4, DQuat, DVec3, dvec3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::HashMap, path::Path, sync::Arc};

/// From so many triangles in the room on it gets slow, and from so many on it is refused (measured, see CLAUDE.md). Without the people that come with the app.
pub const HEAVY: usize = 1500; pub const MOST: usize = 4000;
/// Triangles are cut until no edge is longer than this, in metres, as long as that doesn't make more than CUT of them.
const EDGE: f64 = 0.15; const CUT: usize = 900;
pub const KINDS: [&str; 4] = ["obj", "stl", "glb", "gltf"];

/// The corners of its triangles, three numbers each, in a box from -0.5 to 0.5 to the sides and from 0 to 1 upwards. Sorted so that halves lie close together.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Mesh { pub name: String, pub corners: Vec<f32> }
/// Shared, so that a room with models is copied at once.
#[derive(Clone, PartialEq, Debug)]
pub struct Model(pub Arc<Mesh>);
impl Serialize for Model { fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.0.serialize(s) } }
impl<'a> Deserialize<'a> for Model { fn deserialize<D: Deserializer<'a>>(d: D) -> Result<Self, D::Error> { Mesh::deserialize(d).map(|m| Self(Arc::new(m))) } }
impl Model {
    pub fn count(&self) -> usize { self.0.corners.len() / 9 }
    pub fn points(&self) -> impl Iterator<Item = DVec3> + '_ { self.0.corners.chunks_exact(3).map(|p| dvec3(p[0] as f64, p[1] as f64, p[2] as f64)) }
    /// Whether it can be drawn at all; files may hold anything.
    pub fn sane(&self) -> bool { let c = &self.0.corners; !c.is_empty() && c.len() % 9 == 0 && self.count() <= MOST && c.iter().all(|v| (-1.01..=1.01).contains(v)) }
    /// Tipped over by a quarter turn, for files that mean another direction by "up".
    pub fn tipped(&self) -> Self { Self(Arc::new(Mesh { name: self.0.name.clone(), corners: self.points().flat_map(|p| [p.x as f32, (0.5 - p.z) as f32, (p.y + 0.5) as f32]).collect() })) }
}
/// A model as it comes in: how many triangles the file has, and how large it is in metres.
pub struct Loaded { pub model: Model, pub size: DVec3, pub found: usize }
type Tri = [DVec3; 3];

pub fn thousands(n: usize) -> String { let s = n.to_string(); s.bytes().enumerate().fold(String::new(), |mut t, (i, b)| { if i > 0 && (s.len() - i) % 3 == 0 { t.push(','); } t.push(b as char); t }) }

/// `room`: how many triangles other models in the room have already.
pub fn load(path: &Path, room: usize) -> Result<Loaded, String> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned(); let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if crate::disk::size(path) > 400_000_000 { return Err(format!("\u{201c}{name}\u{201d} is too large. Please simplify it first, for example in Blender.")); }
    let data = crate::disk::read(path).map_err(|e| format!("Couldn't open the file: {e}"))?;
    let all = match &kind[..] { "obj" => obj(&String::from_utf8_lossy(&data)), "stl" => stl(&data), _ => gltf(&data, path.parent()) }.ok_or(format!("Couldn't read \u{201c}{name}\u{201d}. Luxpaint takes OBJ, STL and glTF without compression."))?;
    let found = all.len(); if found + room > MOST { return Err(if room == 0 { format!("\u{201c}{name}\u{201d} has {} triangles. Luxpaint takes up to {}. Please simplify it first, for example in Blender.", thousands(found), thousands(MOST)) }
        else { format!("\u{201c}{name}\u{201d} has {} triangles. Together with the other models that is more than the {} Luxpaint takes.", thousands(found), thousands(MOST)) }); }
    let mut all: Vec<Tri> = all.into_iter().filter(|t| t.iter().all(|p| p.is_finite())).collect(); if kind != "stl" { for p in all.iter_mut().flatten() { *p = dvec3(p.x, -p.z, p.y); } }      // OBJ and glTF mean y by "up"
    let (low, high) = bounds(&all).ok_or(format!("There is no shape in \u{201c}{name}\u{201d}."))?; let long = (high - low).max_element(); if long <= 0.0 { return Err(format!("There is no shape in \u{201c}{name}\u{201d}.")); }
    // metres, or else centimetres, millimetres, or whatever: then a metre
    let unit = [1.0, 0.01, 0.001].into_iter().find(|u| (0.02..=12.0).contains(&(long * u))).unwrap_or(1.0 / long); let foot = dvec3((low.x + high.x) / 2.0, (low.y + high.y) / 2.0, low.z); for p in all.iter_mut().flatten() { *p = (*p - foot) * unit; }
    all.retain(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() > 1e-9); if all.is_empty() { return Err(format!("There is no shape in \u{201c}{name}\u{201d}.")); }
    let all = closed(all, MOST - room); let most = CUT.max(all.len()).min(MOST - room); let mut all = fine(all, most); order(&mut all);
    let size = ((high - low) * unit).max(DVec3::splat(0.01)); let corners = all.iter().flatten().flat_map(|p| [(p.x / size.x) as f32, (p.y / size.y) as f32, (p.z / size.z) as f32]).map(|v| (v * 1e4).round() / 1e4).collect();
    Ok(Loaded { model: Model(Arc::new(Mesh { name, corners })), size, found })
}

fn bounds(all: &[Tri]) -> Option<(DVec3, DVec3)> { all.iter().flatten().fold(None, |b, p| Some(b.map_or((*p, *p), |(l, h): (DVec3, DVec3)| (l.min(*p), h.max(*p))))) }

/// Each piece shows its outside, and pieces with holes or single sheets get a back, or one would look through them.
fn closed(all: Vec<Tri>, most: usize) -> Vec<Tri> {
    let long = bounds(&all).map_or(1.0, |(l, h)| (h - l).max_element()); let mut known: HashMap<[i64; 3], usize> = HashMap::new();
    let at: Vec<[usize; 3]> = all.iter().map(|t| t.map(|p| { let k = (p / long * 1e5).round().to_array().map(|v| v as i64); let n = known.len(); *known.entry(k).or_insert(n) })).collect();
    let mut up: Vec<usize> = (0..known.len()).collect(); fn top(up: &mut [usize], mut a: usize) -> usize { while up[a] != a { up[a] = up[up[a]]; a = up[a]; } a }
    for t in &at { for k in 1..3 { let (a, b) = (top(&mut up, t[0]), top(&mut up, t[k])); up[a] = b; } }
    let mut sides: HashMap<(usize, usize), i32> = HashMap::new(); for t in &at { for k in 0..3 { *sides.entry((t[k], t[(k + 1) % 3])).or_default() += 1; } }      // in a closed piece every edge is met once in each direction
    let mut piece: HashMap<usize, (f64, usize, usize)> = HashMap::new();      // volume, edges, open edges
    for (t, i) in all.iter().zip(&at) { let p = piece.entry(top(&mut up, i[0])).or_default(); p.0 += t[0].dot(t[1].cross(t[2])); for k in 0..3 { p.1 += 1; p.2 += (sides.get(&(i[(k + 1) % 3], i[k])).copied().unwrap_or(0) == 0) as usize; } }
    let mut out = Vec::with_capacity(all.len()); let mut backs = vec![];
    for (t, i) in all.iter().zip(&at) { let (volume, edges, open) = piece[&top(&mut up, i[0])]; let back = [t[0], t[2], t[1]]; if open * 50 > edges { out.push(*t); backs.push(back); } else { out.push(if volume < 0.0 { back } else { *t }); } }
    if out.len() + backs.len() <= most { out.extend(backs); } out
}

/// Cuts the longest edges in half until all are short, or as short as the number of triangles allows. Neighbours cut a shared edge alike, so no gaps open.
fn fine(all: Vec<Tri>, most: usize) -> Vec<Tri> {
    let mut edge = EDGE; loop {
        let (mut todo, mut out) = (all.clone(), vec![]);
        while let Some(t) = todo.pop() { let long = |k: usize| (t[(k + 1) % 3] - t[k]).length(); let k = (0..3).max_by(|a, b| long(*a).total_cmp(&long(*b))).unwrap();
            if long(k) <= edge { out.push(t); if out.len() + todo.len() > most { break; } continue; } let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]); let m = (a + b) / 2.0; todo.extend([[a, m, c], [m, b, c]]); if out.len() + todo.len() > most { break; } }
        if todo.is_empty() { return out; } edge *= 1.25; if edge > 50.0 { return all; }
    }
}

/// Every half lies close together, for the boxes that let rays skip what they can't meet.
fn order(t: &mut [Tri]) {
    if t.len() <= 8 { return; } let mid = |t: &Tri| (t[0] + t[1] + t[2]) / 3.0; let (l, h) = t.iter().map(mid).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p))); let s = h - l; let k = if s.x >= s.y && s.x >= s.z { 0 } else if s.y >= s.z { 1 } else { 2 };
    t.sort_by(|a, b| mid(a)[k].total_cmp(&mid(b)[k])); let h = t.len() / 2; let (a, b) = t.split_at_mut(h); order(a); order(b);
}

fn obj(text: &str) -> Option<Vec<Tri>> {
    let (mut p, mut out) = (vec![], vec![]);
    for l in text.lines() { let mut w = l.split_whitespace(); match w.next() {
        Some("v") => { let v: Vec<f64> = w.take(3).filter_map(|x| x.parse().ok()).collect(); if v.len() < 3 { return None; } p.push(dvec3(v[0], v[1], v[2])); }
        Some("f") => { let f: Option<Vec<DVec3>> = w.map(|x| { let i: i64 = x.split('/').next()?.parse().ok()?; p.get(if i < 0 { p.len() as i64 + i } else { i - 1 } as usize).copied() }).collect(); let f = f?; for k in 2..f.len() { out.push([f[0], f[k - 1], f[k]]); } }
        _ => {} } }
    (!out.is_empty()).then_some(out)
}

fn stl(data: &[u8]) -> Option<Vec<Tri>> {
    let n = data.get(80..84).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize); let v = |b: &[u8]| { let f = |k: usize| f32::from_le_bytes(b[k..k + 4].try_into().unwrap()) as f64; dvec3(f(0), f(4), f(8)) };
    if let Some(n) = n.filter(|n| n.checked_mul(50).is_some_and(|b| b + 84 == data.len()) && *n > 0) { return Some(data[84..84 + 50 * n].chunks_exact(50).map(|t| [v(&t[12..]), v(&t[24..]), v(&t[36..])]).collect()); }
    let text = std::str::from_utf8(data).ok()?; let p: Option<Vec<DVec3>> = text.lines().filter_map(|l| l.trim().strip_prefix("vertex")).map(|l| { let v: Vec<f64> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect(); (v.len() == 3).then(|| dvec3(v[0], v[1], v[2])) }).collect(); let p = p?;
    (!p.is_empty()).then(|| p.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect())
}

fn gltf(data: &[u8], folder: Option<&Path>) -> Option<Vec<Tri>> {
    let word = |k: usize| data.get(k..k + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (head, body): (serde_json::Value, &[u8]) = if data.starts_with(b"glTF") { let n = word(12)?; let end = 20usize.checked_add(n)?; (serde_json::from_slice(data.get(20..end)?).ok()?, word(end).and_then(|m| data.get(end + 8..(end + 8).checked_add(m)?)).unwrap_or(&[])) } else { (serde_json::from_slice(data).ok()?, &[]) };
    if head["extensionsRequired"].as_array().is_some_and(|e| e.iter().any(|e| e.as_str().is_some_and(|e| e.contains("draco") || e.contains("meshopt") || e.contains("quantization")))) { return None; }
    let list = |k: &str| head[k].as_array().cloned().unwrap_or_default(); let int = |v: &serde_json::Value| v.as_u64().map(|v| v as usize);
    let buffers: Vec<Vec<u8>> = list("buffers").iter().map(|b| match b["uri"].as_str() { None => Some(body.to_vec()), Some(u) if u.starts_with("data:") => base64(u.split_once(',')?.1),
        Some(u) => { let p = Path::new(u); if p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) { return None; } crate::disk::read(&folder?.join(u.replace("%20", " "))).ok() } }).collect::<Option<_>>()?;      // only from beside the file or below it
    let (views, access, meshes, nodes) = (list("bufferViews"), list("accessors"), list("meshes"), list("nodes"));
    // the numbers of an accessor, `n` to each entry
    let read = |k: usize, n: usize| -> Option<Vec<f64>> {
        let a = access.get(k)?; let v = views.get(int(&a["bufferView"])?)?; let kind = int(&a["componentType"])?; let size = match kind { 5121 => 1, 5123 => 2, 5125 | 5126 => 4, _ => return None }; let from = int(&v["byteOffset"]).unwrap_or(0).checked_add(int(&a["byteOffset"]).unwrap_or(0))?; let step = int(&v["byteStride"]).unwrap_or(n * size);
        let b = buffers.get(int(&v["buffer"])?)?; let count = int(&a["count"])?; if count > b.len() || step > 4096 { return None; }
        (0..count * n).map(|i| { let at = from + i / n * step + i % n * size; let b = b.get(at..at + size)?; Some(match kind { 5121 => b[0] as f64, 5123 => u16::from_le_bytes([b[0], b[1]]) as f64, 5125 => u32::from_le_bytes(b.try_into().ok()?) as f64, _ => f32::from_le_bytes(b.try_into().ok()?) as f64 }) }).collect()
    };
    let nums = |v: &serde_json::Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>());
    let roots: Vec<usize> = match list("scenes").get(int(&head["scene"]).unwrap_or(0)) { Some(s) => s["nodes"].as_array().into_iter().flatten().filter_map(int).collect(), None => (0..nodes.len()).collect() };
    let mut todo: Vec<(usize, DMat4, usize)> = roots.into_iter().map(|n| (n, DMat4::IDENTITY, 0)).collect(); let mut out = vec![];
    while let Some((k, above, deep)) = todo.pop() {
        let n = nodes.get(k)?; if deep > 64 || todo.len() > 100_000 { return None; } let own = match nums(&n["matrix"]).filter(|m| m.len() == 16) { Some(m) => DMat4::from_cols_slice(&m), None => { let get = |k: &str, usual: &[f64]| nums(&n[k]).filter(|v| v.len() == usual.len()).unwrap_or(usual.to_vec()); let (s, r, t) = (get("scale", &[1.0; 3]), get("rotation", &[0.0, 0.0, 0.0, 1.0]), get("translation", &[0.0; 3])); DMat4::from_scale_rotation_translation(DVec3::from_slice(&s), DQuat::from_slice(&r), DVec3::from_slice(&t)) } };
        let here = above * own; let flip = here.determinant() < 0.0; todo.extend(n["children"].as_array().into_iter().flatten().filter_map(int).map(|c| (c, here, deep + 1)));
        let Some(m) = int(&n["mesh"]).and_then(|m| meshes.get(m)) else { continue };
        for p in m["primitives"].as_array()?.iter().filter(|p| int(&p["mode"]).unwrap_or(4) == 4) {
            let at: Vec<DVec3> = read(int(&p["attributes"]["POSITION"])?, 3)?.chunks_exact(3).map(|p| here.transform_point3(dvec3(p[0], p[1], p[2]))).collect(); let index: Vec<usize> = match int(&p["indices"]) { Some(k) => read(k, 1)?.into_iter().map(|v| v as usize).collect(), None => (0..at.len()).collect() };
            for t in index.chunks_exact(3) { let t = [*at.get(t[0])?, *at.get(t[1])?, *at.get(t[2])?]; out.push(if flip { [t[0], t[2], t[1]] } else { t }); } if out.len() > 20_000_000 { return None; }
        }
    }
    (!out.is_empty()).then_some(out)
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4); let (mut held, mut bits) = (0u32, 0);
    for b in text.bytes().filter(|b| *b != b'=' && !b.is_ascii_whitespace()) { let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None }; held = held << 6 | v as u32; bits += 6; if bits >= 8 { bits -= 8; out.push((held >> bits) as u8); held &= (1 << bits) - 1; } }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A cube of two metres, its last side turned inside out or left away.
    fn cube(sides: usize) -> String { let mut s = String::new(); for i in 0..8 { s += &format!("v {} {} {}\n", (i & 1) * 2, (i >> 1 & 1) * 2, (i >> 2 & 1) * 2); } for f in ["1 3 4 2", "5 6 8 7", "1 2 6 5", "3 7 8 4", "1 5 7 3", "2 4 8 6"].iter().take(sides) { s += &format!("f {f}\n"); } s }
    fn file(name: &str, data: &[u8]) -> std::path::PathBuf { let p = std::env::temp_dir().join(format!("luxpaint_{}_{name}", std::process::id())); std::fs::write(&p, data).unwrap(); p }
    fn area(l: &Loaded) -> f64 { let p: Vec<DVec3> = l.model.points().map(|p| p * l.size).collect(); p.chunks(3).map(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() / 2.0).sum() }
    fn volume(l: &Loaded) -> f64 { let p: Vec<DVec3> = l.model.points().map(|p| p * l.size).collect(); p.chunks(3).map(|t| t[0].dot(t[1].cross(t[2])) / 6.0).sum() }
    #[test]
    fn a_cube_comes_in_whole_outside_out_and_finely_cut() {
        let l = load(&file("a.obj", cube(6).as_bytes()), 0).unwrap(); assert!(l.found == 12 && l.model.sane() && l.model.count() > 100 && l.model.count() <= CUT); assert!((area(&l) - 24.0).abs() < 0.01 && (volume(&l) - 8.0).abs() < 0.01 && l.size == DVec3::splat(2.0));
        let turned: String = cube(6).lines().map(|l| if l.starts_with('f') { let mut w: Vec<&str> = l.split(' ').collect(); w[1..].reverse(); w.join(" ") + "\n" } else { l.to_string() + "\n" }).collect(); assert!((volume(&load(&file("b.obj", turned.as_bytes()), 0).unwrap()) - 8.0).abs() < 0.01);
        assert!((area(&load(&file("c.obj", cube(5).as_bytes()), 0).unwrap()) - 40.0).abs() < 0.01);      // open: every side has a back
        let t = l.model.tipped(); assert!(t.sane() && (volume(&Loaded { model: t, size: l.size, found: 0 }) - 8.0).abs() < 0.01);
    }
    #[test]
    fn units_are_guessed_and_too_much_is_refused() {
        let mm = cube(6).replace(" 2", " 800").replace("f 1 800", "f 1 2"); let l = load(&file("d.obj", mm.lines().filter(|l| l.starts_with('v')).chain(cube(6).lines().filter(|l| l.starts_with('f'))).collect::<Vec<_>>().join("\n").as_bytes()), 0).unwrap(); assert!((l.size.x - 8.0).abs() < 1e-9, "{}", l.size);
        let many = cube(6) + &"f 1 2 3\n".repeat(MOST); let e = load(&file("e.obj", many.as_bytes()), 0).err().unwrap(); assert!(e.contains("4,012 triangles") && e.contains("up to 4,000"), "{e}"); assert!(load(&file("f.obj", cube(6).as_bytes()), MOST - 5).err().unwrap().contains("Together"));
        assert!(load(&file("g.obj", b"nothing"), 0).is_err() && load(&file("h.glb", b"glTF\x02\0\0\0\xff\xff\xff\xff\xff\xff\xff\xff"), 0).is_err() && load(&file("i.stl", b"solid"), 0).is_err());
    }
    #[test]
    fn stl_and_gltf_too() {
        let tri: Vec<u8> = [0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0].iter().flat_map(|v| v.to_le_bytes()).chain([0, 0]).collect(); let mut s = vec![0u8; 80]; s.extend(1u32.to_le_bytes()); s.extend(&tri); let l = load(&file("j.stl", &s), 0).unwrap(); assert!(l.found == 1 && (area(&l) - 1.0).abs() < 1e-3 && (l.size.z - 1.0).abs() < 1e-6);
        let text = r#"{"asset":{"version":"2.0"},"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0,"scale":[3,3,3]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],"bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36,"uri":"data:;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA"}]}"#;
        let l = load(&file("k.gltf", text.as_bytes()), 0).unwrap(); assert!((l.size.x - 3.0).abs() < 1e-6 && (l.size.z - 3.0).abs() < 1e-6, "{}", l.size);
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
