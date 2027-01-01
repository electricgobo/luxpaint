//! Light from wall to wall. The room is measured once, on patches of about 25 cm: how much of the light that leaves one reaches the other (form factors,
//! exact for polygons, times what is free between them). After that the bounced light of any lamp is a few multiplications (radiosity: Goral and others 1984).
//! There is no chance in it, so there is no grain. In the end every small patch gets what small things take away from it and send to it, piece by piece.
use crate::{lamps::polygon, space::{Body, COARSE, Form, LIFT, LUM, NOBODY, Ring, Space}};
use glam::{Vec3, vec3};
use std::f32::consts::PI;

/// So many times light is sent on, as many as in the native Luxpaint.
const TIMES: usize = 8;
/// Patches that send out so many times the average count as bright, the strongest of them up to so many.
const BRIGHT: f32 = 3.0; const MOST: usize = 24;

/// The room in larger patches. owner: for each fine patch the larger one it belongs to; near, share: the up to four larger ones between which its light is blended.
pub struct Level { pub count: usize, pub owner: Vec<u32>, pub near: Vec<[u32; 4]>, pub share: Vec<[f32; 4]>, pub area: Vec<f32>, pub rho: Vec<[f32; 3]> }
#[derive(Clone, Copy, PartialEq)] struct Part { p: Vec3, n: Vec3, eu: Vec3, ev: Vec3, whole: f32, area: f32, body: usize, flat: bool, cut: bool, start: usize }

pub struct Bounce {
    pub coarse: Level, pub small: Level,
    form: Vec<f32>, plain: Vec<f32>, walls: usize,              // coarse x coarse: how much of what each patch sends out arrives here; the same for the walls alone, as if nothing stood in the room
    pub quick: Vec<f32>, step: usize, dyed: bool,                 // small x small: all bounces at once, as brightness
    gather: Option<Gather>, parts: Vec<Part>, scale: Vec<f32>, kept: Option<Kept>,
}
/// What is still true after things were moved. rings: where they stood and where they stand; same: the fine patches that are as they were.
struct Kept { was: Gather, moved: Vec<bool>, rings: Vec<Ring>, same: Vec<bool> }
/// What each fine patch gets from things instead of from the wall behind them; for triangles all they see. first: where the entries of a patch begin.
struct Gather { first: Vec<u32>, share: Vec<f32>, thing: Vec<u32>, wall: Vec<u32>, /** for each patch, where the entries of each thing end */ ends: Vec<u32>, done: usize }
const NONE: u32 = u32::MAX;

fn pieces(long: f32, size: f64) -> usize { (((long as f64 / size * 1e5).round() / 1e5 + 0.5).floor() as usize).max(1) }
/// Rows of `a` (n x n) times v.
fn apply(a: &[f32], v: &[f32], out: &mut [f32]) { let n = v.len(); for (row, o) in a.chunks_exact(n).zip(out) { *o = dot(row, v); } }
#[inline] pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0f32; 16]; let (x, y) = (a.chunks_exact(16), b.chunks_exact(16)); let rest: f32 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| a * b).sum(); for (a, b) in x.zip(y) { for k in 0..16 { s[k] += a[k] * b[k]; } } s.iter().sum::<f32>() + rest
}
fn product(a: &[f32], b: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![0f32; n * n]; for (row, o) in a.chunks_exact(n).zip(out.chunks_exact_mut(n)) { for from in (0..n).step_by(4) { if from + 4 <= n { let k = &row[from..from + 4]; let (b0, r) = b[from * n..(from + 4) * n].split_at(n); let (b1, r) = r.split_at(n); let (b2, b3) = r.split_at(n); for i in 0..n { o[i] += k[0] * b0[i] + k[1] * b1[i] + k[2] * b2[i] + k[3] * b3[i]; } } else { for j in from..n { for i in 0..n { o[i] += row[j] * b[j * n + i]; } } } } } out
}

