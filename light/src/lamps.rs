//! How lamps shine: the same formulas as in engine/lamps.py, all generic, no product data. One unit of strength is 1000 cd for a spot, 300 lux on
//! the wall for wallwashers, 300 cd per metre straight down for a line, and 200 cd all around for a globe.
use crate::space::{LIFT, Space};
use glam::{Vec3, vec3};
use std::f32::consts::PI;

/// Rows of lamps stay even up to a spacing of SPREAD x wall distance. SOFT: a crisp spot, full strength for this part of its beam, then a straight fade; GENTLE: one that fades like a bell.
/// REACH: each point of a strip reaches this many times its distance sideways.
pub const SPREAD: f64 = 1.5; pub const SOFT: f64 = 0.48; pub const GENTLE: f64 = 0.1; pub const REACH: f32 = 0.5; pub const FLOOR_Z: f64 = 0.1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What { Spot { crisp: bool }, Strip, Line, Pendant, Pane }
/// One lamp. up: 0 from above, 1 from the floor, 2 on a wall for the ceiling. at: its middle. a, b: lean of a spot, or a level direction of length 1; c: half beam (spots), distance (strips), length (lines), openness (pendants, see `around`), width (panes).
/// long, slope, tail: a strip's length, where it is brightest and how far it fades below; long: also a pane's height.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lamp { pub what: What, pub up: u8, pub at: Vec3, pub a: f32, pub b: f32, pub c: f32, pub long: f32, pub slope: f32, pub tail: f32, /** of a line, see `around`; a pendant has it in c */ pub open: f32 }

fn smooth(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }
/// The angle for a cosine, for lamps that shine to one side only; right to 0.0001.
#[inline(always)] pub fn acos(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); (1.0 - x).max(0.0).sqrt() * (1.5707288 + x * (-0.2121144 + x * (0.0742610 - 0.0187293 * x))) }
#[inline(always)] pub fn spot(crisp: bool, c: f32, ang: f32) -> f32 { if crisp { 1000.0 * ((c - ang) / (c * (1.0 - SOFT as f32))).clamp(0.0, 1.0) } else { let r = ang / c; let v = (1.0 - r * r).max(0.0); 1000.0 * v * v } }

/// How much of the light sent out by an evenly glowing flat piece with these corners arrives at a point with normal n: its form factor, exact (Lambert's
/// formula for polygons). Only the part above the horizon counts. The corners are seen from the point.
pub fn polygon(corners: &[Vec3; 4], n: Vec3) -> f32 {
    let mut p = [Vec3::ZERO; 8]; let mut k = 0;
    for i in 0..4 { let (a, b) = (corners[i], corners[(i + 1) % 4]); let (x, y) = (a.dot(n), b.dot(n)); if x >= 0.0 { p[k] = a; k += 1; } if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) { p[k] = a + (b - a) * (x / (x - y)); k += 1; } }
    if k < 3 { return 0.0; }
    for q in &mut p[..k] { *q = q.normalize_or_zero(); }
    let mut sum = 0.0; for i in 0..k { let (a, b) = (p[i], p[(i + 1) % k]); let c = a.cross(b); let s = c.length(); if s > 1e-9 { sum += s.atan2(a.dot(b)) * c.dot(n) / s; } }
    (sum / (2.0 * PI)).abs()
}

/// So many tails below its brightest place a strip's light is half as strong: the root of ln 2.
pub const HALF: f64 = 0.8325546;
/// How a strip's light changes on its way down the wall: a soft start, brightest at `slope`, then it fades.
/// Aimed steeper than the search ever does (only by hand, a lamp close to its wall), it grazes: then the wall is lit all the way from the lamp down to where it is aimed.
#[inline] pub fn fall(slope: f32, tail: f32, down: f32) -> f32 {
    let soft = (slope + 0.1).min(tail.clamp(0.3, 0.6)); let t = (down - slope + soft) / soft; let graze = ((slope - 3.0) / 3.0).clamp(0.0, 1.0); if t <= 0.0 && graze <= 0.0 { return 0.0; }
    let over = (down - slope).max(0.0) / tail; if over > 4.0 { return 0.0; } let rise = smooth(t.clamp(0.0, 1.0)); let rise = if graze > 0.0 { rise + (smooth(((down + 0.1) / 0.6).clamp(0.0, 1.0)) - rise) * graze } else { rise }; rise * (-over * over).exp()
}

