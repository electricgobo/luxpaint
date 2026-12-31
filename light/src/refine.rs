//! Refine: starts from the rough lights, then nudges all of them together and adds or drops lights (the second half of engine/refine.py, with the same prices).
use crate::{bounce::dot, lamps::*, light::{To::*, *}, set::*, solver::{nnls, solve}, space::{Form, LUM}};
use glam::Vec3;
use std::{collections::HashMap, f64::consts::PI, rc::Rc};

/// LAMP: a further lamp in a row; TRY: how many new lights are worked out fully in each round; TWIN: cost of overlapping spots, from NEAR alikeness on.
const LAMP: f64 = 0.012; const TRY: usize = 3; const SOME: usize = 4; const TWIN: f64 = 0.25; const NEAR: f64 = 0.3;
/// What suits what: a preference in the price of an answer, not a ban. For the reasons see engine/refine.py.
const CROOKED: f64 = 0.06; const EVEN: f64 = 0.5; const LYING: f64 = 0.06; const STACKED: f64 = 0.14; const MISFIT: f64 = 0.1; const HANG: f64 = 0.02; const WASTE: f64 = 0.1; const WALL: f64 = 2.0; const FROM_BELOW: f64 = 2.0; const SPILL: f64 = 2.0; const FLOOD: (f32, f32) = (0.4, 0.8);
/// Radius in metres up to which a round patch is a job for one spot.
pub const BLOB: f64 = 1.5;

#[derive(Clone)] pub struct Item { pub l: Light, pub f: Rc<Field> }
/// An answer: its lights, how bright, what is still missing and the squared miss.
#[derive(Clone)] pub struct Answer { pub t: Vec<Item>, pub q: Vec<f64>, r: Rc<Vec<f32>>, pub e: f64 }
/// A long, straight stroke: its patches, surface, middle, direction, length and width.
pub struct Stroke { pub on: Vec<bool>, pub to: To, pub mid: Vec3, pub along: Vec3, pub long: f64, pub wide: f64 }

/// must: someone asked for exactly this kind of light, so the best one is wanted whatever it costs.
pub struct Refiner<'a> {
    pub w: &'a World, pub st: &'a Stage, pub set: &'a Set, pub sw: Vec<f32>, pub blank: Vec<f32>, pub least: f64, pub must: bool, pub keep: Vec<Item>, pub ok: Vec<bool>, pub same: Vec<bool>,
    round: Vec<bool>, aim: Vec<f32>, fresh: Vec<bool>, to: Vec<To>, mid: Vec<Vec3>, normal: Vec<Vec3>, weight: Vec<f32>, by: std::cell::OnceCell<Vec<f32>>, pub rounds: std::cell::Cell<usize>,
}

fn top(v: &[f32]) -> f32 { v.iter().fold(0f32, |a, b| a.max(*b)) }
fn sum2(r: &[f32], on: &[bool]) -> f64 { r.iter().zip(on).filter(|(_, on)| **on).map(|(r, _)| (r * r) as f64).sum() }

/// The room's larger patches with their places: where new lights are aimed.
pub fn coarse_places(w: &World) -> (Vec<Vec3>, Vec<Vec3>, Vec<To>) {
    let (s, c) = (&w.s, &w.b.coarse); let m = c.count; let (mut p, mut n, mut a) = (vec![Vec3::ZERO; m], vec![Vec3::ZERO; m], vec![0f32; m]); let mut to = vec![Thing; m];
    for k in 0..s.count() { let i = c.owner[k] as usize; p[i] += s.mid[k] * s.area[k]; a[i] += s.area[k]; n[i] += s.normal[k] * s.area[k]; if w.face[k] < 6 { to[i] = [Floor, Ceiling, North, West, East, South][w.face[k] as usize]; } }
    for i in 0..m { p[i] /= a[i]; n[i] = n[i].normalize_or_zero(); if to[i] == Floor { let q = p[i].with_z(0.01); let d = Vec3::Z * (s.lamp_z() - 0.01); if (0..s.bodies.len()).any(|b| s.meets(b, q, d)) { to[i] = Thing; } } } (p, n, to)      // hidden from straight above, as under a ball: a spotlight may reach in from the side there
}

/// 0 to 1 for every light: how much of what it does for the painting falls on surfaces it is not made for. wish: painted light times weight per patch.
pub fn misfit(l: &Light, f: &[f32], wish: &[f32], up: &[f32]) -> f64 {
    let (mut all, mut level, mut over) = (1e-12f64, 0f64, 0f64); for k in 0..f.len() { let v = (f[k] * wish[k]) as f64; all += v; if up[k].abs() > 0.5 { level += v; } if up[k] < -0.5 { over += v; } } let (s, o) = (level / all, over / all);
    if l.up == 2 { return FROM_BELOW * (0.7 - o).max(0.0) / 0.7; } (if l.up > 0 { FROM_BELOW * (1.0 - o) } else { 0.0 }) + match l.kind { Kind::Strip => (s - 0.3).max(0.0) / 0.7, Kind::Pendant => 1.0 - s, Kind::Line => WALL * (0.7 - s).max(0.0) / 0.7, _ => 0.0 }
}