impl Level {
    pub fn blend(&self, k: usize, of: &[f32]) -> f32 { let (n, s) = (&self.near[k], &self.share[k]); of[n[0] as usize] * s[0] + of[n[1] as usize] * s[1] + of[n[2] as usize] * s[2] + of[n[3] as usize] * s[3] }
    /// Light on fine patches as the mean on the larger ones.
    pub fn mean(&self, s: &Space, light: &[f32]) -> Vec<f32> { let mut out = vec![0f32; self.count]; for k in 0..light.len() { if s.open[k] { out[self.owner[k] as usize] += light[k] * s.area[k]; } } for (o, a) in out.iter_mut().zip(&self.whole(s)) { *o /= a.max(1e-9); } out }
    fn whole(&self, s: &Space) -> Vec<f32> { let mut a = vec![0f32; self.count]; for k in 0..s.count() { if s.open[k] { a[self.owner[k] as usize] += s.area[k]; } } a }
    /// Surfaces in nu x nv larger patches each; people and models in clusters of triangles that lie close together and look the same way.
    fn new(s: &Space, size: impl Fn(usize) -> (usize, usize), cell: f32) -> (Self, Vec<Vec<u32>>) {
        let n = s.count(); let (mut owner, mut near, mut share) = (vec![0u32; n], vec![[0u32; 4]; n], vec![[1.0f32, 0.0, 0.0, 0.0]; n]); let mut count = 0; let mut known = std::collections::HashMap::new();
        for (at, f) in s.faces.iter().enumerate() {
            if f.form == Form::Triangle { let (p, n) = (s.mid[f.start], s.normal[f.start]); let a = n.abs(); let way = if a.x > a.y && a.x > a.z { (n.x > 0.0) as i32 } else if a.y > a.z { 2 + (n.y > 0.0) as i32 } else { 4 + (n.z > 0.0) as i32 }; let person = f.name.starts_with("person"); let c = p / cell; let key = (f.body, way, if person { 0 } else { c.x as i32 }, if person { 0 } else { c.y as i32 }, c.z as i32);
                let k = *known.entry(key).or_insert_with(|| { count += 1; count - 1 }); owner[f.start] = k as u32; near[f.start] = [k as u32; 4]; continue; }
            let (cu, cv) = size(at); let start = count; count += cu * cv;
            let axis = |i: usize, n: usize, c: usize, around: bool| { let x = (i as f32 + 0.5) * c as f32 / n as f32 - 0.5; if around { let a = x.floor(); (((a as i32).rem_euclid(c as i32)) as usize, ((a as i32 + 1).rem_euclid(c as i32)) as usize, x - a) } else { let x = x.clamp(0.0, (c - 1) as f32); let a = (x as usize).min(c.saturating_sub(2)); (a, (a + 1).min(c - 1), x - a as f32) } };
            for j in 0..f.nv { for i in 0..f.nu { let k = f.start + j * f.nu + i; owner[k] = (start + ((j as f32 + 0.5) * cv as f32 / f.nv as f32) as usize * cu + ((i as f32 + 0.5) * cu as f32 / f.nu as f32) as usize) as u32;
                let ((u0, u1, x), (v0, v1, y)) = (axis(i, f.nu, cu, f.form == Form::Ball), axis(j, f.nv, cv, false)); near[k] = [v0 * cu + u0, v0 * cu + u1, v1 * cu + u0, v1 * cu + u1].map(|a| (start + a) as u32); share[k] = [(1.0 - y) * (1.0 - x), (1.0 - y) * x, y * (1.0 - x), y * x]; } }
        }
        let mut own = vec![vec![]; count]; for k in 0..n { own[owner[k] as usize].push(k as u32); } let mut l = Self { count, owner, near, share, area: vec![], rho: vec![] };
        // hidden larger patches must not darken the floor beside a block
        l.area = l.whole(s); let clear: Vec<bool> = own.iter().zip(&l.area).map(|(own, a)| *a > 0.08 * own.iter().map(|k| s.area[*k as usize]).sum::<f32>()).collect();
        for k in 0..n { let mut all = 0.0; for i in 0..4 { if !clear[l.near[k][i] as usize] { l.share[k][i] = 0.0; } all += l.share[k][i]; } if all > 1e-3 { for v in &mut l.share[k] { *v /= all; } } else { l.near[k] = [l.owner[k]; 4]; l.share[k] = [if clear[l.owner[k] as usize] { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]; } }
        l.rho = own.iter().map(|o| s.rgb[o[0] as usize]).collect(); for (a, c) in l.area.iter_mut().zip(&clear) { if !c { *a = 0.0; } } (l, own)
    }
}

impl Bounce {
    pub fn new(s: &Space) -> Self { Self::after(s, None) }
    /// The same, knowing the room from before some things were moved, and which: what they had and have nothing to do with is taken over. It comes out as if all were worked out anew.
    pub fn after(s: &Space, old: Option<(&Space, Bounce, Vec<bool>)>) -> Self {
        let mut known = None; let mut kept = None; if let Some((o, b, moved)) = old { let rings: Vec<Ring> = (0..moved.len()).filter(|b| moved[*b]).flat_map(|b| [&o.around[b], &s.around[b]]).map(|r| Ring { mid: r.mid, r: r.r + 0.02 }).collect(); let body = bodies_of(s);
            let same = (0..s.count()).map(|k| s.open[k] == o.open[k] && (body[k] == NOBODY || !moved[body[k]])).collect(); known = Some((b.parts, b.scale, b.form, b.plain, rings.iter().map(|r| Ring { mid: r.mid, r: r.r }).collect::<Vec<_>>())); kept = b.gather.map(|was| Kept { was, moved, rings, same }); }
        let size = COARSE * s.grow; let grid = |k: usize| { let f = &s.faces[k]; if f.form == Form::Ball { let n = (std::f64::consts::PI * f.u.length() as f64 / size + 0.5).floor().clamp(6.0, 48.0) as usize; (2 * n, n) } else { (pieces(f.u.length(), size), pieces(f.v.length(), size)) } };
        let (coarse, own) = Level::new(s, grid, 0.35); let three = |k: usize| { let (u, v) = grid(k); (u.div_ceil(3), v.div_ceil(3)) }; let (small, _) = Level::new(s, three, 0.8);
        let m = coarse.count; let mut parts = Vec::with_capacity(m); let mut of = vec![(0usize, 0usize); m];
        for (k, f) in s.faces.iter().enumerate() { if f.form != Form::Triangle { let first = coarse.owner[f.start] as usize; let (cu, cv) = grid(k); for i in 0..cu * cv { of[first + i] = (k, i); } } }
        for c in 0..m {
            let o = &own[c]; let f = o[0] as usize; let whole: f32 = o.iter().map(|k| s.area[*k as usize]).sum(); let area = coarse.area[c]; let k = of[c].0;
            if s.tri[f] { let body = s.faces.iter().find(|q| q.start == f).unwrap().body; let v: Vec3 = o.iter().map(|k| s.normal[*k as usize] * s.area[*k as usize]).sum(); let p = o.iter().map(|k| s.mid[*k as usize] * s.area[*k as usize]).sum::<Vec3>() / whole; let a = v.length().max(1e-6); parts.push(Part { p, n: v / a, eu: Vec3::ZERO, ev: Vec3::ZERO, whole: a, area: a, body, flat: false, cut: false, start: f }); continue; }
            let face = &s.faces[k]; let (cu, cv) = grid(k); let (i, j) = (of[c].1 % cu, of[c].1 / cu);
            let (p, n, eu, ev) = if face.form == Form::Flat { let (u, v) = (face.u / cu as f32, face.v / cv as f32); (face.corner + u * (i as f32 + 0.5) + v * (j as f32 + 0.5), face.n, u, v) } else { let ((sa, ca), (sb, cb)) = (((i as f32 + 0.5) / cu as f32 * 2.0 * PI).sin_cos(), (((j as f32 + 0.5) / cv as f32 - 0.5) * PI).sin_cos()); let n = vec3(cb * ca, cb * sa, sb); let r = face.u.length(); (face.corner + n * r, n, vec3(-sa, ca, 0.0) * (2.0 * PI * r / cu as f32 * cb), vec3(-sb * ca, -sb * sa, cb) * (PI * r / cv as f32)) };
            let whole = eu.cross(ev).length(); parts.push(Part { p, n, eu, ev, whole, area: if area > 0.0 { whole * (area / o.iter().map(|k| s.area[*k as usize]).sum::<f32>()) } else { 0.0 }, body: face.body, flat: face.form == Form::Flat, cut: o.iter().any(|k| !s.open[*k as usize]) || (face.body == NOBODY || face.form == Form::Flat) && (0..16).any(|q| s.covered(p + eu * ((q % 4) as f32 / 3.02 - 0.496) + ev * ((q / 4) as f32 / 3.02 - 0.496), n)), start: f });
        }
        let walls = s.faces[..6].iter().enumerate().map(|(k, _)| { let (a, b) = grid(k); a * b }).sum(); let (form, plain, scale) = measure(s, &parts, walls, known);
        let dyed = coarse.rho.iter().any(|c| (c[0] - c[1]).abs() + (c[1] - c[2]).abs() > 1e-4);
        // all bounces at once on the small level, as brightness
        let n = small.count; let mut sent = vec![0f32; n * n]; let up: Vec<usize> = (0..m).map(|c| small.owner[own[c][0] as usize] as usize).collect(); let mut area = vec![0f32; n]; for c in 0..m { area[up[c]] += parts[c].area; }
        for i in 0..m { let row = &mut sent[up[i] * n..(up[i] + 1) * n]; let w = parts[i].area / area[up[i]].max(1e-9); if w <= 0.0 { continue; } for (j, f) in form[i * m..(i + 1) * m].iter().enumerate() { row[up[j]] += f * w; } }
        let mut quick = vec![0f32; n * n];
        for c in 0..if dyed { 3 } else { 1 } {
            let mut a = sent.clone(); for row in a.chunks_exact_mut(n) { for j in 0..n { row[j] *= small.rho[j][c]; } }
            let plus = |a: &[f32]| { let mut a = a.to_vec(); for i in 0..n { a[i * n + i] += 1.0; } a }; let a2 = product(&a, &a, n); let a4 = product(&a2, &a2, n); let mut sum: Vec<f32> = a.iter().zip(&a2).map(|(x, y)| x + y).collect(); sum = product(&sum, &plus(&a2), n); sum = product(&sum, &plus(&a4), n);
            let w = if dyed { LUM[c] } else { 1.0 }; for (q, v) in quick.iter_mut().zip(&sum) { *q += w * v; }
        }
        Self { coarse, small, form, plain, walls, quick, step: n, dyed, gather: None, parts, scale, kept }
    }
    /// Everything that bounces, on the small level, for direct light there.
    pub fn quickly(&self, direct: &[f32], out: &mut [f32]) { let _ = self.step; apply(&self.quick, direct, out); }
    /// Direct light on the coarse patches with all that bounces, for one colour.
    fn settled(&self, direct: &[f32], c: usize) -> Vec<f32> {
        let m = self.coarse.count; let mut all = direct.to_vec(); let mut last = direct.to_vec(); let mut next = vec![0f32; m];
        for _ in 0..TIMES { for (l, r) in last.iter_mut().zip(&self.coarse.rho) { *l *= r[c]; } apply(&self.form, &last, &mut next); std::mem::swap(&mut last, &mut next); for (a, l) in all.iter_mut().zip(&last) { *a += l; } } all
    }
    /// The bounced light on every fine patch, for direct light in one or three colours. fine: with the shadows of small things (after `prepare`).
    pub fn bounced(&self, s: &Space, direct: &[Vec<f32>], fine: bool) -> [Vec<f32>; 3] {
        let m = self.coarse.count; let n = s.count(); let colours = if !self.dyed && direct.len() == 1 { 1 } else { 3 }; let three = |mut v: Vec<Vec<f32>>| { while v.len() < 3 { v.push(v[0].clone()); } <[Vec<f32>; 3]>::try_from(v).unwrap() };
        // what every larger patch sends out, and what arrives from it on the fine ones
        let mut sent: Vec<Vec<f32>> = (0..colours).map(|c| self.settled(&self.coarse.mean(s, &direct[c % direct.len()]), c).iter().zip(&self.coarse.rho).map(|(e, r)| e * r[c]).collect()).collect();
        let mut out: Vec<Vec<f32>> = sent.iter().map(|sent| { let mut last = vec![0f32; m]; apply(&self.form, sent, &mut last); (0..n).map(|k| if s.open[k] { self.coarse.blend(k, &last) } else { 0.0 }).collect() }).collect(); let Some(g) = self.gather.as_ref().filter(|_| fine) else { return three(out) };
        let mut glow: Vec<Vec<f32>> = (0..colours).map(|c| (0..n).map(|k| (direct[c % direct.len()][k] + out[c][k]) * s.rgb[k][c]).collect()).collect();
        // the few places that are much brighter than the rest shine like lamps, with shadows of their own; everything else is looked at piece by piece
        let bright = self.bright(&sent); let own = self.shine(s, &bright, &glow); for c in &bright { for v in &mut sent { v[*c] = 0.0; } } if !bright.is_empty() { let mut is = vec![false; m]; for c in &bright { is[*c] = true; } for k in 0..n { if is[self.coarse.owner[k] as usize] { for v in &mut glow { v[k] = 0.0; } } } }
        for c in 0..colours {
            // what the walls alone would send, and what things change about that
            let (sent, glow) = (&sent[c], &glow[c]); let flat: Vec<f32> = (0..n).map(|k| if self.coarse.owner[k] < self.walls as u32 { self.coarse.blend(k, sent) } else { 0.0 }).collect(); let plain: Vec<f32> = self.plain.chunks_exact(self.walls).map(|r| dot(r, &sent[..self.walls])).collect();
            for k in 0..n { if !s.open[k] { continue; } let mut e = if s.tri[k] { 0.0 } else { self.coarse.blend(k, &plain) }; for i in g.first[k] as usize..g.first[k + 1] as usize { let (t, w) = (g.thing[i], g.wall[i]); let mut v = 0.0; if t != NONE { v += glow[t as usize]; } if w != NONE { v -= flat[w as usize]; } e += g.share[i] * v; } out[c][k] = e.max(0.0) + own[c][k]; }
        }
        three(out)
    }
    /// The larger patches that send out much more than the average: a painted spot on a wall or a picture. Its shadows are sharp, and the few directions in which a place looks at a thing would hit it or miss it by chance.
    fn bright(&self, sent: &[Vec<f32>]) -> Vec<usize> {
        let light = |k: usize| if sent.len() == 1 { sent[0][k] } else { (0..3).map(|c| sent[c][k] * LUM[c]).sum() }; let area = &self.coarse.area; let mean = (0..self.coarse.count).map(|k| light(k) * area[k]).sum::<f32>() / area.iter().sum::<f32>().max(1e-9);
        let mut all: Vec<usize> = (0..self.coarse.count).filter(|k| self.parts[*k].flat && area[*k] > 0.0 && light(*k) > BRIGHT * mean).collect(); all.sort_by(|a, b| (light(*b) * area[*b]).total_cmp(&(light(*a) * area[*a]))); all.truncate(MOST); all
    }
    /// The light that comes straight from these patches, each in four quarters: how large a quarter is from here (exact when it is near), and whether anything stands between.
    fn shine(&self, s: &Space, bright: &[usize], glow: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let n = s.count(); let mut out = vec![vec![0f32; n]; glow.len()]; if bright.is_empty() { return out; }
        struct Quarter { p: Vec3, n: Vec3, u: Vec3, v: Vec3, area: f32, size: f32, light: [f32; 3], /** from far away one quarter stands for all four */ all: Option<[f32; 3]> }
        let mut which = vec![usize::MAX; self.coarse.count]; for (i, c) in bright.iter().enumerate() { which[*c] = i; } let mut sum = vec![(Vec3::ZERO, 0f32, [0f32; 3]); 4 * bright.len()];
        for k in 0..n { let w = which[self.coarse.owner[k] as usize]; if w == usize::MAX || !s.open[k] { continue; } let part = &self.parts[bright[w]]; let d = s.mid[k] - part.p; let q = &mut sum[4 * w + (d.dot(part.eu) > 1e-3 * part.eu.length_squared()) as usize + 2 * (d.dot(part.ev) > 1e-3 * part.ev.length_squared()) as usize]; let a = s.area[k]; q.0 += s.mid[k] * a; q.1 += a; for (c, g) in glow.iter().enumerate() { q.2[c] += g[k] * a; } }
        let all: Vec<Quarter> = sum.iter().enumerate().filter(|(_, q)| q.1 > 0.0).map(|(i, q)| { let part = &self.parts[bright[i / 4]]; let less = (q.1 / (part.whole / 4.0)).sqrt();      // more than one for a middle row, which goes to one side as a whole: a picture's narrow top edge is only one row deep
            let (u, v) = (part.eu / 2.0 * less, part.ev / 2.0 * less); Quarter { p: q.0 / q.1, n: part.n, u, v, area: u.cross(v).length(), size: u.length().max(v.length()), light: q.2.map(|l| l / q.1), all: { let four = &sum[i / 4 * 4..i / 4 * 4 + 4]; let speaks = (0..4).map(|t| (i / 4 * 3 + t) % 4).find(|t| four[*t].1 > 0.0) == Some(i % 4); speaks.then(|| std::array::from_fn(|c| four.iter().map(|f| f.2[c]).sum::<f32>() / q.1)) } } }).collect();
        // those on the same side of something belong together: what stands between it and a place is looked up once
        let mut groups: Vec<(Vec3, f32, Vec<usize>)> = vec![]; { let mut known: Vec<(Vec3, f32, Vec<usize>)> = vec![]; for (i, q) in all.iter().enumerate() { let far = q.p.dot(q.n); if let Some(g) = known.iter_mut().find(|g| g.0.dot(q.n) > 0.999 && (g.1 - far).abs() < 1e-3 && all[g.2[0]].p.distance(q.p) < 1.5) { g.2.push(i); } else { known.push((q.n, far, vec![i])); } }
            for (_, _, mine) in known { let mid = mine.iter().map(|i| all[*i].p).sum::<Vec3>() / mine.len() as f32; let r = mine.iter().map(|i| all[*i].p.distance(mid)).fold(0.0, f32::max); groups.push((mid, r, mine)); } }
        let places = [(0.31f32, 0.23f32), (0.77, 0.31), (0.23, 0.69), (0.69, 0.77)]; let mut between = Vec::with_capacity(s.bodies.len());
        for k in 0..n {
            if !s.open[k] { continue; } let normal = s.normal[k]; let mid = s.mid[k] + normal * LIFT; let half = s.eu[k].length_squared().max(s.ev[k].length_squared()).sqrt() * 0.71;
            // a place is a little piece, not a point: its four quarters take turns, which softens edges
            let beside = s.near_box(mid, 2.0 * half + 0.02); let from = places.map(|(a, b)| if s.tri[k] { mid } else { let q = s.within(k, a, b); if beside && s.covered(q, normal) { mid } else { q + normal * LIFT } });
            for (middle, wide, mine) in &groups {
                if (*middle - mid).dot(normal) < -wide { continue; } let line = *middle - mid; let long = line.length_squared().max(1e-9); let far = long.sqrt() - wide > 2.5; between.clear();
                between.extend((0..s.bodies.len()).filter(|b| { let c = s.around[*b].mid - mid; if c.dot(normal) < -s.around[*b].r - half { return false; } let t = (c.dot(line) / long).clamp(0.0, 1.0); let r = s.around[*b].r + half.max(*wide); (line * t - c).length_squared() < r * r }));
                // what stands in the way of one quarter most likely does for the next, so it is asked first
                for i in mine { let q = &all[*i]; let light = if far { let Some(l) = &q.all else { continue }; l } else { &q.light }; let once = [from[(i + i / 4) % 4]];
                    // from close by it matters a lot where in the place one stands, so all four are asked
                    let near = (q.p - mid).length_squared() < 9.0 * (q.size + half) * (q.size + half); let stand: &[Vec3] = if near { &from } else { &once }; let part = 1.0 / stand.len() as f32;
                    for o in stand { let o = *o; let d = q.p - o; let (x, y) = (d.dot(normal), -d.dot(q.n)); if y <= 1e-4 { continue; } let d2 = d.length_squared();
                        let share = if d2 > 16.0 * q.size * q.size { if x <= 0.0 { continue; } x * y * q.area / (PI * d2 * d2) } else { let (u, v) = (q.u / 2.0, q.v / 2.0); polygon(&[d - u - v, d + u - v, d + u + v, d - u + v], normal) }; if share <= 1e-7 { continue; }
                        let d = d + q.n * LIFT; if let Some(at) = between.iter().position(|b| { let c = s.around[*b].mid - o; let t = (c.dot(d) / d2).clamp(0.0, 1.0); (d * t - c).length_squared() < s.around[*b].r * s.around[*b].r * 1.01 && s.meets(*b, o, d) }) { between.swap(0, at); continue; } for (c, o) in out.iter_mut().enumerate() { o[k] += part * share * light[c]; } } }
            }
        }
        out
    }
    /// All that arrives on these patches, looked at in very many directions: slow, only to check the rest against (tests/check_shadows.py).
    pub fn truth(&self, s: &Space, direct: &[f32], of: std::ops::Range<usize>, rays: usize) -> Vec<f32> {
        let b = &self.bounced(s, &[direct.to_vec()], true)[0]; let glow: Vec<f32> = (0..s.count()).map(|k| (direct[k] + b[k]) * s.rgb[k][0]).collect();
        of.map(|k| { if !s.open[k] { return 0.0; } let n = s.normal[k]; let (u, v) = frame(n); let o = s.mid[k] + n * LIFT; let mut e = 0.0; for j in 0..rays { for i in 0..rays { let r = ((j as f32 + 0.5) / rays as f32).sqrt(); let (sin, cos) = ((i as f32 + (j as f32 * 0.618034).fract()) / rays as f32 * 2.0 * PI).sin_cos(); let d = (u * (r * cos) + v * (r * sin) + n * (1.0 - r * r).sqrt()).normalize(); let (far, wall) = s.wall(o, d); let at = s.first(o, d, NOBODY, far).map_or(wall, |h| h.patch as usize); if s.normal[at].dot(d) < 0.0 { e += glow[at]; } } } e / (rays * rays) as f32 }).collect()
    }
    /// Looks at what stands around, for so many fine patches; true while there is more to do. The engine does this while it waits.
    pub fn prepare(&mut self, s: &Space, many: usize) -> bool {
        let n = s.count(); let g = self.gather.get_or_insert_with(|| Gather { first: vec![0], share: vec![], thing: vec![], wall: vec![], done: 0, ends: vec![] }); let end = (g.done + many).min(n); let body = bodies_of(s); let nb = s.bodies.len(); let kept = self.kept.as_ref();
        for k in g.done..end {
            let was = kept.filter(|w| k < w.was.done && w.same[k]);
            if s.open[k] { if !s.tri[k] { g.things(s, k, body[k], was); } else if let Some(w) = was.filter(|w| { let (o, n) = (s.mid[k] + s.normal[k] * LIFT, s.normal[k]); w.rings.iter().all(|r| (r.mid - o).dot(n) < -r.r) }) { g.take(&w.was, w.was.first[k], w.was.first[k + 1]); } else { g.around(s, k); } }
            g.ends.resize((k + 1) * nb, g.share.len() as u32); g.first.push(g.share.len() as u32);
        }
        g.done = end; if end == n { self.kept = None; } end < n
    }
    pub fn numbers(&self) -> String { format!("{} coarse, {} small, {} entries", self.coarse.count, self.small.count, self.gather.as_ref().map_or(0, |g| g.share.len())) }
}

pub fn bodies_of(s: &Space) -> Vec<usize> { let mut out = vec![NOBODY; s.count()]; for f in &s.faces { out[f.range()].fill(f.body); } out }

/// Form factors between all coarse patches, with and without what stands between them.
type Known = (Vec<Part>, Vec<f32>, Vec<f32>, Vec<f32>, Vec<Ring>);
/// known: the same from before things were moved, with the places they left and took. Pairs of patches that have nothing to do with these keep their number.
fn measure(s: &Space, parts: &[Part], walls: usize, known: Option<Known>) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let m = parts.len(); let known = known.filter(|k| k.0.len() == m); let same: Vec<bool> = (0..m).map(|i| known.as_ref().is_some_and(|k| k.0[i] == parts[i])).collect(); let still: Vec<bool> = (0..m).map(|i| known.as_ref().is_some_and(|k| k.0[i].body == parts[i].body && Part { area: 0.0, cut: false, ..k.0[i] } == Part { area: 0.0, cut: false, ..parts[i] })).collect(); let mut touched = vec![true; m]; let mut form = vec![0f32; m * m]; let mut plain = vec![0f32; m * walls]; let nb = s.bodies.len(); let mut maybe = vec![0u64; m];
    let size: Vec<f32> = parts.iter().map(|p| p.whole.sqrt()).collect(); let reach: Vec<f32> = parts.iter().map(|p| (p.eu.length_squared() + p.ev.length_squared()).sqrt() / 2.0).collect(); let corners: Vec<[Vec3; 4]> = parts.iter().map(|p| [p.p - (p.eu + p.ev) / 2.0, p.p + (p.eu - p.ev) / 2.0, p.p + (p.eu + p.ev) / 2.0, p.p + (p.ev - p.eu) / 2.0]).collect();
    let places = [(-0.29f32, -0.21f32), (0.21, -0.29), (0.29, 0.21), (-0.21, 0.29)];
    for i in 0..m {
        let a = &parts[i]; for v in &mut maybe[i + 1..] { *v = 0; }
        let on_way = |ring: &Ring, j: usize| { let c = ring.mid - a.p; let d = parts[j].p - a.p; let t = (c.dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0); let r = ring.r + reach[i] * (1.0 - t) + reach[j] * t; (d * t - c).length_squared() < r * r }; let behind = |ring: &Ring| a.flat && (ring.mid - a.p).dot(a.n) < -ring.r - reach[i];
        let old = known.as_ref().filter(|_| same[i]);
        if let Some((_, scale, was, _, rings)) = old {
            for j in i + 1..m { touched[j] = !same[j]; } for ring in rings.iter().filter(|r| !behind(r)) { for j in i + 1..m { touched[j] |= on_way(ring, j); } }
            for j in i + 1..m { if !touched[j] { let e = was[i * m + j]; if e > 0.0 { let e = e * a.area / (scale[i] * scale[j]); form[i * m + j] = e; form[j * m + i] = e; } } }
            for (b, ring) in s.around.iter().enumerate() { if behind(ring) { continue; } let bit = 1u64 << b.min(63); for j in i + 1..m { if touched[j] && on_way(ring, j) { maybe[j] |= bit; } } }
        } else {
            touched[i + 1..].fill(true); for (b, ring) in s.around.iter().enumerate() { if behind(ring) { continue; } let bit = 1u64 << b.min(63); for j in i + 1..m { maybe[j] |= if on_way(ring, j) { bit } else { 0 }; } }
        }
        for j in i + 1..m {
            if !touched[j] { continue; } let b = &parts[j]; if a.body != NOBODY && a.body == b.body && !(a.flat && b.flat) { continue; } let d = b.p - a.p; let (x, y) = (d.dot(a.n), -d.dot(b.n)); let d2 = d.length_squared(); let big = size[i].max(size[j]);
            let close = d2 < 25.0 * big * big && a.eu != Vec3::ZERO && b.eu != Vec3::ZERO; if !close && (x <= 0.0 || y <= 0.0) { continue; }
            let f = if !close { x * y / (PI * d2 * d2) * a.whole * b.whole } else {
                if x < -reach[j] || y < -reach[i] { continue; } let k = if d2 < 4.0 * big * big { 4 } else { 2 };
                let half = |a: &Part, c: &[Vec3; 4], b: &Part| { let mut e = 0.0; for u in 0..k { for v in 0..k { let q = a.p + a.eu * ((u as f32 + 0.5) / k as f32 - 0.5) + a.ev * ((v as f32 + 0.5) / k as f32 - 0.5); if (q - b.p).dot(b.n) > 1e-5 { e += polygon(&c.map(|c| c - q), a.n); } } } e / (k * k) as f32 * a.whole };
                (half(a, &corners[j], b) + half(b, &corners[i], a)) / 2.0 };
            if f <= 0.0 { continue; } if j < walls { plain[i * walls + j] = f; } if i < walls { plain[j * walls + i] = f; }
            if a.area <= 0.0 || b.area <= 0.0 { continue; }
            let mut bits = maybe[j]; if a.body != NOBODY && !a.flat { bits &= !(1 << a.body.min(63)); } if b.body != NOBODY && !b.flat { bits &= !(1 << b.body.min(63)); }
            let free = if bits == 0 && !a.cut && !b.cut { 1.0 } else {
                let mut sum = 0.0; for (k, (u, v)) in places.iter().enumerate() { let (g, h) = places[(k * 3 + i + j) % 4]; let p = a.p + a.eu * *u + a.ev * *v + a.n * LIFT; let q = b.p + b.eu * g + b.ev * h + b.n * LIFT; if (a.cut && s.covered(p, a.n)) || (b.cut && s.covered(q, b.n)) { continue; }
                    let mut rest = bits; let mut ok = true; while rest != 0 && ok { let k = rest.trailing_zeros() as usize; rest &= rest - 1; ok = if k < 63 { !s.meets(k, p, q - p) } else { (63..nb).all(|k| k == a.body && !a.flat || k == b.body && !b.flat || !s.meets(k, p, q - p)) }; } if ok { sum += 0.25; } } sum };
            let e = f * free; form[i * m + j] = e; form[j * m + i] = e;
        }
    }
    // everything a patch sees adds up to one, or light would get lost or come from nowhere; both directions stay equal (iterative scaling)
    let mut scale = vec![1f32; m];
    for _ in 0..6 { for i in 0..m { if parts[i].area <= 0.0 { continue; } let sum = dot(&form[i * m..(i + 1) * m], &scale) * scale[i]; if sum > 0.0 { scale[i] = (scale[i] * (parts[i].area / sum).sqrt()).clamp(0.3, 3.0); } } }
    for i in 0..m { let k = if parts[i].area > 0.0 { scale[i] / parts[i].area } else { 0.0 }; for (v, s) in form[i * m..(i + 1) * m].iter_mut().zip(&scale) { *v *= k * s; } let row = &mut plain[i * walls..(i + 1) * walls]; if let Some(k) = known.as_ref().filter(|_| still[i]) { row.copy_from_slice(&k.3[i * walls..(i + 1) * walls]); continue; } let sum: f32 = row.iter().sum(); if sum > 0.0 { row.iter_mut().for_each(|v| *v /= sum); } }
    (form, plain, scale)
}

