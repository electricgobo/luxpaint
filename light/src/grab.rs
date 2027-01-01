//! A light moved by hand (engine/grab.py). The app says which part was taken hold of (its pool of light, the edge of the pool, or the lamp itself), where the hand began
//! and where it is now; the light follows and keeps the rules of its kind. Always worked out from how it was when the hand closed, so the same place of the hand always gives the same light.
use crate::{lamps::*, light::{To::*, *}};
use std::f64::consts::PI;

pub type P = [f64; 3];
fn hyp(v: [f64; 2]) -> f64 { v[0].hypot(v[1]) }
fn out(side: To) -> Option<[f64; 2]> { match side { West => Some([-1.0, 0.0]), East => Some([1.0, 0.0]), South => Some([0.0, -1.0]), North => Some([0.0, 1.0]), _ => None } }

impl Stage {
    /// Fitted into the room, but not by the rules: a light changed by hand stays as the hand left it.
    pub fn free(&self, l: &Light) -> Light { let h = self.by_hand(); h.settle(h.fit(l)) }
    /// l: the light, nth: which lamp of it, p and q: points in the room, was and on: the surfaces there, pool: where its light lands.
    #[allow(clippy::too_many_arguments)]
    pub fn dragged(&self, l: &Light, part: &str, nth: usize, p: P, q: P, was: To, on: To, pool: P) -> Light {
        let h = self.by_hand(); let mut t = l.t; let by = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        match l.kind {
            Kind::Spot | Kind::Run => h.drag_spot(l, part, nth, p, q, was, on, pool), Kind::Strip => h.drag_strip(l, part, p, q, on),
            Kind::Grid => { let far = |v: P| hyp([v[0] - pool[0], v[1] - pool[1]]).atan2((h.lamp_z - v[2]).max(0.3)); if part == "edge" { t[2] += far(q) - far(p); } else { t[0] += by[0]; t[1] += by[1]; } h.fit(&Light { t, ..l.clone() }) }
            _ => {
                // found as an uplight it is from now on a line like any other, that shines up
                let l = &if l.kind == Kind::Line && l.up > 0 && matches!(part, "lamp" | "open") { let mut l = Light { up: 0, ..l.clone() }; l.t[4] = 2.0 - l.t[4]; l } else { l.clone() }; let mut t = l.t; let put = |t: [f64; 6]| h.settle(h.fit(&Light { t, ..l.clone() }));
                if part == "lamp" && l.kind == Kind::Line {      // pulled down to the floor it lies there and shines up, pulled up again it shines down (Axel, 1 January 2027)
                    for i in 0..3 { t[i] += by[i]; } match (l.t[2] < LIES, t[2] < LIES) { (false, true) if t[4] < 1.0 => t[4] = 2.0, (true, false) if t[4] > 1.0 => t[4] = 0.0, _ => () } return put(t);
                }
                if part == "lamp" {      // pulled down near the ground a pendant's shade opens, or its light would end right below it; the ring can close it again
                    for i in 0..3 { t[i] += by[i]; } let new = put(t); if by[2] >= 0.0 { return new; } let open = ((0.9 + h.ground(new.t[0], new.t[1]) - new.t[2]) / 0.7).clamp(0.0, 1.0); t[3] = t[3].max(open); return put(t);
                }
                if part == "pool" { t[0] += by[0]; t[1] += by[1]; return put(t); }
                if part == "open" || l.kind == Kind::Pendant { let k = if l.kind == Kind::Pendant { 3 } else { 4 }; t[k] += (hyp([q[0] - pool[0], q[1] - pool[1]]) - hyp([p[0] - pool[0], p[1] - pool[1]])) / 0.8; for stop in [0.0, 1.0, 2.0] { if (t[k] - stop).abs() < 0.05 { t[k] = stop; } } return put(t); }      // 0.8: how much the ring drawn around a pendant grows until it is open
                // one end of a line: the other stays; it turns in steps of 45 degrees
                let a = along(l.way); let s = if (p[0] - pool[0]) * a[0] + (p[1] - pool[1]) * a[1] >= 0.0 { 1.0 } else { -1.0 }; let u = [a[0] * s, a[1] * s]; let end = [t[0] - u[0] * t[3] / 2.0, t[1] - u[1] * t[3] / 2.0]; let v = [t[0] + u[0] * t[3] / 2.0 + by[0] - end[0], t[1] + u[1] * t[3] / 2.0 + by[1] - end[1]];
                let way = (v[1].atan2(v[0]) / (PI / 4.0)).round() as i32; let u = [(way as f64 * PI / 4.0).cos(), (way as f64 * PI / 4.0).sin()]; let long = (v[0] * u[0] + v[1] * u[1]).max(0.6); h.settle(h.fit(&Light { t: [end[0] + u[0] * long / 2.0, end[1] + u[1] * long / 2.0, t[2], long, l.t[4], 0.0], way: way.rem_euclid(4) as usize, ..l.clone() }))
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn drag_spot(&self, l: &Light, part: &str, nth: usize, p: P, q: P, was: To, on: To, pool: P) -> Light {
        let mut t = l.t; let mut lean = [t[2], t[3]]; let size = hyp(lean); let down = size < 0.02; let mut way = l.way; let mut to = l.to; let at = |l: &Light| { let p = l.places(); p[nth.min(p.len() - 1)] }; let up = l.up > 0; let here = if up { FLOOR_Z } else { self.lamp_z }; let travel = |v: P| if up { v[2] - here } else { here - v[2] }.max(0.3);      // from the lamp's height to the place it lights
        let placed = |t: [f64; 6], way: usize, to: To| self.settle(self.fit(&Light { t, way, to, ..l.clone() }));
        if part == "edge" { let s = at(l); let k = size.hypot(1.0); let axis = [lean[0] / k, lean[1] / k, if up { 1.0 } else { -1.0 } / k]; let far = |v: P| { let d = [v[0] - s[0], v[1] - s[1], v[2] - here]; ((d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2]) / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9)).clamp(-1.0, 1.0).acos() }; t[4] = self.beam(t[4] + far(q) - far(p), l.to, l.up); return placed(t, way, to); }
        let (goal, x) = if part == "lamp" && !down { (pool, [q[0], q[1]]) } else {      // the lamp slides along the ceiling, its light stays where it is
            to = if on == Nothing { Thing } else { on };
            if down { to = if up { Ceiling } else { Floor }; (q, [q[0], q[1]]) } else {
                if let Some(n) = out(on) {      // on another wall it stands to it as it did to the first
                    if let Some(m) = out(was) { let (c, s) = (m[0] * n[0] + m[1] * n[1], m[0] * n[1] - m[1] * n[0]); lean = [c * lean[0] - s * lean[1], s * lean[0] + c * lean[1]]; if way % 2 == 0 { way = if n[0] == 0.0 { 0 } else { 2 }; } }
                    else if lean[0] * n[0] + lean[1] * n[1] < 0.3 * size { let k = size.max((PI / 6.0).tan()); lean = [n[0] * k, n[1] * k]; }
                } (q, [q[0] - lean[0] * travel(q), q[1] - lean[1] * travel(q)]) } };
        (t[2], t[3]) = (lean[0], lean[1]); let new = placed(t, way, to); let a = at(&new); t[0] += x[0] - a[0]; t[1] += x[1] - a[1]; let mut new = placed(t, way, to); if down { return new; }      // as near as the room lets it
        let a = at(&new); let mut v = [(goal[0] - a[0]) / travel(goal), (goal[1] - a[1]) / travel(goal)]; if hyp(v) < 0.03 { v = [l.t[2] / size * 0.03, l.t[3] / size * 0.03]; }      // a spotlight stays one, also right above its light
        new.t[2] = v[0].clamp(-1.0, 1.0); new.t[3] = v[1].clamp(-1.0, 1.0); new
    }
    fn drag_strip(&self, l: &Light, part: &str, p: P, q: P, on: To) -> Light {
        let [mid, a, long, ..] = l.t; let (axis, wall, whole) = self.side(l.side); let by = q[axis] - p[axis]; let aimed = |m: f64, a: f64, g: f64, side: To, slope: f64, tail: f64| self.settle(self.fit(&Light { t: [m, a, g, slope, tail, 0.0], side, ..l.clone() })); let row = |m: f64, a: f64, g: f64, side: To| aimed(m, a, g, side, l.t[3], l.t[4]);
        if part == "fade" {      // the place where it is half as bright: near the brightest a narrow band, far off a long soft gradient (Axel, 1 January 2027)
            if l.up == 2 { return l.clone(); } let deep = if l.up == 1 { q[2] - FLOOR_Z } else { self.lamp_z - q[2] }; return aimed(mid, a, long, l.side, l.t[3], (deep / a - l.t[3]) / HALF);
        }
        if l.up == 2 && part != "edge" {      // on the wall: along it and up and down; its light on the ceiling moves it along, or to the wall that is nearest
            if part == "lamp" { return row(mid + by, a - (q[2] - p[2]), long, l.side); } let near = |v: P| SIDES.into_iter().min_by(|a, b| { let d = |s: To| { let (x, at, _) = self.side(s); (v[1 - x] - at).abs() }; d(*a).total_cmp(&d(*b)) }).unwrap(); let side = near(q);
            return if side == l.side || side == near(p) { row(mid + by, a, long, l.side) } else { row(q[self.side(side).0], a, long, side) };
        }
        if part == "lamp" {      // its light stays where it is, as with a spot: close to the wall it grazes (Axel, 1 January 2027)
            let (lo, hi) = self.from_wall(l.side, l.up); let far = clip(a + (q[1 - axis] - p[1 - axis]) * if wall == 0.0 { 1.0 } else { -1.0 }, lo, hi); return aimed(mid + by, far, long, l.side, l.t[3] * a / far, l.t[4] * a / far);
        }
        if part == "pool" { let slope = l.t[3] + if l.up == 1 { q[2] - p[2] } else { p[2] - q[2] } / a; return if on == l.side || !on.side() { aimed(mid + by, a, long, l.side, slope, l.t[4]) } else { aimed(q[self.side(on).0], a, long, on, slope, l.t[4]) }; }      // up and down it is aimed
        let s = if p[axis] >= mid { 1.0 } else { -1.0 }; let end = mid - s * long / 2.0; let to = (mid + s * long / 2.0 + by).clamp(0.0, whole); let g = ((to - end) * s).max(0.5); row(end + s * g / 2.0, a, g, l.side)
    }
}

/// The same light with a beam nearly twice as wide: paint usually reaches a little further than the light found for it.
pub fn wider(l: &Light) -> Light { let mut l = l.clone(); if matches!(l.kind, Kind::Spot | Kind::Run) { l.t[4] = (1.8 * l.t[4]).min(PI / 4.0); } l }
/// Where a light is seen: a slow start, or the edge of the paint shows its patches.
pub fn seen(f: &[f32]) -> Vec<f32> { let p = f.iter().fold(1e-9f32, |a, b| a.max(*b)); f.iter().map(|f| ((f / p - 0.02) / 0.30).clamp(0.0, 1.0)).collect() }
/// How much of the paint on each patch belongs to the lamp taken hold of (its direct light, the same widened) and not to the others.
pub fn left(all: &[Vec<f32>], others: &[f32]) -> Vec<f32> { let mut out = vec![0f32; others.len()]; for g in all { let s = seen(g); for k in 0..out.len() { out[k] = out[k].max((2.5 * s[k]).min(1.0) * g[k] / (g[k] + others[k]).max(1e-9)); } } out }
/// The painting goes along with the light: where the lamp shines now (f1, its direct light) it becomes the light that is really there, and what belonged to only this lamp (gone) is undecided again.
pub fn wish(painting: &[f32], decided: &[f32], gone: &[f32], total: &[f32], f1: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let now = seen(f1); let (mut e, mut d) = (vec![0f32; now.len()], vec![0f32; now.len()]); for k in 0..now.len() { let b = now[k].max(decided[k] * (1.0 - gone[k])); if b < 0.02 { continue; } let m = (3.0 * now[k]).min(1.0); d[k] = b; e[k] = painting[k] * (1.0 - gone[k]) * (1.0 - m) + total[k] * m; } (e, d)
}