/// The round patches of light in a painting (one value per fine patch), as masks: painted in one piece, about as wide as high, and small enough for one spot. And the long, straight strokes.
pub fn blobs(w: &World, painting: &[f32]) -> (Vec<Vec<bool>>, Vec<Stroke>) {
    let s = &w.s; let (mut out, mut strokes) = (vec![], vec![]); let mut lit = painting.to_vec(); let mut seen = vec![false; lit.len()];
    for (_, behind, front) in &w.over { for (b, f) in behind.iter().zip(front) { lit[*b as usize] = painting[*f as usize]; seen[*f as usize] = true; } }      // a dab over a picture and the wall around it is one patch of light, not a ring with a hole
    for (at, f) in s.faces.iter().enumerate() {
        if f.count() < 9 || f.form == Form::Ball || f.range().filter(|k| seen[*k]).count() * 2 > f.count() { continue; } let g = &lit[f.range()]; let least = 0.2 * top(g).max(1e-9); let mut left: Vec<bool> = g.iter().map(|v| *v > least).collect(); let (nu, nv) = (f.nu, f.nv); let (eu, ev) = (f.u / nu as f32, f.v / nv as f32); let (a, b) = (eu.length() as f64, ev.length() as f64);
        for from in 0..g.len() {
            if !left[from] { continue; } let mut one = vec![from]; left[from] = false; let mut k = 0;
            while k < one.len() { let (i, j) = (one[k] % nu, one[k] / nu); k += 1; for (i, j) in [(i.wrapping_sub(1), j), (i + 1, j), (i, j.wrapping_sub(1)), (i, j + 1)] { if i < nu && j < nv && left[j * nu + i] { left[j * nu + i] = false; one.push(j * nu + i); } } }
            let size = one.len(); if size < 5 { continue; } let area = size as f64 * a * b; let n = size as f64; let (mx, my) = one.iter().fold((0.0, 0.0), |(x, y), k| (x + (k % nu) as f64 * a / n, y + (k / nu) as f64 * b / n));
            let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0); for k in &one { let (x, y) = ((k % nu) as f64 * a - mx, (k / nu) as f64 * b - my); xx += x * x; xy += x * y; yy += y * y; } let k = 1.0 / (n - 1.0); (xx, xy, yy) = (xx * k, xy * k, yy * k);
            let (mean, dev) = ((xx + yy) / 2.0, (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt()); let (short, long) = ((mean - dev).max(1e-9).sqrt(), (mean + dev).max(1e-9).sqrt()); let turn = 0.5 * (2.0 * xy).atan2(xx - yy);
            let mut m = vec![false; lit.len()]; for k in &one { m[f.start + k] = true; } for (wall, behind, front) in &w.over { if *wall == at { for (b, f) in behind.iter().zip(front) { if m[*b as usize] { m[*f as usize] = true; } } } }
            let root = 12f64.sqrt();
            if long > 2.0 * short && area > 0.8 * 12.0 * short * long && short * root < 1.8 { let count = m.iter().filter(|m| **m).count() as f32; let mid = (0..m.len()).filter(|k| m[*k]).map(|k| s.mid[k]).sum::<Vec3>() / count; strokes.push(Stroke { on: m.clone(), to: To::of(&f.name), mid, along: eu / a as f32 * turn.cos() as f32 + ev / b as f32 * turn.sin() as f32, long: long * root, wide: short * root }); }
            if long < 2.0 * short && area > 0.8 * 4.0 * PI * short * long && area < (PI * BLOB * BLOB).min(0.5 * f.count() as f64 * a * b) { out.push(m); }
        }
    }
    (out, strokes)
}
/// Whether a light has its bright middle mostly inside the patch `on`.
fn lands(f: &[f32], on: &[bool]) -> bool { let p = 0.5 * top(f); let (mut a, mut b) = (0, 0); for k in 0..f.len() { if f[k] > p { b += 1; a += on[k] as usize; } } 2 * a > b }
/// Which lights a new stroke belongs to, because it goes on in their light (f, without bounces). Not those that lie under something else.
pub fn painted_on(l: &Light, f: &[f32], changed: &[bool], area: &[f32]) -> bool {
    let p = 0.15 * top(f); let (mut pool, mut hit, mut new) = (0f32, 0f32, 0f32); for k in 0..f.len() { if changed[k] { new += area[k]; } if f[k] > p { pool += area[k]; if changed[k] { hit += area[k]; } } } hit > 0.03 * pool && if l.kind == Kind::Spot { new < 6.0 * pool } else { new > 0.15 * pool }
}

impl<'a> Refiner<'a> {
    /// weight: per patch of the set.
    pub fn new(w: &'a World, st: &'a Stage, set: &'a Set, weight: &[f32], places: &(Vec<Vec3>, Vec<Vec3>, Vec<To>)) -> Self {
        let ok: Vec<bool> = w.start.iter().map(|l| !st.banned(l)).collect(); let same = if st.rules.is_empty() { ok.clone() } else { w.start.iter().zip(&ok).map(|(l, k)| *k && st.fit(l).t.iter().zip(&l.t).all(|(a, b)| (a - b).abs() < 0.02)).collect() };
        let mut cw = vec![1e-12f32; w.b.coarse.count]; for k in 0..set.len() { cw[set.coarse[k] as usize] += weight[k]; }
        Self { w, st, set, sw: weight.iter().map(|w| w.sqrt()).collect(), blank: vec![0.0; set.len()], least: 0.0, must: false, keep: vec![], ok, same, round: vec![false; w.b.coarse.count], aim: vec![], fresh: vec![], to: places.2.clone(), mid: places.0.clone(), normal: places.1.clone(), by: Default::default(), weight: cw, rounds: Default::default() }
    }
    pub fn item(&self, l: Light) -> Item { Item { f: Rc::new(self.w.field(self.set, &l, 1)), l } }
    pub fn items(&self, l: impl IntoIterator<Item = Light>) -> Vec<Item> { l.into_iter().map(|l| self.item(l)).collect() }
    fn own(&self, v: impl Iterator<Item = f32>) -> Vec<f32> { let mut out = vec![0f32; self.weight.len()]; for (v, k) in v.zip(&self.set.coarse) { out[*k as usize] += v; } out }

    pub fn fit(&self, t: &[Item], b: &[f32]) -> Answer {
        let a: Vec<Vec<f32>> = t.iter().map(|i| i.f.all.iter().zip(&self.sw).map(|(f, w)| f * w).collect()).collect(); let g: Vec<Vec<f64>> = (0..a.len()).map(|i| (0..a.len()).map(|j| if j <= i { dot(&a[i], &a[j]) as f64 } else { 0.0 }).collect()).collect(); let g: Vec<Vec<f64>> = (0..a.len()).map(|i| (0..a.len()).map(|j| if j <= i { g[i][j] } else { g[j][i] }).collect()).collect();
        let q = nnls(&g, &a.iter().map(|a| dot(a, b) as f64).collect::<Vec<_>>()); let mut r = b.to_vec(); for (a, q) in a.iter().zip(&q) { let q = *q as f32; if q > 0.0 { for (r, a) in r.iter_mut().zip(a) { *r -= q * a; } } } let e = dot(&r, &r) as f64; Answer { t: t.to_vec(), q, r: Rc::new(r), e }
    }

