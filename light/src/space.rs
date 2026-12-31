//! The room as the engine sees it: patches that hold light, and solid things that throw shadows.
use crate::room::{Finish, Kind, Room, Shape, Spec, owner};
use glam::{Vec3, vec3};

/// Rays start 1 mm in front of the surface.
pub const LIFT: f32 = 1e-3;
pub const LUM: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Bounced light is worked out on patches about this large (metres, more in big rooms).
pub const COARSE: f64 = 0.25;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form { Flat, Ball, Triangle }
/// One surface and where its patches begin; they run along u first, then along v.
#[derive(Clone, Debug)]
pub struct Face { pub name: String, pub form: Form, pub start: usize, pub nu: usize, pub nv: usize, pub corner: Vec3, pub u: Vec3, pub v: Vec3, pub n: Vec3, pub body: usize }
impl Face { pub fn count(&self) -> usize { self.nu * self.nv } pub fn range(&self) -> std::ops::Range<usize> { self.start..self.start + self.nu * self.nv } }
pub const NOBODY: usize = usize::MAX;

/// Something solid.
pub enum Body { Box { mid: Vec3, half: Vec3, cos: f32, sin: f32, faces: Vec<usize> }, Ball { mid: Vec3, r: f32, face: usize }, Mesh(Mesh) }
/// tri: a corner of each triangle and its two edges from there.
pub struct Mesh { pub tri: Vec<[Vec3; 3]>, pub patch: Vec<u32>, nodes: Vec<Node> }
struct Node { low: Vec3, high: Vec3, first: u32, count: u32, next: u32 }      // count 0: its first half follows, its second is at `next`
pub struct Ring { pub mid: Vec3, pub r: f32 }

pub struct Space {
    pub w: f32, pub d: f32, pub h: f32, pub grow: f64, pub spec: Spec,
    pub faces: Vec<Face>, pub mid: Vec<Vec3>, pub normal: Vec<Vec3>, pub eu: Vec<Vec3>, pub ev: Vec<Vec3>, pub area: Vec<f32>, pub rgb: Vec<[f32; 3]>, pub tri: Vec<bool>, pub open: Vec<bool>,
    pub bodies: Vec<Body>, pub around: Vec<Ring>,
}
#[derive(Clone, Copy, Debug)]
pub struct Seen { pub t: f32, pub patch: u32, pub body: usize }

fn slab(low: Vec3, high: Vec3, o: Vec3, inv: Vec3) -> (f32, f32) { let (a, b) = ((low - o) * inv, (high - o) * inv); (a.min(b).max_element(), a.max(b).min_element()) }
/// 1 / d without dividing by nothing.
fn over(d: Vec3) -> Vec3 { let f = |v: f32| 1.0 / if v.abs() < 1e-9 { 1e-9 } else { v }; vec3(f(d.x), f(d.y), f(d.z)) }

impl Mesh {
    pub fn reach(&self) -> (Vec3, Vec3) { (self.nodes[0].low, self.nodes[0].high) }
    fn new(mut all: Vec<([Vec3; 3], u32)>) -> Self {
        fn split(all: &mut [([Vec3; 3], u32)], first: usize, nodes: &mut Vec<Node>) {
            let (low, high) = all.iter().flat_map(|t| t.0).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p))); let here = nodes.len(); nodes.push(Node { low, high, first: first as u32, count: all.len() as u32, next: 0 });
            if all.len() <= 2 { return; }
            // cut where a ray has the least to do on average: small boxes with few triangles (surface area heuristic: Goldsmith and Salmon 1987)
            let by = |k: usize| move |a: &([Vec3; 3], u32), b: &([Vec3; 3], u32)| (a.0[0][k] + a.0[1][k] + a.0[2][k]).total_cmp(&(b.0[0][k] + b.0[1][k] + b.0[2][k])); let skin = |(a, b): (Vec3, Vec3)| { let s = b - a; s.x * s.y + s.y * s.z + s.z * s.x }; let grow = |r: &mut (Vec3, Vec3), t: &([Vec3; 3], u32)| for p in t.0 { r.0 = r.0.min(p); r.1 = r.1.max(p); }; let none = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            let n = all.len(); let mut best = (f32::INFINITY, 0, n / 2); for k in 0..3 { all.sort_by(by(k)); let mut right = vec![0f32; n]; let mut r = none; for i in (1..n).rev() { grow(&mut r, &all[i]); right[i] = skin(r) * (n - i) as f32; } let mut l = none; for i in 1..n { grow(&mut l, &all[i - 1]); let e = skin(l) * i as f32 + right[i]; if e < best.0 { best = (e, k, i); } } }
            if n <= 6 && best.0 + skin((low, high)) >= skin((low, high)) * n as f32 { return; } all.sort_by(by(best.1)); let half = best.2;
            nodes[here].count = 0; let (a, b) = all.split_at_mut(half); split(a, first, nodes); nodes[here].next = nodes.len() as u32; split(b, first + half, nodes);
        }
        let mut nodes = vec![]; split(&mut all, 0, &mut nodes); Self { tri: all.iter().map(|t| [t.0[0], t.0[1] - t.0[0], t.0[2] - t.0[0]]).collect(), patch: all.iter().map(|t| t.1).collect(), nodes }
    }
    /// The nearest triangle before `far`, or any if `any`.
    fn hit(&self, o: Vec3, d: Vec3, mut far: f32, any: bool) -> Option<(f32, u32)> {
        let inv = over(d); let mut stack = [0u32; 64]; let mut n = 1; let mut best = None;
        while n > 0 {
            n -= 1; let at = stack[n] as usize; let b = &self.nodes[at]; let (near, away) = slab(b.low, b.high, o, inv); if near > away || away < 0.0 || near > far { continue; }
            if b.count == 0 { stack[n] = b.next; stack[n + 1] = at as u32 + 1; n += 2; continue; }
            for k in b.first as usize..(b.first + b.count) as usize {
                let [p, e, f] = self.tri[k]; let c = d.cross(f); let det = e.dot(c); if det.abs() < 1e-12 { continue; }
                let s = (o - p) / det; let a = s.dot(c); if !(0.0..=1.0).contains(&a) { continue; } let x = s.cross(e); let b = d.dot(x); if b < 0.0 || a + b > 1.0 { continue; }
                let t = f.dot(x); if t > 0.0 && t < far { far = t; best = Some((t, self.patch[k])); if any { return best; } }
            }
        }
        best
    }
}

