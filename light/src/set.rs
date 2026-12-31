//! The patches the search works on: small where something is painted, large everywhere else, so that thousands of lamps can be tried in a moment.
use crate::{bounce::{Bounce, bodies_of}, lamps::*, light::*, space::{Form, LIFT, Space}};
use glam::Vec3;
use std::rc::Rc;

/// All that stays the same as long as the room does.
pub struct World { pub s: Space, pub b: Bounce, pub stage: Stage, pub points: Points, pub face: Vec<u16>, pub over: Vec<(usize, Vec<u32>, Vec<u32>)>, pub plain: Set, pub start: Vec<Light>, guesses: std::cell::RefCell<Vec<Vec<f32>>>, even: f32 }
/// The patches of one search. of: which of them each fine patch belongs to.
pub struct Set { pub to: Points, x: [Vec<f32>; 3], pub of: Vec<u32>, pub area: Vec<f32>, pub coarse: Vec<u32>, small: Vec<u32>, near: Vec<[u32; 4]>, share: Vec<[f32; 4]>, small_area: Vec<f32>, pub face: Vec<u16>, pub up: Vec<f32> }
/// The light of one lamp on them: direct, all of it, and which part of the lamp each sees.
pub struct Field { pub all: Vec<f32>, pub direct: Vec<f32>, pub seen: Vec<f32> }
/// The part of the patches inside a spot's beam: which one, the angle there, and the light per candela.
pub type Cone = Vec<(u32, f32, f32)>;