    /// The best new Spot and the best new Run, strips and grids, from above and from below, for the light that is still missing (r): thousands of them, aimed at the places that lack most.
    fn aimed(&self, t: &[Item], r: &[f32], peaks: usize) -> Vec<Light> {
        let st = self.st; let (w, d) = (st.w, st.d); let gap: Vec<f32> = self.own(r.iter().zip(&self.sw).map(|(r, w)| r * w)).iter().zip(&self.weight).map(|(g, w)| g / w).collect(); let mut want: Vec<f32> = gap.iter().zip(&self.weight).map(|(g, w)| g.max(0.0) * w.sqrt()).collect(); let p = &self.mid;
        let grids = self.grids(&gap); let (mut spots, mut runs, mut strips): ([Vec<Light>; 2], [Vec<Light>; 2], [Vec<Light>; 2]) = Default::default(); let mut met: Vec<To> = vec![];
        for k in 0..peaks {
            if k == peaks - 1 && met.len() == 1 && peaks > 1 { let other: Vec<f32> = want.iter().zip(&self.to).map(|(w, t)| if *t == met[0] { 0.0 } else { *w }).collect(); if top(&other) > 0.0 { want = other; } }      // the last look goes to another surface, or a filled ceiling hides a pool on the floor
            let mut order: Vec<usize> = (0..want.len()).collect(); let many = 12.min(order.len()); order.select_nth_unstable_by(many - 1, |a, b| want[*b].total_cmp(&want[*a]));
            let c = *order[..many].iter().max_by(|a, b| { let v = |j: usize| (0..want.len()).map(|i| if want[i] > 0.0 { let d = p[i].distance_squared(p[j]); if d < 1.5 { want[i] * (-d / 0.18).exp() } else { 0.0 } } else { 0.0 }).sum::<f32>(); v(**a).total_cmp(&v(**b)) }).unwrap(); if want[c] <= 0.0 { break; }
            let (x, y, z) = (p[c].x as f64, p[c].y as f64, p[c].z as f64); for i in 0..want.len() { if p[i].distance_squared(p[c]) <= 0.8 { want[i] = 0.0; } } let to = self.to[c]; if !met.contains(&to) { met.push(to); }
            let washed = to.side() && !st.has("wallwashers", "forbidden", Some(to), 0); if washed && !self.round[c] { self.strips(to, c, &gap, &mut strips); }      // light washes a wall with a strip, never with a row of spots
            if k < 2 && to.side() && !washed {
                let (axis, at, long) = st.side(to); let turn = if at == 0.0 { -1.0 } else { 1.0 };
                for up in 0..2u8 { if st.has("spots", "forbidden", Some(to), up) { continue; } for mid in [[x, y][axis], long / 2.0] { for off in [0.4, 0.8, 1.3] { for lean in [0.4, 0.7, 1.0] { let q = if axis == 0 { [mid, at - turn * off, 0.0, turn * lean] } else { [at - turn * off, mid, turn * lean, 0.0] };
                    for (n, g) in [(4, 1.1), (6, 0.8), (6, 1.1)] { for h in [11f64, 18.0, 30.0] { for e in [SOFT, GENTLE] { runs[up as usize].push(st.fit(&Light::run([q[0], q[1], q[2], q[3], h.to_radians(), g], 2 * axis, n, e, to, up))); } } } } } } }
            }
            for up in 0..2u8 {
                let drop = if up > 0 { z - FLOOR_Z } else { st.lamp_z - z }; if drop < 0.5 || (up > 0 && self.normal[c].z > 0.5) { continue; }
                let grid = |n: usize, long: f64| -> Vec<f64> { (0..n).map(|k| (k as f64 + 0.5) * long / n as f64).collect() }; let wall = to.side() && st.has("spots", "squareToWall", Some(to), up); let (xs, ys) = if wall && matches!(to, West | East) { (grid(16, w), vec![y]) } else if wall { (vec![x], grid(16, d)) } else { (grid(7, w), grid(7, d)) };
                let mut places: Vec<(f64, f64)> = xs.iter().flat_map(|x| ys.iter().map(move |y| (*x, *y))).collect(); let fits = !st.has("spots", "forbidden", Some(to), up);
                if st.has("spots", "tiltFromVertical", Some(to), up) {
                    let (lo, hi) = st.limits("spots", "tiltFromVertical", Some(to), 0.0, f64::INFINITY, up); let (lo, hi) = (clip(lo, 0.0, 45.0).to_radians().tan() * drop, clip(hi, 0.0, 45.0).to_radians().tan() * drop); let around: Vec<f64> = if wall { vec![match to { West => 0.0, East => PI, South => PI / 2.0, _ => -PI / 2.0 }] } else { (0..12).map(|k| k as f64 * PI / 6.0).collect() };
                    let steps = if hi - lo < 1e-4 { 1 } else { 6 }; places = (0..steps).flat_map(|k| around.iter().map(move |t| (t, lo + (hi - lo) * k as f64 / 5.0))).map(|(t, l)| (x + t.cos() * l, y + t.sin() * l)).filter(|q| q.0 > 0.1 && q.0 < w - 0.1 && q.1 > 0.1 && q.1 < d - 0.1).collect(); if places.is_empty() { places = vec![(clip(x, 0.1, w - 0.1), clip(y, 0.1, d - 0.1))]; }
                }
                if !st.rules.is_empty() { for q in &mut places { *q = st.off_walls("spots", q.0, q.1, Some(to), up); } let mut known = std::collections::HashSet::new(); places.retain(|q| known.insert((q.0.to_bits(), q.1.to_bits()))); }
                if !fits { continue; }
                for (px, py) in places { let (a, b) = ((x - px) / drop, (y - py) / drop); if a.abs().max(b.abs()) <= 1.0 { for h in [5f64, 8.0, 13.0, 20.0, 30.0] { for e in [SOFT, GENTLE] { spots[up as usize].push(st.fit(&Light::spot([px, py, a, b, h.to_radians()], e, to, up))); } } } }
                if k < 2 && !washed {      // runs along the room or at 45 degrees, straight down or from the side
                    let ways: &[usize] = if wall { if matches!(to, West | East) { &[2] } else { &[0] } } else if st.has("spots", "parallelToWalls", Some(to), up) { &[0, 2] } else { &[0, 1, 2, 3] };
                    for way in ways { let u = along(*way); for (n, g) in [(3, 0.8), (4, 1.1), (5, 0.8), (6, 0.8)] { for off in [-1.6, -0.8, 0.0, 0.8, 1.6] { for lean in [-0.4, 0.0, 0.4] { let q = [x + u[0] * off - u[1] * lean * drop, y + u[1] * off + u[0] * lean * drop]; if q[0] > 0.1 && q[0] < w - 0.1 && q[1] > 0.1 && q[1] < d - 0.1 { for h in [6f64, 11.0, 18.0] { for e in [SOFT, GENTLE] { runs[up as usize].push(st.fit(&Light::run([q[0], q[1], u[1] * lean, -u[0] * lean, h.to_radians(), g], *way, n, e, to, up))); } } } } } } }
                }
            }
        }
        for r in &mut runs { r.retain(|l| !st.stuck(l)); }
        // how well each fits what is missing, beside the lights there are: quickly for all, with its real bounces for the best
        let wish: Vec<f32> = r.iter().zip(&self.sw).map(|(r, w)| r * w).collect(); let mut goals = vec![self.w.worth(self.set, &wish)]; let old: Vec<Vec<f32>> = t.iter().map(|i| i.f.all.iter().zip(&self.sw).map(|(f, w)| f * w * w).collect()).collect(); for o in &old { goals.push(self.w.worth(self.set, o)); }
        let gram: Vec<Vec<f64>> = (0..t.len()).map(|i| (0..t.len()).map(|j| dot(&old[i], &t[j].f.all) as f64).collect()).collect(); let w2: Vec<f32> = self.sw.iter().map(|w| w * w).collect(); let whole: f32 = w2.iter().sum();
        let beside = |n: f64, c: &[f64]| if c.is_empty() { n } else { let x = solve(&gram, c); (n - x.iter().zip(c).map(|(a, b)| a * b).sum::<f64>()).max(0.02 * n) };
        let mut best = vec![]; let [a, b] = spots; let [c, d2] = runs; let [e, f] = strips;
        for all in [grids, a, b, c, d2, e, f] {
            if all.is_empty() { continue; } let mut score: Vec<(f64, usize)> = vec![];
            self.tried(&all, |k, direct: &[(u32, f32)]| {
                let mut c = vec![0f64; goals.len()]; let (mut n, mut one, mut lumens) = (0f64, 0f64, 0f32); for (i, e) in direct { let i = *i as usize; for (c, g) in c.iter_mut().zip(&goals) { *c += (e * g[i]) as f64; } n += (w2[i] * e * e) as f64; one += (w2[i] * e) as f64; lumens += e * self.set.area[i]; }
                if c[0] > 0.0 { let b = self.w.about(lumens) as f64; let n = beside(n + 2.0 * b * one + b * b * whole as f64, &c[1..]); score.push((c[0] * c[0] / n.max(1e-12), k)); } });
            let many = 16.min(score.len()); if many == 0 { best.push(all[0].clone()); continue; } score.select_nth_unstable_by(many - 1, |a, b| b.0.total_cmp(&a.0));
            let win = score[..many].iter().map(|(_, k)| { let f = self.w.field(self.set, &all[*k], 1); let (mut c, mut n) = (0f64, 0f64); for i in 0..wish.len() { c += (wish[i] * f.all[i]) as f64; n += (w2[i] * f.all[i] * f.all[i]) as f64; } let o: Vec<f64> = old.iter().map(|o| dot(o, &f.all) as f64).collect(); (if c > 0.0 { c * c / beside(n, &o).max(1e-12) } else { 0.0 }, *k) }).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap(); best.push(all[win.1].clone());
        }
        best
    }
    /// Direct light of many lights, those that only differ in their beam at once. `each` gets the patches a light reaches.
    fn tried(&self, all: &[Light], mut each: impl FnMut(usize, &[(u32, f32)])) {
        let mut same: HashMap<([i64; 6], usize, usize, u8, To), Vec<usize>> = HashMap::new(); let r = |v: f64| (v * 1e4).round() as i64;
        for (k, l) in all.iter().enumerate() { let t = &l.t; let key = match l.kind { Kind::Strip => [r(t[0]), r(t[1]), r(t[2]), 0, 0, 0], Kind::Grid => [r(t[0]), r(t[1]), r(t[3]), r(t[4]), l.by[0] as i64, l.by[1] as i64], _ => [r(t[0]), r(t[1]), r(t[2]), r(t[3]), r(t[5]), 0] }; same.entry((key, l.way, l.n, l.up, l.side)).or_default().push(k); }
        let mut sum = vec![0f32; self.set.len()]; let mut out = vec![];
        for ks in same.values() {
            let first = &all[ks[0]]; let lamps = self.st.lamps(first);
            if first.kind == Kind::Strip {
                let l = &lamps[0]; let high = self.w.s.lamp_z(); let mut seen = vec![]; let wide = Lamp { slope: 1.0, tail: 3.0, ..*l }; let mut e = vec![]; if !self.w.s.bodies.is_empty() { self.w.s.direct(&wide, &self.set.to, Fine { sub: 1, along: 5 }, &mut e, Some(&mut seen)); }
                let reach: Vec<(u32, f32, f32)> = (0..self.set.len()).filter_map(|i| { let (down, much) = l.strip_reach(l.at - self.set.to.p[i], self.set.to.n[i], high); let much = if seen.is_empty() { much } else { much * seen[i] }; (much > 0.0).then_some((i as u32, down, much)) }).collect();
                for k in ks { let (slope, tail) = (all[*k].t[3] as f32, all[*k].t[4] as f32); out.clear(); out.extend(reach.iter().filter_map(|(i, down, much)| { let e = much * fall(slope, tail, *down); (e > 0.0).then_some((*i, e)) })); each(*k, &out); } continue;
            }
            let most = ks.iter().map(|k| all[*k].beam().0).fold(0.0, f64::max) as f32; let cones: Vec<Cone> = lamps.iter().map(|l| self.w.cone(self.set, l, most)).collect();
            for k in ks { let c = all[*k].beam().0 as f32; let crisp = all[*k].soft >= 0.25; out.clear(); if cones.len() == 1 { out.extend(cones[0].iter().filter(|q| q.1 < c).map(|(i, a, g)| (*i, spot(crisp, c, *a) * g))); } else { for (i, a, g) in cones.iter().flatten() { if *a < c { let s = &mut sum[*i as usize]; if *s == 0.0 { out.push((*i, 0.0)); } *s += spot(crisp, c, *a) * g + 1e-20; } } for (i, e) in &mut out { *e = sum[*i as usize]; sum[*i as usize] = 0.0; } } each(*k, &out); }
        }
    }

