//! Taking hold of the light itself. Every light has a small dot where it lands: drag it and the lamp follows, pull the edge around it and
//! the light widens, drag the lamp and it moves while its light stays. The engine works out where the lamp goes (engine/grab.py), a few
//! milliseconds per step, so all rules are in one place. A light moved by hand is held: Solve leaves it alone.
use std::sync::Arc;
use eframe::egui::{self, Key, PointerButton, Pos2, Shape, Stroke, vec2};
use glam::{Vec3, vec3};
use crate::{App, INK, Page, Placed, engine::{Kind, Light}, grey, note, system, room::{Hit, Painting}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part { Pool, Edge, Lamp, Dim, Fade, Open }
/// One lamp as the hand finds it. of: which light it belongs to, nth: which lamp of it; pool: where its light lands, and the surface there.
#[derive(Clone)]
pub struct Grip { of: usize, nth: usize, kind: Kind, held: bool, lamp: Option<Pos2>, on: Option<(Hit, Pos2)>, lamps: Vec<Vec3>, light: Light }
/// What the hand holds. ray: its edge, but taken at a line of its cone. again: the light's panel was open already, so a click closes it. from: where it closed, foot: how far beside the middle, start and last: the same in the room.
pub struct Hold { part: Part, grip: Grip, from: Pos2, foot: egui::Vec2, start: Vec3, was: String, last: (Vec3, String), moved: bool, ending: bool, again: bool, ray: bool }

/// How near the pointer has to be, in points: to where the light lands, to the lamp, to the edge. Much larger than the dots look (Axel).
/// The edge got larger on 31 December 2026 (Axel: hard to catch); on the iPad it is as wide as a finger, 44 points across.
/// With a brush in the hand the first one stays smaller, because no stroke can start inside it; Edit has no such worry.
const NEAR: [[f32; 3]; 2] = [[18.0, 24.0, 11.0], [26.0, 26.0, 16.0]];
/// The ring around a pendant or a linear light that turns where its light goes (Axel, 1 January 2027): how far from the lamp while it shines only down, and how much further when it shines all around, and that again when it shines only up, in points.
const RING: [f32; 2] = [36.0, 24.0];
/// How long a light takes to go on, off or to another colour, in seconds (Axel: "a very short fade").
const FADE: f32 = 0.3;
const SIDES: [&str; 4] = ["north", "south", "west", "east"];

/// What stays when everything is found anew: lights changed by hand, and those whose kind the user picked.
pub fn held_only(p: &Placed, blank: Painting) -> Option<Placed> { keep_only(p, blank, |_, e| e[0] == "Held" || e[0] == "Asked") }
fn keep_only(p: &Placed, blank: Painting, stays: impl Fn(usize, &serde_json::Value) -> bool) -> Option<Placed> {
    let all: Vec<serde_json::Value> = serde_json::from_str(&p.plan).ok()?; let mine: Vec<usize> = (0..all.len()).filter(|i| stays(*i, &all[*i])).collect(); if mine.is_empty() { return None; }
    let lights = p.lights.iter().filter_map(|l| mine.iter().position(|i| *i == l.of).map(|of| Light { of, ..l.clone() })).collect();
    Some(Placed { plan: serde_json::to_string(&mine.iter().map(|i| &all[*i]).collect::<Vec<_>>()).ok()?, lights, words: String::new(), map: Arc::new(vec![]), base: Arc::new(blank) })
}
/// Whether a light was already there, in the same place, before Solve began.
fn stood(old: &Option<Placed>, l: &Light) -> bool { old.as_ref().is_some_and(|o| o.lights.iter().any(|m| m.kind == l.kind && m.up == l.up && Vec3::from(m.at).distance(l.at.into()) < 0.01 && Vec3::from(m.aim).distance(l.aim.into()) < 0.01)) }
fn let_go(p: &mut Placed, of: usize) -> Option<()> {
    let mut all: Vec<serde_json::Value> = serde_json::from_str(&p.plan).ok()?; let e = all.get_mut(of)?; if e[0] != "Held" { return None; } *e = e[2].take();
    p.plan = serde_json::to_string(&all).ok()?; for l in p.lights.iter_mut().filter(|l| l.of == of) { l.held = false; } Some(())
}
/// How far a point is from a line of points on the screen.
fn beside(p: Pos2, line: &[Option<Pos2>]) -> f32 {
    line.windows(2).filter_map(|w| { let (a, b) = (w[0]?, w[1]?); let d = b - a; let t = if d.length_sq() > 0.0 { ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 }; Some(p.distance(a + d * t)) }).fold(f32::MAX, f32::min)
}

/// Whether a point lies in a triangle on the screen.
fn inside(p: Pos2, t: [Option<Pos2>; 3]) -> bool {
    let [Some(a), Some(b), Some(c)] = t else { return false }; let s = [(a, b), (b, c), (c, a)].map(|(a, b)| (b - a).rot90().dot(p - a)); s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
}

/// A closed outline on the screen, looked at in `n` steps and more finely wherever it bends, runs into a corner or gets hidden, down to 1 / 2^deep of a step (Axel, 31 December 2026: funny bits of line).
/// see: what is met at a place from 0 to 1; half: the same between two places already known; meet: whether two neighbours that can't be brought closer touch each other. None where it is broken off.
fn outline<T: Clone>(n: usize, deep: usize, see: impl Fn(f32) -> Option<(T, Pos2)>, half: impl Fn(f32, &Option<(T, Pos2)>, &Option<(T, Pos2)>) -> Option<(T, Pos2)>, meet: impl Fn(&T, &T) -> bool) -> Vec<Option<Pos2>> {
    type Place<T> = (f32, Option<(T, Pos2)>);
    let first: Vec<Place<T>> = (0..n).map(|k| k as f32 / n as f32).map(|t| (t, see(t))).collect(); let mut out: Vec<Option<Pos2>> = vec![]; let mut add = |q: Option<Pos2>| match (out.last(), q) { (Some(None) | None, None) => {} (Some(Some(l)), Some(q)) if l.distance(q) < 1.0 => {} _ => out.push(q) };
    for k in 0..n {
        let end = if k + 1 < n { first[k + 1].clone() } else { (1.0, first[0].1.clone()) }; let mut todo = vec![(first[k].clone(), end, deep)]; add(first[k].1.as_ref().map(|a| a.1));
        while let Some((a, b, left)) = todo.pop() {
            let near = match (&a.1, &b.1) { (None, None) => { add(None); continue; } (Some(x), Some(y)) => x.1.distance(y.1) < 6.0 && meet(&x.0, &y.0), _ => false };
            if near || left == 0 { if !matches!((&a.1, &b.1), (Some(x), Some(y)) if meet(&x.0, &y.0) || x.1.distance(y.1) < 14.0) { add(None); } add(b.1.as_ref().map(|b| b.1)); continue; }
            let t = (a.0 + b.0) / 2.0; let mid = (t, half(t, &a.1, &b.1)); todo.push((mid.clone(), b, left - 1)); todo.push((a, mid, left - 1));
        }
    }
    // begin at a gap, so that no piece is cut where the counting starts
    if let Some(gap) = out.iter().position(|q| q.is_none()) { if out.len() > 1 && out[0].is_some() && out[0] == *out.last().unwrap() { out.pop(); } let gap = gap.min(out.len() - 1); out.rotate_left(gap); } out
}

/// A line that fades out towards the window's edges, so that a large outline doesn't run behind the bars.
fn fading(wide: f32, v: f32, a: f32, room: egui::Rect) -> egui::epaint::PathStroke {
    let free = egui::Rect::from_min_max(room.min + vec2(crate::M, crate::M + crate::TOP), room.max - vec2(crate::M, crate::M + crate::BAR));
    let ink = crate::marker(); egui::epaint::PathStroke::new_uv(wide, move |_, q| { let d = (q.x - free.left()).min(free.right() - q.x).min(q.y - free.top()).min(free.bottom() - q.y); let a = a * (d / 50.0).clamp(0.0, 1.0); if v == INK { ink(a) } else { grey(v, a) } })
}
impl Hold { /// Whether the hand has begun to change something.
    pub fn busy(&self) -> bool { self.moved || self.ending } }
impl App {
    /// Lights can be taken while they are shown, also while Solve still improves a worked-out answer: it stops then. The rough first one has lights too many.
    fn grippable(&self) -> bool { self.over_it.now().lamps && self.changeable() }
    /// The same for the list in the lights menu, which works without seeing the lamps.
    fn changeable(&self) -> bool { self.grab.is_none() && self.ready && (!self.solving || self.half.is_some()) && !self.waiting && self.stroke.is_none() && !self.orbiting && !self.panning && self.half.as_ref().or(self.placed.as_ref()).is_some_and(|p| p.map.len() == 3 * self.room.pos.len()) }
    fn grips(&self) -> Vec<Grip> {
        let eye = self.eye(); let mut out: Vec<Grip> = vec![];
        for (i, l) in self.lights.iter().enumerate() {
            let p = Vec3::from(l.at); let nth = self.lights[..i].iter().filter(|m| m.of == l.of).count(); let lamps: Vec<Vec3> = self.lights.iter().filter(|m| m.of == l.of).map(|m| m.at.into()).collect(); let aim = Vec3::from(l.aim);
            let hit = match l.kind {
                Kind::Spot => self.room.meet(p + aim * 0.02, aim, false), Kind::Line | Kind::Pendant => self.room.meet(p, if l.up > 0 || l.open > 1.0 { Vec3::Z } else { -Vec3::Z }, false),
                // a row has one, in the middle of its wall; a strip where its wall is brightest
                Kind::Wallwasher => (nth == (lamps.len() - 1) / 2).then(|| { let to = vec3(aim.x, aim.y, 0.0).normalize_or(Vec3::Y); let mid = lamps.iter().sum::<Vec3>() / lamps.len() as f32; if l.up == 2 { let far = l.distance.min(0.5 * (self.room.size * to).length()); return self.room.rects.iter().position(|r| r.name == "ceiling").map(|rect| Hit { rect, p: (mid + to * far).with_z(self.room.size.z), n: -Vec3::Z }); }
                    let name = if to.y > 0.5 { "north" } else if to.y < -0.5 { "south" } else if to.x < 0.0 { "west" } else { "east" };
                    self.room.rects.iter().position(|r| r.name == name).map(|rect| Hit { rect, p: (mid + to * l.distance).with_z(if l.length > 0.0 { (mid.z + l.distance * aim.z / aim.truncate().length().max(0.01)).clamp(0.05, self.room.size.z - 0.05) } else { self.room.size.z / 2.0 }), n: -to }) }).flatten(),
            };
            let on = hit.filter(|h| (h.n.dot(eye - h.p) > 0.0 || l.kind == Kind::Wallwasher && self.edge_on(h.n)) && !self.room.hidden(eye, h.p + h.n * 0.01)).and_then(|h| self.project(h.p).map(|q| (h, q)));
            out.push(Grip { of: l.of, nth, kind: l.kind, held: l.held, lamp: if self.room.hidden(eye, p) || self.swallowed(l) { None } else { self.project(p) }, on, lamps, light: l.clone() });
        }
        out
    }
    /// The ring of a pendant or a linear light, on the screen.
    fn hoop(&self, g: &Grip) -> Vec<Option<Pos2>> {
        let Some((c, r)) = Self::circle(g) else { return vec![] }; (0..=72).map(|k| { let (y, x) = (k as f32 / 72.0 * std::f32::consts::TAU).sin_cos(); Some(c + vec2(x, y) * r) }).collect()
    }
    fn circle(g: &Grip) -> Option<(Pos2, f32)> { let open = if g.light.up > 0 { 2.0 - g.light.open } else { g.light.open }; matches!(g.kind, Kind::Pendant | Kind::Line).then_some((g.lamp?, RING[0] + RING[1] * open)) }
    /// The edge of a light in the room, and for rows and lines the two ends that can be pulled.
    fn edge(&self, g: &Grip) -> (Vec<Option<Pos2>>, Vec<Pos2>) {
        // a pendant's sits around its lamp, because it changes the lamp and not what it lights (Axel, 1 January 2027); always the same size on the screen, so that it can be caught from afar too
        if g.kind == Kind::Pendant { return (self.hoop(g), vec![]); }
        let Some((h, _)) = &g.on else { return (vec![], vec![]) }; let l = &g.light; if l.ies.is_some() { return (vec![], vec![]); }      // a real luminaire is as wide as it is
        let eye = self.eye(); let around = |k: usize| (k as f32 / 72.0 * std::f32::consts::TAU).sin_cos();
        let two = |a: Vec3, b: Vec3| { let (a, b) = (self.project(a), self.project(b)); (vec![a, b], [a, b].into_iter().flatten().collect()) };
        match g.kind {
            Kind::Spot => { let (p, d) = (Vec3::from(l.at), Vec3::from(l.aim)); let a = d.any_orthonormal_vector(); let b = d.cross(a); let (s, c) = l.beam.sin_cos();
                // on people and models its rays would land by turns on the body and far behind it: there it is the beam's own circle, as far away as the spot it lights
                if self.room.rects[h.rect].tri { let t = (h.p - p).dot(d); let wide = t * s / c.max(0.1); return ((0..=72).map(|k| { let (y, x) = around(k); self.project(p + d * t + (a * x + b * y) * wide) }).collect(), vec![]); }
                let way = |t: f32| { let (y, x) = (t * std::f32::consts::TAU).sin_cos(); d * c + (a * x + b * y) * s };
                let see = |t: f32| { let e = way(t); self.room.meet(p + e * 0.02, e, false).filter(|h| !self.room.rects[h.rect].tri && h.n.dot(eye - h.p) > 0.0 && !self.room.hidden(eye, h.p + h.n * 0.01)).and_then(|h| self.project(h.p).map(|q| (h, q))) };
                // on the same flat surface there is no need to look again
                let half = |t: f32, a: &Option<(Hit, Pos2)>, b: &Option<(Hit, Pos2)>| match (a, b) { (Some((g, _)), Some((h, _))) if g.rect == h.rect && g.n == h.n => { let e = way(t); let q = p + e * ((g.p - p).dot(g.n) / e.dot(g.n)); self.project(q).map(|on| (Hit { p: q, ..*g }, on)) } _ => see(t) };
                (outline(72, 9, see, half, |a, b| a.p.distance(b.p) < 0.05 && a.n.distance(b.n) > 0.01 || a.rect == b.rect), vec![]) }
            Kind::Pendant => (vec![], vec![]),
            Kind::Line => { let u = Vec3::from(l.aim) * l.length / 2.0; two(h.p - u, h.p + u) }
            Kind::Wallwasher => { let n = g.lamps.len() as f32; let along = vec3(l.aim[0], l.aim[1], 0.0).normalize_or(Vec3::Y).cross(Vec3::Z); let gap = if l.length > 0.0 { l.length } else if n > 1.0 { (g.lamps[1] - g.lamps[0]).length() } else { 1.5 * l.distance }; let u = along * n * gap / 2.0; two(h.p - u, h.p + u) }
        }
    }
    /// The second dot of a wallwasher, where its wall is half as bright as at the first: pulled away from it the light fades out softly, close to it it is a narrow band (Axel, 1 January 2027). At the floor if it would be below.
    fn faded(&self, g: &Grip) -> Option<(Vec3, Pos2)> {
        let (h, c) = g.on.as_ref()?; let l = &g.light; if l.kind != Kind::Wallwasher || l.up == 2 || l.fade <= 0.0 { return None; }
        let p = h.p.with_z((h.p.z + if l.up == 1 { l.fade } else { -l.fade }).clamp(0.05, self.room.size.z - 0.05)); if self.room.hidden(self.eye(), p + h.n * 0.01) { return None; } self.project(p).filter(|q| q.distance(*c) > 6.0).map(|q| (p, q))
    }
    /// A line lamp on the screen, in pieces, so that what hides one end doesn't hide it all.
    fn rod(&self, g: &Grip) -> Vec<Option<Pos2>> {
        let aim = Vec3::from(g.light.aim); let u = if g.kind == Kind::Line { aim } else { aim.with_z(0.0).normalize_or(Vec3::Y).cross(Vec3::Z) } * g.light.length / 2.0; let (p, eye) = (Vec3::from(g.light.at), self.eye()); (0..=12).map(|k| p + u * (k as f32 / 6.0 - 1.0)).map(|q| if self.room.hidden(eye, q) { None } else { self.project(q) }).collect()
    }
    /// The lines of its cone on the screen, where they can be pulled to make the light wider or narrower (Axel, 1 January 2027): in views without perspective that see the cone from the side.
    /// Only as far as one sees them, they fade out.
    fn cone(&self, g: &Grip) -> Option<[[Option<Pos2>; 2]; 2]> {
        let l = &g.light; let d = Vec3::from(l.aim); g.lamp?; if g.kind != Kind::Spot || l.ies.is_some() || l.off || crate::flatness() < 1.0 || d.dot(self.cam.way()).powi(2) > 0.5 || self.prefs.strong.min(self.prefs.long) < 0.05 { return None; }
        Some(self.rays(l).map(|e| [g.lamp, self.project(Vec3::from(l.at) + e * 0.85)]))
    }
    /// The same place as under the pointer, but on the level that a cone's axis and its two lines lie in.
    fn on_cone(&self, l: &Light, at: Pos2) -> Option<Vec3> { let (p, d) = (Vec3::from(l.at), Vec3::from(l.aim)); self.on_plane(at, &Hit { rect: 0, p, n: d.cross(d.cross(self.eye() - p)).normalize_or(Vec3::Y) }) }
    /// What lies under the pointer, and whether it is a line of a cone. The edge only counts for the light that was pointed at or clicked last, the one it is drawn for, so that painting is never in its way.
    fn under(&self, p: Pos2, all: &[Grip]) -> Option<(Grip, Part, bool)> {
        let [pool, lamp, edge] = NEAR[(self.page == Page::Build) as usize]; let edge = if crate::pad::on() { 18.0 } else { edge }; let close = |q: Option<Pos2>, near: f32| q.map(|q| q.distance(p)).filter(|d| *d < near); let mut best: Option<(f32, Grip, Part)> = None;
        for g in all {
            // a line can be taken anywhere along it, not just in its middle
            let there = if g.light.length > 0.0 { Some(beside(p, &self.rod(g))).filter(|d| *d < lamp) } else { close(g.lamp, lamp) };
            let low = g.light.open <= 1.0 && self.stem(&g.light).is_some();      // the dot below a standing lamp is in the way of the lamp itself
            for (d, part) in [(close(g.on.as_ref().map(|o| o.1), pool).filter(|_| !low), Part::Pool), (there, Part::Lamp)] { if let Some(d) = d && best.as_ref().is_none_or(|b| d < b.0) { best = Some((d, g.clone(), part)); } } }
        if let Some(g) = self.near.or(self.picked).and_then(|n| all.iter().find(|g| (g.of, g.nth) == n)) && let Some(d) = close(self.faded(g).map(|f| f.1), pool) && best.as_ref().is_none_or(|b| d < b.0) { best = Some((d, g.clone(), Part::Fade)); }
        if best.is_none() && let Some(g) = self.near.or(self.picked).and_then(|n| all.iter().find(|g| (g.of, g.nth) == n)) {
            let (line, ends) = self.edge(g); let d = if ends.is_empty() { beside(p, &line) } else { ends.iter().map(|e| e.distance(p) - 4.0).fold(f32::MAX, f32::min) }; if d < edge { best = Some((d, g.clone(), Part::Edge)); }
            if g.kind == Kind::Line && let Some((c, r)) = Self::circle(g) { let d = (c.distance(p) - r).abs(); if d < edge && best.as_ref().is_none_or(|b| d < b.0) { best = Some((d, g.clone(), Part::Open)); } }
        }
        let ray = if matches!(best, None | Some((_, _, Part::Edge))) {      // with a tool in the hand only those of the light one is at, or no stroke could begin beside a lamp
            let mine = self.near.or(self.picked); all.iter().filter_map(|g| { let near = mine == Some((g.of, g.nth)); if !near && (self.page != Page::Build || g.lamps.len() > 4) { return None; } let d = self.cone(g)?.iter().map(|r| beside(p, r)).fold(f32::MAX, f32::min); (d < if near { edge } else { 0.6 * edge }).then(|| (d, g.clone())) }).min_by(|a, b| a.0.total_cmp(&b.0))
        } else { None };
        if let Some((d, g)) = ray && best.as_ref().is_none_or(|b| d < b.0) { return Some((g, Part::Edge, true)); }
        best.map(|(_, g, part)| (g, part, false))
    }

    /// Without perspective a surface seen from its side is only a line: ceiling and floor in an elevation, side walls there and in a plan.
    fn edge_on(&self, n: Vec3) -> bool { crate::flatness() >= 1.0 && self.cam.way().dot(n).abs() < 0.1 }
    /// Where the pointer is on the plane through `p`. Where that is only a line it goes along it, as far away as it was.
    fn level_at(&self, at: Pos2, p: Vec3, n: Vec3) -> Option<Vec3> {
        if !self.edge_on(n) { return self.on_plane(at, &Hit { rect: 0, p, n }); } let way = self.cam.way();
        self.on_plane(at, &Hit { rect: 0, p, n: (way - n * way.dot(n)).normalize() }).map(|q| q - n * (q - p).dot(n))
    }
    /// Where the hand is in the room, for the part it holds, and on which surface.
    fn reach(&self, h: &Hold, at: Pos2, lift: bool) -> Option<(Vec3, String)> {
        if h.ray { return self.on_cone(&h.grip.light, at).map(|p| (p, h.was.clone())); }
        let at = at + h.foot; let g = &h.grip; let (hit, _) = g.on.as_ref().map_or((None, 0), |o| (Some(&o.0), 0)); let same = |p: Vec3| (p, h.was.clone()); let s = self.room.size; let inside = |p: Vec3| p.clamp(vec3(-1.0, -1.0, 0.0), s + vec3(1.0, 1.0, 0.0));
        let flat = |p: Vec3, n: Vec3| self.level_at(at, p, n).map(|p| same(inside(p))); let lamp = Vec3::from(g.light.at);
        match (h.part, g.kind) {
            (Part::Fade, _) => self.level_at(at, hit?.p, hit?.n).map(|p| same(p.with_z(p.z.clamp(-s.z, 2.0 * s.z)))),      // also past the floor: then the whole wall is nearly even
            (Part::Lamp, Kind::Line | Kind::Pendant) if !lift && self.edge_on(Vec3::Z) => {              // seen from the side it goes where the hand goes, also up and down (Axel, 1 January 2027); a hand that only wavers a little keeps the height
                let q = self.on_plane(at, &Hit { rect: 0, p: h.start, n: self.cam.way() })?; let level = (at.y - self.project(h.start)?.y).abs() < 7.0; Some(same(inside(if level { q.with_z(h.start.z) } else { q }))) }
            (Part::Lamp, Kind::Line | Kind::Pendant) if g.light.up == 0 && !lift => {              // anywhere in the room, as high as it hangs: as if one pulled its foot on the floor, because it often hangs at the height of the eye
                let foot = h.start.with_z(0.0); let q = self.project(foot)? + (at - h.foot - h.from); let to = self.level_at(q, foot, Vec3::Z)?; Some(same(inside((h.start + to - foot).with_z(h.last.0.z)))) }
            (Part::Lamp, Kind::Line | Kind::Pendant) if lift => {              // with Option up and down: the point above that is nearest to the line of sight
                let lamp = h.last.0;
                let (eye, d) = self.sight(at); let (w, b) = (lamp - eye, d.z); let f = 1.0 - b * b; (f > 1e-3).then(|| same(lamp + Vec3::Z * ((b * w.dot(d) - w.z) / f).clamp(-s.z, s.z))) }
            (Part::Lamp, Kind::Wallwasher) if g.light.up == 2 => flat(lamp, vec3(g.light.aim[0], g.light.aim[1], 0.0).normalize_or(Vec3::Y)),      // on its wall
            (Part::Lamp, _) => flat(lamp, Vec3::Z),
            (Part::Pool, Kind::Wallwasher) if g.light.up == 2 => flat(hit?.p, Vec3::Z),
            (Part::Edge, Kind::Pendant) | (Part::Open, _) => Some(same(hit.map_or(lamp, |h| h.p) + Vec3::X * ((at.distance(self.project(lamp)?) - RING[0]) / RING[1] * 0.8 + 3.0))),      // the engine opens it by one for 0.8 m; 3 m further out, so that it can also be pulled further in than where the ring was caught, or it never got back to shining only down
            (_, Kind::Line | Kind::Pendant) => flat(hit?.p, Vec3::Z),
            (part, kind) => {
                if let Some(h) = hit.filter(|h| (kind == Kind::Wallwasher || h.n.z.abs() > 0.9) && self.edge_on(h.n)) { return flat(h.p, h.n); }      // what lands on the floor stays there, or it would jump to the wall behind
                let (eye, d) = self.sight(at); let met = self.room.meet(eye, d, false).map(|m| (m.p, self.room.rects[m.rect].name.clone()));
                if kind == Kind::Spot { let never = if g.light.up > 0 { "floor" } else { "ceiling" }; return met.filter(|m| m.1 != never); }
                match met { Some(m) if part == Part::Pool && SIDES.contains(&&m.1[..]) => Some(m), _ => flat(hit?.p, hit?.n) }
            }
        }
    }

    /// The hand on a light. True while it is there, so nothing gets painted.
    pub fn light_hand(&mut self, ui: &egui::Ui, canvas: &egui::Response, may: bool) -> bool {
        let (at, down, esc, twice) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.key_pressed(Key::Escape), i.pointer.button_double_clicked(PointerButton::Primary)));
        if let Some(mut h) = self.hold.take() {
            ui.ctx().request_repaint(); let Some(at) = at else { self.hold = Some(h); return true };
            if h.ending { self.hold = Some(h); return true; }          // waits a moment for the finished light
            if h.part == Part::Dim { if !down { h.ending = true; self.engine.solve((format!("{{\"id\":{},\"floats\":0,\"to\":[{},0,0],\"on\":\"\",\"end\":true}}\n", self.job, h.last.0.x), vec![])); } self.hold = Some(h); return true; }
            if esc { if h.moved { self.step_back(false); self.redo.pop(); } return true; }
            if !h.moved && at.distance(h.from) > 3.0 { if let Some(g) = self.picked.and_then(|n| self.grips().into_iter().find(|g| (g.of, g.nth) == n)) { h.grip = g; } h.moved = true; self.tuning = false; self.take_light(&h, None); }      // Solve may have gone on since the press
            if !h.moved { if down { self.hold = Some(h); return true; } self.tuning = !twice && !h.again; if twice && h.grip.held { self.remember(); if let Some(p) = &mut self.placed { let_go(p, h.grip.of); self.lights = p.lights.clone(); } } return true; }
            let to = self.reach(&h, at, ui.input(|i| i.modifiers.alt)); let new = to.as_ref().is_some_and(|t| *t != h.last); if let Some(t) = to { h.last = t; }
            if new || !down { let p = h.last.0; self.engine.solve((format!("{{\"id\":{},\"floats\":0,\"to\":{:?},\"on\":{:?},\"end\":{}}}\n", self.job, p.to_array(), h.last.1, !down), vec![])); }
            h.ending = !down; self.hold = Some(h); return true;
        }
        self.over = None; if !self.grippable() { self.near = None; return false; }
        // Backspace removes the light under the pointer, at its lamp or where its light lands, or else the one clicked last
        if !down && ui.input(|i| i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete)) && let Some(n) = self.near.or(self.picked) && self.remove_light(n) { return true; }
        let Some(p) = (if canvas.drag_started_by(PointerButton::Primary) { ui.input(|i| i.pointer.press_origin()) } else if down { None } else { canvas.hover_pos() }) else { if !down { self.near = None; } return false };
        let all = self.grips(); let found = self.under(p, &all).filter(|_| may);
        if let Some((g, part, _)) = &found { self.near = Some((g.of, g.nth)); self.over = Some(*part); }
        else if let Some(g) = self.near.and_then(|n| all.iter().find(|g| (g.of, g.nth) == n)) {      // the edge stays in sight until the pointer has left it
            let (line, _) = self.edge(g); let mid = if g.kind == Kind::Pendant { g.lamp } else { g.on.as_ref().map(|o| o.1) };
            let along = self.cone(g).is_some_and(|c| inside(p, [c[0][0], c[0][1], c[1][1]]) || c.iter().any(|r| beside(p, r) < 24.0)) || self.faded(g).is_some_and(|f| beside(p, &[mid, Some(f.1)]) < 24.0) || Self::circle(g).is_some_and(|(c, r)| c.distance(p) < r + 24.0);      // and on the way down from its lamp
            if !along && mid.is_none_or(|m| m.distance(p) > line.iter().flatten().map(|q| q.distance(m)).fold(0.0, f32::max) + 24.0) { self.near = None; } }
        if !canvas.drag_started_by(PointerButton::Primary) { return false; }
        let Some((g, part, ray)) = found else { self.near = None; self.picked = None; return std::mem::take(&mut self.tuning) };      // a press beside the open panel only closes it
        let again = self.tuning && self.picked == Some((g.of, g.nth)); self.picked = Some((g.of, g.nth));
        let pool = g.on.as_ref().map(|o| (o.0.p, self.room.rects[o.0.rect].name.clone())); let (mid, start, was) = match part {
            Part::Lamp => (g.lamp.or(Some(p)), Vec3::from(g.light.at), "ceiling".to_string()), Part::Pool => { let q = pool.unwrap(); (g.on.as_ref().map(|o| o.1), q.0, q.1) } Part::Fade => { let f = self.faded(&g).unwrap(); (Some(f.1), f.0, pool.unwrap().1) } _ => (None, Vec3::ZERO, pool.map_or("ceiling".to_string(), |q| q.1)) };
        let mut h = Hold { part, foot: mid.map_or(vec2(0.0, 0.0), |m| m - p), from: p, start, last: (start, was.clone()), was, moved: false, ending: false, again, ray, grip: g };
        if matches!(part, Part::Edge | Part::Open) { let Some(t) = self.reach(&h, p, false) else { return false }; h.start = t.0; h.last = t; }
        self.hold = Some(h); true
    }
    /// Whether the hand is dragging a light, its edge or its lamp.
    pub fn moving_light(&self) -> bool { self.hold.as_ref().is_some_and(|h| h.moved && h.part != Part::Dim && h.last.0 != h.start) }
    /// Takes a light out, with the paint that only it had lit. False if it can't be taken just now.
    pub fn remove_light(&mut self, n: (usize, usize)) -> bool {
        if !self.grippable() { return false; } let Some(g) = self.grips().into_iter().find(|g| (g.of, g.nth) == n) else { return false };
        let h = Hold { part: Part::Lamp, foot: vec2(0.0, 0.0), from: Pos2::ZERO, start: g.light.at.into(), last: (g.light.at.into(), String::new()), was: "ceiling".into(), moved: true, ending: true, again: false, ray: false, grip: g };
        self.take_light(&h, Some(("remove", serde_json::Value::Null))); (self.near, self.over, self.picked) = (None, None, None); self.hold = Some(h); true
    }
    /// Changes the light that was clicked, see lamp.rs. One undo.
    pub fn set_light(&mut self, set: serde_json::Value) { self.change_light("set", set); }
    fn change_light(&mut self, how: &str, set: serde_json::Value) {
        if !self.grippable() { return; } let Some(g) = self.picked.and_then(|n| self.grips().into_iter().find(|g| (g.of, g.nth) == n)) else { return }; let at = Vec3::from(g.light.at);
        let h = Hold { part: Part::Lamp, foot: vec2(0.0, 0.0), from: Pos2::ZERO, start: at, last: (at, String::new()), was: "ceiling".into(), moved: true, ending: true, again: false, ray: false, grip: g }; self.take_light(&h, Some((how, set))); self.fade = -FADE; self.hold = Some(h);
    }
    /// The dimmer of the clicked light, 1 is as bright as it was found. Follows the hand; the hand lifting ends it.
    pub fn dim_light(&mut self, to: f32) {
        if self.hold.is_none() { if !self.grippable() { return; } let Some(g) = self.picked.and_then(|n| self.grips().into_iter().find(|g| (g.of, g.nth) == n)) else { return };
            let h = Hold { part: Part::Dim, foot: vec2(0.0, 0.0), from: Pos2::ZERO, start: Vec3::ZERO, last: (Vec3::NEG_X, String::new()), was: "ceiling".into(), moved: true, ending: false, again: false, ray: false, grip: g }; self.take_light(&h, None); self.hold = Some(h); }
        let Some(h) = self.hold.as_mut().filter(|h| h.part == Part::Dim && !h.ending && h.last.0.x != to) else { return }; h.last.0.x = to;
        self.engine.solve((format!("{{\"id\":{},\"floats\":0,\"to\":[{to},0,0],\"on\":\"\",\"end\":false}}\n", self.job), vec![]));
    }
    /// Another kind of light in the place of the clicked one, for the same paint. One undo.
    pub fn turn_light(&mut self, kind: usize) { self.turning = kind; self.misfit = false; self.change_light("turn", serde_json::json!(kind)); }
    /// The same lamps among new lights: the pointer and the open panel stay with them while Solve goes on.
    pub fn follow(&mut self, new: &[Light]) {
        let same = |n: (usize, usize)| { let was = self.lights.iter().filter(|l| l.of == n.0).nth(n.1)?; let far = |l: &Light| Vec3::from(l.at).distance(Vec3::from(was.at));
            let (i, l) = new.iter().enumerate().filter(|(_, l)| l.kind == was.kind && l.up == was.up).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).filter(|(_, l)| far(l) < 1.0)?; Some((l.of, new[..i].iter().filter(|m| m.of == l.of).count())) };
        (self.near, self.picked) = (self.near.and_then(same), self.picked.and_then(same));
    }
    /// Where a light is on the screen: its lamp, or else the place it lights; and the right end of both.
    pub fn where_is(&self, n: (usize, usize)) -> Option<(Pos2, f32)> { let g = self.grips().into_iter().find(|g| (g.of, g.nth) == n)?; let on = g.on.map(|o| o.1); let p = g.lamp.or(on)?; Some((p, p.x.max(on.map_or(p.x, |q| q.x)))) }
    /// Tells the engine what the hand holds. One undo for the whole movement.
    fn take_light(&mut self, h: &Hold, act: Option<(&str, serde_json::Value)>) {
        if std::mem::take(&mut self.solving) && let Some(p) = self.half.take() { self.cut = Some(self.placed.replace(p)); }      // Solve goes on with the rest when the hand lifts
        self.pool.clear(); self.fade = 0.0; self.remember(); self.job += 1; self.stage.clear(); let Some(p) = &self.placed else { return }; let n = p.lights.iter().map(|l| l.of + 1).max().unwrap_or(0); let strong: Vec<f32> = (0..n).map(|i| p.lights.iter().find(|l| l.of == i).map_or(0.0, |l| l.strength)).collect();
        let fresh: Vec<usize> = self.cut.as_ref().map_or(vec![], |old| (0..n).filter(|i| !p.lights.iter().any(|l| l.of == *i && (l.held || stood(old, l)))).collect());      // still being worked out
        let g = &h.grip; let pool = g.on.as_ref().map_or_else(|| self.room.meet(Vec3::from(g.light.at) + Vec3::from(g.light.aim) * 0.02, g.light.aim.into(), false).map_or(g.light.at.into(), |h| h.p), |o| o.0.p); let (part, set) = act.unwrap_or((match h.part { Part::Pool => "pool", Part::Edge => "edge", Part::Lamp => "lamp", Part::Dim => "dim", Part::Fade => "fade", Part::Open => "open" }, serde_json::Value::Null));
        let act_kind = (part == "turn").then_some(self.turning); let mut data = self.painting.light.clone(); data.extend_from_slice(&self.painting.decided);
        self.engine.solve((format!("{{\"id\":{},\"floats\":{},\"rules\":{},\"palette\":{},\"shelf\":{},\"day\":{:?},\"grab\":{{\"set\":{set},\"of\":{},\"nth\":{},\"part\":{part:?},\"was\":{:?},\"from\":{:?},\"pool\":{:?},\"fresh\":{fresh:?}}},\"plan\":{},\"strengths\":{strong:?}}}\n", self.job, data.len(), self.rules_text(act_kind), self.palette(), self.on_shelf(), self.spec.days(), g.of, g.nth, h.was, h.start.to_array(), pool.to_array(), p.plan), data));
        self.near = Some((0, g.nth)); self.picked = self.near;
    }
    /// The engine's answer to a step of the hand: the light, and the painting that goes along with it.
    pub fn moved_light(&mut self, stage: String, lights: Vec<Light>, words: String, plan: String, mut all: Vec<f32>, fits: bool) {
        let n = self.room.pos.len(); if all.len() != 6 * n || self.hold.as_ref().is_none_or(|h| !h.moved) { return; }
        if !fits { self.misfit = true; self.applied = (vec![], -1.0); if self.cut.is_none() { self.undo.pop(); self.hold = None; self.stage = stage; return; } }      // no such light does the job: everything stays
        self.pool = all.split_off(5 * n); let decided = all.split_off(4 * n); let light = all.split_off(3 * n); let map = Arc::new(all); self.painting = Painting { light, decided }; let base = Arc::new(self.painting.clone()); (self.asked, self.based) = (base.clone(), base.clone());
        self.fade = self.fade.abs(); self.lights = lights; self.words = words; self.answer = Some(map.clone()); self.dirty = true; if let Some((_, k)) = &mut self.near { *k = (*k).min(self.lights.iter().filter(|l| l.of == 0).count().max(1) - 1); self.picked = self.near; }
        if stage == "final" { if self.lights.is_empty() { self.daylight = Some(map.clone()); } self.placed = (!self.lights.is_empty()).then(|| Placed { plan, lights: self.lights.clone(), words: self.words.clone(), map, base }); self.hold = None; self.stage = stage;
            if let Some(old) = self.cut.take() {                 // taken while Solve was at work: the light in the hand and those from before stay, the rest is looked for again
                let blank = Painting::new(&self.room); self.placed = self.placed.take().and_then(|p| keep_only(&p, blank, |i, _| p.lights.iter().any(|l| l.of == i && (l.held || stood(&old, l))))).map(|p| Placed { base: old.as_ref().map_or(p.base.clone(), |o| o.base.clone()), ..p }); let near = self.near; self.solve(false); self.near = near;
            }
        }
    }

    /// Small dots where the lights land; around the one pointed at its edge, and what the hand is changing.
    /// How clearly the cones and dots of one light show: a run or grid of many lamps would be a thicket, so its own come only when one points at it.
    pub fn marked(&self, ui: &egui::Ui, l: &Light, many: usize) -> f32 {
        if l.kind != Kind::Spot || many <= 3 { return 1.0; } let on = self.near.or(self.picked).is_some_and(|n| n.0 == l.of); if self.still { on as u8 as f32 } else { ui.ctx().animate_bool_with_time(egui::Id::unique(("marks", l.of)), on, 0.15) }
    }
    /// The lux where a light lands, and where that is: at its dot, for a row of real wallwashers at the brightest height above or below it, because its dot sits in the middle.
    fn lands(&self, g: &Grip) -> Option<(f32, Pos2)> {
        let (h, c) = g.on.as_ref()?; if g.kind != Kind::Wallwasher || g.light.up == 2 || g.light.length > 0.0 { return Some((self.lux_at(h), *c)); }
        let top = self.room.size.z; (0..24).map(|i| { let mut q = h.clone(); q.p.z = top * (i as f32 + 0.5) / 24.0; (self.lux_at(&q), q.p) }).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(e, p)| (e, self.project(p).unwrap_or(*c)))
    }
    pub fn grip_marks(&mut self, ui: &egui::Ui) {
        if !(self.changeable() && self.to_lamps > 0.02) && self.hold.is_none() { return; } let all = self.grips(); let quiet = self.to_lamps * (1.0 - self.calm); let p = ui.painter();
        // the edge is quiet until the hand is on it, then as strong as the lines of the cone, with a short fade (Axel, 1 January 2027)
        let held = matches!(self.hold.as_ref().map(|h| h.part).or(self.over), Some(Part::Edge | Part::Open)); let lit = ui.ctx().animate_bool_with_time(egui::Id::unique("edge"), held, 0.15); let lit = lit * lit * (3.0 - 2.0 * lit);
        for g in &all {
            crate::marks_of(Some(&g.light)); let near = self.near.or(self.picked) == Some((g.of, g.nth)); let a = if near { 1.0 } else { 0.7 * quiet * self.marked(ui, &g.light, g.lamps.len()) };
            let edged = !g.light.by.is_some_and(|b| b[0] > 1 && b[1] > 1) || self.over == Some(Part::Edge) || self.hold.as_ref().is_some_and(|h| h.part == Part::Edge);      // one pool of a grid runs out of the window in loose arcs: only while its edge is meant
            if near && !edged && let Some(c) = g.lamp { p.circle_stroke(c, 11.0, Stroke::new(1.5, crate::mark( 0.9))); }
            if near && !edged && self.script.is_some() && let Some(e) = self.edge(g).0.iter().flatten().max_by(|a, b| a.x.total_cmp(&b.x)) { self.spots.push(("Edge", *e)); }
            if near && edged {
                let (line, ends) = self.edge(g); let rest = (0.5 * crate::BEAM * self.prefs.strong).clamp(0.15, 1.0); let ink = (rest * (1.0 + lit)).min(1.0);      // a little thicker than the lines of the cone and at rest half as strong (Axel, 31 December 2026), but never gone: one has to see what one drags
                let mut part: Vec<Pos2> = vec![]; let room = self.area; let draw = |part: &mut Vec<Pos2>| { let l = std::mem::take(part); if l.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() > 24.0 || !ends.is_empty() && l.len() > 1 { p.add(Shape::line(l.clone(), fading(3.5, 0.0, 0.64 * rest, room))); p.add(Shape::line(l, fading(1.5, INK, ink, room))); } };
                // scraps are not drawn
                for q in &line { match q { Some(q) => part.push(*q), None => draw(&mut part) } } draw(&mut part);
                if let Some((c, (_, f))) = g.on.as_ref().map(|o| o.1).zip(self.faded(g)) { p.add(Shape::line(vec![c, f], fading(1.5, INK, ink, room))); p.circle_filled(f, 5.0, grey(0.0, 0.35)); p.circle_filled(f, 3.5, crate::mark(1.0)); }
                if g.kind == Kind::Line { let ring: Vec<Pos2> = self.hoop(g).into_iter().flatten().collect(); p.add(Shape::line(ring.clone(), fading(3.5, 0.0, 0.64 * rest, room))); p.add(Shape::line(ring, fading(1.5, INK, ink, room))); }
                for e in &ends { p.circle_filled(*e, 6.0, grey(0.0, 0.35)); p.circle_filled(*e, 4.5, crate::mark( 1.0)); }
                if let Some(c) = g.lamp { p.circle_stroke(c, 11.0, Stroke::new(1.5, crate::mark( 0.9))); }
                if self.script.is_some() { let e = ends.last().copied().or_else(|| line.iter().flatten().max_by(|a, b| a.x.total_cmp(&b.x)).copied()); if let Some(e) = e { self.spots.push(("Edge", e)); } }
            }
            if self.tuning && self.picked == Some((g.of, g.nth)) && let Some((e, c)) = self.lands(g) { note(p, c + vec2(0.0, 24.0), egui::Align2::CENTER_CENTER, &crate::lux(e), "", self.area, 1.0); }      // what the dimmer does, where it lands (Axel)
            if a > 0.02 && (g.light.open > 1.0 || self.stem(&g.light).is_none()) && let Some((_, c)) = &g.on { let r = if near { 4.5 } else { 2.5 }; p.circle_filled(*c, r + 1.5, grey(0.0, 0.35 * a)); p.circle_filled(*c, r, crate::mark( a)); if g.held { p.circle_stroke(*c, r + 3.5, Stroke::new(1.2, crate::mark( a))); } }
            if self.script.is_some() { let (pool, lamp) = [("Pool", "Lamp"), ("Pool 2", "Lamp 2"), ("Pool 3", "Lamp 3")][g.of.min(2)]; if let Some((_, c)) = &g.on { if self.area.shrink(60.0).contains(*c) && (g.of > 0 || !self.script.as_ref().is_some_and(|s| s.film.is_some()) || c.y > self.area.top() + 0.60 * self.area.height()) { self.spots.push((pool, *c)); } } if let Some(c) = g.lamp { self.spots.push((lamp, c)); } }
        }
        crate::marks_of(None); if self.tuning { return; } let part = self.hold.as_ref().map(|h| h.part).or(self.over); let Some(part) = part else { return }; let Some(q) = ui.input(|i| i.pointer.latest_pos()) else { return }; let Some(g) = all.iter().find(|g| self.near == Some((g.of, g.nth))) else { return };
        let ray = self.hold.as_ref().map_or_else(|| part == Part::Edge && beside(q, &self.edge(g).0) > 20.0, |h| h.ray);
        let out = if ray { g.lamp.zip(g.on.as_ref()).map_or(vec2(1.0, 0.0), |(l, o)| (o.1 - l).rot90()) } else { if g.kind == Kind::Pendant || part == Part::Open { g.lamp } else { g.on.as_ref().map(|o| o.1) }.map_or(vec2(1.0, 0.0), |o| q - o) }; let icon = if part == Part::Fade { egui::CursorIcon::ResizeVertical } else if matches!(part, Part::Edge | Part::Open) { if out.x.abs() > 2.0 * out.y.abs() { egui::CursorIcon::ResizeHorizontal } else if out.y.abs() > 2.0 * out.x.abs() { egui::CursorIcon::ResizeVertical } else if out.x * out.y > 0.0 { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw } }
            else if self.hold.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }; ui.ctx().set_cursor_icon(icon);
        let l = &g.light; let says = match (part, g.kind) { (Part::Fade, _) => "Half as bright here".into(), (Part::Edge, Kind::Spot) if l.ies.is_none() => format!("{:.0}\u{b0}", 2.0 * l.beam.to_degrees()), (Part::Edge, Kind::Line | Kind::Wallwasher) if l.length > 0.0 => format!("{:.1} m", l.length), (Part::Edge, Kind::Pendant) | (Part::Open, _) => goes(if l.up > 0 { 2.0 - l.open } else { l.open }), (Part::Edge, Kind::Wallwasher) => if g.lamps.len() == 1 { "1 lamp".into() } else { format!("{} lamps", g.lamps.len()) },
            (Part::Lamp, Kind::Line | Kind::Pendant) if l.up == 0 => format!("{:.1} m high", l.at[2]), _ => l.ies.as_ref().map_or(String::new(), |n| format!("{n}, {:.0} %", 100.0 * l.level.unwrap_or(0.0))) };
        let says = match (part, self.lands(g)) { (Part::Pool, Some((e, _))) if says.is_empty() => crate::lux(e), (Part::Pool, Some((e, _))) => format!("{}, {says}", crate::lux(e)), _ => says };
        // resting on a lamp tells what it is, in place of how to use it, which one has read often enough (Axel, 1 January 2027); the rest stands in its panel, a click away
        if part == Part::Lamp && self.hold.is_none() { card(p, q + vec2(18.0, 26.0), &l.ies.clone().unwrap_or_else(|| crate::lights::name(crate::lights::kind(l), g.lamps.len())), &values(l, g.lamps.len()), self.area); return; }
        let high = part == Part::Lamp && matches!(g.kind, Kind::Line | Kind::Pendant) && !crate::pad::on() && !self.edge_on(Vec3::Z);
        let more = if self.script.as_ref().is_some_and(|s| s.barless) { "" } else { match (part, self.hold.is_some()) { (Part::Fade, false) => "Drag for a softer or sharper fade", (Part::Lamp, true) if high => if system::mac() { "Option for height" } else { "Alt for height" }, (Part::Pool, false) if g.held => "Double-click to unlock", _ => "" } }; if says.is_empty() && more.is_empty() { return; }
        // beside the pool, never on it; next to the pointer only if the pool runs out of the picture
        let side = if matches!(part, Part::Lamp | Part::Fade | Part::Open) || ray || part == Part::Edge && g.kind == Kind::Pendant { None } else { g.on.as_ref().map(|o| egui::pos2(self.edge(g).0.iter().flatten().fold(o.1.x, |m, q| m.max(q.x)) + 14.0, o.1.y)) }.filter(|s| s.x < self.area.right() - 280.0 && s.x > q.x);
        note(p, side.unwrap_or(q + vec2(18.0, 26.0)), egui::Align2::LEFT_CENTER, &says, more, self.area, 1.0);
    }
}