impl World {
    pub fn new(spec: &crate::room::Spec) -> Self { Self::after(spec, None) }
    /// The room after something in it was moved: what that has nothing to do with is taken over from before.
    pub fn after(spec: &crate::room::Spec, old: Option<World>) -> Self {
        let s = Space::new(spec); let old = old.and_then(|w| { let moved = s.since(&w.s)?; Some((w.s, w.b, moved)) }); let b = match old { Some((o, b, moved)) => Bounce::after(&s, Some((&o, b, moved))), None => Bounce::new(&s) }; let stage = Stage::new(&s); let body = bodies_of(&s); let cut = s.cut(); let points = Points { p: s.mid.clone(), n: s.normal.clone(), eu: s.eu.clone(), ev: s.ev.clone(), cut, tri: s.tri.clone(), body: body.iter().map(|b| *b as u16).collect() };
        let mut face = vec![0u16; s.count()]; for (k, f) in s.faces.iter().enumerate() { face[f.range()].fill(k.min(u16::MAX as usize) as u16); }
        // per wall: its patches that hang behind something flat, a picture, and the patch of that picture in front of each
        let mut over = vec![]; for w in 2..6 { let f = &s.faces[w]; let behind: Vec<u32> = f.range().filter(|k| !s.open[*k]).map(|k| k as u32).collect(); if behind.is_empty() { continue; } let near: Vec<u32> = (0..s.count()).filter(|k| { let d = (s.mid[*k] - f.corner).dot(f.n); s.normal[*k].dot(f.n) > 0.99 && d > 1e-3 && d < 0.2 && s.open[*k] && !f.range().contains(k) }).map(|k| k as u32).collect(); if near.is_empty() { continue; }
            let front = behind.iter().map(|k| *near.iter().min_by(|a, b| s.mid[**a as usize].distance_squared(s.mid[*k as usize]).total_cmp(&s.mid[**b as usize].distance_squared(s.mid[*k as usize]))).unwrap()).collect(); over.push((w, behind, front)); }
        let mut w = Self { plain: Set::new(&s, &b, &points, &face, &[]), s, b, stage, points, face, over, start: vec![], guesses: Default::default(), even: 0.0 };
        let mut out = vec![0f32; w.b.small.count]; w.b.quickly(&vec![1.0; w.b.small.count], &mut out); w.even = out.iter().zip(&w.b.small.area).map(|(a, b)| a * b).sum::<f32>() / w.b.small.area.iter().sum::<f32>();
        w.start = w.stage.first_guesses(); w
    }
    /// Works out the light of so many more of the first guesses; true while there are others left. Done on the side, because in a crowded room it takes seconds.
    pub fn guess(&self, many: usize) -> bool { let mut g = self.guesses.borrow_mut(); let to = (g.len() + many).min(self.start.len()); for k in g.len()..to { g.push(self.field(&self.plain, &self.start[k], 1).all); } to < self.start.len() }
    /// The light of all first guesses. Only asked for when a lamp is really looked for: when a thing was moved and the lamps stay, nobody has to wait for them.
    pub fn guesses(&self) -> std::cell::Ref<'_, Vec<Vec<f32>>> { while self.guess(100) {} self.guesses.borrow() }
    /// The light of one light on the patches of a set, with all that bounces.
    pub fn field(&self, set: &Set, l: &Light, sub: usize) -> Field {
        let (direct, seen) = self.direct(set, l, sub); let b = self.bounced(set, &direct); let mut all = direct.clone(); for (a, b) in all.iter_mut().zip(&b) { *a += b; } Field { all, direct, seen }
    }
    pub fn direct(&self, set: &Set, l: &Light, sub: usize) -> (Vec<f32>, Vec<f32>) {
        let mut out = vec![0f32; set.len()]; let mut seen = vec![1f32; set.len()]; let mut e = vec![]; let lamps = self.stage.lamps(l); let one = lamps.len() == 1;
        for lamp in &lamps {
            if let What::Spot { crisp } = lamp.what && (sub == 1 || self.s.bodies.is_empty()) { for (k, ang, g) in self.cone(set, lamp, lamp.c) { out[k as usize] += spot(crisp, lamp.c, ang) * g; } continue; }
            if one { self.s.direct(lamp, &set.to, Fine { sub, along: 3 * sub }, &mut out, Some(&mut seen)); } else { self.s.direct(lamp, &set.to, Fine { sub, along: 3 * sub }, &mut e, None); for (o, e) in out.iter_mut().zip(&e) { *o += e; } }
        }
        (out, seen)
    }
    /// What bounces, for this direct light.
    pub fn bounced(&self, set: &Set, direct: &[f32]) -> Vec<f32> {
        let sent = self.sent(set, direct); let mut got = vec![0f32; sent.len()]; self.b.quickly(&sent, &mut got); set.near.iter().zip(&set.share).map(|(n, s)| got[n[0] as usize] * s[0] + got[n[1] as usize] * s[1] + got[n[2] as usize] * s[2] + got[n[3] as usize] * s[3]).collect()
    }
    fn sent(&self, set: &Set, direct: &[f32]) -> Vec<f32> { let mut e = vec![0f32; self.b.small.count]; for k in 0..direct.len() { e[set.small[k] as usize] += direct[k] * set.area[k]; } for (e, a) in e.iter_mut().zip(&set.small_area) { *e /= a.max(1e-9); } e }
    /// The other way round: for something wished on the patches (light times weight), how much direct light on each patch adds to it, bounces included.
    pub fn worth(&self, set: &Set, wish: &[f32]) -> Vec<f32> {
        let n = self.b.small.count; let mut g = vec![0f32; n]; for k in 0..wish.len() { for i in 0..4 { g[set.near[k][i] as usize] += set.share[k][i] * wish[k]; } } let mut h = vec![0f32; n]; for (row, g) in self.b.quick.chunks_exact(n).zip(&g) { if *g != 0.0 { for (h, r) in h.iter_mut().zip(row) { *h += r * g; } } }
        for (h, a) in h.iter_mut().zip(&set.small_area) { *h /= a.max(1e-9); } (0..wish.len()).map(|k| wish[k] + h[set.small[k] as usize] * set.area[k]).collect()
    }
    /// About how bright the bounced light of a lamp is on average, from its lumens that arrive.
    pub fn about(&self, lumens: f32) -> f32 { lumens * self.even / self.b.small.area.iter().sum::<f32>() }
    /// What lies inside a beam, seen from the lamp.
    pub fn cone(&self, set: &Set, l: &Lamp, most: f32) -> Cone {
        let axis = Vec3::new(l.a, l.b, if l.up == 1 { 1.0 } else { -1.0 }).normalize(); let k = most.min(1.55).cos(); let n = set.len(); let mut in_ = vec![0f32; n]; let [x, y, z] = &set.x; let (x, y, z) = (&x[..n], &y[..n], &z[..n]);
        for i in 0..n { let (dx, dy, dz) = (x[i] - l.at.x, y[i] - l.at.y, z[i] - l.at.z); in_[i] = dx * axis.x + dy * axis.y + dz * axis.z - k * (dx * dx + dy * dy + dz * dz).sqrt(); }
        let mut out = vec![]; for i in 0..n { if in_[i] <= 0.0 { continue; } let d = set.to.p[i] - l.at; let face = -d.dot(set.to.n[i]); if face <= 0.0 { continue; } let d2 = d.length_squared(); let far = d2.sqrt(); out.push((i as u32, acos(d.dot(axis) / far), face / (d2 * far))); }
        let s = &self.s; if s.bodies.is_empty() { return out; }
        let mut hid = vec![false; out.len()]; for (b, ring) in s.around.iter().enumerate() { let c = ring.mid - l.at; let far = c.length(); if far > ring.r && acos(c.dot(axis).max(0.0) / far) > most + (ring.r / far).min(1.0).asin() + 0.02 && c.dot(axis) > 0.0 { continue; }
            for (h, (i, ..)) in hid.iter_mut().zip(&out) { if *h { continue; } let i = *i as usize; let d = set.to.p[i] - l.at; let t = (c.dot(d) / d.length_squared()).clamp(0.0, 1.0); if (d * t - c).length_squared() < ring.r * ring.r { let q = set.to.p[i] + set.to.n[i] * LIFT; *h = s.meets(b, q, l.at - q); } } }
        let mut k = 0; out.retain(|_| { k += 1; !hid[k - 1] }); out
    }
}