    /// Linear wallwashers for what lacks around patch c on this wall: as long as that or as the whole wall, for all of its height or a part.
    fn strips(&self, to: To, c: usize, gap: &[f32], out: &mut [Vec<Light>; 2]) {
        let st = self.st; let (axis, _, wall) = st.side(to); let mine: Vec<usize> = (0..gap.len()).filter(|k| self.to[*k] == to).collect(); let most = mine.iter().map(|k| gap[*k]).fold(0.0, f32::max); let x = |k: usize| self.mid[k][axis] as f64; let mut spans = vec![(0.0, wall)];
        let mut on: Vec<f64> = mine.iter().filter(|k| gap[**k] > 0.3 * most && (self.mid[**k].z - self.mid[c].z).abs() < 0.3).map(|k| x(*k)).collect(); on.sort_by(f64::total_cmp);
        if !on.is_empty() { let mut all: Vec<i64> = mine.iter().map(|k| (x(*k) * 50.0).round() as i64).collect(); all.sort(); all.dedup(); let cell = wall / all.len().max(1) as f64; let mut parts: Vec<(f64, f64)> = vec![]; for v in &on { match parts.last_mut() { Some(p) if v - p.1 <= 1.6 * cell => p.1 = *v, _ => parts.push((*v, *v)) } }
            let near = |p: &(f64, f64)| (p.0 - x(c)).max(x(c) - p.1).max(0.0); let own = *parts.iter().min_by(|a, b| near(a).total_cmp(&near(b))).unwrap(); for p in [(on[0], on[on.len() - 1]), own] { let p = (p.0 - cell / 2.0, p.1 + cell / 2.0); if !spans.iter().any(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs() < 1e-3) { spans.push(p); } } }
        for up in 0..2u8 { let (lo, hi) = st.from_wall(to, up); let mut far: Vec<f64> = [0.7, 1.0, 1.4].iter().map(|k| clip(k * st.h / 3.0, lo, hi)).collect(); far.dedup(); for (p, q) in &spans { for a in &far { for at in [0.25, 0.4, 0.6, 1.0, 1.5, 2.0] { for tail in [0.25, 0.5, 1.0, 2.0, 3.2] { let l = st.fit(&Light::strip([(p + q) / 2.0, *a, q - p, at, tail], to, up)); if !st.banned(&l) { out[up as usize].push(l); } } } } } }
    }
    /// Even grids of downlights for a large painted part of the floor, half a spacing from its edges. Soft beams only: where crisp ones overlap, the floor looks chequered.
    fn grids(&self, gap: &[f32]) -> Vec<Light> {
        let st = self.st; let floor = |k: usize| self.normal[k].z > 0.5 && self.mid[k].z < 1e-3; let most = (0..gap.len()).filter(|k| floor(*k)).map(|k| gap[k]).fold(f32::MIN, f32::max); let on: Vec<usize> = (0..gap.len()).filter(|k| floor(*k) && gap[*k] > 0.35 * most && self.weight[*k] > 1e-9).collect(); if on.len() < 9 || most <= 0.0 { return vec![]; } let cells = (0..gap.len()).filter(|k| floor(*k)).count() as f64;
        let edge = |i: usize| { let mut v: Vec<f64> = on.iter().map(|k| self.mid[*k][i] as f64).collect(); v.sort_by(f64::total_cmp); let at = |q: f64| { let p = q * (v.len() - 1) as f64; let a = p as usize; v[a] + (v[(a + 1).min(v.len() - 1)] - v[a]) * (p - a as f64) }; (at(0.02), at(0.98)) }; let ((x0, x1), (y0, y1)) = (edge(0), edge(1)); let (a, b) = (x1 - x0, y1 - y0); if a.min(b) < 2.4 || on.len() as f64 * st.w * st.d / cells < 0.6 * a * b { return vec![]; }
        let to = |e: f64, i: f64| if (e - i).abs() > 0.6 { e } else { i }; let (x0, x1, y0, y1) = (to(x0, 0.0), to(x1, st.w), to(y0, 0.0), to(y1, st.d)); let (a, b) = (x1 - x0, y1 - y0); let mut out = vec![];      // filled up to the wall
        for n in 2..6usize { for m in 2..6usize { let (g, h) = (a / n as f64, b / m as f64); if g / h > 0.6 && g / h < 1.67 && (n == 2 || g > 1.4) && (m == 2 || h > 1.4) { for c in [20f64, 27.0, 35.0, 43.0] { let l = st.fit(&Light::grid([(x0 + x1) / 2.0, (y0 + y1) / 2.0, c.to_radians(), g, h], [n, m])); if !st.banned(&l) { out.push(l); } } } } } out
    }

