//! Build: putting simple things into the room by hand. Whatever is carried lies on the surface under the pointer, can't
//! leave the room, and takes along what stands on it. No numbers to type, no axes, no modes.
use eframe::egui::{self, Color32, Key, PointerButton, Pos2, Sense, Shape as Ink, Stroke, pos2, vec2};
use glam::{DVec3, Vec3, dvec3};
use crate::{model::{self, Loaded}, App, INK, MUTED, engine::Light, grey, icon, medium, note, room::{Finish, PANE, PLAIN, Room, Shape, Spec, Thing, WHITE, people}};

const SNAP: f64 = 0.12;                                          // this near to a wall or a middle, things click into place
/// To the nearest step of the settings in metres; 0 is off, then to the centimetre.
fn step(x: f64, snap: f64) -> f64 { let k = if snap > 0.0 { 1.0 / snap } else { 100.0 }; (x * k).round() / k }
/// A pull on one side of a box: along its width, its depth, or its height.
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Side { Width(f64), Depth(f64), Top }
pub enum Grab {
    /// Carried. `foot`: from the pointer to the middle of its foot, on the screen. `free`: hangs on the pointer until the next click.
    Carry { id: u32, before: Spec, rest: Room, foot: egui::Vec2, free: bool, from: Pos2, moved: bool },
    Turn { id: u32, before: Spec }, Pull { id: u32, before: Spec, side: Side },
    /// A wall or the ceiling, numbered as in `Spec::colours`.
    /// Taken anywhere, at `p`. `up`: metres for each point the pointer goes up, for a wall that moves straight away from the eye.
    Wall { k: usize, before: Spec, p: DVec3, up: Option<f64>, from: Pos2, moved: bool },
}

/// The brightest a window gets, in lumens per square metre: a bright, hazy day. At first it is a quarter of that, a dull one, so that painted light still shows beside it.
const DAYS: f64 = 5_000.0;
/// Windows wait for a later version (Axel, 29 December 2026): they work, but are only offered with LUXPAINT_DAYLIGHT set, for session 19 of the self-test.
static DAYLIGHT: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("LUXPAINT_DAYLIGHT").is_some());
/// What the bar offers: the thing behind each name (standing at 0, 0).
pub fn kit(name: &str) -> Thing {
    let t = |shape, w, d, h, z| Thing { id: 0, shape, z, w, d, h, ..PLAIN };
    match name { "Box" => t(Shape::Box, 1.0, 1.0, 1.0, 0.0), "Painting" => t(Shape::Painting, 1.0, 0.05, 1.0, 1.1), "Window" => Thing { rgb: PANE, day: DAYS / 4.0, ..t(Shape::Window, 1.6, 0.05, 1.5, 0.9) }, "Ball" => t(Shape::Ball, 0.8, 0.8, 0.8, 0.0), _ => t(Shape::Person, 0.6, 0.4, 1.8, 0.0) }
}

/// The colours to choose from: how much red, green and blue each sends back.
fn colours(look: Finish) -> &'static [(&'static str, [f64; 3])] {
    if look == Finish::Metal { return &[("Aluminium", [0.80, 0.80, 0.80]), ("Steel", [0.45, 0.45, 0.46]), ("Black metal", [0.08, 0.08, 0.08]), ("Brass", [0.72, 0.54, 0.24]), ("Copper", [0.72, 0.38, 0.24])]; }
    &[("White", WHITE), ("Light grey", [0.55; 3]), ("Grey", [0.30; 3]), ("Dark grey", [0.12; 3]), ("Black", [0.04; 3]), ("Oak", [0.45, 0.28, 0.14]),
      ("Sand", [0.60, 0.49, 0.34]), ("Yellow", [0.66, 0.46, 0.08]), ("Terracotta", [0.45, 0.17, 0.08]), ("Red", [0.4413, 0.0360, 0.0104]), ("Green", [0.1245, 0.3829, 0.0630]), ("Blue", [0.06, 0.14, 0.45])]
}

/// A carried thing at its new place, with all that stands on it, inside the room.
fn with_riders(before: &Spec, t: &Thing, new: Thing) -> Vec<Thing> {
    let mut all = vec![new]; for r in before.riders(t.id) { let q = *before.thing(r).unwrap(); let (s, c) = (new.deg - t.deg).to_radians().sin_cos(); let (x, y) = (q.x - t.x, q.y - t.y);
        all.push(Thing { x: new.x + x * c - y * s, y: new.y + x * s + y * c, z: q.z - t.z - t.h + new.z + new.h, deg: q.deg + new.deg - t.deg, ..q }); }
    let mut spec = before.clone(); spec.things.retain(|q| !all.iter().any(|a| a.id == q.id)); for a in &mut all { spec.inside(a); } all
}
/// Where a thing comes to rest in an elevation: onto `p`, but as far from the eye as it was. look: the level way the eye looks.
pub fn sideways(spec: &Spec, t: &Thing, p: DVec3, look: DVec3, snap: f64) -> Thing {
    let mut new = land(spec, t, p, DVec3::Z, p.z, look, snap); let off = (new.x - t.x) * look.x + (new.y - t.y) * look.y; new.x -= off * look.x; new.y -= off * look.y; spec.inside(&mut new); new
}
/// Where a carried thing comes to rest when its foot points at `p` on a surface with normal `n`.
/// floor: the height of the ground in front of an upright surface. look: the way the eye looks.
pub fn land(spec: &Spec, t: &Thing, p: DVec3, n: DVec3, floor: f64, look: DVec3, snap: f64) -> Thing {
    let mut t = *t;
    if t.flat() {                              // always hangs flat, its front to the room; pointed anywhere else it takes the nearest wall that faces the eye, at the height it had
        let flat = n.z.abs() < 1e-3; let walls = [(p.x, DVec3::X, dvec3(0.0, p.y, 0.0)), (spec.width - p.x, DVec3::NEG_X, dvec3(spec.width, p.y, 0.0)), (p.y, DVec3::Y, dvec3(p.x, 0.0, 0.0)), (spec.length - p.y, DVec3::NEG_Y, dvec3(p.x, spec.length, 0.0))];
        let (n, q) = if flat { (n, p) } else { let w = walls.into_iter().filter(|w| w.1.dot(look) <= 0.0).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap(); (w.1, w.2) };
        t.deg = (n.x.atan2(-n.y).to_degrees() * 10.0).round() / 10.0; let mut c = q + n * t.d / 2.0; if n.x.abs() > 0.999 { c.y = step(c.y, snap); } if n.y.abs() > 0.999 { c.x = step(c.x, snap); } (t.x, t.y) = (c.x, c.y); if flat { t.z = step(p.z, snap); } spec.inside(&mut t); return t;
    }
    if n.z > 0.5 { (t.x, t.y, t.z) = (step(p.x, snap), step(p.y, snap), p.z); }           // onto a floor or a top
    else { let c = p + n * t.reach(n); (t.x, t.y, t.z) = (if n.x.abs() < 1e-3 { step(c.x, snap) } else { c.x }, if n.y.abs() < 1e-3 { step(c.y, snap) } else { c.y }, floor); }        // in front of a wall or a thing
    if n.z > 0.5 {
        for q in spec.things.iter().filter(|q| snap > 0.0 && q.id != t.id && (q.z + q.h - p.z).abs() < 0.01 && q.under(p.x, p.y)) { if (q.x - t.x).hypot(q.y - t.y) < SNAP { (t.x, t.y) = (q.x, q.y); } }      // the middle of what it stands on
        let (a, b) = (t.reach(DVec3::X), t.reach(DVec3::Y));
        if snap > 0.0 { if t.x - a < SNAP { t.x = a; } if spec.width - t.x - a < SNAP { t.x = spec.width - a; } if t.y - b < SNAP { t.y = b; } if spec.length - t.y - b < SNAP { t.y = spec.length - b; } }
    }
    t.z = (t.z * 100.0).round() / 100.0; spec.inside(&mut t); t
}