/// Where the light of a pendant or a line goes, from only down over all around to only up, in words.
fn goes(open: f32) -> String { match open { o if o < 0.02 => "Down".into(), o if o > 1.98 => "Up".into(), o if (o - 1.0).abs() < 0.02 => "All around".into(), o => format!("{:.0} % up", 50.0 * o) } }
/// Two lines beside the pointer: what it is (later the short text of a product), and its numbers (Axel, 1 January 2027).
fn card(p: &egui::Painter, at: Pos2, name: &str, more: &str, within: egui::Rect) {
    let (g, h) = (p.layout_no_wrap(name.into(), crate::medium(), grey(INK, 1.0)), p.layout_no_wrap(more.into(), crate::text(), grey(crate::MUTED, 1.0))); let size = vec2(g.size().x.max(h.size().x), g.size().y + 3.0 + h.size().y);
    let room = within.shrink(12.0); let at = egui::pos2(at.x.min(room.right() - size.x).max(room.left()), (at.y - g.size().y / 2.0).min(room.bottom() - size.y).max(room.top())); let r = egui::Rect::from_min_size(at, size);
    p.add(egui::Shadow { offset: [0, 0], blur: 26, spread: 2, color: egui::Color32::from_black_alpha(150) }.as_shape(r, 8.0)); let below = at + vec2(0.0, g.size().y + 3.0); p.galley(at, g, egui::Color32::WHITE); p.galley(below, h, egui::Color32::WHITE);
}
/// A lamp in a few numbers, as one looks for it in a catalogue. With a beam the candela in its middle and its angle, they say how strong it is there; without one the lumens. Then how high it hangs or how far from its wall it is.
fn values(l: &Light, many: usize) -> String {
    let mut all: Vec<String> = vec![]; let each = if many > 1 { " each" } else { "" }; let beam = l.kind == Kind::Spot && l.ies.is_none();
    if l.off { all.push("Off".into()); } else if beam { all.push(format!("{} cd{each}", crate::lamp::rounded(1000.0 * l.strength))); } else if let Some(v) = l.lumens { all.push(format!("{} lm{each}", crate::lamp::rounded(v))); }      // at strength 1 the middle of a beam has 1000 cd (`spot` in lamps.rs)
    if beam { all.push(format!("{:.0}\u{b0}", 2.0 * l.beam.to_degrees())); } if l.kind == Kind::Line && l.length > 0.0 { all.push(format!("{:.1} m long", l.length)); }
    if l.up == 0 { all.push(if l.kind == Kind::Wallwasher && l.distance > 0.0 { format!("{:.2} m from the wall", l.distance) } else { format!("{:.1} m high", l.at[2]) }); } all.join("   ")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn placed() -> Placed { let l = |of, held| Light { of, held, ..Default::default() }; let blank = Painting { light: vec![], decided: vec![] }; Placed { plan: "[[\"Spot\",[1,2],0.48,\"floor\"],[\"Held\",2.5,[\"Row\",[1,2,3],\"north\",2]]]".into(), lights: vec![l(0, false), l(1, true), l(1, true)], words: String::new(), map: Arc::new(vec![]), base: Arc::new(blank) } }
    #[test]
    fn held_lights_survive_and_can_be_let_go() {
        let mut p = placed(); let blank = || Painting { light: vec![], decided: vec![] }; let q = held_only(&p, blank()).unwrap(); assert_eq!(q.plan, "[[\"Held\",2.5,[\"Row\",[1,2,3],\"north\",2]]]"); assert!(q.lights.len() == 2 && q.lights.iter().all(|l| l.of == 0 && l.held));
        assert!(let_go(&mut p, 0).is_none()); let_go(&mut p, 1).unwrap(); assert!(p.plan.ends_with("[\"Row\",[1,2,3],\"north\",2]]") && p.lights.iter().all(|l| !l.held)); assert!(held_only(&p, blank()).is_none());
    }
    #[test]
    fn the_pointer_lies_in_the_cone_or_beside_it() {
        let t = [Some(egui::pos2(100.0, 0.0)), Some(egui::pos2(50.0, 100.0)), Some(egui::pos2(150.0, 100.0))]; let back = [t[0], t[2], t[1]];
        for t in [t, back] { assert!(inside(egui::pos2(100.0, 50.0), t) && !inside(egui::pos2(60.0, 50.0), t) && !inside(egui::pos2(100.0, 120.0), t)); } assert!(!inside(egui::pos2(100.0, 50.0), [t[0], None, t[2]]));
    }
    #[test]
    fn an_outline_runs_to_its_corners() {
        // a circle on the screen, half of it on one surface and half on another that it touches; a part from 0.6 to 0.7 is hidden
        let see = |t: f32| (!(0.6..0.7).contains(&t)).then(|| { let (y, x) = (t * std::f32::consts::TAU).sin_cos(); ((t < 0.5) as u8, egui::pos2(100.0 * x, 100.0 * y)) }); let all = outline(12, 9, see, |t, _, _| see(t), |_, _| true);
        assert_eq!(all.iter().filter(|q| q.is_none()).count(), 1); assert!(all[0].is_none()); let line: Vec<Pos2> = all.iter().flatten().copied().collect(); assert!(line.windows(2).all(|w| (0.9..6.1).contains(&w[0].distance(w[1]))));
        let at = |t: f32| { let (y, x) = (t * std::f32::consts::TAU).sin_cos(); egui::pos2(100.0 * x, 100.0 * y) }; assert!(line[0].distance(at(0.7)) < 1.5 && line.last().unwrap().distance(at(0.6)) < 1.5);
        let whole = outline(12, 9, |t| Some(((), at(t))), |t, _, _| Some(((), at(t))), |_, _| true); assert!(whole.iter().all(|q| q.is_some()) && whole[0].unwrap().distance(whole.last().unwrap().unwrap()) < 1.5);
    }
    #[test]
    fn a_lamp_says_its_values() {
        let l = Light { kind: Kind::Spot, at: [1.0, 2.0, 2.9], beam: 0.2094, strength: 2.4, lumens: Some(1240.0), ..Default::default() }; assert_eq!(values(&l, 4), "2,400 cd each   24\u{b0}   2.9 m high"); assert_eq!(values(&Light { off: true, ..l.clone() }, 1), "Off   24\u{b0}   2.9 m high");
        assert_eq!(values(&Light { kind: Kind::Wallwasher, distance: 0.9, ..l }, 1), "1,200 lm   0.90 m from the wall");
    }
    #[test]
    fn distance_to_a_broken_line() { let q = |x, y| Some(egui::pos2(x, y)); assert_eq!(beside(egui::pos2(5.0, 3.0), &[q(0.0, 0.0), q(10.0, 0.0), None, q(5.0, 3.0)]), 3.0); }
}