    /// 0 to 1: how much of a light's bright part (above a fifth of its peak) falls beside the paint.
    fn waste(&self, f: &[f32]) -> f64 { let p = 0.2 * top(f); let (mut a, mut b) = (0f64, 1e-9f64); for k in 0..f.len() { if f[k] > p { a += (f[k] * self.blank[k]) as f64; b += (f[k] * self.set.area[k]) as f64; } } a / b }
    /// How badly a whole answer breaks rules that can only be judged on the finished light.
    fn broken(&self, t: &[Item], wish: &[f32]) -> f64 {
        let st = self.st; if st.rules.is_empty() { return 0.0; } let mut out = 0.0;
        for (kind, name) in [(Kind::Line, "lines"), (Kind::Pendant, "pendants")] { for r in st.rules(name, "forbidden", None, 0) { if r.place != "walls" && r.place != "floor" { continue; } for i in t.iter().filter(|i| i.l.kind == kind) { let (mut a, mut b) = (0f64, 1e-12f64); for k in 0..wish.len() { let v = (i.f.all[k] * wish[k]) as f64; b += v; if self.set.up[k].abs() > 0.5 { a += v; } } if (a / b < 0.5) == (r.place == "walls") { out += 1.0; } } } }
        for r in st.rules.iter().filter(|r| r.what == "numberOfLamps") { let n: usize = t.iter().filter(|i| r.light == "all" || r.light == i.l.family() || r.light == "uplights" && i.l.up > 0).map(|i| i.l.lamps_in()).sum(); let n = n as f64; if r.relation != "atLeast" { out += (n - r.value).max(0.0); } if r.relation != "atMost" { out += (r.value - n).max(0.0); } }
        out
    }

    /// Damped least-squares steps on all lights at once; only steps that improve the fit are kept.
    pub fn polish(&self, t: Vec<Item>, b: &[f32], rounds: usize, enough: f64) -> Answer {
        let k0 = self.keep.len(); let mut now = self.fit(&t, b); let mut damp = 1e-2f64; if t.len() <= k0 { return now; } let n = self.set.len(); let high = self.w.s.lamp_z();
        for _ in 0..rounds {
            self.rounds.set(self.rounds.get() + 1); let mut rows: Vec<Vec<f32>> = vec![]; let mut sizes = vec![];
            for (i, item) in now.t.iter().enumerate().skip(k0) {
                let l = &item.l; let step = l.step(); let k = l.count(); sizes.push(k); let q = now.q[i] as f32;
                for j in 0..k { let mut row = vec![0f32; n]; if q > 0.0 && l.most()[j] > 0.0 { let mut d = [0f64; 6]; for sign in [1.0, -1.0] { d[j] = sign * step[j]; let m = self.st.moved(l, &d); let k = sign as f32 * q / (2.0 * step[j] as f32); self.nudged(&m, &item.f.seen, k, high, &mut row); } for (r, w) in row.iter_mut().zip(&self.sw) { *r *= w; } } rows.push(row); }
            }
            let own = rows.len(); for i in &now.t { rows.push(i.f.all.iter().zip(&self.sw).map(|(f, w)| f * w).collect()); } let m = rows.len(); let mut g = vec![vec![0f64; m]; m]; for i in 0..m { for j in 0..=i { let v = dot(&rows[i], &rows[j]) as f64; g[i][j] = v; g[j][i] = v; } } let c: Vec<f64> = rows.iter().map(|r| dot(r, &now.r) as f64).collect(); let trace: f64 = (0..m).map(|i| g[i][i]).sum(); let _ = own; let mut gain = 0.0;
            for _ in 0..5 {
                let mut a = g.clone(); for i in 0..m { a[i][i] += damp * g[i][i] + 1e-9 * trace; } let d = solve(&a, &c); let mut next = now.t[..k0].to_vec(); let mut at = 0; let mut lights = vec![];
                for (i, k) in now.t[k0..].iter().zip(&sizes) { let most = i.l.most(); let step: Vec<f64> = (0..*k).map(|j| clip(d[at + j], -most[j], most[j])).collect(); lights.push(self.st.moved(&i.l, &step)); at += k; } if lights.iter().any(|l| self.st.stuck(l)) { damp *= 6.0; continue; }
                next.extend(self.items(lights)); let new = self.fit(&next, b); if new.e < now.e { gain = 1.0 - (new.e / now.e).sqrt(); now = new; damp = (damp / 5.0).max(1e-5); break; } damp *= 6.0;
            }
            if gain < enough { break; }
        }
        now
    }
    /// Adds k times the direct light of a nudged light; what each patch sees of it is taken from where it was.
    fn nudged(&self, l: &Light, seen: &[f32], k: f32, high: f32, out: &mut [f32]) {
        for lamp in self.st.lamps(l) { if let What::Spot { crisp } = lamp.what { for (i, a, g) in self.w.cone(self.set, &lamp, lamp.c) { out[i as usize] += k * spot(crisp, lamp.c, a) * g; } } else { for i in 0..out.len() { if seen[i] > 0.0 { let e = lamp.lux(self.set.to.p[i], self.set.to.n[i], high); if e > 0.0 { out[i] += k * e * seen[i]; } } } } }
    }