/// How a pendant or a line spreads its light, as much in all: open 0 shines only down, 1 evenly all around, 2 only up (Axel, 1 January 2027). down: how strong it is this way when it shines only down, less than nothing above it; even: how strong all around.
#[inline] fn around(open: f32, down: f32, even: f32) -> f32 { if open <= 1.0 { down.max(0.0) * (1.0 - open) + even * open } else { (-down).max(0.0) * (open - 1.0) + even * (2.0 - open) } }

impl Lamp {
    /// Lux at a point q of a surface with normal n, without shadows. high: how high lamps hang (LAMP_Z).
    #[inline] pub fn lux(&self, q: Vec3, n: Vec3, high: f32) -> f32 {
        let to = self.at - q;
        match self.what {
            What::Spot { crisp } => { let face = to.dot(n); if face <= 0.0 { return 0.0; } let d2 = to.length_squared(); let d = d2.sqrt(); let axis = vec3(self.a, self.b, if self.up == 1 { 1.0 } else { -1.0 }); let ang = acos(-to.dot(axis) / (d * axis.length())); if ang >= self.c { return 0.0; } spot(crisp, self.c, ang) * face / (d2 * d) }
            What::Pendant => { let face = to.dot(n); if face <= 0.0 { return 0.0; } let d2 = to.length_squared(); let d = d2.sqrt(); 200.0 * around(self.c, 4.0 * to.z / d, 1.0) * face / (d2 * d) }
            What::Strip => self.strip(to, n, high),
            What::Line => self.line(to, n),
            What::Pane => { let out = vec3(self.a, self.b, 0.0); if to.dot(out) >= 0.0 { return 0.0; } let (u, v) = (vec3(-self.b, self.a, 0.0) * self.c / 2.0, Vec3::Z * self.long / 2.0); polygon(&[to - u - v, to + u - v, to + u + v, to - u + v], n) }
        }
    }
    /// A straight linear wallwasher: what a dense row of single ones would give, as an exact sum along it, so it has no scallops.
    fn strip(&self, to: Vec3, n: Vec3, high: f32) -> f32 { let (down, much) = self.strip_reach(to, n, high); if much <= 0.0 { 0.0 } else { much * fall(self.slope, self.tail, down) } }
    /// How far below the lamp a point is, per metre out, and the light there if the strip were equally bright all the way down.
    pub fn strip_reach(&self, to: Vec3, n: Vec3, high: f32) -> (f32, f32) {
        let cove = self.up == 2; let u = vec3(-self.b, self.a, 0.0); let out = -(to.x * self.a + to.y * self.b); let front = if cove { -to.z } else { out }; if front <= 0.05 { return (0.0, 0.0); }
        let down = if cove { out } else if self.up == 1 { -to.z } else { to.z } / front; if down < -0.6 { return (0.0, 0.0); }
        let wide = REACH * front * (down * self.c / high).max(1.0); let mid = to.dot(u); let (a, b) = (n.dot(to - u * mid), n.dot(u)); if b.abs() + a.max(0.0) <= 1e-6 { return (0.0, 0.0); }
        let k = PI / wide; let (mut lo, mut hi) = ((mid - self.long / 2.0).max(-wide), (mid + self.long / 2.0).min(wide)); if b > 1e-6 { lo = lo.max(-a / b); } else if b < -1e-6 { hi = hi.min(-a / b); } if hi <= lo { return (0.0, 0.0); }
        let g = |t: f32| { let (s, c) = (k * t).sin_cos(); a * (t + s / k) / 2.0 + b * (t * t / 2.0 + t * s / k + c / (k * k)) / 2.0 };
        (down, 300.0 * self.c / REACH * (g(hi) - g(lo)).max(0.0) / (front * front * front))
    }
    /// A straight line that glows evenly downwards (or up): the exact sum along it.
    fn line(&self, to: Vec3, n: Vec3) -> f32 {
        let u = vec3(self.a, self.b, 0.0); let mid = to.dot(u); let e = to - u * mid; let r2 = e.length_squared().max(1e-6); let r = r2.sqrt(); let rise = around(self.open, if self.up == 1 { -e.z } else { e.z }, r / PI); if rise <= 0.0 { return 0.0; }
        let (a, b) = (n.dot(e), n.dot(u)); let (mut lo, mut hi) = (mid - self.c / 2.0, mid + self.c / 2.0); if b > 1e-6 { lo = lo.max(-a / b); } else if b < -1e-6 { hi = hi.min(-a / b); } else if a <= 0.0 { return 0.0; } if hi <= lo { return 0.0; }
        let f = |t: f32| a * (t / (2.0 * r2 * (r2 + t * t)) + (t / r).atan() / (2.0 * r2 * r)) - b / (2.0 * (r2 + t * t)); 300.0 * rise * (f(hi) - f(lo)).max(0.0)
    }
    /// From where it shines: its middle, or a place along it (or on it, for a pane); s and r from 0 to 1.
    pub fn from(&self, s: f32, r: f32) -> Vec3 {
        match self.what { What::Strip => self.at + vec3(-self.b, self.a, 0.0) * ((s - 0.5) * self.long), What::Line => self.at + vec3(self.a, self.b, 0.0) * ((s - 0.5) * self.c), What::Pane => self.at + vec3(-self.b, self.a, 0.0) * ((s - 0.5) * self.c) + Vec3::Z * ((r - 0.5) * self.long), _ => self.at }
    }
    pub fn length(&self) -> f32 { match self.what { What::Strip => self.long, What::Line => self.c, What::Pane => self.c.hypot(self.long), _ => 0.0 } }
    /// A place on a long lamp, chosen where it counts for the point q (s, r: 0 to 1): the place, and how much it counts.
    fn place(&self, s: f32, r: f32, q: Vec3, n: Vec3, high: f32) -> (Vec3, f32) {
        let to = self.at - q;
        match self.what {
            What::Strip => { let f = (if self.up == 2 { -to.z } else { -(to.x * self.a + to.y * self.b) }).max(0.05); let down = (if self.up == 2 { -(to.x * self.a + to.y * self.b) } else { to.z.abs() }) / f; let wide = REACH * f * (down * self.c / high).max(1.0); let mid = to.x * -self.b + to.y * self.a;
                let (lo, hi) = ((mid - self.long / 2.0).max(-wide), (mid + self.long / 2.0).min(wide)); if hi <= lo { return (self.at, 0.0); } let t = lo + (hi - lo) * s; let p = self.at + vec3(-self.b, self.a, 0.0) * (t - mid); let c = (t / wide * PI / 2.0).cos(); (p, c * c * (p - q).dot(n).max(0.0)) }
            What::Line => { let u = vec3(self.a, self.b, 0.0); let mid = to.dot(u); let far = (to - u * mid).length().max(1e-3); let (lo, hi) = (((mid - self.c / 2.0) / far).atan(), ((mid + self.c / 2.0) / far).atan()); let t = (lo + (hi - lo) * s).tan() * far; let p = self.at + u * (t - mid); (p, (p - q).dot(n).max(0.0) / (far * far + t * t)) }
            _ => (self.from(s, r), self.part(s, r, q, n)),
        }
    }
    /// One small part of a pane, to weigh its shadows: how much this place on it counts for the point q.
    fn part(&self, s: f32, r: f32, q: Vec3, n: Vec3) -> f32 {
        let to = self.from(s, r) - q; let d2 = to.length_squared().max(1e-6); let face = to.dot(n); if face <= 0.0 { return 0.0; }
        (-(to.x * self.a + to.y * self.b)).max(0.0) * face / (d2 * d2)
    }
    /// What it gives at strength 1, all directions together, in lumens.
    pub fn lumens(&self, high: f64) -> f64 {
        let c = self.c as f64; let sum = |f: &dyn Fn(f64) -> f64, end: f64, n: usize| { let h = end / (n - 1) as f64; (0..n).map(|i| f(i as f64 * h) * if i == 0 || i == n - 1 { 0.5 } else { 1.0 }).sum::<f64>() * h }; let pi = std::f64::consts::PI;
        match self.what {
            What::Spot { crisp } => 2000.0 * pi * sum(&|g| spot(crisp, c as f32, g as f32) as f64 / 1000.0 * g.sin(), c, 400), What::Line => 300.0 * pi * c, What::Pendant => 800.0 * pi, What::Pane => c * self.long as f64,
            What::Strip => { let (at, tail) = (self.slope as f64, self.tail as f64); 300.0 * c * self.long as f64 * sum(&|d| fall(self.slope, self.tail, d as f32) as f64 * (d * c / high).max(1.0), (at + 4.0 * tail).max(20.0), 4000) }
        }
    }
}