/// Two directions that stand square on n.
fn frame(n: Vec3) -> (Vec3, Vec3) { let u = if n.z.abs() < 0.9 { vec3(-n.y, n.x, 0.0).normalize() } else { vec3(0.0, n.z, -n.y).normalize() }; (u, n.cross(u)) }

impl Gather {
    fn add(&mut self, share: f32, thing: u32, wall: u32) { self.share.push(share); self.thing.push(thing); self.wall.push(wall); }
    fn take(&mut self, was: &Gather, from: u32, to: u32) { let r = from as usize..to as usize; self.share.extend_from_slice(&was.share[r.clone()]); self.thing.extend_from_slice(&was.thing[r.clone()]); self.wall.extend_from_slice(&was.wall[r]); }
    /// All that a triangle of a person or model sees, in an even fan of directions.
    fn around(&mut self, s: &Space, k: usize) {
        const N: usize = 14; let n = s.normal[k]; let (u, v) = frame(n); let o = s.mid[k] + n * LIFT;
        for j in 0..N { for i in 0..N { let r = ((j as f32 + 0.5) / N as f32).sqrt(); let (sin, cos) = ((i as f32 + 0.5 * (j % 2) as f32) / N as f32 * 2.0 * PI).sin_cos(); let d = (u * (r * cos) + v * (r * sin) + n * (1.0 - r * r).sqrt()).normalize();
            let (far, wall) = s.wall(o, d); let at = s.first(o, d, NOBODY, far).map_or(wall, |h| h.patch as usize); if s.normal[at].dot(d) < 0.0 { self.add(1.0 / (N * N) as f32, at as u32, NONE); } } }
    }
    /// The things a patch sees: each piece of them, and the wall that would be seen without it.
    fn things(&mut self, s: &Space, k: usize, own: usize, was: Option<&Kept>) {
        let n = s.normal[k]; let o = s.mid[k] + n * LIFT; let nb = s.bodies.len();
        // where moved things were and are, as seen from here: direction, how wide, and where they begin
        let near: Vec<(Vec3, f32, f32)> = was.iter().flat_map(|w| &w.rings).filter(|r| (r.mid - o).dot(n) > -r.r).map(|r| { let c = r.mid - o; let far = c.length(); if far <= r.r { (n, 4.0, 0.0) } else { (c / far, (r.r / far).asin() + 1e-3, far - r.r) } }).collect();
        for (b, body) in s.bodies.iter().enumerate() {
            self.ends.resize(k * nb + b, self.share.len() as u32);
            if b == own && !matches!(body, Body::Mesh(_)) { continue; } let ring = &s.around[b]; let c = ring.mid - o; let up = c.dot(n); if up < -ring.r { continue; } let d2 = c.length_squared(); let far = d2.sqrt();
            if ring.r * ring.r / d2 * ((up + ring.r) / far).min(1.0) < 4e-4 { continue; }      // too small to matter
            if let Some(w) = was && !w.moved[b] && near.iter().all(|(d, wide, begins)| *begins > far + ring.r || far > ring.r && (d.dot(c) / far).clamp(-1.0, 1.0).acos() > wide + (ring.r / far).asin()) { let i = k * nb + b; self.take(&w.was, if b == 0 { w.was.first[k] } else { w.was.ends[i - 1] }, w.was.ends[i]); continue; }
            match body {
                Body::Box { faces, .. } => for f in faces {
                    let f = &s.faces[*f]; if (o - f.corner).dot(f.n) <= 1e-4 { continue; } let (lu, lv) = (f.u.length(), f.v.length());
                    let near = { let q = o - f.corner; let (a, b) = ((q.dot(f.u) / (lu * lu)).clamp(0.0, 1.0), (q.dot(f.v) / (lv * lv)).clamp(0.0, 1.0)); (q - f.u * a - f.v * b).length() }; let step = |l: f32| ((l / (near + 0.35 * l).max(0.08) / 0.5).ceil() as usize).clamp(1, 8);
                    let (nu, nv) = (step(lu), step(lv)); self.pane(s, o, n, b, f.corner, f.u / nu as f32, f.v / nv as f32, nu, nv, 0);
                }
                Body::Ball { r, .. } => {
                    let wide = 1.0 - (1.0 - (r * r / d2).min(1.0)).sqrt(); let (rings, turns) = if wide > 0.05 { (8, 16) } else if wide > 0.01 { (5, 10) } else { (3, 6) }; let w = c / far; let (u, v) = frame(w); let each = 2.0 * wide / (rings * turns) as f32;
                    for j in 0..rings { let cos = 1.0 - wide * (j as f32 + 0.5) / rings as f32; let sin = (1.0 - cos * cos).max(0.0).sqrt(); for i in 0..turns { let (q, p) = ((i as f32 + 0.5 * (j % 2) as f32) / turns as f32 * 2.0 * PI).sin_cos(); let d = w * cos + u * (sin * p) + v * (sin * q); let e = d.dot(n); if e > 0.0 { self.ray(s, o, d, b, each * e); } } }
                }
                Body::Mesh(_) => {
                    let w = c / far; let (u, v) = frame(w); let (mut a, mut h) = (0f32, 0f32); let (low, high) = s.reach(b); for i in 0..8 { let q = vec3(if i & 1 > 0 { high.x } else { low.x }, if i & 2 > 0 { high.y } else { low.y }, if i & 4 > 0 { high.z } else { low.z }) - ring.mid; a = a.max(q.dot(u).abs()); h = h.max(q.dot(v).abs()); }
                    let cell = (0.09 * far).clamp(0.05, 0.6); let (nu, nv) = (((2.0 * a / cell).ceil() as usize).max(2), ((2.0 * h / cell).ceil() as usize).max(2)); let (du, dv) = (2.0 * a / nu as f32, 2.0 * h / nv as f32);
                    for j in 0..nv { for i in 0..nu { let q = c + u * ((i as f32 + 0.5) * du - a) + v * ((j as f32 + 0.5) * dv - h); let l2 = q.length_squared(); let l = l2.sqrt(); let d = q / l; let e = d.dot(n); if e > 0.0 { self.ray(s, o, d, b, e * d.dot(w) * du * dv / (l2 * PI)); } } }
                }
            }
        }
    }
    fn ray(&mut self, s: &Space, o: Vec3, d: Vec3, body: usize, share: f32) { let (far, wall) = s.wall(o, d); if let Some(h) = s.first(o, d, NOBODY, far) && h.body == body { let at = h.patch as usize; self.add(share, if s.normal[at].dot(d) < 0.0 && s.open[at] { h.patch } else { NONE }, wall as u32); } }
    /// A flat side of a box in nu x nv pieces; pieces too close for their size are divided again.
    #[allow(clippy::too_many_arguments)] fn pane(&mut self, s: &Space, o: Vec3, n: Vec3, body: usize, corner: Vec3, u: Vec3, v: Vec3, nu: usize, nv: usize, deep: usize) {
        let size = u.length().max(v.length());
        for j in 0..nv { for i in 0..nu {
            let a = corner + u * i as f32 + v * j as f32 - o; let c = a + (u + v) / 2.0; let d2 = c.length_squared(); let far = d2.sqrt(); if c.dot(n) < -size { continue; }
            if size > 0.6 * far && size > 0.05 && deep < 4 { self.pane(s, o, n, body, a + o, u / 2.0, v / 2.0, 2, 2, deep + 1); continue; }
            let share = if far > 4.0 * size && c.dot(n) > size { let m = u.cross(v); c.dot(n) * -c.dot(m) / (d2 * d2 * PI) } else { polygon(&[a, a + u, a + u + v, a + v], n) }; if share <= 1e-7 { continue; }
            let d = if c.dot(n) > 0.0 { c / far } else { (c + n * (1e-3 - c.dot(n))).normalize() }; self.ray(s, o, d, body, share);
        } }
    }
}
impl Space {
    /// The box around a thing made of triangles.
    pub fn reach(&self, body: usize) -> (Vec3, Vec3) { match &self.bodies[body] { Body::Mesh(m) => m.reach(), _ => { let r = &self.around[body]; (r.mid - Vec3::splat(r.r), r.mid + Vec3::splat(r.r)) } } }
}