/// Pulls one side to `reach` metres from the opposite one, which stays where it is.
pub fn pull(spec: &Spec, t: &Thing, side: Side, long: f64, snap: f64) -> Thing {
    let mut t = *t; let (u, v) = t.axes(); let long = step(long.clamp(0.05, 12.0), snap).max(0.05);
    match side {
        Side::Top if t.shape == Shape::Ball => { let l = long.min(spec.height - t.z).max(0.1); (t.w, t.d, t.h) = (l, l, l); }
        Side::Top if t.shape == Shape::Model => { let k = long.min(spec.height - t.z).max(0.05) / t.h; (t.w, t.d, t.h) = (t.w * k, t.d * k, t.h * k); }      // never out of shape
        Side::Top => t.h = long.min(spec.height - t.z),
        Side::Width(s) => { let c = u * s * (long - t.w) / 2.0; t.w = long; t.x += c.x; t.y += c.y; }
        Side::Depth(s) => { let c = v * s * (long - t.d) / 2.0; t.d = long; t.x += c.x; t.y += c.y; }
    }
    spec.inside(&mut t); t
}

/// How small and how large the room may get, in metres: along a wall and in height. Below 2.4 m nothing hangs above people's heads;
/// from about 15 m on the light gets coarse.
const ROOM: (f64, f64) = (2.0, 12.0); const HIGH: (f64, f64) = (2.4, 12.0);
/// A size within these limits, and never so small that what stands in the room no longer fits. k as in `stretch`.
fn fitting(spec: &Spec, k: usize, long: f64) -> f64 {
    let need = |t: &Thing| match k { 1 => if t.flat() { t.h } else { t.z + t.h }, 3 | 4 => 2.0 * t.reach(DVec3::X), _ => 2.0 * t.reach(DVec3::Y) };
    let (low, high) = if k == 1 { HIGH } else { ROOM }; let most = spec.things.iter().map(need).fold(low, f64::max); long.clamp((most * 20.0 - 1e-6).ceil() / 20.0, high.max(most + 0.05))
}
/// Makes the room larger or smaller on one side. Everything stays where it is, only paintings and windows on that wall go with it.
pub fn stretch(spec: &Spec, k: usize, long: f64, snap: f64) -> Spec {
    let mut new = spec.clone(); let long = step(long, snap); if k == 1 { new.height = fitting(spec, 1, long); let all = new.clone(); for t in &mut new.things { all.inside(t); } return new; }
    let wide = matches!(k, 3 | 4); let size = if wide { &mut new.width } else { &mut new.length }; let by = fitting(spec, k, long) - *size; *size += by; let all = new.clone();
    for t in &mut new.things {
        let v = t.axes().1; let (to, gap) = match k { 3 => (-v.x, t.x), 4 => (v.x, spec.width - t.x), 5 => (-v.y, t.y), _ => (v.y, spec.length - t.y) }; let on = t.flat() && to > 0.9 && gap < t.d;
        if on == matches!(k, 2 | 4) { if wide { t.x += by; } else { t.y += by; } }      // the left and the front wall are where measuring starts, so there the rest moves over
        all.inside(t);
    }
    new
}

/// How near the pointer has to be to a point one can pull, in points. Much larger than the points look (Axel).
const REACH: f32 = 20.0;

impl App {
    /// The middle of a wall, the way it moves, and how large the room is that way.
    fn wall_point(&self, k: usize) -> (DVec3, DVec3, f64) {
        let r = &self.room.rects[k]; let n = r.n.as_dvec3(); let size = match k { 1 => self.spec.height, 3 | 4 => self.spec.width, _ => self.spec.length }; ((r.corner + (r.u + r.v) / 2.0).as_dvec3(), -n, size)
    }
    /// How the hand moves wall `k`, taken at `p`: None if it can't, because the view is straight onto it and it would not even look any different; Some(None) along with the pointer;
    /// Some(metres) for each point the pointer goes up, if the wall moves away from the eye: there following the pointer would throw it about.
    fn how(&self, k: usize, p: DVec3) -> Option<Option<f64>> {
        let ahead = -self.cam.way().as_dvec3(); let b = self.wall_point(k).1.dot(ahead).abs();
        if crate::flatness() >= 1.0 { return (b < 0.97).then_some(None); }
        Some((b > 0.9).then(|| (p - self.eye().as_dvec3()).dot(ahead) * 4.0 * self.cam.long(self.aspect()) as f64 / self.area.height() as f64))
    }
    fn put(&mut self, before: &Spec, changed: &[Thing]) {
        let mut spec = before.clone(); for t in changed { if let Some(q) = spec.things.iter_mut().find(|q| q.id == t.id) { *q = *t; } }
        if spec != self.spec { self.rebuild(spec); }
    }
    /// From here on until the hand lets go, everything counts as one change.
    fn begin(&mut self) { self.remember(); self.hold(); }
    pub fn hold(&mut self) { self.resizing = Some((self.room.clone(), self.moment())); }