    /// Lights already placed stay where they are. New ones are only sought for what was painted since (changed), so everywhere else the light they give counts as good enough. Returns what is still missing there.
    pub fn hold(&mut self, keep: Vec<Item>, before: &[f32], painting: &[f32], changed: &[bool]) -> Vec<f32> {
        let b: Vec<f32> = before.iter().zip(&self.sw).map(|(a, b)| a * b).collect(); let q = self.fit(&keep, &b).q; let mut have = vec![0f32; self.set.len()]; for (i, q) in keep.iter().zip(&q) { for (h, f) in have.iter_mut().zip(&i.f.all) { *h += *q as f32 * f; } } self.keep = keep;
        self.aim = (0..have.len()).map(|k| if changed[k] { painting[k] } else { have[k] }).collect(); self.fresh = changed.to_vec(); (0..have.len()).map(|k| if changed[k] { (painting[k] - have[k]).max(0.0) } else { 0.0 }).collect()
    }

    /// One round patch of light, one spot; one long stroke, one even row. On paper two spots often fit a hand-painted circle better, but whoever paints a circle means one light.
    fn gathered(&self, mut found: Answer, b: &[f32], painting: &[f32]) -> Answer {
        let (round, long) = blobs(self.w, painting); let k0 = self.keep.len(); let round: Vec<Vec<bool>> = round.iter().map(|m| self.set.mask(&self.w.s, m)).filter(|m| m.contains(&true)).collect();
        let spot = |rest: &[Item], on: &[bool], lack: &[f32]| { let r: Vec<f32> = lack.iter().zip(on).map(|(l, on)| if *on { l.max(0.0) } else { 0.0 }).collect(); self.aimed(rest, &r, 1).into_iter().filter(|l| l.kind == Kind::Spot && l.up == 0).collect::<Vec<_>>() };
        for i in k0..found.t.len() {      // one long light over several round patches, as along a row of pictures: every patch gets its own spot instead
            let l = &found.t[i]; if !matches!(l.l.kind, Kind::Strip | Kind::Run) { continue; } let p = 0.3 * top(&l.f.all); let under: Vec<&Vec<bool>> = round.iter().filter(|on| { let (mut a, mut n) = (0, 0); for k in 0..on.len() { if on[k] { n += 1; a += (l.f.all[k] > p) as usize; } } a as f32 > 0.4 * n as f32 }).collect(); if under.len() < 2 { continue; }
            let mut rest = found.t.clone(); rest.remove(i); let all: Vec<bool> = (0..b.len()).map(|k| under.iter().any(|on| on[k])).collect(); let lack = if rest.is_empty() { b.to_vec() } else { self.fit(&rest, b).r.to_vec() };
            let new: Option<Vec<Light>> = under.iter().map(|on| spot(&rest, on, &lack).into_iter().next()).collect(); let Some(new) = new else { continue }; let mut t = rest; t.extend(self.items(new)); let r = self.polish(t, b, 10, 0.003); if sum2(&r.r, &all) < (0.3 * sum2(b, &all)).max(1.1 * sum2(&found.r, &all)) { found = r; break; }
        }
        for on in &round {
            let count = on.iter().filter(|o| **o).count(); let mine: Vec<bool> = found.t.iter().enumerate().map(|(i, t)| { if i < k0 { return false; } let f = &t.f.all; let p = 0.5 * top(f); let (mut n, mut hit, mut area) = (0, 0, 0f32); for k in 0..f.len() { if f[k] > p { n += 1; hit += on[k] as usize; area += self.set.area[k]; } } lands(f, on) || t.l.kind == Kind::Spot && hit as f32 > 0.2 * n.min(count) as f32 && (area as f64) < PI * BLOB * BLOB }).collect();      // also a spot around a small bright middle that was painted into its light
            if found.t.iter().zip(&mine).filter(|(_, m)| **m).map(|(t, _)| if t.l.kind == Kind::Strip { 2 } else { t.l.lamps_in() }).sum::<usize>() < 2 { continue; }      // a short strip is no job for a round patch either
            let rest: Vec<Item> = found.t.iter().zip(&mine).filter(|(_, m)| !**m).map(|(t, _)| t.clone()).collect(); let lack = if rest.is_empty() { b.to_vec() } else { self.fit(&rest, b).r.to_vec() }; let new = spot(&rest, on, &lack);
            let Some(r) = new.into_iter().map(|l| { let mut t = rest.clone(); t.push(self.item(l)); self.polish(t, b, 10, 0.003) }).min_by(|a, c| sum2(&a.r, on).total_cmp(&sum2(&c.r, on))) else { continue }; if sum2(&r.r, on) < (0.3 * sum2(b, on)).max(1.1 * sum2(&found.r, on)) { found = r; }
        }
        for stroke in &long {
            let on = self.set.mask(&self.w.s, &stroke.on); let mine: Vec<bool> = found.t.iter().enumerate().map(|(i, t)| i >= k0 && lands(&t.f.all, &on)).collect(); let own: Vec<&Item> = found.t.iter().zip(&mine).filter(|(_, m)| **m).map(|(t, _)| t).collect(); if own.is_empty() || !own.iter().all(|t| matches!(t.l.kind, Kind::Spot | Kind::Run)) { continue; }
            let rest: Vec<Item> = found.t.iter().zip(&mine).filter(|(_, m)| !**m).map(|(t, _)| t.clone()).collect(); let new = self.items(self.rows(stroke)); if new.is_empty() { continue; } let with = |l: &Item| { let mut t = rest.clone(); t.push(l.clone()); t };
            let mut tries: Vec<(f64, &Item)> = new.iter().map(|l| (sum2(&self.fit(&with(l), b).r, &on), l)).collect(); tries.sort_by(|a, b| a.0.total_cmp(&b.0)); let r = tries.iter().take(2).map(|(_, l)| self.polish(with(l), b, 10, 0.003)).min_by(|a, c| sum2(&a.r, &on).total_cmp(&sum2(&c.r, &on))).unwrap(); let good = if own.len() < 2 { 0.8 * sum2(&found.r, &on) } else { (1.5 * sum2(&found.r, &on)).max(0.12 * sum2(b, &on)) }; if sum2(&r.r, &on) < good { found = r; }      // a single row only gives way to a clearly better one
        }
        found
    }
    /// Even rows of spots for one long stroke on the floor, half a spacing in from its ends; on a wall a strip.
    fn rows(&self, s: &Stroke) -> Vec<Light> {
        let st = self.st; let (x, y, z) = (s.mid.x as f64, s.mid.y as f64, s.mid.z as f64); let drop = st.lamp_z - z; let (ax, ay) = (s.along.x as f64, s.along.y as f64); let flat = ax.hypot(ay); if !(s.to.side() || s.to == Floor) || flat < 0.97 || drop < 0.5 { return vec![]; }      // upright strokes on a wall are no row on the ceiling
        let way = ((ay.atan2(ax).to_degrees() / 45.0).round() as i32).rem_euclid(4) as usize; let u = along(way); if (u[0] * ax + u[1] * ay).abs() < 0.97 * flat { return vec![]; } let mut out = vec![]; let wall = s.to.side(); let (axis, at, _) = if wall { st.side(s.to) } else { (0, 0.0, 0.0) }; let turn = if at == 0.0 { -1.0 } else { 1.0 };
        if wall && !st.has("wallwashers", "forbidden", Some(s.to), 0) { for a in [0.7 * st.h / 3.0, st.h / 3.0, 1.4 * st.h / 3.0] { for k in [0.8, 0.9, 1.0] { for tail in [0.25, 0.4, 0.7] { out.push(st.fit(&Light::strip([[x, y][axis], a, s.long, k * drop / a, tail], s.to, 0))); } } } }
        else { for n in 2..9usize { let gap = s.long / n as f64; if gap <= 0.3 || gap >= 1.7 || gap > 1.6 * s.wide.max(0.5) { continue; } for off in if wall { &[0.6, 0.9, 1.3, 1.8][..] } else { &[0.0][..] } { let q = if !wall { [x, y, 0.0, 0.0] } else if axis == 0 { [x, at - turn * off, 0.0, turn * off / drop] } else { [at - turn * off, y, turn * off / drop, 0.0] }; let reach = drop.hypot(*off);
            for k in [0.35, 0.5, 0.7] { let h = clip((k * s.wide.max(gap) / reach).atan(), 4f64.to_radians(), 40f64.to_radians()); for e in [SOFT, GENTLE] { out.push(st.fit(&Light::run([q[0], q[1], q[2], q[3], h, gap], way, n, e, s.to, 0))); } } } } }
        out.retain(|l| !st.banned(l)); out
    }
    /// Whoever paints a small pool beside a filled wall wants both. So a painted surface that stayed mostly dark gets the best spot for it, if that brings it at least a quarter closer.
    fn forgotten(&self, found: Answer, b: &[f32]) -> Answer {
        let many = found.t.len(); let mut now = found; let want: Vec<f32> = b.iter().zip(&self.sw).map(|(b, w)| b * w).collect(); let most = top(&want);
        for (at, f) in self.w.s.faces.iter().enumerate() {
            if f.count() < 9 { continue; } let on: Vec<bool> = self.set.face.iter().map(|k| *k as usize == at).collect(); let (mut asked, mut got, mut peak) = (0f64, 0f64, 0f32);
            for k in 0..on.len() { if on[k] { let have: f32 = now.t.iter().zip(&now.q).map(|(i, q)| i.f.all[k] * *q as f32).sum::<f32>() * self.sw[k] * self.sw[k]; let a = self.set.area[k]; asked += (want[k] * a) as f64; got += (have.min(want[k]) * a) as f64; peak = peak.max(want[k]); } }
            if asked <= 0.0 || peak < 0.15 * most || got > 0.35 * asked { continue; } let r: Vec<f32> = now.r.iter().zip(&on).map(|(r, on)| if *on { r.max(0.0) } else { 0.0 }).collect();
            let new = self.items(self.aimed(&now.t, &r, 1).into_iter().filter(|l| l.kind == Kind::Spot && (l.up == 0 || f.name == "ceiling"))); let Some(r) = new.into_iter().map(|l| { let mut t = now.t.clone(); t.push(l); self.fit(&t, b) }).min_by(|a, c| sum2(&a.r, &on).total_cmp(&sum2(&c.r, &on))) else { continue }; if sum2(&r.r, &on) < 0.5625 * sum2(&now.r, &on) { now = r; }
        }
        if now.t.len() > many { self.polish(now.t, b, 10, 0.003) } else { now }
    }