/// Where a point of a sphere lies: which of nu steps around and nv from pole to pole.
fn on_ball(n: Vec3, nu: usize, nv: usize) -> usize {
    let a = n.y.atan2(n.x) / std::f32::consts::TAU; let b = n.z.clamp(-1.0, 1.0).asin() / std::f32::consts::PI + 0.5; let cell = |t: f32, n: usize| ((t * n as f32) as usize).min(n - 1); cell(b, nv) * nu + cell(a - a.floor(), nu)
}
impl Face {
    /// The patch at a point of this surface.
    pub fn at(&self, p: Vec3) -> usize {
        match self.form { Form::Triangle => self.start, Form::Ball => self.start + on_ball((p - self.corner).normalize_or_zero(), self.nu, self.nv),
            Form::Flat => { let q = p - self.corner; let cell = |e: Vec3, n: usize| ((q.dot(e) / e.length_squared() * n as f32).max(0.0) as usize).min(n - 1); self.start + cell(self.v, self.nv) * self.nu + cell(self.u, self.nu) } }
    }
}

impl Space {
    pub fn new(spec: &Spec) -> Self {
        let mut room = Room::build(&Spec { panel: false, glass: false, ..spec.clone() }); let surface = { let s = spec; let mut a = 2.0 * (s.width * s.length + s.width * s.height + s.length * s.height); for t in &s.things { a += match t.shape { Shape::Box => 2.0 * (t.w * t.d + t.w * t.h + t.d * t.h), Shape::Painting | Shape::Window => t.w * t.h, Shape::Ball => std::f64::consts::PI * t.w * t.w, _ => 2.0 }; } a };
        let grow = 1.1f64.powi((((surface / 240.0).ln() / 2.0 / 1.1f64.ln() - 1e-9).ceil() as i32).max(0));
        room.rects.retain(|r| !matches!(r.kind, Kind::Bounds | Kind::Glass | Kind::Gloss));
        let n = room.pos.len(); let mut s = Self { w: spec.width as f32, d: spec.length as f32, h: spec.height as f32, grow, spec: spec.clone(), faces: vec![], mid: room.pos.clone(), normal: room.normal.clone(), eu: Vec::with_capacity(n), ev: Vec::with_capacity(n), area: Vec::with_capacity(n), rgb: Vec::with_capacity(n), tri: Vec::with_capacity(n), open: vec![], bodies: vec![], around: vec![] };
        for t in spec.things.iter().filter(|t| t.look != Finish::Glass) {
            let (sin, cos) = (t.deg as f32).to_radians().sin_cos(); let mine: Vec<usize> = room.rects.iter().enumerate().filter(|(_, r)| owner(&r.name) == Some(t.id)).map(|(k, _)| k).collect(); let c = vec3(t.x as f32, t.y as f32, t.z as f32);
            match t.shape {
                Shape::Ball => { let r = t.w as f32 / 2.0; s.around.push(Ring { mid: c + Vec3::Z * r, r }); s.bodies.push(Body::Ball { mid: c + Vec3::Z * r, r, face: mine[0] }); }
                Shape::Box | Shape::Painting | Shape::Window => { let half = vec3(t.w as f32, t.d as f32, t.h as f32) / 2.0; let mid = c + Vec3::Z * half.z; s.around.push(Ring { mid, r: half.length() }); s.bodies.push(Body::Box { mid, half, cos, sin, faces: mine }); }
                Shape::Person | Shape::Model => { if mine.is_empty() { continue; } let tri: Vec<_> = mine.iter().map(|k| { let r = &room.rects[*k]; ([r.corner, r.corner + r.u, r.corner + r.v], r.start as u32) }).collect();
                    let (low, high) = tri.iter().flat_map(|t| t.0).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p))); let mid = (low + high) / 2.0; let r = tri.iter().flat_map(|t| t.0).map(|p| p.distance(mid)).fold(0.0, f32::max); s.around.push(Ring { mid, r }); s.bodies.push(Body::Mesh(Mesh::new(tri))); }
            }
        }
        let who: std::collections::HashMap<u32, usize> = spec.things.iter().filter(|t| t.look != Finish::Glass && (!t.mesh() || room.rects.iter().any(|r| owner(&r.name) == Some(t.id)))).enumerate().map(|(k, t)| (t.id, k)).collect();
        for r in &room.rects {
            let form = if matches!(r.kind, Kind::Ball | Kind::Mirror) { Form::Ball } else if r.tri { Form::Triangle } else { Form::Flat }; let shade = r.reflectance.to_array();
            for j in 0..r.nv { for i in 0..r.nu {
                let (eu, ev) = match form { Form::Flat => (r.u / r.nu as f32, r.v / r.nv as f32), Form::Triangle => (r.u, r.v), Form::Ball => { let n = s.normal[r.start + j * r.nu + i]; let flat = n.x.hypot(n.y).max(1e-6); let radius = r.u.length();
                    (vec3(-n.y / flat, n.x / flat, 0.0) * (std::f32::consts::TAU * radius / r.nu as f32 * flat), vec3(-n.z * n.x / flat, -n.z * n.y / flat, flat) * (std::f32::consts::PI * radius / r.nv as f32)) } };
                s.eu.push(eu); s.ev.push(ev); s.area.push(eu.cross(ev).length() * if r.tri { 0.5 } else { 1.0 }); s.rgb.push(shade); s.tri.push(r.tri);
            } }
            s.faces.push(Face { name: r.name.clone(), form, start: r.start, nu: r.nu, nv: r.nv, corner: r.corner, u: r.u, v: r.v, n: r.n, body: owner(&r.name).and_then(|id| who.get(&id).copied()).unwrap_or(NOBODY) });
        }
        s.open = (0..n).map(|k| !s.covered(s.mid[k], s.normal[k])).collect(); s
    }
    pub fn count(&self) -> usize { self.mid.len() }
    pub fn face(&self, name: &str) -> &Face { self.faces.iter().find(|f| f.name == name).unwrap() }
    /// A point of a patch, a and b from 0 to 1.
    pub fn within(&self, k: usize, mut a: f32, mut b: f32) -> Vec3 {
        if self.tri[k] { if a + b > 1.0 { (a, b) = (1.0 - a, 1.0 - b); } self.mid[k] + self.eu[k] * (a - 1.0 / 3.0) + self.ev[k] * (b - 1.0 / 3.0) } else { self.mid[k] + self.eu[k] * (a - 0.5) + self.ev[k] * (b - 0.5) }
    }
    /// Which patches are partly hidden in something.
    pub fn cut(&self) -> Vec<bool> { (0..self.count()).map(|k| !self.tri[k] && !matches!(self.eu[k], Vec3::ZERO) && self.near_box(self.mid[k], (self.eu[k] + self.ev[k]).length()) && (0..16).any(|q| self.covered(self.within(k, (q % 4) as f32 / 4.0 + 0.125, (q / 4) as f32 / 4.0 + 0.125), self.normal[k]))).collect() }
    pub fn near_box(&self, p: Vec3, more: f32) -> bool { self.bodies.iter().zip(&self.around).any(|(b, a)| matches!(b, Body::Box { .. }) && p.distance(a.mid) < a.r + more) }
    /// Which things stand elsewhere than in this older room, or look different to the light; none if more than that has changed, so that nothing of the old one can be kept.
    pub fn since(&self, old: &Space) -> Option<Vec<bool>> {
        if (self.w, self.d, self.h, self.grow) != (old.w, old.d, old.h, old.grow) || self.count() != old.count() || self.faces.len() != old.faces.len() || self.bodies.len() != old.bodies.len() { return None; }
        let mut moved = vec![false; self.bodies.len()];
        for (f, g) in self.faces.iter().zip(&old.faces) { if (f.form, f.start, f.nu, f.nv, f.body) != (g.form, g.start, g.nu, g.nv, g.body) { return None; } let same = (f.corner, f.u, f.v) == (g.corner, g.u, g.v) && f.range().all(|k| self.open[k] == old.open[k]); if f.body == NOBODY { if (f.corner, f.u, f.v) != (g.corner, g.u, g.v) { return None; } } else if !same { moved[f.body] = true; } }
        Some(moved)
    }
    /// Whether something lies on this point of a surface, or so close in front that nobody can see it: a centimetre, because a picture hangs a few millimetres off its wall. The dark gap behind it must not count as part of the wall beside it, or its shadow bleeds out on all sides.
    pub fn covered(&self, p: Vec3, n: Vec3) -> bool { self.buried(p + n * 0.01) }
    /// Inside something solid or outside the room, where nobody can see.
    pub fn buried(&self, p: Vec3) -> bool {
        p.min_element() < 0.0 || p.x > self.w || p.y > self.d || p.z > self.h || self.bodies.iter().any(|b| match b { Body::Box { mid, half, cos, sin, .. } => { let q = p - *mid; (q.x * cos + q.y * sin).abs() < half.x - 1e-4 && (q.y * cos - q.x * sin).abs() < half.y - 1e-4 && q.z.abs() < half.z - 1e-4 } _ => false })
    }
    /// Whether this thing is met between o and o + d.
    #[inline] pub fn meets(&self, body: usize, o: Vec3, d: Vec3) -> bool {
        match &self.bodies[body] {
            Body::Box { mid, half, cos, sin, .. } => { let q = o - *mid; let turn = |v: Vec3| vec3(v.x * cos + v.y * sin, v.y * cos - v.x * sin, v.z); let (a, b) = slab(-*half, *half, turn(q), over(turn(d))); a < b && b > 0.0 && a < 0.9999 }
            Body::Ball { mid, r, .. } => { let q = o - *mid; let a = d.length_squared(); let near = -q.dot(d) / a; let root = r * r - (q + d * near).length_squared(); root > 0.0 && (0.0..0.9999).contains(&(near - (root / a).sqrt())) }
            Body::Mesh(m) => m.hit(o + d * 1e-6, d, 0.9999, true).is_some(),
        }
    }
    /// The first thing a ray meets, without the walls. d has length 1.
    pub fn first(&self, o: Vec3, d: Vec3, skip: usize, far: f32) -> Option<Seen> {
        let mut best: Option<Seen> = None; let mut limit = far;
        for (k, (b, a)) in self.bodies.iter().zip(&self.around).enumerate() {
            if k == skip && !matches!(b, Body::Mesh(_)) { continue; } let q = a.mid - o; let along = q.dot(d); if along + a.r < 0.0 || along - a.r > limit || (q - d * along).length_squared() > a.r * a.r { continue; }
            match b {
                Body::Box { mid, half, cos, sin, faces } => {
                    let q = o - *mid; let turn = |v: Vec3| vec3(v.x * cos + v.y * sin, v.y * cos - v.x * sin, v.z); let (t, away) = slab(-*half, *half, turn(q), over(turn(d)));
                    if t < away && t > 1e-5 && t < limit { limit = t; let p = o + d * t; let f = faces.iter().map(|f| &self.faces[*f]).filter(|f| f.n.dot(d) < 0.0).min_by(|a, b| (p - a.corner).dot(a.n).abs().total_cmp(&(p - b.corner).dot(b.n).abs())); if let Some(f) = f { best = Some(Seen { t, patch: f.at(p) as u32, body: k }); } }
                }
                Body::Ball { mid, r, face } => { let near = (*mid - o).dot(d); let root = r * r - (o + d * near - *mid).length_squared(); if root > 0.0 { let t = near - root.sqrt(); if t > 1e-5 && t < limit { limit = t; best = Some(Seen { t, patch: self.faces[*face].at(o + d * t) as u32, body: k }); } } }
                Body::Mesh(m) => if let Some((t, patch)) = m.hit(o + d * 1e-4, d, limit, false) { limit = t; best = Some(Seen { t, patch, body: k }); }
            }
        }
        best
    }
    /// The wall a ray ends on: how far, and its patch. Works from anywhere inside.
    pub fn wall(&self, o: Vec3, d: Vec3) -> (f32, usize) {
        let mut best = (f32::INFINITY, 0); for (k, f) in self.faces[..6].iter().enumerate() { let c = f.n.dot(d); if c < -1e-6 { let t = (f.corner - o).dot(f.n) / c; if t < best.0 { best = (t.max(0.0), k); } } }
        (best.0, self.faces[best.1].at(o + d * best.0))
    }
}