    /// A new thing, hanging on the pointer.
    fn take(&mut self, name: &str, at: Pos2, free: bool) {
        let next = self.spec.things.iter().filter(|t| t.shape == Shape::Person).last().map_or(0, |t| (t.figure + 1) % people().len());                // somebody else each time
        self.begin(); let mut before = self.spec.clone(); let first = before.things.iter().map(|t| t.id).max().unwrap_or(0).max(self.last_id) + 1; let rest = Room::build(&before);
        self.last_id = first; before.things.push(Thing { id: first, figure: next, ..kit(name) });
        self.hang(first, before, rest, free, at);
    }
    fn hang(&mut self, first: u32, before: Spec, rest: Room, free: bool, at: Pos2) {
        self.page = crate::Page::Build; self.picked = None; self.side = None; self.chosen = Some(first); self.grab = Some(Grab::Carry { id: first, before, rest, foot: egui::Vec2::ZERO, free, from: at, moved: true });
    }
    /// A 3D file: refused with too many triangles, asked about with many, or else it hangs on the pointer (Axel, 29 December 2026).
    pub fn load(&mut self, path: &std::path::Path) {
        match model::load(path, self.spec.triangles()) { Err(e) => self.notice = Some(e), Ok(l) => if l.found + self.spec.triangles() > model::HEAVY { self.heavy = Some(l); } else { self.bring(l); } }
    }
    pub fn bring(&mut self, l: Loaded) {
        self.begin(); let mut before = self.spec.tidy(); let first = before.things.iter().map(|t| t.id).max().unwrap_or(0).max(self.last_id) + 1; let rest = Room::build(&before); self.last_id = first;
        let figure = before.models.iter().position(|m| *m == l.model).unwrap_or_else(|| { before.models.push(l.model); before.models.len() - 1 }); let mut t = Thing { id: first, shape: Shape::Model, figure, w: l.size.x, d: l.size.y, h: l.size.z, x: self.spec.width / 2.0, y: self.spec.length / 2.0, ..PLAIN }; self.spec.inside(&mut t); before.things.push(t); self.hang(first, before, rest, true, self.area.center());
    }
    fn carry_from(&mut self, id: u32, at: Pos2) {
        let Some(t) = self.spec.thing(id).copied() else { return }; let mut away = self.spec.clone(); let along = away.riders(id); away.things.retain(|q| q.id != id && !along.contains(&q.id));
        let foot = self.project(dvec3(t.x, t.y, t.z).as_vec3()).map_or(egui::Vec2::ZERO, |f| f - at);
        self.side = None; self.chosen = Some(id); self.hold(); self.grab = Some(Grab::Carry { id, before: self.spec.clone(), rest: Room::build(&away), foot, free: false, from: at, moved: false });
    }
    /// The chosen thing once more, with all that stands on it, hanging on the pointer until the next click.
    pub fn twin(&mut self, at: Pos2) {
        let Some(id) = self.chosen.filter(|_| self.grab.is_none()) else { return }; self.begin(); let mut before = self.spec.clone(); let rest = Room::build(&before); let ids: Vec<u32> = std::iter::once(id).chain(before.riders(id)).collect(); let first = before.things.iter().map(|t| t.id).max().unwrap_or(0).max(self.last_id) + 1;
        for (k, i) in ids.into_iter().enumerate() { let Some(t) = before.thing(i).copied() else { continue }; self.last_id = first + k as u32; before.things.push(Thing { id: self.last_id, x: t.x + 1000.0, ..t }); }      // far away until the hand brings it in, so nothing belongs to both
        self.side = None; self.chosen = Some(first); self.grab = Some(Grab::Carry { id: first, before, rest, foot: egui::Vec2::ZERO, free: true, from: at, moved: true });
    }
    fn delete(&mut self) {
        let Some(id) = self.chosen.take() else { return }; self.grab = None; self.resizing = None; self.remember(); let mut spec = self.spec.clone();
        let fall = spec.riders(id); let t = spec.thing(id).copied(); spec.things.retain(|q| q.id != id && !(q.flat() && fall.contains(&q.id) && t.is_some_and(|t| t.holds(q))));
        if let Some(t) = t { for q in spec.things.iter_mut().filter(|q| fall.contains(&q.id)) { q.z -= t.h; } }      // what stood on it comes down
        self.rebuild(spec);
    }

