//! The kinds of light, how far each may be moved, and the rules the user wrote. The same as the first half of engine/refine.py:
//! a Spot, a Run of equal spots, a Grid of downlights, a Strip (one linear wallwasher), a Line or a Pendant, each with a few numbers that may be nudged.
use crate::{lamps::*, room::{Finish, Shape}, space::Space};
use glam::vec3;
use serde::Deserialize;
use serde_json::{Value, json};
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind { Spot, Strip, Line, Pendant, Run, Grid }
/// What a light shines on. The sides run along x or y.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum To { Nothing, Floor, Ceiling, North, West, East, South, Thing }
use To::*;
pub const SIDES: [To; 4] = [North, South, West, East];
impl To {
    pub fn of(name: &str) -> To { match name { "floor" => Floor, "ceiling" => Ceiling, "north" => North, "west" => West, "east" => East, "south" => South, "" => Nothing, _ => Thing } }
    pub fn name(self) -> &'static str { ["", "floor", "ceiling", "north", "west", "east", "south", "thing"][self as usize] }
    pub fn side(self) -> bool { matches!(self, North | West | East | South) }
}
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Rule { pub light: String, pub place: String, pub what: String, #[serde(default)] pub relation: String, #[serde(default)] pub value: f64, #[serde(default)] pub unit: String }

/// One light of an answer. t: its numbers, in this order:
///   Spot x, y, lean x, lean y, half beam · Run the same, spacing · Grid x, y, half beam, spacing x, spacing y · Strip along the wall, distance, length, slope, tail · Line x, y, height, length · Pendant x, y, height, openness
#[derive(Clone, PartialEq, Debug)]
pub struct Light { pub kind: Kind, pub t: [f64; 6], pub side: To, pub way: usize, pub n: usize, pub by: [usize; 2], pub soft: f64, pub to: To, pub up: u8, pub asked: bool }
/// Half a globe that lies on the floor: as low as a pendant goes.
pub const GLOBE: f64 = 0.2;
/// A linear light pulled lower than this lies on the floor and shines up.
pub const LIES: f64 = 0.5;

/// What the lights live in: the room, and the rules. hand: a light changed by hand is fitted into the room; the rules are for Solve, the hand is free.
#[derive(Clone)]
pub struct Stage { pub w: f64, pub d: f64, pub h: f64, pub lamp_z: f64, pub grow: f64, pub rules: Vec<Rule>, pub hand: bool, feet: Vec<[f64; 5]>, tall: Vec<[f64; 6]> }

pub const CROOKED_WAYS: usize = 4;
/// A whole wall, from right under the ceiling to the floor.
pub const WASH: [f64; 2] = [0.5, 3.2];
const EDGE: f64 = 0.08;
pub fn along(way: usize) -> [f64; 2] { let a = way as f64 * PI / 4.0; [a.cos(), a.sin()] }
/// Python's rounding and clipping: the upper end wins.
pub fn clip(v: f64, lo: f64, hi: f64) -> f64 { v.max(lo).min(hi) }

impl Light {
    pub fn new(kind: Kind, t: &[f64]) -> Self { let mut l = Self { kind, t: [0.0; 6], side: Nothing, way: 0, n: 1, by: [1, 1], soft: SOFT, to: Nothing, up: 0, asked: false }; l.t[..t.len()].copy_from_slice(t); l }
    pub fn spot(t: [f64; 5], soft: f64, to: To, up: u8) -> Self { Self { soft, to, up, ..Self::new(Kind::Spot, &t) } }
    pub fn run(t: [f64; 6], way: usize, n: usize, soft: f64, to: To, up: u8) -> Self { Self { way, n, soft, to, up, ..Self::new(Kind::Run, &t) } }
    pub fn strip(t: [f64; 5], side: To, up: u8) -> Self { Self { side, up, ..Self::new(Kind::Strip, &t) } }
    pub fn line(t: [f64; 4], way: usize, up: u8) -> Self { Self { way, up, ..Self::new(Kind::Line, &t) } }
    pub fn grid(t: [f64; 5], by: [usize; 2]) -> Self { Self { by, soft: GENTLE, to: Floor, ..Self::new(Kind::Grid, &t) } }
    pub fn count(&self) -> usize { match self.kind { Kind::Spot | Kind::Strip | Kind::Grid => 5, Kind::Run => 6, _ => 4 } }
    pub fn step(&self) -> [f64; 6] { match self.kind { Kind::Spot | Kind::Run => [0.02, 0.02, 0.02, 0.02, 0.01, 0.02], Kind::Strip => [0.02, 0.02, 0.04, 0.03, 0.06, 0.0], Kind::Line => [0.02, 0.02, 0.03, 0.04, 0.0, 0.0], Kind::Pendant => [0.02, 0.02, 0.02, 0.05, 0.0, 0.0], Kind::Grid => [0.02, 0.02, 0.01, 0.02, 0.02, 0.0] } }
    pub fn most(&self) -> [f64; 6] { match self.kind { Kind::Spot | Kind::Run => [0.4, 0.4, 0.4, 0.4, 0.15, 0.2], Kind::Strip => [0.4, 0.15, 0.6, 0.3, 0.5, 0.0], Kind::Line => [0.4, 0.4, 0.5, 0.6, 0.0, 0.0], Kind::Pendant => [0.4, 0.4, 0.3, 0.4, 0.0, 0.0], Kind::Grid => [0.0, 0.0, 0.15, 0.0, 0.0, 0.0] } }
    pub fn lamps_in(&self) -> usize { match self.kind { Kind::Grid => self.by[0] * self.by[1], Kind::Run => self.n, _ => 1 } }
    /// Where a light keeps its half beam.
    pub fn wide(&self) -> usize { if self.kind == Kind::Grid { 2 } else { 4 } }
    pub fn family(&self) -> &'static str { match self.kind { Kind::Strip => "wallwashers", Kind::Line => "lines", Kind::Pendant => "pendants", _ => "spots" } }
    /// The places of the lamps of a spot, run or grid.
    pub fn places(&self) -> Vec<[f64; 2]> {
        let t = &self.t; match self.kind {
            Kind::Run => { let u = along(self.way); (0..self.n).map(|k| { let s = (k as f64 - (self.n - 1) as f64 / 2.0) * t[5]; [t[0] + u[0] * s, t[1] + u[1] * s] }).collect() }
            Kind::Grid => { let [n, m] = self.by; (0..m).flat_map(|j| (0..n).map(move |i| [t[0] + (i as f64 - (n - 1) as f64 / 2.0) * t[3], t[1] + (j as f64 - (m - 1) as f64 / 2.0) * t[4]])).collect() }
            _ => vec![[t[0], t[1]]],
        }
    }
    /// The half beam of a spot, run or grid, and its lean.
    pub fn beam(&self) -> (f64, f64, f64) { if self.kind == Kind::Grid { (self.t[2], 0.0, 0.0) } else { (self.t[4], self.t[2], self.t[3]) } }

    pub fn pack(&self) -> Value {
        let t = &self.t[..self.count()]; let (to, up) = (self.to.name(), self.up);
        match self.kind { Kind::Spot => json!(["Spot", t, self.soft, to, up, ""]), Kind::Run => json!(["Run", t, self.way, self.n, self.soft, to, up, ""]), Kind::Grid => json!(["Grid", t, self.by, self.soft, to, ""]), Kind::Strip => json!(["Strip", t, self.side.name(), up]), Kind::Line => json!(["Line", &self.t[..if self.t[4] > 0.0 { 5 } else { 4 }], self.way, up]), Kind::Pendant => json!(["Pendant", t]) }
    }
    /// A light from a plan. Real luminaires become generic lights here, and a row of single wallwashers a strip.
    pub fn from_plan(v: &Value) -> Option<Self> {
        let a = v.as_array()?; let t: Vec<f64> = a.get(1)?.as_array()?.iter().map(|v| v.as_f64().filter(|v| v.is_finite())).collect::<Option<_>>()?; let f = |k: usize, or: f64| a.get(k).and_then(Value::as_f64).unwrap_or(or); let i = |k: usize, or: usize| a.get(k).and_then(Value::as_u64).map_or(or, |v| v as usize); let s = |k: usize| To::of(a.get(k).and_then(Value::as_str).unwrap_or(""));
        let five = || <[f64; 5]>::try_from(&t[..]).ok(); let four = || <[f64; 4]>::try_from(&t[..]).ok();
        Some(match a.first()?.as_str()? {
            "Spot" => Self::spot(five()?, f(2, SOFT), s(3), i(4, 0).min(1) as u8), "Run" => Self::run(<[f64; 6]>::try_from(&t[..]).ok()?, i(2, 0) % 4, i(3, 2).clamp(1, 16), f(4, SOFT), s(5), i(6, 0).min(1) as u8),
            "Grid" => { let by = a.get(2)?.as_array()?; let n = |k: usize| by.get(k).and_then(Value::as_u64).map(|v| (v as usize).clamp(1, 8)); Self { soft: f(3, GENTLE), to: s(4), ..Self::grid(five()?, [n(0)?, n(1)?]) } }
            "Strip" => Self::strip(five()?, Some(s(2)).filter(|s| s.side())?, i(3, 0).min(2) as u8), "Line" => { let open = t.get(4).map_or(0.0, |v| v.clamp(0.0, 2.0)); let mut l = Self::line(<[f64; 4]>::try_from(t.get(..4)?).ok()?, i(2, 0) % 4, i(3, 0).min(1) as u8); l.t[4] = open; l }, "Pendant" => Self::new(Kind::Pendant, &four()?),
            "Row" => { if t.len() < 3 { return None; } Self::strip([t[0], t[1], i(3, 1) as f64 * t[2], WASH[0], WASH[1]], Some(s(2)).filter(|s| s.side())?, i(4, 0).min(2) as u8) }
            _ => return None,
        })
    }
}

impl Stage {
    pub fn new(s: &Space) -> Self {
        let feet = s.spec.things.iter().filter(|t| t.z < 0.3 && t.shape != Shape::Painting && t.shape != Shape::Window || t.z < 0.3 && t.flat() && t.look != Finish::Glass).map(|t| [t.x, t.y, t.w / 2.0 + 0.15, (if t.shape == Shape::Ball { t.w } else { t.d }) / 2.0 + 0.15, t.deg.to_radians()]).collect();
        let tall = s.spec.things.iter().map(|t| if t.shape == Shape::Ball { [t.x, t.y, t.w, t.w, t.z + t.w, 0.0] } else { [t.x, t.y, t.w, t.d, t.z + t.h, t.deg.to_radians()] }).collect();
        Self { w: s.spec.width, d: s.spec.length, h: s.spec.height, lamp_z: s.spec.height - 0.1, grow: s.grow, rules: vec![], hand: false, feet, tall }
    }
    pub fn by_hand(&self) -> Self { Self { rules: vec![], hand: true, ..self.clone() } }
    /// Runs along x (0) or y (1), where it is, and how long.
    pub fn side(&self, s: To) -> (usize, f64, f64) { match s { North => (0, self.d, self.w), South => (0, 0.0, self.w), West => (1, 0.0, self.d), _ => (1, self.w, self.d) } }
    fn size(&self, axis: usize) -> f64 { if axis == 0 { self.w } else { self.d } }

    /// The rules about `what` for one kind of light. to: what it shines on, None if that isn't known.
    pub fn rules(&self, kind: &str, what: &str, to: Option<To>, up: u8) -> Vec<&Rule> {
        if self.rules.is_empty() { return vec![]; }
        let fits = |p: &str| p == "anywhere" || (p == "above" && up == 0) || (p != "above" && to.is_none()) || match (p, to) { ("above", _) => false, ("floor", t) => t == Some(Floor), ("ceiling", t) => t == Some(Ceiling), ("walls", t) => t.is_some_and(To::side), ("objects", t) => t == Some(Thing), _ => true };
        self.rules.iter().filter(|r| r.what == what && (r.light == kind || r.light == "all" || (up > 0 && r.light == "uplights")) && fits(&r.place)).collect()
    }
    pub fn has(&self, kind: &str, what: &str, to: Option<To>, up: u8) -> bool { !self.rules(kind, what, to, up).is_empty() }
    /// The range the rules leave, inside low and high where possible. Lengths in metres, angles in degrees.
    pub fn limits(&self, kind: &str, what: &str, to: Option<To>, mut low: f64, mut high: f64, up: u8) -> (f64, f64) {
        for r in self.rules(kind, what, to, up) { let v = r.value * match r.unit.as_str() { "centimetres" => 0.01, "partOfRoomHeight" => self.h, _ => 1.0 }; if r.relation != "atMost" { low = low.max(v); high = high.max(low); } if r.relation != "atLeast" { high = high.min(v); low = low.min(high); } } (low, high)
    }
    /// A place moved as far as the rules about distances from the wall ask for.
    pub fn off_walls(&self, kind: &str, x: f64, y: f64, to: Option<To>, up: u8) -> (f64, f64) {
        if !self.has(kind, "distanceFromWall", to, up) { return (x, y); } let (lo, hi) = self.limits(kind, "distanceFromWall", to, 0.0, f64::INFINITY, up); let lo = lo.min(self.w / 2.0).min(self.d / 2.0);
        let near = [(West, x), (East, self.w - x), (South, y), (North, self.d - y)]; let (side, far) = near.iter().find(|n| Some(n.0) == to).copied().unwrap_or_else(|| *near.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap()); let d = clip(far, lo, hi.max(lo));
        let (x, y) = match side { West => (d, y), East => (self.w - d, y), South => (x, d), _ => (x, self.d - d) }; if Some(side) == to { return (x, y); } (clip(x, lo, self.w - lo), clip(y, lo, self.d - lo))
    }
    /// The lean of a spot as the rules allow it. An uplight for the ceiling never leans more than 25 degrees: one in a corner, tilted across the whole ceiling, only grazes and dazzles.
    pub fn aim(&self, mut a: f64, mut b: f64, to: To, up: u8) -> (f64, f64) {
        if to.side() && self.has("spots", "squareToWall", Some(to), up) { if matches!(to, North | South) { a = 0.0 } else { b = 0.0 } }
        if self.has("spots", "tiltFromVertical", Some(to), up) {
            let (lo, hi) = self.limits("spots", "tiltFromVertical", Some(to), 0.0, f64::INFINITY, up); let (lo, hi) = (clip(lo, 0.0, 60.0).to_radians().tan(), clip(hi, 0.0, 60.0).to_radians().tan()); let mut l = a.hypot(b);
            if l < 1e-6 { (a, b) = match to { West => (-1e-6, 0.0), North => (0.0, 1e-6), South => (0.0, -1e-6), _ => (1e-6, 0.0) }; l = 1e-6; } let k = clip(l, lo, hi) / l; (a * k, b * k)
        } else if up > 0 && matches!(to, Nothing | Ceiling) { let k = (25f64.to_radians().tan() / a.hypot(b).max(1e-9)).min(1.0); (a * k, b * k) } else { (a, b) }
    }
    pub fn beam(&self, c: f64, to: To, up: u8) -> f64 { let (lo, hi) = self.limits("spots", "beamAngle", Some(to), 8.0, 90.0, up); clip(c, lo.to_radians() / 2.0, hi.to_radians() / 2.0) }

    fn in_foot(x: f64, y: f64, f: &[f64; 5]) -> (bool, f64, f64) { let (s, c) = f[4].sin_cos(); let (dx, dy) = (x - f[0], y - f[1]); let (u, v) = (dx * c + dy * s, dy * c - dx * s); (u.abs() < f[2] - 1e-6 && v.abs() < f[3] - 1e-6, u, v) }
    /// The nearest free place on the floor.
    fn beside(&self, mut x: f64, mut y: f64) -> (f64, f64) {
        for _ in 0..4 { for f in &self.feet { let (hit, u, v) = Self::in_foot(x, y, f); if !hit { continue; } let (s, c) = f[4].sin_cos();
            let best = [(f[2], v), (-f[2], v), (u, f[3]), (u, -f[3])].iter().map(|(u, v)| (f[0] + u * c - v * s, f[1] + u * s + v * c)).filter(|p| (0.1..=self.w - 0.1).contains(&p.0) && (0.1..=self.d - 0.1).contains(&p.1)).min_by(|a, b| (a.0 - x).hypot(a.1 - y).total_cmp(&(b.0 - x).hypot(b.1 - y))); if let Some(p) = best { (x, y) = p; } } } (x, y)
    }
    /// True if a light on the floor stands in something.
    pub fn stuck(&self, l: &Light) -> bool {
        if self.feet.is_empty() || l.up != 1 { return false; }
        let at: Vec<[f64; 2]> = match l.kind { Kind::Strip | Kind::Line => { let lamp = &self.lamps(l)[0]; (0..16).map(|k| lamp.from((k as f32 + 0.5) / 16.0, 0.5)).map(|p| [p.x as f64, p.y as f64]).collect() } _ => l.places() };
        at.iter().any(|p| self.feet.iter().any(|f| Self::in_foot(p[0], p[1], f).0))
    }
    /// The light, moved to the nearest place where it stands free.
    pub fn settle(&self, l: Light) -> Light {
        if !self.stuck(&l) { return l; } for far in 1..25 { for k in 0..16 { let (s, c) = (k as f64 * PI / 8.0).sin_cos(); let far = far as f64 * 0.1; let m = self.moved(&l, &[far * c, far * s]); if !self.stuck(&m) { return m; } } } l
    }
    /// How far wallwashers may be from what they light.
    pub fn from_wall(&self, side: To, up: u8) -> (f64, f64) {
        if up == 2 { let hi = (self.h - 2.1).max(0.3); return (hi.min(0.4), hi); } if self.hand { return (0.15, 0.45 * self.size(1 - self.side(side).0)); }
        let most = 0.8 * self.size(1 - self.side(side).0); let (lo, hi) = self.limits("wallwashers", "distanceFromWall", Some(side), 0.7 * self.h / 3.0, 1.5 * self.h / 3.0, up); (lo.min(most), hi.min(most))      // inside the room, also in a high and narrow one
    }
    /// How low something may hang: above head height, and 60 cm clear of a block below.
    fn lowest(&self, x: f64, y: f64) -> f64 { self.tall.iter().fold(2.1, |low, [bx, by, w, d, top, t]| { let (s, c) = t.sin_cos(); let (u, v) = ((x - bx) * c + (y - by) * s, (y - by) * c - (x - bx) * s); if u.abs() < w / 2.0 + 0.2 && v.abs() < d / 2.0 + 0.2 { f64::max(low, top + 0.6) } else { low } }) }

    /// How high what stands here is, 0 on the bare floor: there a pendant can stand as a floor or table lamp.
    fn ground(&self, x: f64, y: f64) -> f64 { self.tall.iter().fold(0.0, |high, [bx, by, w, d, top, t]| { let (s, c) = t.sin_cos(); let (u, v) = ((x - bx) * c + (y - by) * s, (y - by) * c - (x - bx) * s); if u.abs() < w / 2.0 + 0.1 && v.abs() < d / 2.0 + 0.1 { f64::max(high, *top) } else { high } }) }

    /// The light nudged by d, as far as the room and the rules let it.
    pub fn moved(&self, l: &Light, d: &[f64]) -> Light {
        let mut t = l.t; for (t, d) in t.iter_mut().zip(d) { *t += d; } let (w, dd) = (self.w, self.d); let mut out = l.clone(); let to = Some(l.to);
        match l.kind {
            Kind::Spot => { let (mut x, mut y) = self.off_walls("spots", clip(t[0], 0.1, w - 0.1), clip(t[1], 0.1, dd - 0.1), to, l.up); if l.up > 0 { (x, y) = self.beside(x, y); } let (a, b) = self.aim(clip(t[2], -1.0, 1.0), clip(t[3], -1.0, 1.0), l.to, l.up); out.t = [x, y, a, b, self.beam(t[4], l.to, l.up), 0.0]; }
            Kind::Run => { let u = along(l.way); let (ux, uy) = (u[0].abs(), u[1].abs()); let k = (l.n - 1) as f64; let (lo, hi) = self.limits("spots", "spacingBetweenLamps", to, 0.3, 2.0, l.up); let wide = ((w - 0.3) / (ux * k).max(1e-9)).min((dd - 0.3) / (uy * k).max(1e-9)); let gap = clip(t[5], lo, hi).min(wide);
                let (ex, ey) = (ux * k * gap / 2.0 + 0.1, uy * k * gap / 2.0 + 0.1); let (x, y) = self.off_walls("spots", clip(t[0], ex, w - ex), clip(t[1], ey, dd - ey), to, l.up); let (a, b) = self.aim(clip(t[2], -1.0, 1.0), clip(t[3], -1.0, 1.0), l.to, l.up); out.t = [clip(x, ex, w - ex), clip(y, ey, dd - ey), a, b, self.beam(t[4], l.to, l.up), gap]; }
            Kind::Grid => { let keep = self.limits("spots", "distanceFromWall", to, 0.0, f64::INFINITY, 0).0; let (lo, hi) = self.limits("spots", "spacingBetweenLamps", to, 0.5, 4.0, 0); out.t = [t[0], t[1], self.beam(t[2], l.to, 0), t[3], t[4], 0.0];
                for i in 0..2 { let long = self.size(i); let n = l.by[i] as f64; let edge = keep.max(0.2).min(long / 3.0); let gap = clip(t[3 + i], lo, hi).min((long - 2.0 * edge) / (n - 1.0).max(1.0)); let e = gap * (n - 1.0) / 2.0 + edge; out.t[3 + i] = gap; out.t[i] = clip(t[i], e, long - e); } }
            Kind::Strip => { let wall = self.side(l.side).2; let (lo, hi) = self.from_wall(l.side, l.up); let a = clip(t[1], lo, hi); let off = (if self.hand { 0.1 } else { EDGE * a }).min(wall / 4.0); let long = clip(t[2], (if self.hand { 0.5f64 } else { 1.2 }).min(wall - 2.0 * off), wall - 2.0 * off); let half = long / 2.0; let (steep, tail) = if self.hand && l.up < 2 { ((self.lamp_z / a).max(3.0), (1.2 * self.h / a).max(3.6)) } else { (3.0, 3.6) };      // by hand down to the floor, however close to the wall it hangs
                out.t = [clip(t[0], off + half, wall - off - half), a, long, clip(t[3], 0.2, steep), clip(t[4], 0.2, tail), 0.0]; }
            Kind::Line => {
                let u = along(l.way); let (ux, uy) = (u[0].abs(), u[1].abs()); let gap = 0.15; let mut long = clip(t[3], 0.6, ((w - 2.0 * gap) / ux.max(1e-9)).min((dd - 2.0 * gap) / uy.max(1e-9))); let (mut ex, mut ey) = (ux * long / 2.0 + gap, uy * long / 2.0 + gap); let (mut x, mut y) = (clip(t[0], ex, w - ex), clip(t[1], ey, dd - ey));
                let low = (0..9).map(|k| (k as f64 / 8.0 - 0.5) * long).map(|s| self.lowest(x + u[0] * s, y + u[1] * s)).fold(0.0, f64::max); let (mut lo, mut hi) = self.limits("lines", "heightAboveFloor", None, low, self.lamp_z, 0);
                if self.hand { lo = (0..9).map(|k| (k as f64 / 8.0 - 0.5) * long).map(|s| self.ground(x + u[0] * s, y + u[1] * s)).fold(0.0, f64::max).min(self.lamp_z - FLOOR_Z) + FLOOR_Z; }      // by hand as low as one likes
                if l.up > 0 { (lo, hi) = (FLOOR_Z, FLOOR_Z); }
                if self.has("lines", "distanceFromWall", None, l.up) { let keep = self.limits("lines", "distanceFromWall", None, 0.0, f64::INFINITY, l.up).0.min(w / 2.0 - 0.3).min(dd / 2.0 - 0.3); (ex, ey) = (ex - gap, ey - gap); let k = ((w / 2.0 - keep) / ex.max(1e-9)).min((dd / 2.0 - keep) / ey.max(1e-9)).min(1.0); (long, ex, ey) = (long * k, ex * k, ey * k); (x, y) = (clip(x, ex + keep, w - ex - keep), clip(y, ey + keep, dd - ey - keep)); }
                out.t = [x, y, clip(t[2], lo, hi.min(self.lamp_z)), long, clip(t[4], 0.0, 2.0), 0.0]; if self.hand && l.up == 0 && out.t[2] < LIES { out.t[4] = out.t[4].max(1.0); }      // on the floor it can't shine only down
            }
            Kind::Pendant => { let (x, y) = self.off_walls("pendants", clip(t[0], 0.3, w - 0.3), clip(t[1], 0.3, dd - 0.3), None, 0); let (lo, hi) = self.limits("pendants", "heightAboveFloor", None, self.lowest(x, y), self.h - 0.5, 0);
                // by hand all the way down, where it stands on a stem or lies there as a globe; near the ground its shade opens, or its light would end right below it (Axel, 1 January 2027)
                if self.hand { let top = self.h - 0.2; let low = (self.ground(x, y) + GLOBE).min(top); let z = clip(t[2], low, top); let open = ((0.9 + low - GLOBE - z) / 0.7).clamp(0.0, 1.0); out.t = [x, y, z, clip(t[3], open, 2.0), 0.0, 0.0]; return out; }
                out.t = [x, y, clip(t[2], lo, hi.min(self.h - 0.2)), clip(t[3], 0.0, 1.0), 0.0, 0.0]; }
        }
        out
    }
    pub fn fit(&self, l: &Light) -> Light { self.moved(l, &[]) }

    /// The lamps of a light, for the light itself.
    pub fn lamps(&self, l: &Light) -> Vec<Lamp> {
        let t = &l.t; let f = |v: f64| v as f32; let none = Lamp { what: What::Pendant, up: l.up, at: vec3(0.0, 0.0, 0.0), a: 0.0, b: 0.0, c: 0.0, long: 0.0, slope: 0.0, tail: 0.0, open: 0.0 };
        match l.kind {
            Kind::Spot | Kind::Run | Kind::Grid => { let (c, a, b) = l.beam(); let z = if l.up > 0 { FLOOR_Z } else { self.lamp_z }; l.places().iter().map(|p| Lamp { what: What::Spot { crisp: l.soft >= 0.25 }, at: vec3(f(p[0]), f(p[1]), f(z)), a: f(a), b: f(b), c: f(c), ..none }).collect() }
            Kind::Strip => { let (axis, at, _) = self.side(l.side); let out = if at == 0.0 { -1.0 } else { 1.0 }; let (off, to, z) = match l.up { 0 => (at - out * t[1], out, self.lamp_z), 1 => (at - out * t[1], out, FLOOR_Z), _ => (at - out * 0.1, -out, self.h - t[1]) }; let (p, a, b) = if axis == 0 { (vec3(f(t[0]), f(off), f(z)), 0.0, f(to)) } else { (vec3(f(off), f(t[0]), f(z)), f(to), 0.0) };
                vec![Lamp { what: What::Strip, at: p, a, b, c: f(t[1]), long: f(t[2]), slope: f(t[3]), tail: f(t[4]), ..none }] }
            Kind::Line => { let u = along(l.way); vec![Lamp { what: What::Line, at: vec3(f(t[0]), f(t[1]), f(t[2])), a: f(u[0]), b: f(u[1]), c: f(t[3]), open: f(t[4]), ..none }] }
            Kind::Pendant => vec![Lamp { at: vec3(f(t[0]), f(t[1]), f(t[2])), c: f(t[3]), ..none }],
        }
    }
    /// How the app draws it: kind, place, direction (of a wallwasher to where its wall is brightest), and its number (half beam, distance, length, openness).
    pub fn drawn(&self, l: &Light) -> Vec<(&'static str, &'static str, [f64; 3], [f64; 3], f64)> {
        let t = &l.t; let v = |p: glam::Vec3| [p.x as f64, p.y as f64, p.z as f64];
        match l.kind {
            Kind::Spot | Kind::Run | Kind::Grid => { let (c, a, b) = l.beam(); let z = if l.up > 0 { FLOOR_Z } else { self.lamp_z }; l.places().iter().map(|p| ("spot", "beam", [p[0], p[1], z], [a, b, if l.up > 0 { 1.0 } else { -1.0 }], c)).collect() }
            Kind::Strip => { let s = self.lamps(l)[0]; vec![("wallwasher", "distance", v(s.at), [s.a as f64, s.b as f64, match l.up { 0 => -t[3], 1 => t[3], _ => 2.0 }], t[1])] }
            Kind::Line => { let u = along(l.way); vec![("line", "length", [t[0], t[1], t[2]], [u[0], u[1], 0.0], t[3])] } Kind::Pendant => vec![("pendant", "open", [t[0], t[1], t[2]], [0.0, 0.0, -1.0], t[3])],
        }
    }
    /// True if the rules forbid this light, as far as that can be told without looking at its light.
    pub fn banned(&self, l: &Light) -> bool {
        if self.stuck(l) { return true; } if self.rules.is_empty() { return false; } let kind = l.family(); let to = if l.kind == Kind::Strip { if l.up == 2 { Ceiling } else { l.side } } else { l.to };
        if l.kind == Kind::Grid && self.limits(kind, "tiltFromVertical", Some(to), 0.0, f64::INFINITY, 0).0 > 0.0 { return true; }
        let out = if to != Nothing || kind == "wallwashers" { self.has(kind, "forbidden", Some(to), l.up) } else { self.rules(kind, "forbidden", None, l.up).iter().any(|r| r.place == "anywhere" || r.place == "above") };
        out || (matches!(l.kind, Kind::Line | Kind::Run) && l.way % 2 == 1 && self.has(kind, "parallelToWalls", None, l.up))
    }
    /// The surface the middle of a spot reaches, blocks not considered.
    fn aimed(&self, mut l: Light) -> Light { let (x, y) = (l.t[0] + l.t[2] * self.lamp_z, l.t[1] + l.t[3] * self.lamp_z); l.to = if x < 0.0 { West } else if x > self.w { East } else if y < 0.0 { South } else if y > self.d { North } else if l.up > 0 { Ceiling } else { Floor }; l }

    /// Spots on a ceiling grid, and wallwashers set by the usual rule: a third of the room height from the wall. Of several lengths, since only part of a wall may be lit. Then uplights, lines and pendants.
    pub fn first_guesses(&self) -> Vec<Light> {
        let mut out = vec![]; let (w, d, h) = (self.w, self.d, self.h); let mid = |n: usize, long: f64| (0..n).map(move |k| (k as f64 + 0.5) * long / n as f64); let t = 35f64.to_radians().tan(); let mut known = std::collections::HashSet::new();
        for beam in [8f64, 20.0] { for x in mid(8, w) { for y in mid(8, d) { for (a, b) in [(0.0, 0.0), (t, 0.0), (-t, 0.0), (0.0, t), (0.0, -t)] { out.push(self.aimed(Light::spot([x, y, a, b, beam.to_radians()], SOFT, Nothing, 0))); } } } }
        for side in SIDES {
            let long = self.side(side).2;
            for a in [0.8 * h / 3.0, h / 3.0, 1.3 * h / 3.0] { let full = ((long / (SPREAD * a) - 1e-6).ceil() as usize).max(1); let gap = long / full as f64; for n in 1..=full { for k in 0..=full - n { for up in 0..if a == h / 3.0 { 2 } else { 1 } { out.push(self.fit(&Light::strip([gap * (k as f64 + n as f64 / 2.0), a, n as f64 * gap, WASH[0], WASH[1]], side, up))); } } } }
            let high = (h - 2.1).max(0.3); let mut all = vec![(h / 3.0).min(high)]; if high > all[0] { all.push(high); }
            for a in all { let full = (((long - 2.0 * a) / (SPREAD * a) - 1e-6).ceil().max(0.0) as usize + 1).max(1); let gap = (long - 2.0 * a) / (full - 1).max(1) as f64; for n in 1..=full { for k in 0..=full - n { out.push(self.fit(&Light::strip([a + gap * (k as f64 + (n - 1) as f64 / 2.0), a, n as f64 * gap, WASH[0], WASH[1]], side, 2))); } } }
        }
        for x in mid(7, w) { for y in mid(7, d) { for h in [8f64, 20.0] { let l = self.fit(&Light::spot([x, y, 0.0, 0.0, h.to_radians()], SOFT, Nothing, 1)); out.push(self.aimed(l)); } } }
        let mut new = |l: Light, out: &mut Vec<Light>| { if known.insert((l.kind, l.way, l.up, l.t.map(|v| (v * 100.0).round() as i64))) { out.push(l); } };
        for way in [0, 2] { for long in [1.5, 3.0, 4.8] { for x in mid(5, w) { for y in mid(5, d) { let l = self.fit(&Light::line([x, y, 0.0, long], way, 1)); if !self.stuck(&l) { new(l, &mut out); } } } } }
        let every = |long: f64| (0..).map(|k| 0.5 + k as f64 * self.grow).take_while(move |v| *v < long);
        for way in 0..4 { for long in [1.5, 3.0, 4.8] { for x in every(w) { for y in every(d) { for z in [2.6, self.lamp_z] { new(self.fit(&Light::line([x, y, z, long], way, 0)), &mut out); } } } } }
        if h - 0.5 >= 2.1 { for x in mid(8, w) { for y in mid(8, d) { for z in [2.1, 3.6] { for c in [0.0, 1.0] { new(self.fit(&Light::new(Kind::Pendant, &[x, y, z, c])), &mut out); } } } } }
        out
    }
}