impl Set {
    pub fn len(&self) -> usize { self.area.len() }
    /// painted: which fine patches are painted (none: large patches everywhere).
    pub fn new(s: &Space, b: &Bounce, fine: &Points, face: &[u16], painted: &[bool]) -> Self {
        let n = s.count(); let count = painted.iter().filter(|p| **p).count(); let step = if count < 5000 { 1 } else { 2 }; let mut near = vec![false; b.coarse.count]; for k in 0..painted.len() { if painted[k] { near[b.coarse.owner[k] as usize] = true; } }
        let mut of = vec![0u32; n]; let mut known: std::collections::HashMap<(u32, u32, u32), u32> = Default::default(); let mut own: Vec<Vec<u32>> = vec![];
        for f in &s.faces { for j in 0..f.nv { for i in 0..f.nu { let k = f.start + j * f.nu + i; let c = b.coarse.owner[k]; let key = if near[c as usize] { if s.tri[k] { (c, 1 + k as u32, 0) } else { (c, 1 + (i / step) as u32, (j / step) as u32) } } else { (c, 0, 0) }; let e = *known.entry(key).or_insert_with(|| { own.push(vec![]); own.len() as u32 - 1 }); own[e as usize].push(k as u32); of[k] = e; } } }
        let mut set = Self { to: Points::default(), x: [vec![], vec![], vec![]], of, area: vec![], coarse: vec![], small: vec![], near: vec![], share: vec![], small_area: vec![0.0; b.small.count], face: vec![], up: vec![] };
        for o in &own {
            let open: Vec<usize> = o.iter().map(|k| *k as usize).filter(|k| s.open[*k]).collect(); let some = if open.is_empty() { vec![o[0] as usize] } else { open.clone() }; let area: f32 = open.iter().map(|k| s.area[*k]).sum();
            let first = o[0] as usize; let mean = some.iter().map(|k| s.mid[*k]).sum::<Vec3>() / some.len() as f32; let k = if s.tri[first] { *some.iter().max_by(|a, b| s.area[**a].total_cmp(&s.area[**b])).unwrap() } else { *some.iter().min_by(|a, b| s.mid[**a].distance_squared(mean).total_cmp(&s.mid[**b].distance_squared(mean))).unwrap() };
            let flat = s.faces[face[first] as usize].form == Form::Flat; let (mut eu, mut ev) = (s.eu[k], s.ev[k]);
            if flat && some.len() > 1 { let wide = |e: Vec3| { let l = e.length(); let v = some.iter().map(|k| s.mid[*k].dot(e) / l); let (a, b) = v.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v))); e * ((b - a) / l + 1.0) }; (eu, ev) = (wide(eu), wide(ev)); }
            let p = if flat && some.len() > 1 { mean } else { s.mid[k] }; set.to.p.push(p); set.to.n.push(s.normal[k]); set.to.eu.push(eu); set.to.ev.push(ev); set.to.cut.push(o.iter().any(|k| fine.cut[*k as usize])); set.to.tri.push(s.tri[k]); set.to.body.push(fine.body[k]);
            set.area.push(area); set.coarse.push(b.coarse.owner[k]); set.small.push(b.small.owner[k]); set.near.push(b.small.near[k]); set.share.push(b.small.share[k]); set.small_area[b.small.owner[k] as usize] += area; set.face.push(face[k]); set.up.push(s.normal[k].z);
        }
        set.x = [set.to.p.iter().map(|p| p.x).collect(), set.to.p.iter().map(|p| p.y).collect(), set.to.p.iter().map(|p| p.z).collect()]; set
    }
    pub fn total(&self, v: &[f32]) -> Vec<f32> { let mut out = vec![0f32; self.len()]; for (v, k) in v.iter().zip(&self.of) { out[*k as usize] += v; } out }
    /// Which patches lie mostly in this mask of fine ones.
    pub fn mask(&self, s: &Space, on: &[bool]) -> Vec<bool> { let (mut a, mut b) = (vec![0f32; self.len()], vec![0f32; self.len()]); for k in 0..on.len() { let e = self.of[k] as usize; b[e] += s.area[k]; if on[k] { a[e] += s.area[k]; } } a.iter().zip(&b).map(|(a, b)| *a > 0.5 * b).collect() }
}
pub type Known = Rc<Field>;