    /// The pointer on the Build page. True while it is busy with a thing, so the view stays still.
    pub fn build_hand(&mut self, ui: &egui::Ui, canvas: &egui::Response) -> bool {
        self.snap = if ui.input(|i| i.modifiers.alt) { 0.0 } else { (self.prefs.snap as f64 * 100.0).round() / 100.0 };      // things click into place by themselves; Option held sets them free
        let held = self.grab.is_some(); let (at, down, pressed, esc, del) = ui.input(|i| (i.pointer.latest_pos(), if held { i.pointer.any_down() } else { i.pointer.primary_down() }, i.pointer.primary_pressed(), i.key_pressed(Key::Escape), i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete)));
        if self.chosen.is_some_and(|id| self.spec.thing(id).is_none()) && self.grab.is_none() { self.chosen = None; }
        if del { self.delete(); }
        let Some(at) = at else { return self.grab.is_some() };
        if let Some(mut g) = self.grab.take() {
            let mut done = !down;
            match &mut g {
                Grab::Carry { id, before, rest, foot, free, from, moved } => {
                    if !*moved && at.distance(*from) > 4.0 { *moved = true; self.undo.push(self.resizing.clone().unwrap().1); self.redo.clear(); self.unsaved = true; }
                    if *free { done = pressed && { let (eye, d) = self.sight(at + *foot); rest.meet(eye, d, true).is_some() }; }
                    if esc { self.resizing = None; self.step_back(false); self.redo.pop(); self.chosen = None; return true; }
                    if *moved && self.area.shrink(4.0).contains(at) {
                        let (eye, d) = self.sight(at + *foot);
                        // in an elevation the floor is only a line: there it goes sideways, as far away as it was, and down onto what is under the pointer
                        if let Some(t) = before.thing(*id).filter(|t| !t.flat() && crate::flatness() >= 1.0 && d.z.abs() < 0.02) {
                            let (eye, d) = (eye.as_dvec3(), d.as_dvec3()); let p = eye + d * (dvec3(t.x, t.y, t.z) - eye).dot(d); let (x, y) = (p.x.clamp(0.01, before.width - 0.01), p.y.clamp(0.01, before.length - 0.01));
                            if let Some(h) = rest.meet(dvec3(x, y, p.z.clamp(0.05, before.height - 0.05)).as_vec3(), Vec3::NEG_Z, true) && h.n.z > 0.5 { let new = sideways(before, t, h.p.as_dvec3(), d, self.snap); self.put(before, &with_riders(before, t, new)); }
                        } else if let Some(h) = rest.meet(eye, d, true) && let Some(t) = before.thing(*id) && h.n.z > -0.5 {
                            // in front of a wall the ground is the floor, in front of a thing it is what that thing stands on
                            let floor = rest.thing_of(h.rect).and_then(|q| before.thing(q)).map_or(0.0, |q| q.z); let new = land(before, t, h.p.as_dvec3(), h.n.as_dvec3(), floor, d.as_dvec3(), self.snap);
                            self.put(before, &with_riders(before, t, new));
                        }
                    }
                }
                Grab::Wall { .. } => {}
                Grab::Turn { id, before } => if let Some(t) = before.thing(*id).copied() && let Some(p) = self.level(at, t.z) {
                    let mut deg = (p.y - t.y).atan2(p.x - t.x).to_degrees().round(); let step = (deg / 15.0).round() * 15.0; if self.snap > 0.0 && (deg - step).abs() <= 3.0 { deg = step; }
                    let mut new = Thing { deg, ..t }; before.inside(&mut new); let mut all = vec![new];
                    for r in before.riders(*id) { let q = *before.thing(r).unwrap(); let (s, c) = (deg - t.deg).to_radians().sin_cos(); let (x, y) = (q.x - t.x, q.y - t.y); all.push(Thing { x: new.x + x * c - y * s, y: new.y + x * s + y * c, deg: q.deg + deg - t.deg, ..q }); }
                    self.put(before, &all);
                },
                Grab::Pull { id, before, side } => if let Some(t) = before.thing(*id).copied() {
                    let (start, way) = Self::rail(&t, *side); let (eye, d) = self.sight(at); let (eye, d) = (eye.as_dvec3(), d.as_dvec3());
                    // the point on the rail that is nearest to the line of sight
                    let (w, b) = (start - eye, way.dot(d)); let k = 1.0 - b * b; if k > 1e-3 { let long = (b * w.dot(d) - w.dot(way)) / k; let new = pull(before, &t, *side, long, self.snap);
                        let mut all = vec![new]; for r in before.riders(*id) { let q = *before.thing(r).unwrap(); if t.holds(&q) {             // a painting stays on its side of the box
                            let out = -q.axes().1; let far = |t: &Thing, way: DVec3| (dvec3(t.x, t.y, 0.0) + way * if matches!(side, Side::Width(_)) { t.w } else { t.d } / 2.0).dot(way); let by = if out.dot(way) > 0.7 && !matches!(side, Side::Top) { way * (far(&new, way) - far(&t, way)) } else { DVec3::ZERO };
                            all.push(Thing { x: q.x + by.x, y: q.y + by.y, ..q }); } else { all.push(Thing { z: q.z + new.h - t.h, ..q }); } } self.put(before, &all); }
                },
            }
            if let Grab::Wall { k, from, moved, .. } = &mut g {
                if !*moved && at.distance(*from) > 4.0 { *moved = true; self.undo.push(self.resizing.clone().unwrap().1); self.redo.clear(); self.unsaved = true; }
                if done && !*moved && self.side == Some(*k) { self.side = None; }      // only a click: it lets go of the wall
            }
            if let Grab::Wall { k, before, p, up, from, moved: true } = &g {
                let (c, way, size) = self.wall_point(*k); let start = *p + way * ((c - *p).dot(way) - size); let (eye, d) = self.sight(at); let (eye, d) = (eye.as_dvec3(), d.as_dvec3());
                let (w, b) = (start - eye, way.dot(d)); let f = 1.0 - b * b; let was = match *k { 1 => before.height, 3 | 4 => before.width, _ => before.length };
                let long = match up { Some(up) => Some(was + (from.y - at.y) as f64 * up), None => (f > 0.02).then(|| (b * w.dot(d) - w.dot(way)) / f) };
                if let Some(long) = long { let spec = stretch(before, *k, long, self.snap); if spec != self.spec {      // the view stands still meanwhile, also where the origin moves
                    let by = Vec3::new(if *k == 3 { spec.width - self.spec.width } else { 0.0 } as f32, if *k == 5 { spec.length - self.spec.length } else { 0.0 } as f32, 0.0); let (cam, goal, pivot) = (self.cam, self.goal, self.pivot);
                    self.rebuild(spec); (self.cam, self.goal, self.pivot) = (cam, goal, pivot + by); self.cam.at += by; self.goal.at += by; } }
            }
            if done { self.resizing = None; } else { self.grab = Some(g); }
            ui.ctx().request_repaint(); return true;
        }
        if canvas.drag_started_by(PointerButton::Primary) && let Some(at) = ui.input(|i| i.pointer.press_origin()) {
            // the chosen wall goes with the hand wherever one takes it, without a point to aim at (Axel, 1 January 2027); on all others a drag turns the view
            if let Some(k) = self.faced(at).filter(|k| *k > 0 && Some(*k) == self.side) && let (eye, d) = self.sight(at) && let Some(p) = self.room.pick(eye, d).map(|h| h.p.as_dvec3()) && let Some(up) = self.how(k, p) {
                self.chosen = None; self.hold(); self.grab = Some(Grab::Wall { k, before: self.spec.clone(), p, up, from: at, moved: false }); return true; }
            if let Some(id) = self.chosen && let Some(t) = self.spec.thing(id).copied() {
                if let Some((_, what)) = self.handle_at(&t, at) { self.begin(); let before = self.spec.clone();
                    self.grab = Some(match what { Some(side) => Grab::Pull { id, before, side }, None => Grab::Turn { id, before } }); return true; }
            }
            let (eye, d) = self.sight(at); let on = self.room.meet(eye, d, true).and_then(|h| self.room.thing_of(h.rect));
            match on { Some(id) => { self.carry_from(id, at); return true; } None => { self.chosen = None; self.tapped = Some(at); } }
        }
        // a click on a wall, the floor or the ceiling chooses it; dragging there turns the view, until it is chosen
        if !down && let Some(from) = self.tapped.take() && at.distance(from) < 4.0 { let (eye, d) = self.sight(at); self.side = self.room.pick(eye, d).map(|h| h.rect).filter(|k| *k < 6 && Some(*k) != self.side); }
        false
    }

    /// Where the line of sight meets a level plane.
    fn level(&self, p: Pos2, z: f64) -> Option<DVec3> { let (eye, d) = self.sight(p); let (eye, d) = (eye.as_dvec3(), d.as_dvec3()); let t = (z - eye.z) / d.z; (t > 0.0).then(|| eye + d * t) }
    /// The line a side is pulled along: from the opposite side outwards.
    fn rail(t: &Thing, side: Side) -> (DVec3, DVec3) {
        let (u, v) = t.axes(); let m = dvec3(t.x, t.y, t.z + t.h / 2.0);
        match side { Side::Top => (dvec3(t.x, t.y, t.z), DVec3::Z), Side::Width(s) => (m - u * s * t.w / 2.0, u * s), Side::Depth(s) => (m - v * s * t.d / 2.0, v * s) }
    }
    /// The points to grab on a chosen thing: on the two sides that face the eye, on top, and one on the ring to turn it.
    /// The point of a thing the hand is on: the nearest one. On a thing that looks small they reach less far, or one couldn't take the thing itself any more.
    fn handle_at(&self, t: &Thing, at: Pos2) -> Option<(Pos2, Option<Side>)> {
        let mid = self.project(dvec3(t.x, t.y, t.z + t.h / 2.0).as_vec3()); let near = |q: Pos2| mid.map_or(REACH, |m| (0.5 * m.distance(q)).clamp(13.0, REACH));
        self.handles(t).into_iter().filter(|h| h.0.distance(at) < near(h.0)).min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)))
    }
    fn handles(&self, t: &Thing) -> Vec<(Pos2, Option<Side>)> {
        let mut all = vec![]; let (u, v) = t.axes(); let to = self.eye().as_dvec3() - dvec3(t.x, t.y, t.z); let mut add = |p: DVec3, what| if let Some(q) = self.project(p.as_vec3()) { all.push((q, what)); };
        if t.shape != Shape::Ball && !t.flat() { add(dvec3(t.x, t.y, t.z) + u * Self::ring(t), None); }
        if t.shape == Shape::Box || t.flat() { for side in [Side::Width(u.dot(to).signum()), Side::Depth(v.dot(to).signum())] { if t.flat() && matches!(side, Side::Depth(_)) { continue; } let (s, w) = Self::rail(t, side); add(s + w * if matches!(side, Side::Width(_)) { t.w } else { t.d }, Some(side)); } }
        if t.shape != Shape::Person { add(dvec3(t.x, t.y, t.z + t.h), Some(Side::Top)); }
        all
    }
    fn ring(t: &Thing) -> f64 { (t.w.hypot(t.d) / 2.0 + 0.18).max(0.4) }

    /// A measure beside a point that is held or about to be.
    fn says(ui: &egui::Ui, q: Pos2, says: String) {
        note(ui.painter(), q + vec2(16.0, -24.0), egui::Align2::LEFT_CENTER, &says, "", ui.ctx().content_rect(), 1.0);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    /// Whether a point to pull the chosen wall or thing by lies in this part of the window.
    pub fn in_the_way(&self, r: egui::Rect) -> bool {
        let r = r.expand(16.0); if self.side.is_some() { return false; }
        self.chosen.and_then(|id| self.spec.thing(id)).is_some_and(|t| self.handles(t).iter().any(|(p, _)| r.contains(*p)))
    }
    /// The wall, floor or ceiling under the pointer, if no thing is in front of it.
    fn faced(&self, at: Pos2) -> Option<usize> { let (eye, d) = self.sight(at); if self.room.meet(eye, d, true).is_some_and(|h| self.room.thing_of(h.rect).is_some()) { return None; } self.room.pick(eye, d).map(|h| h.rect).filter(|k| *k < 6) }

    /// Outline, ring and points of the chosen thing.
    pub fn build_marks(&self, ui: &egui::Ui, on_room: bool) {
        // what the pointer rests on shows itself, so nobody has to be told that walls can be pulled and coloured
        if on_room && self.grab.is_none() && !self.orbiting && let Some(at) = ui.input(|i| i.pointer.hover_pos()) && let Some(k) = self.faced(at).filter(|k| Some(*k) != self.side) {
            let w = &self.room.rects[k]; let c = [w.corner, w.corner + w.u, w.corner + w.u + w.v, w.corner + w.v].map(|p| self.project(p)); for k in 0..4 { if let (Some(a), Some(b)) = (c[k], c[(k + 1) % 4]) { ui.painter().line_segment([a, b], Stroke::new(1.4, crate::mark( 0.45))); } }
        }
        if let Some(r) = self.side.map(|k| &self.room.rects[k]) {
            let c = [r.corner, r.corner + r.u, r.corner + r.u + r.v, r.corner + r.v].map(|p| self.project(p)); for k in 0..4 { if let (Some(a), Some(b)) = (c[k], c[(k + 1) % 4]) { ui.painter().line_segment([a, b], Stroke::new(1.8, crate::mark( 0.9))); } }
        }
        if let Some(k) = self.side.filter(|k| *k > 0) && let Some(at) = ui.input(|i| i.pointer.hover_pos()) {
            // the hand on it tells that it can be moved, and while it moves its measure goes along, on a tablet above the finger
            let (moves, up) = match &self.grab { Some(Grab::Wall { moved: true, up, .. }) => (true, Some(up.is_some())), None if on_room && !self.orbiting && self.over.is_none() && self.faced(at) == Some(k) => (false, self.how(k, self.wall_point(k).0).map(|u| u.is_some())), _ => (false, None) };
            if moves { Self::says(ui, if crate::pad::on() { at - vec2(16.0, 44.0) } else { at }, format!("{:.2} m", self.wall_point(k).2)); }
            if let Some(up) = up { ui.ctx().set_cursor_icon(if up { egui::CursorIcon::ResizeVertical } else if moves { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }); }
        }
        let Some(t) = self.chosen.and_then(|id| self.spec.thing(id)).copied() else { return }; let p = ui.painter(); let (u, v) = t.axes();
        let line = |a: DVec3, b: DVec3, s: Stroke| if let (Some(a), Some(b)) = (self.project(a.as_vec3()), self.project(b.as_vec3())) { p.line_segment([a, b], s); };
        if t.shape == Shape::Box || t.flat() {
            let c = |i: f64, j: f64, k: f64| dvec3(t.x, t.y, t.z + t.h * k) + u * t.w * i / 2.0 + v * t.d * j / 2.0; let to = self.eye().as_dvec3() - dvec3(t.x, t.y, t.z); let (a, b) = (u.dot(to).signum(), v.dot(to).signum());
            for (x, y, bright) in [((a, b, 0.), (a, b, 1.), 1), ((a, -b, 0.), (a, -b, 1.), 1), ((-a, b, 0.), (-a, b, 1.), 1), ((a, b, 0.), (a, -b, 0.), 1), ((a, b, 0.), (-a, b, 0.), 1), ((a, b, 1.), (a, -b, 1.), 1), ((a, b, 1.), (-a, b, 1.), 1), ((-a, -b, 1.), (a, -b, 1.), 1), ((-a, -b, 1.), (-a, b, 1.), 1)] {
                line(c(x.0, x.1, x.2), c(y.0, y.1, y.2), Stroke::new(1.8, crate::mark( 0.9 * bright as f32))); }
        }
        let carried = matches!(self.grab, Some(Grab::Carry { moved: true, .. }));
        let r = Self::ring(&t); let ring: Vec<Pos2> = (0..=72).filter_map(|k| { let a = k as f64 / 72.0 * std::f64::consts::TAU; self.project((dvec3(t.x, t.y, t.z) + dvec3(a.cos(), a.sin(), 0.0) * r).as_vec3()) }).collect();
        if !t.flat() { p.add(Ink::line(ring, Stroke::new(1.2, crate::mark( if matches!(self.grab, Some(Grab::Turn { .. })) { 0.8 } else { 0.28 })))); }
        if carried { return; }
        let at = ui.input(|i| i.pointer.hover_pos()); let held = match &self.grab { Some(Grab::Pull { side, .. }) => Some(Some(*side)), Some(Grab::Turn { .. }) => Some(None), _ => None };
        let over = at.and_then(|a| self.handle_at(&t, a)); for (q, what) in self.handles(&t) {
            let same = |a: Option<Side>, b: Option<Side>| match (a, b) { (Some(a), Some(b)) => std::mem::discriminant(&a) == std::mem::discriminant(&b), (None, None) => true, _ => false };
            let on = held.map_or(over.is_some_and(|o| o.0 == q), |h| same(h, what));
            p.circle_filled(q, if on { 7.5 } else { 5.5 }, if what.is_some() { crate::mark( 1.0) } else { grey(0.086, 1.0) }); p.circle_stroke(q, if on { 7.5 } else { 5.5 }, Stroke::new(1.6, if what.is_some() { grey(0.086, 1.0) } else { crate::mark(1.0) }));
            if on {
                let says = match what { None => format!("{:.0}\u{b0}", t.deg.rem_euclid(360.0)), Some(Side::Top) => format!("{:.2} m", t.h), Some(Side::Width(_)) => format!("{:.2} m", t.w), Some(Side::Depth(_)) => format!("{:.2} m", t.d) };
                Self::says(ui, q, says);
            }
        }
    }

    /// For the self-test: where the points of the chosen thing or wall are.
    pub fn build_spots(&mut self) {
        if self.script.is_none() { return; }
        if let Some(t) = self.chosen.and_then(|id| self.spec.thing(id)).copied() { for (p, what) in self.handles(&t) { match what { Some(Side::Top) => self.spots.push(("Top", p)), None => self.spots.push(("Ring", p)), _ => {} } } }
        if let Some(k) = self.side.filter(|k| *k > 0) && let Some(q) = self.project(self.wall_point(k).0.as_vec3()) { self.spots.push(("Wall", q)); }
    }
    /// Is the pointer on a point of the chosen thing? Then it goes before a light that happens to lie there.
    pub fn on_point(&self, ui: &egui::Ui) -> bool {
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else { return false };
        self.chosen.and_then(|id| self.spec.thing(id)).is_some_and(|t| self.handle_at(t, at).is_some())
    }
    /// What can be put into the room, above the button for it: click, then place it, or drag it out.
    pub fn shapes(&mut self, ui: &egui::Ui, bar: egui::Rect, a: f32) {
        let on = self.page == crate::Page::Build && self.grab.is_none() && !(self.choosing || self.options); let a = a * ui.ctx().animate_bool_with_time(egui::Id::unique("shapes"), on, 0.15); if !on || a < 0.02 { return; }
        let list: Vec<&str> = ["Ball", "Box", "Painting", "Window", "Person", "3D file"].into_iter().filter(|n| *n != "Window" || *DAYLIGHT).collect();
        let step = 46.0; let b = egui::Rect::from_min_max(pos2(bar.right() - list.len() as f32 * step - 28.0, bar.top() - 8.0 - crate::BAR), pos2(bar.right(), bar.top() - 8.0)); self.bar(ui, "shapes", b, a); let mut c = pos2(b.left() + 14.0 + step / 2.0, b.center().y);
        for name in list {
            let s = ui.interact(egui::Rect::from_center_size(c, vec2(step, b.height())), ui.scope_id().with(name), Sense::click_and_drag()); self.spots.push((name, c)); icon(ui.painter(), if name == "3D file" { "Add" } else { name }, c, grey(if s.hovered() { INK } else { MUTED }, a));
            if name == "3D file" { if s.clicked() && let Some(p) = self.choose_model() { self.load(&p); } }
            else if self.grab.is_none() && let Some(at) = ui.input(|i| i.pointer.latest_pos()) { if s.clicked() { self.take(name, at, true); } else if s.dragged() && at.distance(c) > 22.0 { self.take(name, at, false); } }
            if s.hovered() && self.grab.is_none() { crate::hint(ui.painter(), pos2(c.x, b.top() - 20.0), egui::Align2::CENTER_CENTER, name, if name == "3D file" { "OBJ, STL or glTF" } else if matches!(name, "Painting" | "Window") { "click, then hang it on a wall" } else { "click, then place it" }, self.area.shrink(crate::M), 1.0); }
            c.x += step;
        }
    }
    /// Takes the chosen thing away; below its materials.
    pub fn bin(&mut self, ui: &egui::Ui, c: Pos2, a: f32) {
        let q = egui::Rect::from_center_size(c, vec2(crate::TOP, crate::TOP)); self.block(ui, "bin", q, a); let s = ui.interact(q, ui.scope_id().with("Remove"), Sense::click()); self.spots.push(("Remove", c));
        icon(ui.painter(), "Remove", c, grey(if s.hovered() { INK } else { MUTED }, a)); if s.hovered() { crate::hint(ui.painter(), c - vec2(30.0, 0.0), egui::Align2::RIGHT_CENTER, "Remove", "Backspace", ui.ctx().content_rect(), 1.0); } if s.clicked() { self.delete(); }
    }
    /// What the menu at the right is about: a thing, a wall, or None for the room.
    pub fn subject(&self) -> Option<(String, Thing)> {
        if self.grab.as_ref().is_some_and(|g| !matches!(g, Grab::Carry { moved: false, .. })) { return None; }      // gone while the hand is moving something
        if let Some(k) = self.side { return Some((["Floor", "Ceiling", "Back wall", "Left wall", "Right wall", "Front wall"][k].into(), Thing { rgb: self.spec.colours[k], gloss: self.spec.gloss[k], ..PLAIN })); }
        let t = *self.spec.thing(self.chosen?)?; Some((match t.shape { Shape::Box => "Box", Shape::Painting => "Painting", Shape::Window => "Window", Shape::Ball => "Ball", Shape::Person => "Person", Shape::Model => self.spec.models.get(t.figure).map_or("3D file", |m| &m.0.name) }.into(), t))
    }
    /// A box and the ball standing on it, if one of the two is chosen.
    fn pair(&self) -> Option<(u32, u32)> {
        if self.side.is_some() { return None; } let t = self.spec.thing(self.chosen?)?; let on = |b: &Thing| self.spec.riders(b.id).into_iter().find(|r| self.spec.thing(*r).is_some_and(|r| r.shape == Shape::Ball && (r.w - b.w).abs() < 0.02));
        match t.shape { Shape::Box => on(t).map(|r| (t.id, r)), Shape::Ball => self.spec.things.iter().find(|b| b.shape == Shape::Box && on(b) == Some(t.id)).map(|b| (b.id, t.id)), _ => None }
    }
    /// What it can be made of besides: walls and people are neither, and only a box can be glass.
    fn looks(&self, t: &Thing) -> &'static [(&'static str, Finish)] {
        const ALL: [(&str, Finish); 3] = [("Paint", Finish::Matt), ("Metal", Finish::Metal), ("Glass", Finish::Glass)]; if self.side.is_some() || matches!(t.shape, Shape::Person | Shape::Window | Shape::Model) { &[] } else if t.shape == Shape::Box { &ALL } else { &ALL[..2] }
    }
    pub fn material_height(&self, t: &Thing) -> f32 { let facts = 17.0 * self.facts(t).len() as f32; if t.shape == Shape::Window { return 84.0 + facts; } 64.0 + facts + if self.looks(t).is_empty() { 0.0 } else { 34.0 } + if t.look == Finish::Glass || t.shape == Shape::Person { 0.0 } else { 34.0 } + if t.look == Finish::Glass { 14.0 } else { colours(t.look).len().div_ceil(6) as f32 * 36.0 } + if t.shape == Shape::Person { 164.0 } else { 0.0 } }
    /// What an architect and a lighting designer ask first about the chosen wall or thing: how large it is, and how much light it gets on average and at most.
    fn facts(&self, t: &Thing) -> Vec<String> {
        let on = match self.side { Some(k) => Some(k), None => self.chosen.filter(|_| t.flat()).and_then(|id| (0..self.room.rects.len()).filter(|k| self.room.rects[*k].paintable() && crate::room::owner(&self.room.rects[*k].name) == Some(id)).max_by_key(|k| self.room.rects[*k].nu * self.room.rects[*k].nv)) };
        let mut all = vec![match (self.side, t.shape) {
            (Some(k), _) => { let r = &self.room.rects[k]; format!("{:.2} \u{d7} {:.2} m", r.u.length(), r.v.length()) }
            (_, Shape::Ball) => format!("\u{d8} {:.2} m", t.w), (_, Shape::Person) => format!("{:.2} m tall", t.h),
            _ if t.flat() => format!("{:.2} \u{d7} {:.2} m", t.w, t.h), _ => format!("{:.2} \u{d7} {:.2} \u{d7} {:.2} m", t.w, t.d, t.h) }];
        if let Some((i, r)) = on.map(|k| (k, &self.room.rects[k])).filter(|_| self.answer.is_some() && self.shown.len() == 3 * self.room.pos.len()) {
            // asked several times for every picture, so it is only worked out when the light is another one (31 December 2026: it took 5 ms, and turning the view stuttered)
            let key = (i, self.compares(), self.ratio.cd.to_bits(), if self.dirty { self.tick } else { 0 }); if let Some((k, light, said)) = &*self.fact.borrow() && *k == key && std::sync::Arc::ptr_eq(light, &self.packed) { all.extend(said.clone()); return all; } let first = all.len();
            // what a box or a painting covers gets no light and doesn't count
            let covered = |p: Vec3| self.side.is_some() && self.spec.things.iter().any(|b| (b.shape == Shape::Box || b.flat()) && b.under(p.x as f64, p.y as f64) && (p.z as f64) > b.z - 0.01 && (p.z as f64) < b.z + b.h + 0.01);
            let (mut sum, mut top, mut n) = (0.0f32, 0.0f32, 0); for k in (r.start..r.start + r.nu * r.nv).filter(|k| !covered(self.room.pos[*k])) { let e = if self.compares() { self.times_of(i, k) } else { self.lux_of(k) }; sum += e; top = top.max(e); n += 1; }
            if n > 0 && self.compares() { all.push(format!("\u{d7}{} on average, at most \u{d7}{}", crate::ratio::says(sum / n as f32), crate::ratio::says(top))); } else if n > 0 { all.push(format!("{} lux on average, at most {}", crate::roundly(sum / n as f32), crate::roundly(top))); }
            *self.fact.borrow_mut() = Some((key, self.packed.clone(), all.get(first).cloned()));
        }
        all
    }
    /// The material menu: which figure, what it is made of, what colour.
    pub fn materials(&mut self, ui: &egui::Ui, title: &str, was: Thing, x: f32, mut y: f32, a: f32) {
        let (mut t, y0) = (was, y); let wide = crate::SIDE - 2.0 * crate::PAD; if let Some(pair) = self.pair() {      // a ball on a box: both by name, so it is plain that each has its own material
            let mut at = x; for (name, id) in [("Base", pair.0), ("Sphere", pair.1)] { let (hit, b) = self.word(ui, name, pos2(at, y), id == was.id, a); at = b.right() + 16.0; if hit { self.chosen = Some(id); } }
        } else { let mut job = egui::text::LayoutJob::simple_singleline(title.into(), medium(), grey(INK, a)); job.wrap = egui::text::TextWrapping::truncate_at_width(wide - 80.0); let g = ui.painter().layout_job(job); ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, Color32::WHITE); }
        for says in self.facts(&was) { y += 17.0; ui.painter().text(pos2(x, y + 2.0), egui::Align2::LEFT_CENTER, says, crate::small(), grey(MUTED, a)); } y += 32.0;
        if t.shape == Shape::Person {
            let step = wide / 5.0; let p = ui.painter();
            for (k, who) in people().iter().enumerate() {
                let c = pos2(x + step * ((k % 5) as f32 + 0.5), y + 28.0 + 80.0 * (k / 5) as f32); let name = ["Person 1", "Person 2", "Person 3", "Person 4", "Person 5", "Person 6", "Person 7", "Person 8", "Person 9", "Person 10"][k]; self.spots.push((name, c));
                let s = ui.interact(egui::Rect::from_center_size(c, vec2(step, 72.0)), ui.scope_id().with(name), Sense::click()); let ink = grey(if t.figure == k { INK } else if s.hovered() { MUTED } else { 0.36 }, a);
                let mut m = egui::Mesh::default(); for q in who.iter() { m.colored_vertex(pos2(c.x + q[0] as f32 * 35.0, c.y + 32.0 - q[2] as f32 * 35.0), ink); } m.indices = (0..m.vertices.len() as u32).collect(); p.add(Ink::mesh(m));
                if s.clicked() { t.figure = k; }
            }
            y += 164.0;
        }
        if !self.looks(&t).is_empty() {
            let mut at = x + 5.0; for &(name, look) in self.looks(&t) {
                let on = t.look == look; let c = pos2(at, y); if on { ui.painter().circle_filled(c, 4.0, grey(INK, a)); } else { ui.painter().circle_stroke(c, 3.5, Stroke::new(1.2, grey(crate::QUIET, a))); }
                let (hit, b) = self.word(ui, name, pos2(at + 12.0, y), on, a); at = b.right() + 22.0;
                if hit && !on { t.look = look; t.rgb = if t.look == Finish::Metal { colours(look)[0].1 } else { WHITE }; t.gloss = if t.look == Finish::Metal { 0.5 } else { 0.0 }; }
            }
            y += 34.0;
        }
        if t.shape == Shape::Model { if self.word(ui, "Tip over", pos2(x, y), false, a).0 && let Some(m) = self.spec.models.get(t.figure) {      // files don't agree on what is up
            let m = m.tipped(); self.remember(); let mut spec = self.spec.clone(); let k = spec.models.iter().position(|q| *q == m).unwrap_or_else(|| { spec.models.push(m); spec.models.len() - 1 });
            if let Some(q) = spec.things.iter_mut().find(|q| q.id == t.id) { q.figure = k; (q.d, q.h) = (t.h, t.d); let mut q2 = *q; spec.inside(&mut q2); if let Some(q) = spec.things.iter_mut().find(|q| q.id == t.id) { *q = q2; } } self.rebuild(spec); return; } y += 34.0; }
        if t.shape == Shape::Window { if let Some(g) = self.fine(ui, "Daylight", pos2(x, y), (t.day / DAYS).sqrt() as f32, "", a).0 { t.day = ((g * g) as f64 * DAYS / 10.0).round() * 10.0; } }
        else if t.look != Finish::Glass && !t.mesh() { if let Some(g) = self.fine(ui, "Gloss", pos2(x, y), t.gloss as f32, "", a).0 { t.gloss = (g as f64 * 100.0).round() / 100.0; } y += 34.0; }
        if t.look == Finish::Glass { ui.painter().text(pos2(x, y - 4.0), egui::Align2::LEFT_CENTER, "Clear. Light passes through.", crate::small(), grey(crate::QUIET, a)); }
        else if t.shape != Shape::Window { let place = |k: usize| pos2(x + 13.0 + (k % 6) as f32 * (wide - 26.0) / 5.0, y + 6.0 + (k / 6) as f32 * 36.0); let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| (0..colours(t.look).len()).any(|k| egui::Rect::from_center_size(place(k), vec2(34.0, 34.0)).contains(q)));
        for (k, &(name, rgb)) in colours(t.look).iter().enumerate() {
            let c = place(k); let s = ui.interact(egui::Rect::from_center_size(c, vec2(34.0, 34.0)), ui.scope_id().with(name), Sense::click()); self.spots.push((name, c));
            let shown = |k: f64| { let f = |v: f64| ((v * k).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8; Color32::from_rgba_unmultiplied(f(rgb[0]), f(rgb[1]), f(rgb[2]), (255.0 * a) as u8) }; let p = ui.painter();
            p.circle_filled(c, 11.0, shown(1.0)); if t.look == Finish::Metal { p.add(Ink::convex_polygon(vec![c + vec2(-10.0, 3.0), c + vec2(3.0, -10.0), c + vec2(7.5, -7.5), c + vec2(-7.5, 7.5)], shown(1.7), Stroke::NONE)); }
            p.circle_stroke(c, 11.0, Stroke::new(1.0, grey(1.0, 0.14 * a)));
            if t.rgb == rgb { p.circle_stroke(c, 14.5, Stroke::new(1.6, grey(INK, a))); } else if s.hovered() { p.circle_stroke(c, 14.5, Stroke::new(1.0, grey(MUTED, a))); }
            if s.hovered() || (t.rgb == rgb && !over) { p.text(pos2(x + wide, y0), egui::Align2::RIGHT_CENTER, name, crate::text(), grey(if s.hovered() { INK } else { MUTED }, a)); }      // its name in the title line
            if s.clicked() { t.rgb = rgb; }
        } }
        if !ui.input(|i| i.pointer.any_down()) { self.polishing = false; }
        if t != was { let only = Thing { gloss: was.gloss, day: was.day, ..t } == was; if !(only && self.polishing) { self.remember(); } self.polishing = only;      // one pull at the slider is one step back
            let mut spec = self.spec.clone(); if let Some(k) = self.side { spec.colours[k] = t.rgb; spec.gloss[k] = t.gloss; } else if let Some(q) = spec.things.iter_mut().find(|q| q.id == t.id) { *q = t; } self.rebuild(spec); }
    }
    /// Lights that ended up inside a thing or too far down are the engine's business; here they only disappear from view.
    /// Where a pendant or a linear light that was pulled down by hand stands: on the floor below head height, or close above a thing. None while it hangs.
    pub fn stem(&self, l: &Light) -> Option<f32> {
        if l.up > 0 || !matches!(l.kind, crate::engine::Kind::Pendant | crate::engine::Kind::Line) { return None; } let (x, y, z) = (l.at[0] as f64, l.at[1] as f64, l.at[2] as f64); let top = self.spec.things.iter().filter(|t| t.under(x, y)).map(|t| t.z + if t.shape == Shape::Ball { t.w } else { t.h }).filter(|h| *h < z).fold(0.0, f64::max);
        (z < if top > 0.0 { top + 0.59 } else { 2.09 }).then_some(top as f32)
    }
    pub fn swallowed(&self, l: &Light) -> bool { let p = Vec3::from(l.at).as_dvec3(); self.spec.things.iter().any(|t| t.shape == Shape::Box && t.under(p.x, p.y) && p.z > t.z && p.z < t.z + t.h) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec() -> Spec { Spec { things: vec![Thing { id: 1, x: 2.0, y: 2.0, ..kit("Box") }, Thing { id: 2, ..kit("Ball") }, Thing { id: 3, ..kit("Painting") }], ..Spec::cornell() } }
    #[test]
    fn in_an_elevation_a_thing_keeps_its_distance() {
        let s = spec(); let ball = Thing { x: 3.0, y: 2.93, z: 0.0, ..s.things[1] };      // off the raster, and it stays there
        let t = sideways(&s, &ball, dvec3(3.87, 2.93, 0.0), DVec3::Y, 0.1); assert!((t.x - 3.9).abs() < 1e-9 && (t.y - 2.93).abs() < 1e-9 && t.z == 0.0, "{} {} {}", t.x, t.y, t.z);
        let t = sideways(&s, &ball, dvec3(3.0, 1.52, 0.0), DVec3::NEG_X, 0.1); assert!((t.x - 3.0).abs() < 1e-9 && (t.y - 1.5).abs() < 1e-9, "{} {}", t.x, t.y);
    }
    #[test]
    fn the_room_stops_at_what_stands_in_it() {
        let mut s = spec(); s.things[0].w = 3.0; s.things[0].x = 2.0; s.things[1].z = 2.0;      // a wide box, and a ball two metres up
        for k in 1..7 { for long in [0.1, 1.0, 5.0, 99.0] { let n = stretch(&s, k, long, 0.1); assert!((2.0..=12.0).contains(&n.width) && (2.0..=12.0).contains(&n.length) && (2.4..=12.0).contains(&n.height));
            for (t, was) in n.things.iter().zip(&s.things) { assert!((t.w, t.d, t.h) == (was.w, was.d, was.h) && (t.shape == Shape::Painting || (t.z - was.z).abs() < 1e-9)); let (a, b) = (t.reach(DVec3::X), t.reach(DVec3::Y)); assert!(t.x >= a - 1e-6 && t.x <= n.width - a + 1e-6 && t.y >= b - 1e-6 && t.y <= n.length - b + 1e-6 && t.z + t.h <= n.height + 1e-6); } } }
        assert!(stretch(&s, 3, 0.1, 0.1).width == 3.0 && (stretch(&s, 1, 0.1, 0.1).height - 2.8).abs() < 1e-9);
    }
    #[test]
    fn things_land_on_floors_tops_and_walls() {
        let s = spec(); let (cube, ball, plate) = (s.things[0], s.things[1], s.things[2]);
        let t = land(&s, &ball, dvec3(2.05, 1.95, 1.0), DVec3::Z, 0.0, DVec3::ZERO, 0.1); assert_eq!((t.x, t.y, t.z), (2.0, 2.0, 1.0));                      // on the cube, clicked to its middle
        let t = land(&s, &cube, dvec3(0.55, 3.0, 0.0), DVec3::Z, 0.0, DVec3::ZERO, 0.1); assert_eq!((t.x, t.y, t.z), (0.5, 3.0, 0.0));                       // flush with the wall
        let t = land(&s, &cube, dvec3(5.56, 3.0, 2.0), DVec3::NEG_X, 0.0, DVec3::ZERO, 0.1); assert!((t.x - 5.06).abs() < 1e-9 && t.z == 0.0);                 // pushed at a wall it stands in front of it
        for (snap, x, y) in [(0.1, 3.0, 3.4), (0.5, 3.0, 3.5), (0.0, 3.04, 3.36)] { let t = land(&s, &ball, dvec3(3.04, 3.36, 0.0), DVec3::Z, 0.0, DVec3::ZERO, snap); assert_eq!((t.x, t.y), (x, y)); }
        for (p, n) in [(dvec3(0.0, 3.0, 1.0), DVec3::X), (dvec3(5.56, 3.0, 1.0), DVec3::NEG_X), (dvec3(3.0, 5.59, 1.0), DVec3::NEG_Y), (dvec3(3.0, 0.0, 1.0), DVec3::Y)] {
            let t = land(&s, &plate, p, n, 0.0, DVec3::ZERO, 0.1); let near = land(&s, &plate, p * dvec3(1.0, 1.0, 0.0) + n * 0.5, DVec3::Z, 0.0, DVec3::ZERO, 0.1); assert!((near.deg, near.z) == (t.deg, 1.1) && (near.x - t.x).hypot(near.y - t.y) < 1e-9, "{near:?}"); let (_, v) = t.axes(); assert!(v.dot(n) < -0.999 && (dvec3(t.x, t.y, 0.0) - dvec3(p.x, p.y, 0.0) - n * 0.025).length() < 1e-6 && t.z == 1.0, "{t:?}"); }
    }
    #[test]
    fn pulling_a_wall_leaves_everything_but_its_paintings_in_place() {
        let s = spec(); let art = |id, x, deg| Thing { id, x, y: 3.0, deg, ..kit("Painting") }; let mut s = Spec { things: vec![s.things[0], art(8, 0.025, 90.0 + 180.0), art(9, 5.535, 90.0)], ..s }; for t in &mut s.things[1..] { t.deg = if t.x < 1.0 { 90.0 } else { -90.0 }; }
        let of = |k| { let n = stretch(&s, k, 7.56, 0.1); let x: Vec<f64> = n.things.iter().map(|t| (t.x * 1000.0).round() / 1000.0).collect(); (n.width, x) };
        assert_eq!(of(4), (7.6, vec![2.0, 0.025, 7.575])); assert_eq!(of(3), (7.6, vec![4.04, 0.025, 7.575])); assert_eq!(stretch(&s, 1, 99.0, 0.1).height, 12.0);
    }
    #[test]
    fn pulling_a_side_leaves_the_opposite_one_in_place() {
        let s = spec(); let t = Thing { deg: 30.0, ..s.things[0] }; let far = |t: &Thing| dvec3(t.x, t.y, 0.0) - t.axes().0 * t.w / 2.0;
        let q = pull(&s, &t, Side::Width(1.0), 1.62, 0.1); assert!((q.w - 1.6).abs() < 1e-9 && (far(&q) - far(&t)).length() < 1e-9);
        assert_eq!(pull(&s, &t, Side::Top, 99.0, 0.1).h, 5.49); assert_eq!(pull(&s, &s.things[1], Side::Top, 1.5, 0.1).w, 1.5); assert_eq!(pull(&s, &t, Side::Depth(-1.0), -4.0, 0.1).d, 0.1); assert_eq!(pull(&s, &t, Side::Width(1.0), 1.624, 0.0).w, 1.62);
    }
}