    /// Searches twice and keeps the better answer: once from the rough answer `first`, once from the dark, lighting first what lacks most.
    /// painting: on the patches of the set; full: the same on the fine patches, for the shapes in it (with what is held, only what is new).
    pub fn solve(&mut self, painting: &[f32], full: &[f32], first: Vec<Light>, mut most: usize, worth: f64) -> (Vec<Light>, Vec<f64>) {
        let n = self.set.len(); let mut b: Vec<f32> = painting.iter().zip(&self.sw).map(|(p, w)| p * w).collect(); let all = b.clone(); let mut whole = (dot(&b, &b) as f64).sqrt(); let k0 = self.keep.len(); let mut shape = full.to_vec();
        if k0 > 0 { b = self.aim.iter().zip(&self.sw).map(|(p, w)| p * w).collect(); whole = sum2(&b, &self.fresh).sqrt().max(0.1 * whole).max(1e-6); most = k0 + 6; for k in 0..shape.len() { let e = self.set.of[k] as usize; if !self.fresh[e] { shape[k] = self.aim[e]; } } }      // a stroke is judged by its own size, or small ones would get nothing
        self.round.fill(false); for on in blobs(self.w, &shape).0 { for (k, on) in on.iter().enumerate() { if *on { self.round[self.w.b.coarse.owner[k] as usize] = true; } } }
        whole = whole.max(self.least); let miss = |r: &Answer| r.e.sqrt() / whole; let peak = top(painting); let limit: Vec<f32> = self.set.up.iter().map(|u| peak * if *u < -0.5 { FLOOD.0 } else { FLOOD.1 }).collect(); let all_light = (0..n).map(|k| (painting[k] * (self.set.area[k] - self.blank[k])) as f64).sum::<f64>().max(1e-9); let wish: Vec<f32> = b.iter().zip(&self.sw).map(|(b, w)| b * w).collect();
        // what an answer has to be worth; lights stacked on one place cost extra
        let price = |r: &Answer| -> f64 {
            let t = &r.t; if t.is_empty() { return 0.0; } let mut twins = 0.0; let point: Vec<bool> = t.iter().map(|i| !matches!(i.l.kind, Kind::Strip | Kind::Line)).collect();      // lines and wallwashers may overlap each other: that is how walls are layered
            if t.len() > 1 && point.contains(&true) { let v: Vec<Vec<f32>> = t.iter().map(|i| { let mut v: Vec<f32> = i.f.all.iter().zip(&self.sw).map(|(f, w)| f * w).collect(); let l = dot(&v, &v).sqrt().max(1e-12); v.iter_mut().for_each(|v| *v /= l); v }).collect(); for i in 0..t.len() { for j in i + 1..t.len() { if point[i] || point[j] { twins += (dot(&v[i], &v[j]) as f64 - NEAR).max(0.0); } } } }
            let mut suits = 0.0; let mut along: Vec<(To, u8)> = vec![]; let mut lamps = 0.0;
            for i in t { let l = &i.l; suits += CROOKED * (l.way % 2) as f64 + MISFIT * misfit(l, &i.f.all, &wish, &self.set.up) + if l.kind == Kind::Pendant { HANG } else { 0.0 } + if l.up > 0 && (l.kind == Kind::Line || l.kind == Kind::Spot && l.t[4] > 30f64.to_radians()) { LYING } else { 0.0 } + WASTE * self.waste(&i.f.all); lamps += (l.lamps_in() - 1) as f64 * if l.kind == Kind::Grid { EVEN } else { 1.0 }; if l.kind == Kind::Strip { if along.contains(&(l.side, l.up)) { suits += STACKED; } else { along.push((l.side, l.up)); } } }
            suits += STACKED * t.iter().filter(|i| matches!(i.l.kind, Kind::Spot | Kind::Run) && along.contains(&(i.l.to, 0))).count() as f64;
            let mut sum = vec![0f32; n]; for (i, q) in t.iter().zip(&r.q) { let q = *q as f32; if q > 0.0 { for (s, f) in sum.iter_mut().zip(&i.f.all) { *s += q * f; } } } let spill = (0..n).map(|k| ((sum[k] - limit[k]).max(0.0) * self.blank[k]) as f64).sum::<f64>() / all_light;
            self.broken(t, &wish) + suits + SPILL * spill + worth * t.len() as f64 + LAMP * (worth / 0.02).max(1.0) * lamps + TWIN * twins };
        let kinds: Vec<usize> = self.w.start.iter().map(|l| l.kind as usize + 10 * l.up as usize).collect(); let mut known = kinds.clone(); known.sort(); known.dedup(); let dark = self.fit(&self.keep, &b); let mut found: Option<Answer> = None; let from = if first.is_empty() { vec![vec![]] } else { vec![first, vec![]] };
        for begin in from {
            let mut best = if begin.is_empty() { dark.clone() } else { let mut t = self.keep.clone(); t.extend(self.items(begin)); self.polish(t, &b, 10, 0.01) };
            while best.t.len() < most && miss(&best) > 0.005 {
                let lack = self.own(best.r.iter().zip(&self.sw).map(|(r, w)| r * w)); let mut new = self.aimed(&best.t, &best.r, 4);
                // of the ready-made lights the best SOME of each kind, each judged beside the lights that are there
                let old: Vec<Vec<f32>> = best.t.iter().map(|i| { let mut o = self.own(i.f.all.iter().zip(&self.sw).map(|(f, w)| f * w * w)); for (o, w) in o.iter_mut().zip(&self.weight) { *o /= w; } o }).collect(); let heavy: Vec<Vec<f32>> = old.iter().map(|o| o.iter().zip(&self.weight).map(|(o, w)| o * w).collect()).collect(); let gram: Vec<Vec<f64>> = heavy.iter().map(|a| old.iter().map(|b| dot(a, b) as f64).collect()).collect();
                let guesses = self.w.guesses(); let by = self.by.get_or_init(|| guesses.iter().map(|g| g.iter().zip(&self.weight).map(|(g, w)| g * g * w).sum()).collect()); let mut top: Vec<Vec<(f64, usize)>> = vec![vec![]; known.len()]; for (k, g) in guesses.iter().enumerate() { if !self.ok[k] || kinds[k] % 10 == 0 { continue; } let c = dot(g, &lack) as f64; if c <= 0.0 { continue; } let n = by[k] as f64; let n = if old.is_empty() { n } else { let v: Vec<f64> = heavy.iter().map(|h| dot(h, g) as f64).collect(); (n - solve(&gram, &v).iter().zip(&v).map(|(a, b)| a * b).sum::<f64>()).max(0.02 * n) }; top[known.iter().position(|v| *v == kinds[k]).unwrap()].push((c * c / n.max(1e-30), k)); }
                for t in &mut top { t.sort_by(|a, b| b.0.total_cmp(&a.0)); let mut got: Vec<&Light> = vec![]; for (_, k) in t.iter() { let l = &self.w.start[*k]; if got.iter().any(|g| g.side == l.side && g.way == l.way && (0..2).all(|i| (g.t[i] - l.t[i]).abs() < 0.8) && (g.t[2] - l.t[2]).abs() < 1.0) { continue; } got.push(l); if got.len() == SOME { break; } } new.extend(got.into_iter().map(|l| self.st.fit(l))); } if new.is_empty() { break; }
                let mut quick: Vec<(f64, Vec<Item>)> = self.items(new).into_iter().map(|l| { let mut t = best.t.clone(); t.push(l); let r = self.fit(&t, &b); (miss(&r) + price(&r), t) }).collect(); quick.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (cost, r) = quick.into_iter().take(TRY).map(|(_, t)| { let r = self.polish(t, &b, 6, 0.01); (miss(&r) + price(&r), r) }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap(); if cost >= miss(&best) + price(&best) && !(self.must && best.t.is_empty()) { break; } best = r;
            }
            if best.t.is_empty() { continue; } best = self.polish(best.t, &b, 10, 0.003);
            while best.t.len() > k0.max(1) {      // leave out what is not worth it
                let less = (k0..best.t.len()).map(|k| { let mut t = best.t.clone(); t.remove(k); let r = self.fit(&t, &b); (miss(&r) + price(&r), t) }).min_by(|a, b| a.0.total_cmp(&b.0)); let Some((_, t)) = less else { break }; let r = self.polish(t, &b, 10, 0.01); if miss(&r) + price(&r) > miss(&best) + price(&best) { break; } best = r;
            }
            if found.as_ref().is_none_or(|f| miss(&best) + price(&best) < miss(f) + price(f)) { found = Some(best); }
        }
        let Some(mut found) = found else { return (vec![], vec![]) };
        if found.t.len() > k0 + 1 && found.t.len() <= k0 + 8 { for i in k0..found.t.len() {      // each spot may look once more for a better place beside the others
            if found.t[i].l.kind != Kind::Spot { continue; } let mut rest = found.t.clone(); let was = rest.remove(i); let r = self.fit(&rest, &b).r; let Some(l) = self.aimed(&rest, &r, 1).into_iter().find(|l| l.kind == Kind::Spot && l.up == was.l.up) else { continue }; rest.insert(i, self.item(l)); let r = self.polish(rest, &b, 10, 0.003); if miss(&r) + price(&r) < miss(&found) + price(&found) - 1e-3 { found = r; }
        } } if worth >= 0.02 { found = self.gathered(found, &b, &shape); } found = self.forgotten(found, &b);
        let q = if k0 > 0 { self.fit(&found.t, &all).q } else { found.q.clone() }; (found.t.iter().map(|i| i.l.clone()).collect(), q)      // where they are stays, how bright they are follows the whole painting
    }
}
/// Brightness of a colour.
pub fn bright(c: [f32; 3]) -> f32 { c[0] * LUM[0] + c[1] * LUM[1] + c[2] * LUM[2] }