/// Points that light falls on: each stands for a piece of surface with these edges.
#[derive(Default, Clone)]
pub struct Points { pub p: Vec<Vec3>, pub n: Vec<Vec3>, pub eu: Vec<Vec3>, pub ev: Vec<Vec3>, pub cut: Vec<bool>, pub tri: Vec<bool>, pub body: Vec<u16> }
impl Points {
    pub fn len(&self) -> usize { self.p.len() }
    fn spot(&self, k: usize, a: f32, b: f32) -> Vec3 { let (a, b) = if self.tri[k] { let (a, b) = if a + b > 1.0 { (1.0 - a, 1.0 - b) } else { (a, b) }; (a - 1.0 / 3.0, b - 1.0 / 3.0) } else { (a - 0.5, b - 0.5) }; self.p[k] + self.eu[k] * a + self.ev[k] * b + self.n[k] * LIFT }
}
/// How finely shadows are looked at: sub x sub places on each piece of surface, and so many along a long lamp.
#[derive(Clone, Copy)]
pub struct Fine { pub sub: usize, pub along: usize }

impl Space {
    pub fn lamp_z(&self) -> f32 { self.h - 0.1 }
    /// Which things may stand between a lamp and each point: one bit per thing (the last bit for all from the 32nd on). Only for points where `lit`.
    /// Never too few, sometimes one too many: a line from a piece of the lamp to a piece of surface strays from the middle line by no more than the larger of the two halves.
    pub fn between(&self, l: &Lamp, to: &Points, lit: &[f32]) -> Vec<u32> {
        let on: Vec<u32> = (0..to.len()).filter(|i| lit[*i] > 0.0).map(|i| i as u32).collect(); let n = on.len(); let mut out = vec![0u32; to.len()]; if n == 0 { return out; }
        // number by number in rows of their own, so that several points are looked at in one go
        let [mut x, mut y, mut z, mut half] = [0; 4].map(|_| vec![0f32; n]); for (k, i) in on.iter().enumerate() { let i = *i as usize; let p = to.p[i]; (x[k], y[k], z[k]) = (p.x, p.y, p.z); half[k] = to.eu[i].length_squared().max(to.ev[i].length_squared()).sqrt() * 0.71 + LIFT; }
        let long = l.length(); let steps = if long > 0.0 { (long / 0.5).ceil().clamp(2.0, 12.0) as usize } else { 1 }; let piece = if steps == 1 { 0.0 } else if l.what == What::Pane { long / 2.0 } else { long / steps as f32 / 2.0 };
        let mut bits = vec![0u32; n];
        for (k, ring) in self.around.iter().enumerate() {
            let bit = 1u32 << k.min(31);
            for s in 0..steps {
                let at = if steps == 1 { l.from(0.5, 0.5) } else { l.from((s as f32 + 0.5) / steps as f32, 0.5) }; let c = ring.mid - at; let (x, y, z, half, bits) = (&x[..n], &y[..n], &z[..n], &half[..n], &mut bits[..n]);
                for i in 0..n {
                    let (dx, dy, dz) = (x[i] - at.x, y[i] - at.y, z[i] - at.z); let t = (c.x * dx + c.y * dy + c.z * dz) / (dx * dx + dy * dy + dz * dz); let t = if t > 0.0 { t } else { 0.0 }; let t = if t < 1.0 { t } else { 1.0 };
                    let (ex, ey, ez) = (dx * t - c.x, dy * t - c.y, dz * t - c.z); let r = ring.r + if half[i] > piece { half[i] } else { piece }; bits[i] |= if ex * ex + ey * ey + ez * ez < r * r { bit } else { 0 };
                }
            }
        }
        for (i, b) in on.iter().zip(&bits) { out[*i as usize] = *b; } out
    }
    fn free(&self, bits: u32, q: Vec3, d: Vec3) -> bool {
        let mut b = bits & 0x7fff_ffff; while b != 0 { let k = b.trailing_zeros() as usize; if self.meets(k, q, d) { return false; } b &= b - 1; }
        bits >> 31 == 0 || (31..self.bodies.len()).all(|k| !self.meets(k, q, d))
    }
    /// How much of a lamp each point sees, 0 to 1, and the light there: writes lux for strength 1 into `out`. `seen` keeps the part that is free, for lamps that are only nudged.
    pub fn direct(&self, l: &Lamp, to: &Points, fine: Fine, out: &mut Vec<f32>, mut seen: Option<&mut Vec<f32>>) {
        let high = self.lamp_z(); out.clear(); out.extend((0..to.len()).map(|k| l.lux(to.p[k], to.n[k], high))); if let Some(s) = &mut seen { s.clear(); s.resize(to.len(), 1.0); }
        if self.bodies.is_empty() { return; } let long = l.length() > 0.0; let sub = fine.sub; let bits = self.between(l, to, out);
        for k in 0..to.len() {
            if out[k] <= 0.0 || (bits[k] == 0 && !to.cut[k]) { continue; }
            let (mut sum, mut all, mut open) = (0.0, 0.0, 0); let turn = (k as f32 * 0.618034).fract();
            for j in 0..sub { for i in 0..sub {
                let q = to.spot(k, (i as f32 + 0.5) / sub as f32, (j as f32 + 0.5) / sub as f32); if to.cut[k] && self.covered(q, to.n[k]) { continue; } open += 1;
                if !long { let e = if sub == 1 { out[k] } else { l.lux(q, to.n[k], high) }; all += e; if e > 0.0 && self.free(bits[k], q, l.at - q) { sum += e; } continue; }
                let e = if sub == 1 { out[k] } else { l.lux(q, to.n[k], high) }; let m = fine.along; let shift = ((j * sub + i) as f32 + 0.5) / (sub * sub) as f32; let (mut a, mut b) = (0.0, 0.0);
                for s in 0..m { let (x, y) = if l.what == What::Pane { ((s as f32 + shift) / m as f32, ((s as f32 + shift) * 0.618034 + turn).fract()) } else { ((s as f32 + shift) / m as f32, 0.5) }; let (p, w) = l.place(x, y, q, to.n[k], high); if w > 0.0 { b += w; if self.free(bits[k], q, p - q) { a += w; } } }
                all += e; if b > 0.0 { sum += e * a / b; }
            } }
            let e = if open == 0 { 0.0 } else { sum / open as f32 }; if let Some(s) = &mut seen { s[k] = if all > 0.0 { sum / all } else { 0.0 }; } out[k] = e;
        }
    }
}
