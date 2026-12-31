//! Luxpaint: paint the light, find the source.
mod build; mod colour; mod disk; mod engine; mod files; mod grip; mod help; mod lamp; mod lights; mod model; mod room; mod rules; mod script; mod prefs; mod pad; mod about; mod export; mod gltf; mod system; mod view; mod ratio;

use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}}};
use eframe::{egui::{self, Color32, Key, PointerButton, Pos2, Sense, Shape, Stroke, pos2, vec2}, egui_wgpu};
use glam::{Mat4, Vec3, vec3};
use engine::{Engine, Kind, Light, News};
use system::Order;
use room::{Hit, Mode, Painting, Room, Spec};

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)] enum Tool { Brush, Blur, Fill, Gradient }
/// What the hand does in the room. Nobody switches it as such: a tool paints; the hand, or a shape one puts into the room, builds.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)] enum Page { Build, Paint }
/// How the room looks: the real light, or false colours to read it (Axel, 29 December 2026). The drawing, with what was painted, only shows while Tab is held.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)] enum View { Drawing, Render, Analysis }
/// What lies over the picture: the lamps, a faint grid, lux as numbers, curves of equal light, the outlines.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)] struct Layers { lamps: bool, grid: bool, values: bool, curves: bool, lines: bool }
/// The picture, for each of the three its own layers, and, for testing, where the light differs from the painting.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)] struct Over { view: View, all: [Layers; 3], #[serde(skip)] debug: bool }
impl Over {
    fn just(view: View) -> Self { let plain = Layers { lamps: true, grid: false, values: false, curves: false, lines: false }; Self { view, all: [Layers { lines: true, ..plain }, plain, Layers { grid: true, values: true, curves: true, ..plain }], debug: false } }
    fn reads(self) -> bool { self.view == View::Analysis }
    fn colours(self) -> bool { self.reads() && !self.debug }
    fn missed(self) -> bool { self.reads() && self.debug }
    fn turn(&mut self) { self.view = if self.reads() { View::Render } else { View::Analysis }; }
    fn now(&self) -> &Layers { &self.all[self.view as usize] }
    fn set(&mut self) -> &mut Layers { &mut self.all[self.view as usize] }
}

/// False colours: lux and colour, the same as STOPS in view.wgsl.
const SCALE: [(f32, [f32; 3]); 9] = [(1.0, [0.078, 0.082, 0.110]), (10.0, [0.170, 0.190, 0.500]), (50.0, [0.130, 0.480, 0.740]), (100.0, [0.140, 0.670, 0.540]), (200.0, [0.530, 0.790, 0.270]),
    (300.0, [0.950, 0.830, 0.240]), (500.0, [0.940, 0.540, 0.180]), (1000.0, [0.840, 0.200, 0.180]), (3000.0, [0.980, 0.860, 0.880])];
/// The numbers on the scale: as few as possible, the ones lighting designers plan with (Axel, 31 December 2026). 0.1 and 1 only come when the scale is pulled down to the dark.
const MARKS: [f32; 10] = [0.1, 1.0, 10.0, 50.0, 100.0, 300.0, 500.0, 1000.0, 5000.0, 10000.0];
/// False colour of so many lux, on the scale as it stands.
fn tint(lux: f32, range: f32, a: f32) -> Color32 {
    let l = (lux / range).clamp(1.0, 1000.0).log2(); let i = (1..8).find(|i| SCALE[*i].0.log2() >= l).unwrap_or(7); let (u, v) = (SCALE[i - 1], SCALE[i]); let t = (l - u.0.log2()) / (v.0.log2() - u.0.log2());
    let c = |j: usize| ((u.1[j] + (v.1[j] - u.1[j]) * t) * 255.0) as u8; Color32::from_rgba_unmultiplied(c(0), c(1), c(2), (255.0 * a) as u8)
}
/// Where the scale starts after a pull of dx pixels: the number under the hand moves with it.
fn pulled(range: f32, along: f32) -> f32 { (range.log2() - along * 1000f32.log2() / WIDE).clamp(0.1f32.log2(), 10f32.log2()).exp2() }
const FLOW: f32 = 0.14;      // how much of its strength one dab of the brush leaves
const WIDE: f32 = 260.0;      // the scale on screen
const SWITCH: f32 = 40.0;     // height of the switch between lux and ratio above it
/// To two figures, as one would say it.
fn roundly(x: f32) -> f32 { let m = 10f32.powf(x.max(1.0).log10().floor() - 1.0).max(1.0); (x / m).round() * m }

/// A finished answer: the lights, as the engine describes them, and the painting they were found for.
#[derive(Clone)]
struct Placed { plan: String, lights: Vec<Light>, words: String, map: Arc<Vec<f32>>, base: Arc<Painting> }
/// One step of undo.
#[derive(Clone)]
struct Moment { spec: Spec, painting: Painting, placed: Option<Placed> }

/// Where a line of sight crosses the endless plane of a surface, at most 60 m from the place on it. Not counted from the eye: without perspective that stands 400 m away, and neither a gradient nor a light could be pulled there (Axel, 31 December 2026).
fn across(eye: Vec3, d: Vec3, on: &Hit) -> Option<Vec3> { let t = (on.p - eye).dot(on.n) / d.dot(on.n); let q = eye + d * t; (t > 0.0 && q.distance(on.p) < 60.0).then_some(q) }
/// How steeply one looks down in an isometric drawing: all three directions are equally shortened, 35.26 degrees.
const ISOMETRIC: f32 = 0.615_479_7;
#[derive(Clone, Copy)]
struct Camera { yaw: f32, pitch: f32, dist: f32, at: Vec3, mm: f32 }        // at: what it looks at, mm: the lens, as on a 35 mm film camera
impl Camera {
    fn way(&self) -> Vec3 { vec3(self.pitch.cos() * self.yaw.cos(), self.pitch.cos() * self.yaw.sin(), self.pitch.sin()) }
    /// Without perspective the eye stands so far off that all lines of sight are parallel. How large the room is seen still follows from `dist`.
    /// On the way there it steps back while the lens grows longer, so what lies at `at` keeps its size.
    fn away(&self) -> f32 { let f = flatness(); if f <= 0.0 { self.dist } else { 1.0 / ((1.0 - f) / self.dist + f / AWAY) } }
    fn eye(&self) -> Vec3 { self.at + self.away() * self.way() }
    fn long(&self, aspect: f32) -> f32 { self.lens(aspect) * self.dist / self.away() }      // half the height of the picture one metre away, seen from there
    fn right(&self) -> Vec3 { vec3(-self.yaw.sin(), self.yaw.cos(), 0.0) }      // also straight from above
    fn axes(&self) -> glam::Mat3 { let back = self.way(); let right = self.right(); glam::Mat3::from_cols(right, back.cross(right), back) }
    /// Turns and zooms while `p` stays at the same place in the picture.
    fn about(&mut self, p: Vec3, yaw: f32, pitch: f32, dist: f32) {
        let was = self.axes().transpose() * (self.at - p); (self.yaw, self.pitch) = (yaw, pitch); self.at = p + self.axes() * was * (dist / self.dist); self.dist = dist;
    }
    /// Shifts the view sideways and up by a step on the screen, so that what lies as deep as `p` follows the hand. h: height of the window.
    fn slide(&mut self, d: egui::Vec2, p: Vec3, aspect: f32, h: f32) -> Vec3 {
        let k = 2.0 * self.long(aspect) * if flatness() >= 1.0 { AWAY } else { (self.eye() - p).dot(self.way()).max(0.5) } / h; let a = self.axes(); let by = (a.y_axis * d.y - a.x_axis * d.x) * k; self.at += by; by
    }
/// Half the height of the picture, one metre away. In the usual window the width is what the lens shows; narrow windows see just as much of the room from left to right.
    fn lens(&self, aspect: f32) -> f32 { 18.0 / self.mm / 1.58 * (1.35 / aspect).max(1.0) }
    /// Without perspective the view clicks into place when it is nearly one that is known from drawings: a plan, an elevation from any side or corner, an isometric one from any corner (Axel, 31 December 2026).
    fn click(&mut self) {
        let quarter = std::f32::consts::FRAC_PI_2; let yaw = (self.yaw / quarter).round() * quarter; if quarter - self.pitch.abs() < 0.20 { (self.pitch, self.yaw) = (quarter.copysign(self.pitch), yaw); return; }      // a plan always stands square, also the one of the ceiling, seen from below
        let corner = ((self.yaw / quarter - 0.5).round() + 0.5) * quarter; for (yaw, pitch) in [(yaw, 0.0), (corner, 0.0), (corner, ISOMETRIC), (corner, -ISOMETRIC)] { if (self.yaw - yaw).abs() < 0.16 && (self.pitch - pitch).abs() < 0.14 { (self.yaw, self.pitch) = (yaw, pitch); return; } }
    }
    /// Another lens. The camera steps back or forward, so the room stays as large in the picture.
    fn fit(&mut self, mm: f32) { self.dist *= mm / self.mm; self.mm = mm; }
    /// Where the eye stands and looks, as a place in the room.
    fn stand(&self) -> Mat4 { Mat4::look_at_rh(self.at + self.dist * self.way(), self.at, self.axes().y_axis).inverse() }
    fn matrix(&self, aspect: f32) -> Mat4 {
        let h = self.dist * self.lens(aspect); let far = self.away(); (if flatness() >= 1.0 { Mat4::orthographic_rh(-h * aspect, h * aspect, -h, h, AWAY - 60.0, AWAY + 60.0) } else { Mat4::perspective_rh(2.0 * self.long(aspect).atan(), aspect, (far - 60.0).max(0.05), if flatness() > 0.0 { far + 80.0 } else { 80.0 }) }) * Mat4::look_at_rh(self.eye(), self.at, self.axes().y_axis)
    }
}

/// Size and strength being changed with command held: where that began, on the screen and in the room, and what they were.
struct Sizing { from: Pos2, on: Hit, size: f32, strength: f32 }
enum Stroke3 { Brush { last: Hit }, Gradient { from: Hit, to: Vec3, before: Painting } }

struct App {
    sizing: Option<Sizing>, front: (f32, f32), first: (f32, f32), air: f32, shape: f32, file: Option<PathBuf>, example: Option<String>, unsaved: bool, pending: Option<Order>, notice: Option<String>, heavy: Option<model::Loaded>, leaving: bool, titled: String, menu: bool, scenes: Vec<PathBuf>, listing: Option<&'static str>, still: bool, looked: f64, wish: lights::Wish, helping: bool, /** the pipette of the white balance is in the hand; true while it is pressed on the room */ pipette: Option<bool>, choosing: bool, showing: bool, half: Option<Placed>, cut: Option<Option<Placed>>, soften: bool, hold: Option<grip::Hold>, near: Option<(usize, usize)>, over: Option<grip::Part>,      // the painting on disk; what waits for "save first?"; a message; the window's title; less motion; when the system's wishes were read; what Solve may use, the help open, the lights menu open, the kind pointed at in it, lights shown, something was blurred since the last answer; the light in the hand, the one last pointed at (its edge is shown), and what of it lies under the pointer
    soft: Vec<Vec<(usize, f32)>>, room: Arc<Room>, spec: Spec, painting: Painting, undo: Vec<Moment>, redo: Vec<Moment>, dirty: bool,
    restart: Option<f64>, resizing: Option<(Arc<Room>, Moment)>, polishing: bool, options: bool,      // when to restart the engine, how things were before a size is pulled, settings open
    fade: f32,              // seconds left of the short, even fade after a light was switched or got another colour; below zero: how long it will be once the engine answers
    pool: Vec<f32>, clean: bool,      // the direct light of the lamp in the hand; whether the calm drawing shows only that
    page: Page, prefs: prefs::Prefs, over_it: Over, habits: Vec<rules::Habit>, panel: f32,      // no tool in the hand, so dragging only turns the view; the rules, height of their panel
    painted: bool, grab: Option<build::Grab>, chosen: Option<u32>, side: Option<usize>, tapped: Option<Pos2>, snap: f64, focus: Option<Vec3>, applied: (Vec<String>, f64), debug: bool, ies: Option<PathBuf>, stroked: Option<usize>, misfit: bool, turning: usize, guest: bool, enough: bool, daylight: Option<Arc<Vec<f32>>>, redim: bool, tuning: bool, shelf: Vec<engine::Shelf>, picked: Option<(usize, usize)>, to_cells: f32, to_values: f32, to_lamps: f32, turned: (Over, f32), last_id: u32,      // on the Build page: what the hand holds, what is chosen; ies: folder with real luminaires; picked: the light clicked last, for Backspace
    tool: Tool, mode: Mode, size: f32, strength: f32, exposure: f32, white: f32, panels: [bool; 6], veiled: bool,
    cam: Camera, goal: Camera, home: bool, pivot: Vec3, moved: f64, stroke: Option<Stroke3>, orbiting: bool, panning: bool, fly: Vec3,       // the point the view turns around, and when it last moved
    engine: Engine, ready: bool, flat: f32, ratio: ratio::Ratio, fingers: pad::Fingers, spare: Vec<Moment>, greeting: bool, cover: Option<egui::TextureHandle>, export: Option<export::Export>, wrote: Option<std::sync::mpsc::Receiver<Result<(), String>>>, trouble: Option<String>, job: u64, waiting: bool, solving: bool, ring: f32, busy: bool, ruling: bool, stage: String, words: String,
    lights: Vec<Light>, drawn: Vec<(Light, f32)>, answer: Option<Arc<Vec<f32>>>, shown: Vec<f32>, placed: Option<Placed>, asked: Arc<Painting>, based: Arc<Painting>, /** `based` as it was before the blur changed it along with the painting, for undo */ sharp: Option<Arc<Painting>>, /** the light as the graphics chip takes it */ packed: Arc<Vec<[u32; 4]>>, /** which picture this is, and what was last said about the light on a surface, see `facts` */ tick: u64, fact: std::cell::RefCell<Option<((usize, bool, u32, u64), Arc<Vec<[u32; 4]>>, Option<String>)>>,      // drawn: the lights as they glide to their places, and how far each has faded in; based: the painting that the light on show was found for
   
    plain: f32, to_answer: f32, to_miss: f32, to_lux: f32, to_contours: f32, range: f32, ink: f32, calm: f32, vp: Mat4, area: egui::Rect, spots: Vec<(&'static str, Pos2)>, script: Option<script::Script>,
}

/// Slider position 0..1 to a value, evenly spaced to the eye.
fn ease(t: f32, low: f32, high: f32) -> f32 { low * (high / low).powf(t) }
static TIPS: AtomicBool = AtomicBool::new(true);      // tooltips, a setting
static YELLOW: AtomicBool = AtomicBool::new(false);      // marks in yellow, a setting
static FLAT: AtomicBool = AtomicBool::new(false);        // no perspective, a setting
static FLATTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);      // how far the view is on its way there, 0 to 1, as the bits of an f32
fn flatness() -> f32 { f32::from_bits(FLATTER.load(Relaxed)) }
const AWAY: f32 = 400.0;      // where the eye stands then, in metres
static CLEARER: AtomicBool = AtomicBool::new(false);      // the system asks for more contrast
static SOLID: AtomicBool = AtomicBool::new(false);        // or for nothing see-through
fn grey(level: f32, alpha: f32) -> Color32 { let level = if (0.45..0.9).contains(&level) && CLEARER.load(Relaxed) { level + 0.6 * (1.0 - level) } else { level }; let v = (level * 255.0) as u8; Color32::from_rgba_unmultiplied(v, v, v, (alpha.clamp(0.0, 1.0) * 255.0) as u8) }

/// A line of fine dots, evenly spread from end to end, each with a dark rim so it also shows on bright paint.
fn dots(p: &egui::Painter, path: &[Pos2], a: f32) {
    let long: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum(); if long < 1.0 { return; } let step = long / (long / 8.0).round().max(1.0); let mut next = 0.0;
    for w in path.windows(2) { let d = w[0].distance(w[1]); while next < d { let q = w[0].lerp(w[1], next / d); p.circle_filled(q, 2.9, grey(0.0, 0.45 * a)); p.circle_filled(q, 1.7, mark(a)); next += step; } next -= d; }
}
// Look: few dark glass parts floating over the room, rounded icons, Inter, and nothing but greys. What is active is simply lighter.
/// The outline around some points, as a rubber band would lie.
fn hull(mut all: Vec<Pos2>) -> Vec<Pos2> {
    all.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))); all.dedup(); if all.len() < 3 { return vec![]; } let n = all.len(); let mut out: Vec<Pos2> = vec![];
    for q in all.iter().chain(all[..n - 1].iter().rev()) { while out.len() > 1 && { let (a, b) = (out[out.len() - 2], out[out.len() - 1]); (b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x) <= 0.0 } { if out.last() == Some(&all[n - 1]) { break; } out.pop(); } out.push(*q); }
    out.pop(); out
}
fn accent(alpha: f32) -> Color32 { grey(INK, alpha) }
/// What marks something in the picture: lamps, their light, handles and what is chosen. White, or the yellow of radianceWeb (a setting).
fn mark(alpha: f32) -> Color32 { if YELLOW.load(Relaxed) { Color32::from_rgba_unmultiplied(0xff, 0xd2, 0x3c, (alpha.clamp(0.0, 1.0) * 255.0) as u8) } else { grey(INK, alpha) } }
const INK: f32 = 0.949;       // #f2f2f2 strongest text
const MUTED: f32 = 0.639;     // #a3a3a3 reading text
const QUIET: f32 = 0.604;     // #9a9a9a inactive; no darker, small text needs a contrast of 4.5 to 1 on the bars
const LEVEL: (f32, f32) = (-std::f32::consts::FRAC_PI_2, 0.0);      // the first view, in the start room and the examples: straight into the room from the front, the back wall like an empty canvas (Axel, 31 December 2026, after two days of a view from above)
/// How far away the room is seen at the start. Level: close enough that the frame of its opening lies just outside the window, like a canvas,
/// and only the four edges into the depth show; they run into the window's corners if it has the room's proportions. Otherwise: just far enough that all of it is in the window.
fn far(room: Vec3, mm: f32, aspect: f32, (yaw, pitch): (f32, f32)) -> f32 {
    let cam = Camera { yaw, pitch, dist: 1.0, at: Vec3::ZERO, mm }; let up = cam.lens(aspect);
    if pitch != 0.0 { return frame(room, &cam, mid(room, (yaw, pitch)), aspect).0; }
    let (high, wide) = (room.z / 2.0 / up, room.x / 2.0 / (up * aspect)); let (near, all) = (high.min(wide), high.max(wide)); let other = ((all / near - 1.0) / 0.15).clamp(0.0, 1.0);      // a room of other proportions than the window is seen whole
    // on the iPad a room much wider than the screen stays clear of the bar at the left, which takes more of an upright one; the start room still fills the screen like a canvas
    let whole = if pad::on() && wide > 1.2 * high { 1.0 / (1.0 - 2.0 * 93.0 / if aspect < 1.0 { 820.0 } else { 1180.0 }) } else { 1.03 };
    room.y / 2.0 + 0.86 * near + (whole * all - 0.86 * near) * other
}
const SCENES: [&str; 7] = ["Scene 1", "Scene 2", "Scene 3", "Scene 4", "Scene 5", "Scene 6", "Scene 7"];      // their names for the self-test
const WINDOW: (f32, f32) = (1360.0, 837.0);      // the back wall's golden rectangle
const LENS: (f32, f32) = (18.0, 85.0);
/// Seen from above and looking at `m`: how far away the whole room fits between the bars, and how much too high it then stands in the window (1: half the window).
fn frame(room: Vec3, cam: &Camera, m: Vec3, aspect: f32) -> (f32, f32) {
    let (a, up) = (cam.axes().transpose(), cam.lens(aspect)); let all: [Vec3; 8] = std::array::from_fn(|k| a * (room * vec3((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32) - m));
    let d = all.iter().map(|p| p.z + (p.x.abs() / aspect).max(p.y.abs()) / (0.77 * up)).fold(0.0, f32::max); let (low, top) = all.iter().map(|p| p.y / (d - p.z) / up).fold((f32::MAX, f32::MIN), |(l, t), y| (l.min(y), t.max(y)));
    (d, (low + top) / 2.0 - (BAR - TOP) / WINDOW.1)
}
/// The point the view looks at in the beginning: the room's middle; from above a little nearer to the eye, and so high that the room stands with equal air under the upper and over the lower bar.
fn mid(room: Vec3, (yaw, pitch): (f32, f32)) -> Vec3 {
    let mut m = room * 0.5; if pitch == 0.0 { return m; } m += vec3(0.1 * room.x * yaw.cos(), 0.1 * room.y * yaw.sin(), 0.0); let (cam, aspect) = (Camera { yaw, pitch, dist: 1.0, at: Vec3::ZERO, mm: 35.0 }, WINDOW.0 / WINDOW.1);
    for _ in 0..6 { let (d, off) = frame(room, &cam, m, aspect); m.z += off * d * cam.lens(aspect) / pitch.cos(); } m
}
const M: f32 = 16.0;          // from the window's edge to the floating parts
const BAR: f32 = 62.0;        // height of the bar at the bottom
const TOP: f32 = 50.0;        // height of the bars at the top, and width of one button in them
const TOOL: f32 = 56.0;       // width of one tool
const GAP: f32 = 18.0;        // between the tools and Edit
const AIR: [f32; 3] = [13.0, 4.0, 6.0];      // more beside a thin line, where what stands there is narrower than a tool: before the sign of size, after the slider of strength, before undo. So every line has 27 points free on both sides (Axel, 31 December 2026)
const STEP: f32 = 44.0;       // width of undo, of redo and of the button between the sliders
const SLIDE: f32 = 146.0;     // width of one slider with its sign
const SHORT: f32 = 100.0;     // the same while one paints
const SIDE: f32 = 256.0;      // width of the panel that opens above the bar
const SIZE: f32 = 0.55; const STRENGTH: f32 = 0.5;       // where the two sliders stand in a new painting
const PAD: f32 = 20.0;        // inside the panel
/// Line drawings on a 24 x 24 field: M start, L line, C curve, Z close, O circle (centre, radius), D dot.
fn drawing(name: &str) -> &'static str {
    match name {
        "Pipette" => "M 13.5 7.5 L 4 17 C 3 18 3 19 3 21 C 5 21 6 21 7 20 L 16.5 10.5 M 13.5 7.5 L 17.5 3.5 C 18.4 2.4 20 2.3 20.9 3.1 C 21.7 4 21.6 5.6 20.5 6.5 L 16.5 10.5 M 11.5 5.5 L 18.5 12.5",
        "Brush" => "M 20 4 C 15 6 11 10 9.3 13 M 20 4 C 18 9 14 13 11 14.7 M 9.3 13 C 5.5 12.6 5.7 16.6 3.5 19.5 C 7 20.6 11.9 19 11 14.7 C 10.7 13.8 10.1 13.2 9.3 13",
        "Blur" => "M 12 3.4 C 9.4 7.6 6 11 6 14.6 C 6 18 8.6 20.6 12 20.6 C 15.4 20.6 18 18 18 14.6 C 18 11 14.6 7.6 12 3.4 M 9 14.8 C 9.2 16.6 10.3 17.6 12 17.8",
        "Downlight" => "M 3.6 4.4 L 20.4 4.4 M 8.2 4.4 L 8.2 7.8 L 15.8 7.8 L 15.8 4.4 M 8.2 11 L 6.6 19.8 M 12 11 L 12 20.2 M 15.8 11 L 17.4 19.8",
        "Spot" => "M 3.6 3.4 L 20.4 3.4 M 6.925 6.607 L 6.925 3.4 M 4.14 8.558 L 9.71 4.657 L 11.66 7.442 L 6.09 11.34 L 4.14 8.558 M 7.811 13.8 L 10.71 20.56 M 10.6 11.85 L 14.95 18.08 M 13.38 9.9 L 18.74 14.94",
        "Wallwasher" => "M 4.6 20.6 L 4.6 3.4 L 20.4 3.4 M 13.2 3.4 L 13.2 6.8 L 20.4 6.8 L 20.4 3.4 M 11.74 7.3 L 6.502 11.33 M 14.12 9.441 L 9.772 14.27 M 16.5 11.58 L 13.04 17.22",
        "Line" => "M 3.4 5.6 L 20.6 5.6 L 20.6 8.8 L 3.4 8.8 L 3.4 5.6 M 6.4 12.2 L 6.4 16.6 M 12 12.2 L 12 19 M 17.6 12.2 L 17.6 16.6",
        "Pendant" => "M 12 3.2 L 12 8.6 M 4.8 15.6 C 5.4 6.4 18.6 6.4 19.2 15.6 L 4.8 15.6 M 9.8 18.4 C 10.8 20 13.2 20 14.2 18.4",
        "Anew" => "M 19.2 12 C 19.2 16 16 19.2 12 19.2 C 8 19.2 4.8 16 4.8 12 C 4.8 8 8 4.8 12 4.8 C 14.6 4.8 16.8 6 18.2 8 M 18.8 4 L 18.5 8.3 L 14.2 8",
        "Bulb" => "M 9.4 16.4 C 9.4 14.4 6.6 13 6.6 9.4 C 6.6 2.2 17.4 2.2 17.4 9.4 C 17.4 13 14.6 14.4 14.6 16.4 L 9.4 16.4 M 10 19.6 L 14 19.6",
        "Words" => "M 4 5 L 20 5 L 20 16 L 12.4 16 L 8.4 19.8 L 8.4 16 L 4 16 L 4 5 M 8 9 L 16 9 M 8 12.2 L 13 12.2",
        "Open" => "M 7.4 10 L 12 14.4 L 16.6 10", "Close" => "M 7.4 14.2 L 12 9.8 L 16.6 14.2",
        "Fill" => "M 11 3.5 L 18.8 11.3 C 19.4 11.9 19.4 12.5 18.8 13.1 L 12.4 19.2 C 11.4 20.2 10.2 20.2 9.2 19.2 L 4.3 14.3 C 3.3 13.3 3.3 12.1 4.3 11.1 L 11 4.6 M 3.8 12.8 L 19 12.8 M 20.6 15.6 C 19.5 17.2 19.1 18 19.1 18.8 C 19.1 20.6 22.1 20.6 22.1 18.8 C 22.1 18 21.7 17.2 20.6 15.6",
        "Gradient" => "M 6.4 4 L 17.6 4 C 19.2 4 20 4.8 20 6.4 L 20 17.6 C 20 19.2 19.2 20 17.6 20 L 6.4 20 C 4.8 20 4 19.2 4 17.6 L 4 6.4 C 4 4.8 4.8 4 6.4 4 M 4 6.8 L 20 6.8 M 4 10 L 20 10 M 4 14.4 L 20 14.4",
        "Erase" => "M 9 19.5 L 4.6 15.1 C 3.7 14.2 3.7 13.2 4.6 12.3 L 12.5 4.4 C 13.4 3.5 14.4 3.5 15.3 4.4 L 19.6 8.7 C 20.5 9.6 20.5 10.6 19.6 11.5 L 11.6 19.5 L 9 19.5 M 8.4 8.5 L 15.5 15.6 M 11.6 19.5 L 20 19.5",
        "Box" => "M 12 3.5 L 19.5 7.6 L 19.5 16.4 L 12 20.5 L 4.5 16.4 L 4.5 7.6 L 12 3.5 M 4.5 7.6 L 12 11.8 L 19.5 7.6 M 12 11.8 L 12 20.5",
        "Painting" => "M 3.5 5 L 20.5 5 L 20.5 19 L 3.5 19 L 3.5 5 M 6.8 16 L 10.6 10.6 L 13.4 14.2 L 15 12.4 L 17.4 16 L 6.8 16 O 15.8 8.8 1.1",
        "Window" => "M 5 3.5 L 19 3.5 L 19 20.5 L 5 20.5 L 5 3.5 M 12 3.5 L 12 20.5 M 5 12 L 19 12",
        "Ball" => "O 12 12 8.2 M 4.2 13.4 C 8 16.6 16 16.6 19.8 13.4",
        "Person" => "O 12 5.6 2.4 M 7.6 14.2 C 7.6 9.4 16.4 9.4 16.4 14.2 M 9.8 12.6 L 9.8 20.5 M 14.2 12.6 L 14.2 20.5",
        "Turn round" => "O 12 12 8.2 M 12 3.8 L 12 20.2 M 14.4 5 L 14.4 19 M 16.8 6.8 L 16.8 17.2 M 19 9 L 19 15",
        "Remove" => "M 4.5 6.5 L 19.5 6.5 M 9.5 6.5 L 9.5 4 L 14.5 4 L 14.5 6.5 M 6.5 6.5 L 7.4 20 L 16.6 20 L 17.5 6.5 M 10.2 10 L 10.4 16.6 M 13.8 10 L 13.6 16.6",
        "Add" => "M 12 5 L 12 19 M 5 12 L 19 12",
        "Lines" => "M 3.8 4.6 L 20.2 4.6 L 20.2 19.4 L 3.8 19.4 L 3.8 4.6 M 8.6 8.8 L 15.4 8.8 L 15.4 14.6 L 8.6 14.6 L 8.6 8.8 M 3.8 4.6 L 8.6 8.8 M 20.2 4.6 L 15.4 8.8 M 20.2 19.4 L 15.4 14.6 M 3.8 19.4 L 8.6 14.6",
        "Edit" => "M 8.7 14 L 8.7 4.9 C 8.7 2.9 11.7 2.9 11.7 4.9 L 11.7 11.4 M 11.7 10.6 C 11.7 8.9 14.5 8.9 14.5 10.6 L 14.5 12 M 14.5 11.3 C 14.5 9.7 17.2 9.7 17.2 11.3 L 17.2 12.7 M 17.2 12.2 C 17.2 10.8 19.8 10.8 19.8 12.2 L 19.8 15.4 C 19.8 19 17.6 21 14.2 21 L 13.2 21 C 10.8 21 9.6 19.9 8.4 18.2 L 5.2 13.8 C 4.2 12.3 6.1 11 7.3 12.3 L 8.7 14",
        "Analysis" => "O 6.9 14.4 3.7 O 17.1 14.4 3.7 M 10.6 13.8 C 11.2 12.6 12.8 12.6 13.4 13.8 M 3.3 13.4 L 5.4 7.2 C 5.7 6.3 6.6 6 7.6 6.5 M 20.7 13.4 L 18.6 7.2 C 18.3 6.3 17.4 6 16.4 6.5",
        "Display" => "O 9.4 9.4 5.8 D 17.50 9.58 0.95 D 19.62 11.70 0.95 D 20.40 14.60 0.95 D 19.62 17.50 0.95 D 17.50 19.62 0.95 D 14.60 20.40 0.95 D 11.70 19.62 0.95 D 9.58 17.50 0.95",
        "Grid" => "M 4.5 4.5 L 19.5 4.5 L 19.5 19.5 L 4.5 19.5 L 4.5 4.5 M 9.5 4.5 L 9.5 19.5 M 14.5 4.5 L 14.5 19.5 M 4.5 9.5 L 19.5 9.5 M 4.5 14.5 L 19.5 14.5",
        "Values" => "O 6 6 0.9 O 12 6 0.9 O 18 6 0.9 O 6 12 0.9 O 12 12 0.9 O 18 12 0.9 O 6 18 0.9 O 12 18 0.9 O 18 18 0.9",
        "Uplight" => "M 3.6 19.6 L 20.4 19.6 M 8.2 19.6 L 8.2 16.2 L 15.8 16.2 L 15.8 19.6 M 8.2 13 L 6.6 4.2 M 12 13 L 12 3.8 M 15.8 13 L 17.4 4.2",
        "Contours" => "M 4 13.2 C 3 8 7.4 3.8 12.6 4 C 17.8 4.2 21 8 20.4 12.6 C 19.8 17.4 15.8 20.4 11.4 20 C 7.4 19.6 4.6 17 4 13.2 M 7.4 13 C 6.8 9.8 9.4 7.2 12.6 7.4 C 15.6 7.6 17.4 9.8 17 12.4 C 16.6 15.2 14.2 16.8 11.6 16.6 C 9.4 16.4 7.8 15 7.4 13 O 12.2 12 1.5",
        "Missed" => "O 12 12 8.2 M 7.6 10.2 L 16.4 10.2 M 7.6 13.8 L 16.4 13.8 M 14.4 7.2 L 9.6 16.8",
        "Duplicate" => "M 8.5 8.5 L 20 8.5 L 20 20 L 8.5 20 L 8.5 8.5 M 5.6 15.5 L 4 15.5 L 4 4 L 15.5 4 L 15.5 5.6",
        "Undo" => "M 8.5 4.8 L 4.4 8.9 L 8.5 13 M 4.4 8.9 L 14.2 8.9 C 21.4 8.9 21.4 19 14.2 19 L 9 19",
        "Redo" => "M 15.5 4.8 L 19.6 8.9 L 15.5 13 M 19.6 8.9 L 9.8 8.9 C 2.6 8.9 2.6 19 9.8 19 L 15 19",
        "Menu" => "M 4.5 7 L 19.5 7 M 4.5 12 L 19.5 12 M 4.5 17 L 19.5 17",
        "Settings" => "M 4 8 L 12.6 8 O 15.4 8 2.8 M 18.2 8 L 20 8 M 4 16 L 5.8 16 O 8.6 16 2.8 M 11.4 16 L 20 16",
        _ => "",
    }
}
/// Draws an icon in thin lines with round ends. Its name shows when the pointer rests on it.
fn icon(p: &egui::Painter, name: &str, c: Pos2, ink: Color32) { icon_of(p, name, c, ink, 21.0); }
fn icon_of(p: &egui::Painter, name: &str, c: Pos2, ink: Color32, size: f32) {
    let line = Stroke::new(1.6, ink); let k = size / 24.0; let at = |x: f32, y: f32| c + vec2(x - 12.0, y - 12.0) * k;
    let end = |run: &mut Vec<Pos2>| if run.len() > 1 { for q in [run[0], run[run.len() - 1]] { p.circle_filled(q, 0.8, ink); } p.add(Shape::line(std::mem::take(run), line)); } else { run.clear(); };
    let mut parts = drawing(name).split(' ').peekable(); let mut run: Vec<Pos2> = vec![];
    while let Some(what) = parts.next() {
        let mut v = vec![]; while let Some(n) = parts.peek().and_then(|s| s.parse::<f32>().ok()) { v.push(n); parts.next(); }
        match what {
            "M" => { end(&mut run); run.push(at(v[0], v[1])); }
            "L" => run.push(at(v[0], v[1])),
            "C" => { let (a, b, c, d) = (run[run.len() - 1], at(v[0], v[1]), at(v[2], v[3]), at(v[4], v[5]));
                let fine = (6.0 * p.ctx().pixels_per_point()).round().clamp(12.0, 48.0); for i in 1..=fine as usize { let t = i as f32 / fine;      // more pieces when the interface is drawn larger, or the curve shows corners
                    let u = 1.0 - t; run.push((a.to_vec2() * u * u * u + b.to_vec2() * 3.0 * u * u * t + c.to_vec2() * 3.0 * u * t * t + d.to_vec2() * t * t * t).to_pos2()); } }
            "O" => { p.circle_stroke(at(v[0], v[1]), v[2] * k, line); }
            "D" => { p.circle_filled(at(v[0], v[1]), v[2] * k, ink); }
            _ => {}
        }
    }
    end(&mut run);
}
/// Where the metre cells of a side have their middles, from its corner on. from: where that corner lies, way: 1 or -1, whether the side runs up or down from there.
/// A narrow rest at the end gets none; n: only every n-th cell.
fn middles(from: f32, way: f32, long: f32, n: i32) -> Vec<f32> {
    let (a, b) = (from.min(from + way * long), from.max(from + way * long));
    (a.floor() as i32..b.ceil() as i32).filter(|k| k.rem_euclid(n) == n / 2).filter_map(|k| { let (p, q) = (a.max(k as f32), b.min(k as f32 + 1.0)); (q - p > 0.4 || q - p > 0.99 * long).then(|| ((p + q) / 2.0 - from) * way) }).collect()
}
/// Does the outline around these points meet the rectangle? Two shapes without dents are apart exactly if a straight line fits between them, and one along an edge is enough.
fn meets(points: &[Pos2], r: egui::Rect) -> bool {
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]; let apart = |n: egui::Vec2| { let span = |all: &[Pos2]| all.iter().map(|p| p.to_vec2().dot(n)).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v))); let ((a, b), (c, d)) = (span(points), span(&corners)); b < c || d < a };
    !(apart(vec2(1.0, 0.0)) || apart(vec2(0.0, 1.0)) || points.iter().enumerate().any(|(k, p)| points[..k].iter().any(|q| apart((*p - *q).rot90()))))
}
/// Dark glass that floats over the room.
fn glass(p: &egui::Painter, r: egui::Rect, a: f32) {
    pane(p, r, if r.height() <= BAR { r.height() / 2.0 } else { 28.0 }, 0.0, a);
}
/// A small switch, 30 by 16 points.
fn switch(p: &egui::Painter, k: egui::Rect, on: bool, a: f32) { p.rect_filled(k, 8.0, grey(if on { 0.80 } else { 0.27 }, a)); p.circle_filled(pos2(if on { k.right() - 8.0 } else { k.left() + 8.0 }, k.center().y), 5.5, grey(if on { 0.11 } else { MUTED }, a)); }
/// more: how much lighter than usual, for the lights menu while it breathes or under the pointer.
/// Frosted glass: the room shines through, very blurred; lamps, numbers and lines behind it don't, or they would lie among the words.
fn pane(p: &egui::Painter, r: egui::Rect, round: f32, more: f32, a: f32) {
    if a < 0.01 { return; } let clear = CLEARER.load(Relaxed); let deep = a > 1.0;      // panels with a lot to read are a little denser
    p.add(egui_wgpu::Callback::new_paint_callback(r.expand(1.0), view::Frost { rect: r, round, more, clear: if clear || SOLID.load(Relaxed) { 0.0 } else if deep { 0.16 } else { 0.30 }, a: a.min(1.0), place: Default::default() }));
    p.rect_stroke(r, round, Stroke::new(1.0, grey(1.0, if clear { 0.5 } else { 0.09 + 1.5 * more } * a)), egui::StrokeKind::Inside);
}
/// Words that only tell something: no pill (that is for what can be clicked), just a soft darkness behind them so they stay readable over the room.
/// Two parts, the second quieter; the whole is kept inside `within`.
fn lux(e: f32) -> String { format!("{e:.0} lux") }
fn hint(p: &egui::Painter, at: Pos2, hangs: egui::Align2, says: &str, more: &str, within: egui::Rect, a: f32) { if TIPS.load(Relaxed) && !pad::HUSH.load(Relaxed) { note(p, at, hangs, says, &pad::keyless(more), within, a); } }
fn note(p: &egui::Painter, at: Pos2, hangs: egui::Align2, says: &str, more: &str, within: egui::Rect, a: f32) {
    let (g, h) = (p.layout_no_wrap(says.into(), medium(), grey(INK, a)), p.layout_no_wrap(more.into(), text(), grey(MUTED, a))); let gap = if g.size().x > 0.0 && h.size().x > 0.0 { 8.0 } else { 0.0 }; let size = vec2(g.size().x + gap + h.size().x, g.size().y.max(h.size().y));
    let half = size.x / 2.0 + 10.0; let c = hangs.anchor_size(at, size).center(); let c = pos2(c.x.clamp(within.left() + half, (within.right() - half).max(within.left() + half)), c.y); let r = egui::Rect::from_center_size(c, size);
    p.add(egui::Shadow { offset: [0, 0], blur: 26, spread: 2, color: Color32::from_black_alpha((150.0 * a) as u8) }.as_shape(r, 8.0));
    let (gy, hx, hy) = (c.y - g.size().y / 2.0, r.left() + g.size().x + gap, c.y - h.size().y / 2.0); p.galley(pos2(r.left(), gy), g, Color32::WHITE); p.galley(pos2(hx, hy), h, Color32::WHITE);
}
fn describe(spec: &Spec) -> String { serde_json::to_string(spec).expect("room as text") }
// Two sizes only, and one bolder weight for what is active or a heading.
fn medium() -> egui::FontId { egui::FontId::new(13.0, egui::FontFamily::Name("medium".into())) }
fn text() -> egui::FontId { egui::FontId::proportional(13.0) }
fn small() -> egui::FontId { egui::FontId::proportional(11.0) }

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let script = script::Script::from_env(); let film = script.as_ref().is_some_and(|s| s.film.is_some()); let old = script.is_some() && !film && !matches!(std::env::var("LUXPAINT_TEST_BUILD").as_deref(), Ok("2" | "3" | "4" | "5" | "6" | "8" | "9" | "10" | "11" | "12" | "13" | "14" | "15" | "16" | "17" | "18" | "19" | "20" | "21" | "22" | "23" | "24" | "25" | "26" | "27" | "28" | "29" | "30" | "31" | "37" | "32"));      // most of the self-test plays in the Cornell box, seen from the corner: it needs to see the tops of things
        let spec = if old { Spec::cornell() } else { Spec::default() }; let room = Arc::new(Room::build(&spec));
        let state = cc.wgpu_render_state.as_ref().expect("a graphics chip that wgpu can use");
        state.renderer.write().callback_resources.insert(view::View::new(state, &room));
        cc.egui_ctx.set_theme(egui::Theme::Dark); cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);      // `sized` does it, within limits, and Command 0 is the whole room
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("Inter".into(), Arc::new(egui::FontData::from_static(include_bytes!("../fonts/Inter-Regular.ttf"))));
        fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "Inter".into()); fonts.families.insert(egui::FontFamily::Monospace, vec!["Inter".into()]);      // the window library's own fonts are left out: 1.2 MB nobody sees
        fonts.font_data.insert("Inter Medium".into(), Arc::new(egui::FontData::from_static(include_bytes!("../fonts/Inter-Medium.ttf"))));
        fonts.families.insert(egui::FontFamily::Name("medium".into()), vec!["Inter Medium".into(), "Inter".into()]);
        fonts.font_data.insert("Inter SemiBold".into(), Arc::new(egui::FontData::from_static(include_bytes!("../fonts/Inter-SemiBold-ascii.ttf")))); fonts.families.insert(egui::FontFamily::Name("title".into()), vec!["Inter SemiBold".into(), "Inter".into()]); fonts.font_data.insert("Inter Light".into(), Arc::new(egui::FontData::from_static(include_bytes!("../fonts/Inter-Light-ascii.ttf")))); fonts.families.insert(egui::FontFamily::Name("light".into()), vec!["Inter Light".into(), "Inter".into()]);      // both only for the card under About
        cc.egui_ctx.set_fonts(fonts);
        let ctx = cc.egui_ctx.clone();
        let prefs = prefs::Prefs::load(); let lens = rules::kept_number("lens", 35.0).clamp(LENS.0, LENS.1); let front = if old { (-1.98, 0.34) } else { LEVEL };
        let cam = Camera { yaw: front.0, pitch: front.1, dist: if old { 1.6 * far(room.size, lens, WINDOW.0 / WINDOW.1, LEVEL) } else { far(room.size, lens, WINDOW.0 / WINDOW.1, front) }, at: mid(room.size, if old { LEVEL } else { front }), mm: lens };
        system::menu(&cc.egui_ctx); let file = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.extension().is_some_and(|e| e == "lxp"));
        let mut app = Self {
            sizing: None, file: None, example: None, unsaved: false, pending: None, notice: None, heavy: None, leaving: false, titled: String::new(), menu: false, scenes: vec![], listing: None, still: false, looked: -9.0, wish: Default::default(), helping: false, pipette: None, choosing: false, showing: false, half: None, cut: None, soften: false, hold: None, near: None, over: None,
            soft: room.soft(), painting: Painting::new(&room), undo: vec![], redo: vec![], dirty: true, tool: Tool::Brush, mode: Mode::Add, size: SIZE, strength: STRENGTH, exposure: 0.5, white: colour::WHITE, panels: [false; 6], veiled: false,
            cam, goal: cam, home: false, pivot: cam.at, moved: -9.0, stroke: None, orbiting: false, panning: false, fly: Vec3::ZERO, engine: Engine::start(describe(&spec), move || ctx.request_repaint()), ready: false, flat: { let f = FLAT.load(Relaxed) as u8 as f32; FLATTER.store(f.to_bits(), Relaxed); f }, ratio: Default::default(), fingers: Default::default(), spare: vec![], cover: None, greeting: if script.is_some() { std::env::var_os("LUXPAINT_GREET").is_some() } else { prefs.is(prefs::On::Splash) }, export: None, wrote: None, trouble: None, job: 0, waiting: false, solving: false, ring: 0.0, busy: false, ruling: false,
            stage: String::new(), words: String::new(), lights: vec![], drawn: vec![], answer: None, shown: vec![0.0; 3 * room.pos.len()], placed: None, asked: Arc::new(Painting::new(&room)), based: Arc::new(Painting::new(&room)), sharp: None, packed: Default::default(), tick: 0, fact: Default::default(), plain: 1.0, to_answer: 0.0, to_miss: 0.0, to_lux: 0.0, to_contours: 0.0, range: 1.0, ink: 1.0, calm: 0.0, vp: Mat4::IDENTITY,
            area: egui::Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0)), spots: vec![], script, front, first: front, air: 1.0, shape: WINDOW.0 / WINDOW.1, room, spec, restart: None, resizing: None, polishing: false, options: false,
            pool: vec![], clean: false, fade: 0.0, page: Page::Paint, prefs, over_it: Over::just(if old { View::Drawing } else { View::Render }), habits: rules::load(), panel: 200.0, painted: false, grab: None, chosen: None, side: None, tapped: None, snap: 0.1, to_cells: 0.0, to_values: 0.0, to_lamps: 1.0, turned: (Over::just(View::Render), 9.0), focus: None, applied: (vec![], -99.0), debug: option_env!("LUXPAINT_PUBLIC").is_none() && (std::env::var_os("LUXPAINT_IES").is_some() || std::env::var_os("LUXPAINT_TEST").is_none()), ies: rules::ies_folder(), stroked: None, misfit: false, turning: 0, guest: false, enough: false, daylight: None, redim: false, tuning: false, shelf: vec![], picked: None, last_id: 0,
        };
        if let Some(f) = file { app.open(f); } app
    }

    /// The light on show now belongs to another painting. Nothing jumps: what was shown as fresh paint until now becomes part of it, and eases to the new answer.
    fn rebase(&mut self, on: Arc<Painting>) {
        for (i, (new, old)) in on.light.iter().zip(&self.based.light).enumerate() { if new != old { for v in &mut self.shown[3 * i..3 * i + 3] { *v = (*v + new - old).max(0.0); } } }
        self.based = on; self.sharp = None;
    }
    fn mid(&self) -> Vec3 { mid(self.room.size, self.front) }
    fn eye(&self) -> Vec3 { self.cam.eye() }
    /// The light to be seen, in red, green and blue for every patch.
    fn shining(&self) -> Vec<f32> { let mut all: Vec<f32> = self.shown.iter().enumerate().map(|(k, v)| (v + self.painting.light[k / 3] - self.based.light[k / 3]).max(0.0)).collect(); self.room.glow(&self.spec, &mut all); all }
    /// What the drawing shows: the painting, or in the calm drawing (`clean`) only the light in the hand, softly fading.
    fn wished(&self) -> (std::borrow::Cow<'_, [f32]>, std::borrow::Cow<'_, [f32]>) {
        if !self.clean { return ((&self.painting.light[..]).into(), (&self.painting.decided[..]).into()); }
        let mut light = self.pool.clone(); light.resize(self.painting.light.len(), 0.0); let most = light.iter().copied().fold(1e-6, f32::max); let decided: Vec<f32> = light.iter().map(|v| ((v / most - 0.02) / 0.3).clamp(0.0, 1.0)).collect(); (light.into(), decided.into())
    }
    /// Whether there is light without any lamp. `daylight` is what the windows alone give, as far as it is known for this room; `redim`: they were made brighter or darker since.
    fn daylit(&self) -> bool { self.daylight.is_some() && self.spec.days().iter().any(|d| *d > 0.0) }
    fn aspect(&self) -> f32 { self.area.width() / self.area.height().max(1.0) }
    fn matrix(&self) -> Mat4 { self.cam.matrix(self.aspect()) }
    /// The line of sight through a point of the window.
    fn sight(&self, p: Pos2) -> (Vec3, Vec3) {
        let q = (p - self.area.min) / self.area.size(); let (ahead, k, a) = (-self.cam.way(), self.cam.long(self.aspect()), self.cam.axes()); let by = a.x_axis * ((q.x * 2.0 - 1.0) * k * self.aspect()) + a.y_axis * ((1.0 - q.y * 2.0) * k);
        if flatness() >= 1.0 { (self.eye() + by * AWAY, ahead) } else { (self.eye(), (ahead + by).normalize()) }
    }
    fn project(&self, p: Vec3) -> Option<Pos2> {
        let c = self.vp * p.extend(1.0);
        (c.w > 0.05).then(|| self.area.min + vec2((c.x / c.w * 0.5 + 0.5) * self.area.width(), (0.5 - c.y / c.w * 0.5) * self.area.height()))
    }
    fn pick(&self, p: Pos2) -> Option<Hit> { let (eye, d) = self.sight(p); self.room.pick(eye, d) }
    fn sideways(&self) -> Vec3 { self.cam.right() }
    fn radius(&self) -> f32 { ease(self.size, 0.12, 2.2) }
    fn lux(&self) -> f32 { ease(self.strength, 15.0, 900.0) }

    fn moment(&self) -> Moment { Moment { spec: self.spec.clone(), painting: self.painting.clone(), placed: self.placed.clone() } }
    fn remember(&mut self) { self.unsaved = true; self.stroked = None; self.undo.push(self.moment()); if self.undo.len() > 100 { self.undo.remove(0); } self.redo.clear(); }
    fn step_back(&mut self, forward: bool) {
        let now = self.moment(); let (from, to) = if forward { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let Some(m) = from.pop() else { return }; to.push(now); self.unsaved = true; self.misfit = false; self.become_(m);
    }
    /// Everything as it was, or as it is in a file.
    /// Paintings of before 30 December 2026 don't say how many lumens their lights give.
    fn ask_lumens(&self) {
        let Some(p) = self.placed.as_ref().filter(|p| self.ready && !self.solving && !self.waiting && p.lights.iter().any(|l| l.lumens.is_none())) else { return }; let n = p.lights.iter().map(|l| l.of + 1).max().unwrap_or(0);
        let strong: Vec<f32> = (0..n).map(|i| p.lights.iter().find(|l| l.of == i).map_or(0.0, |l| l.strength)).collect(); self.engine.solve((format!("{{\"id\":{},\"floats\":0,\"tell\":true,\"palette\":{},\"shelf\":{},\"plan\":{},\"strengths\":{strong:?}}}\n", self.job, self.palette(), self.on_shelf(), p.plan), vec![]));
    }
    fn become_(&mut self, m: Moment) {
        if m.spec != self.spec { self.rebuild(m.spec); }
        if let Some(b) = self.sharp.take() && b.light.len() == self.based.light.len() { self.based = b; }
        self.painting = m.painting; self.placed = m.placed; self.dirty = true; self.job += 1; self.solving = false; self.waiting = false; self.soften = false; self.hold = None; self.near = None; self.picked = None;
        match &self.placed {                                     // the lights go back too; only an answer that never came is asked for again
            Some(p) => { let whole = p.map.len() == 3 * self.room.pos.len(); let base = p.base.clone();      // not if the room was changed again before the engine was done
                (self.lights, self.words, self.answer) = (p.lights.clone(), p.words.clone(), whole.then(|| p.map.clone())); let again = !whole || *base != self.painting; if whole { self.rebase(base); } if again { self.solve(false); } else { self.ask_lumens(); } }
            None => { self.clear(); if self.painting.decided.iter().any(|d| *d > 0.0) || self.daylight.is_none() && !self.spec.days().is_empty() { self.solve(false); } }
        }
    }
    // ---- files, and what the menus ask for ----

    fn open(&mut self, path: PathBuf) {
        match files::open(&path) {
            Ok(f) => { self.reset(); self.wish = f.wish; self.fresh(f.moment); self.exposure = f.exposure; self.white = f.white; let [yaw, pitch, dist, x, y, z, mm] = f.view; let mm = mm.clamp(LENS.0, LENS.1); self.cam = Camera { yaw, pitch: pitch.clamp(-1.5, if FLAT.load(Relaxed) { std::f32::consts::FRAC_PI_2 } else { 1.5 }), dist: dist.clamp(1.0, 200.0), at: vec3(x, y, z), mm }; self.goal = self.cam; self.pivot = self.cam.at; self.home = false; self.file = Some(path);
                if let Some(s) = f.show { let unit = |v: f32| v.clamp(0.0, 1.0); (self.over_it, self.range, self.page, self.tool, self.mode, self.size, self.strength) = (s.over, s.range.clamp(0.1, 10.0), s.page, s.tool, s.mode, unit(s.size), unit(s.strength)); (self.front, self.home) = (s.front, s.home); self.habits = rules::sorted(s.rules); self.guest = true; self.ratio = ratio::Ratio { on: s.ratio.is_some(), at: s.ratio.map(|[p, n, _]| (p.into(), n.into())), range: s.ratio.map_or(1.0, |r| r[2][0].clamp(0.1, 10.0)), ..Default::default() }; } }
            Err(e) => self.notice = Some(e),
        }
    }
    fn fresh(&mut self, m: Moment) { self.grab = None; self.chosen = None; self.side = None; self.resizing = None; self.stroke = None; self.become_(m); self.undo.clear(); self.redo.clear(); self.unsaved = false; self.file = None; self.example = None; }
    /// Saves, and says whether it worked.
    fn save(&mut self, elsewhere: bool) -> bool {
        let path = match &self.file { Some(f) if !elsewhere => Some(f.clone()), old => { let name = old.as_ref().map_or("Untitled".into(), |f| files::bare(f, "lxp")); self.choose(Some(&name), "lxp") } };
        let Some(path) = path else { return false };
        let c = self.goal; let sheet = files::Sheet { moment: self.moment(), exposure: self.exposure, white: self.white, view: [c.yaw, c.pitch, c.dist, c.at.x, c.at.y, c.at.z, c.mm], wish: self.wish.clone(),
            show: Some(files::Show { over: self.over_it, range: self.range, ratio: self.ratio.at.filter(|_| self.ratio.on).map(|(p, n)| [p.to_array(), n.to_array(), [self.ratio.range, 0.0, 0.0]]), page: self.page, tool: self.tool, mode: self.mode, size: self.size, strength: self.strength, front: self.front, home: self.home, rules: self.habits.clone() }) };
        match files::save(&path, &sheet) { Ok(()) => { self.file = Some(path); self.unsaved = false; true } Err(e) => { self.notice = Some(e); false } }
    }
    /// A 3D file; the self-test brings its own.
    fn choose_model(&self) -> Option<PathBuf> { if self.script.is_some() { std::env::var_os("LUXPAINT_MODEL").map(PathBuf::from) } else { system::choose(None, &model::KINDS) } }
    fn choose(&self, save: Option<&str>, kind: &str) -> Option<PathBuf> { if let Some(s) = &self.script { return Some(s.folder.join(format!("test.{kind}"))); } system::choose(save, &[kind]).map(|p| if save.is_some() { files::ending(p, kind) } else { p }) }      // save: the name without an ending, the window adds it
    fn order(&mut self, ctx: &egui::Context, o: Order) {
        self.menu = false; if self.pending.is_some() || self.notice.is_some() || self.heavy.is_some() || self.greeting { return; }
        if self.unsaved && matches!(o, Order::New | Order::Open | Order::Quit | Order::Scene(_)) { self.pending = Some(o); } else { self.carry_out(ctx, o); }
    }
    fn carry_out(&mut self, ctx: &egui::Context, o: Order) {
        let busy = self.stroke.is_some() || self.sizing.is_some() || self.grab.is_some() || self.hold.is_some();
        match o {
            // everything as at the very first start, the settings and the rules too (Axel, 31 December 2026); an example or an opened painting leaves those alone
            Order::New => { self.guest = false; self.habits = rules::first(); rules::save(&self.habits); self.prefs = Default::default(); self.prefs.keep(); self.looked = -9.0; self.blank(Spec::default(), self.first, 1.0); }
            Order::Scene(k) => if let Some(p) = self.scenes.get(k as usize).cloned() { let name = files::title(&p);
                if p.extension().is_some_and(|e| e == "lxp") { self.open(p); self.file = None; }      // saving asks for a name, so the scene stays as it is
                else { match files::scene(&p) { Ok((spec, air)) => self.blank(spec, LEVEL, air), Err(e) => self.notice = Some(e) } } self.example = Some(name); }
            Order::Open => if let Some(p) = self.choose(None, "lxp") { self.open(p); },
            Order::Save | Order::SaveAs => { self.save(o == Order::SaveAs); }
            Order::Jpg => if !busy { self.save_image("jpg"); }, Order::Png => if !busy { self.save_image("png"); }, Order::Gltf => if !busy { self.save_room(ctx); },
            Order::Undo | Order::Redo => if !busy { self.step_back(o == Order::Redo); },
            Order::Settings => self.options = !self.options,
            Order::Help => { self.helping = !self.helping; self.options = false; self.menu = false; self.choosing = false; }
            Order::About => { self.greeting = true; self.helping = false; self.options = false; self.menu = false; self.choosing = false; }
            Order::Quit => { self.leaving = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            Order::Edit => if !busy { if self.page == Page::Build { self.paint(); } else { self.page = Page::Build; } },
            Order::Brush | Order::Blur | Order::Fill | Order::Gradient => if !busy { self.paint(); self.tool = match o { Order::Brush => Tool::Brush, Order::Blur => Tool::Blur, Order::Fill => Tool::Fill, _ => Tool::Gradient }; if self.mode == Mode::Undecide { self.mode = Mode::Add; } },      // a tool picked anew paints; Erase after it erases with its shape
            Order::Lighten | Order::Darken | Order::Erase => if !busy { self.paint(); self.mode = match o { Order::Lighten => Mode::Add, Order::Darken => Mode::Subtract, _ => Mode::Undecide }; if self.tool == Tool::Blur { self.tool = Tool::Brush; } },
            Order::Lamps => { let o = self.over_it.set(); o.lamps = !o.lamps; }
            Order::Contours => { let o = self.over_it.set(); o.curves = !o.curves; }
            Order::Colours => self.over_it.turn(),
            Order::Values => { let o = self.over_it.set(); o.values = !o.values; }
            Order::Grid => { let o = self.over_it.set(); o.grid = !o.grid; }
            Order::Lines => { let o = self.over_it.set(); o.lines = !o.lines; }
            Order::Larger => self.sized(ctx, 0.1), Order::Smaller => self.sized(ctx, -0.1),
            Order::Whole => { let (yaw, pitch) = self.front; let round = 2.0 * std::f32::consts::PI; self.goal.yaw = yaw + ((self.goal.yaw - yaw) / round).round() * round; self.goal.pitch = pitch; self.goal.dist = self.clear_far(self.goal.mm); self.home = true; self.focus = None; self.pivot = self.cam.at; }      // back to the front, the shorter way round
            Order::Solve => self.anew(),
        }
        ctx.request_repaint();
    }
    /// Everything the user can set, as at the very start; only the user's own rules stay, those of an opened painting go with it.
    fn reset(&mut self) {
        self.wish = Default::default(); self.exposure = 0.5; self.white = colour::WHITE; self.range = 1.0; self.ratio = Default::default(); self.over_it = Over::just(View::Render); self.paint(); (self.tool, self.mode, self.size, self.strength) = (Tool::Brush, Mode::Add, SIZE, STRENGTH);
        self.soften = false; self.near = None; self.over = None; self.picked = None; self.tuning = false; self.misfit = false; self.applied = (vec![], -99.0); self.choosing = false; self.ruling = false; self.helping = false; self.options = false; self.showing = false; self.focus = None;
        self.goal.mm = 35.0; rules::keep_number("lens", 35.0); if std::mem::take(&mut self.guest) { self.habits = rules::load(); }
    }
    /// A new painting in this room.
    /// An empty room, first seen from `front`; air: how many times further away than usual.
    fn blank(&mut self, spec: Spec, front: (f32, f32), air: f32) { self.reset(); (self.front, self.air) = (front, air); let painting = Painting::new(&Room::build(&spec)); self.fresh(Moment { spec, painting, placed: None }); self.face(35.0); }
    /// A tool in the hand again.
    fn paint(&mut self) { self.page = Page::Paint; self.chosen = None; self.side = None; }
    /// The whole room from the front, at once.
    fn face(&mut self, mm: f32) { self.goal = Camera { yaw: self.front.0, pitch: self.front.1, dist: self.air * far(self.room.size, mm, self.aspect(), self.front), at: self.mid(), mm }; self.cam = self.goal; self.pivot = self.cam.at; self.home = false; self.fly = Vec3::ZERO; }
    /// Before anything else in a frame: menus, dropped files, the window's close button and title, and what the system wishes for.
    fn desk(&mut self, ctx: &egui::Context) {
        for o in system::picked() { self.order(ctx, o); }
        let (paint, o) = (self.page == Page::Paint, *self.over_it.now());
        system::mark(&[(Order::Edit, !paint), (Order::Colours, self.over_it.reads()), (Order::Lamps, o.lamps), (Order::Grid, o.grid), (Order::Values, o.values), (Order::Contours, o.curves), (Order::Lines, o.lines),
            (Order::Brush, paint && self.tool == Tool::Brush), (Order::Blur, paint && self.tool == Tool::Blur), (Order::Fill, paint && self.tool == Tool::Fill), (Order::Gradient, paint && self.tool == Tool::Gradient), (Order::Lighten, paint && self.mode == Mode::Add), (Order::Darken, paint && self.mode == Mode::Subtract), (Order::Erase, paint && self.mode == Mode::Undecide)]);
        let (now, close, dropped) = ctx.input(|i| (i.time, i.viewport().close_requested(), i.raw.dropped_files.first().cloned()));
        #[cfg(target_arch = "wasm32")]      // there it takes a moment until a file has been read
        let dropped = { system::unsaved(self.unsaved); if let Some(f) = dropped.as_ref().and_then(|f| f.web_file()) { system::dropped(f); } system::arrived().pop().and_then(|(p, dropped)| if dropped || model::KINDS.iter().any(|k| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(k))) { Some(p) } else { self.open(p); None }) };
        #[cfg(not(target_arch = "wasm32"))]
        let dropped = dropped.map(|f| f.path().to_path_buf());
        if let Some(p) = dropped { if p.extension().is_some_and(|e| model::KINDS.iter().any(|k| e.eq_ignore_ascii_case(k))) { self.load(&p); } else if self.unsaved { self.notice = Some("Save this painting first, then drop the other one again.".into()); } else { self.open(p); } }
        if close && self.unsaved && !self.leaving && self.script.is_none() { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); self.pending = Some(Order::Quit); }
        if now - self.looked > 1.0 { self.looked = now; let (still, clearer, solid) = system::wishes(); self.still = still || self.prefs.is(prefs::On::Still); CLEARER.store(clearer, Relaxed); SOLID.store(solid, Relaxed); if self.pending.is_none() { let all = files::scenes(); if all != self.scenes { system::scenes(&all.iter().map(|p| files::title(p)).collect::<Vec<_>>()); self.scenes = all; } } }
        let name = self.file.as_ref().and_then(|f| f.file_stem()).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned()); let title = format!("{name}{} \u{2013} Luxpaint", if self.unsaved { " (edited)" } else { "" });
        if title != self.titled { ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone())); self.titled = title; }
    }
    /// A question or a message in the middle of the window; nothing else can be touched meanwhile.
    fn question(&mut self, ui: &egui::Ui) {
        let (head, more, names): (String, &str, &[&'static str]) = if let Some(n) = &self.notice { (n.clone(), "", &["OK"]) } else if let Some(l) = &self.heavy { (format!("\u{201c}{}\u{201d} has {} triangles.", l.model.0.name, model::thousands(l.found)), "Luxpaint will get slower with it.", &["Cancel", "Load Anyway"]) } else if self.pending.is_some() { ("Save this painting first?".into(), "Otherwise the changes are lost.", &["Don\u{2019}t Save", "Cancel", "Save"]) } else { return };
        ui.interact(self.area, ui.scope_id().with("behind"), Sense::click_and_drag()); let p = ui.painter(); p.rect_filled(self.area, 0.0, Color32::from_black_alpha(120));
        let g = p.layout(head, medium(), grey(INK, 1.0), 300.0); let b = egui::Rect::from_center_size(self.area.center(), vec2(360.0, g.size().y + if more.is_empty() { 92.0 } else { 114.0 })); glass(p, b, 1.15);
        let low = b.top() + 24.0 + g.size().y; p.galley(pos2(b.left() + 24.0, b.top() + 22.0), g, Color32::WHITE); p.text(pos2(b.left() + 24.0, low + 13.0), egui::Align2::LEFT_CENTER, more, text(), grey(MUTED, 1.0));
        let mut hit = None; let mut x = b.right() - 20.0;
        for (k, name) in names.iter().enumerate().rev() {
            let main = k + 1 == names.len(); let g = p.layout_no_wrap((*name).into(), if main { medium() } else { text() }, Color32::PLACEHOLDER); let q = egui::Rect::from_min_max(pos2(x - g.size().x - 30.0, b.bottom() - 48.0), pos2(x, b.bottom() - 18.0));
            let s = ui.interact(q, ui.scope_id().with(("answer", *name)), Sense::click()); self.spots.push((*name, q.center())); p.rect_filled(q, 15.0, if main { grey(INK, 1.0) } else { grey(1.0, if s.hovered() { 0.16 } else { 0.09 }) });
            p.galley(q.center() - g.size() / 2.0, g, grey(if main { 0.086 } else { INK }, 1.0)); if s.clicked() { hit = Some(*name); } x = q.left() - 8.0;
        }
        if ui.input(|i| i.key_pressed(Key::Enter)) { hit = names.last().copied(); } if ui.input(|i| i.key_pressed(Key::Escape)) { hit = Some("Cancel"); }
        let Some(hit) = hit else { return }; if self.notice.take().is_some() { return; } if let Some(l) = self.heavy.take() { if hit == "Load Anyway" { self.bring(l); } return; }
        let Some(o) = self.pending.take() else { return }; if hit == "Don\u{2019}t Save" || (hit == "Save" && self.save(false)) { self.unsaved = false; self.carry_out(ui.ctx(), o); }
    }

    fn clear(&mut self) { self.rebase(Arc::new(Painting::new(&self.room))); self.answer = Some(self.daylight.clone().unwrap_or_else(|| Arc::new(vec![0.0; 3 * self.room.pos.len()]))); self.lights.clear(); self.words.clear(); }
    /// A new room: shown at once, while the light engine starts again a moment after the last change. The lights stay.
    fn rebuild(&mut self, spec: Spec) {
        if self.resizing.is_none() && spec.dull() == self.spec.dull() { let mut room = Room::clone(&self.room); room.polish(&spec); self.room = Arc::new(room); self.redim |= spec.days() != self.spec.days(); self.spec = spec; self.dirty = true; return; }      // gloss or daylight only: lamps and engine stay as they are
        let (old, Moment { painting, placed, .. }) = self.resizing.clone().unwrap_or_else(|| (self.room.clone(), self.moment())); let was = far(self.room.size, 35.0, self.aspect(), self.front); let mid = self.mid();
        self.room = Arc::new(Room::build(&spec)); self.soft = self.room.soft(); self.spec = spec; self.painting = self.room.carry(&old, &painting);
        let k = far(self.room.size, 35.0, self.aspect(), self.front) / was; let by = self.mid() - mid; for c in [&mut self.goal, &mut self.cam] { c.dist *= k; c.at += by; } self.pivot += by;
        self.placed = placed.map(|p| Placed { base: Arc::new(self.room.carry(&old, &p.base)), map: Arc::new(vec![]), ..p });       // its light was for the old room, so ask again
        self.daylight = None; self.redim = false; self.waiting |= self.solving || self.placed.is_some() || !self.spec.days().is_empty() || self.painting.decided.iter().any(|d| *d > 0.0); self.answer = None; self.shown = vec![0.0; 3 * self.room.pos.len()]; self.based = Arc::new(Painting::new(&self.room));
        self.job += 1; self.solving = false; self.stage.clear(); self.ready = false; self.trouble = None; self.restart = Some(f64::MAX); self.dirty = true;
    }
    fn restart_engine(&mut self, ui: &egui::Ui) {
        let Some(at) = self.restart else { return }; let (now, held) = ui.input(|i| (i.time, i.pointer.any_down()));
        if at == f64::MAX || held { self.restart = Some(now + 0.15); }
        else if now > at { let ctx = ui.ctx().clone(); self.engine = Engine::start(describe(&self.spec), move || ctx.request_repaint()); self.restart = None; }
        ui.ctx().request_repaint();
    }
    /// Looks for lights in the background. Those already placed stay where they are, unless everything is to be found anew.
    /// Finds all lights anew. One undo brings the old ones back.
    fn anew(&mut self) { if self.placed.is_some() && !self.solving { self.remember(); } self.solve(true); }
    fn solve(&mut self, anew: bool) {
        if anew { self.placed = self.placed.take().and_then(|p| grip::held_only(&p, Painting::new(&self.room))); }
        if !self.ready { self.waiting = self.trouble.is_none(); return; }
        self.hold = None; self.half = None; self.cut = None; self.picked = None; self.job += 1; self.waiting = false; self.solving = true; self.stage.clear(); self.asked = Arc::new(self.painting.clone());
        let keep = self.placed.as_ref().filter(|p| !p.plan.is_empty()); let mut data = Vec::with_capacity(4 * self.room.pos.len());
        for p in std::iter::once(&self.asked).chain(keep.map(|k| &k.base)) { data.extend_from_slice(&p.light); data.extend_from_slice(&p.decided); }
        let rules = self.rules_text(None);
        self.engine.solve((format!("{{\"id\":{},\"floats\":{},\"rules\":{rules},\"detail\":{},\"loosen\":{},\"palette\":{},\"shelf\":{},\"day\":{:?},\"plan\":{}}}\n", self.job, data.len(), self.wish.detail, self.soften, self.palette(), self.on_shelf(), self.spec.days(), keep.map_or("[]", |k| &k.plan)), data));
    }

    /// Which of the user's rules have shaped the lights that just came. Said for a moment under the lights menu, so the rules are not forgotten.
    fn tell_rules(&mut self) {
        let old = self.placed.as_ref().map_or(&[][..], |p| &p.lights[..]); let new: Vec<Light> = self.lights.iter().filter(|l| !l.held && !old.iter().any(|m| m.kind == l.kind && m.up == l.up && (0..3).all(|k| (m.at[k] - l.at[k]).abs() < 0.01 && (m.aim[k] - l.aim[k]).abs() < 0.01))).cloned().collect();
        let on: Vec<String> = new.iter().map(|l| { let (p, d) = (Vec3::from(l.at), Vec3::from(l.aim)); let d = match l.kind { Kind::Spot => d, Kind::Wallwasher if l.up == 2 => Vec3::Z, Kind::Wallwasher => d.with_z(0.0).normalize_or(Vec3::Y), _ if l.up > 0 => Vec3::Z, _ => -Vec3::Z }; self.room.meet(p + d * 0.02, d, false).map_or(String::new(), |h| self.room.rects[h.rect].name.clone()) }).collect();
        self.applied = (rules::applied(&self.habits, &new, &on, &self.lights, self.room.size.to_array()), -1.0);
    }
    /// How clearly the news about the last lights shows, for five seconds: a rule had a say, or no such light fits.
    fn news(&mut self, ui: &egui::Ui) -> f32 {
        let now = ui.input(|i| i.time); if self.applied.1 == -1.0 { self.applied.1 = now; } let t = (now - self.applied.1) as f32; if self.applied.0.is_empty() && !self.misfit || t > 5.0 || self.choosing || self.options || self.menu { return 0.0; }
        ui.ctx().request_repaint(); (t / 0.25).min((5.0 - t) / 0.8).clamp(0.0, 1.0)
    }

    /// Where Solve takes its luminaires from: a folder of IES files, or nothing for generic ones. Only for testing so far, so it needs Debug.
    fn palette(&self) -> String { if self.wish.real { self.on_shelf() } else { "\"\"".into() } }
    /// The same folder, always, so that a single light can be changed to one of its luminaires.
    fn on_shelf(&self) -> String { serde_json::to_string(&self.ies.as_ref().filter(|_| self.debug).map_or("".into(), |p| p.to_string_lossy())).unwrap_or("\"\"".into()) }
    /// The rules as the engine gets them. only: the one kind of light it may use, to change a light to that.
    fn rules_text(&self, only: Option<usize>) -> String { serde_json::to_string(&lights::Wish::rules(only, rules::clear(&self.habits))).unwrap_or("[]".into()) }

    fn listen(&mut self) {
        while let Ok(news) = self.engine.news.try_recv() { match news {
            News::Ready if self.restart.is_some() => {}
            News::Ready => { self.ready = true; if self.waiting { self.solve(false); } self.ask_lumens(); }
            News::Told { id, lights } => if id == self.job { let tell = |all: &mut Vec<Light>| for l in all { l.lumens = lights.iter().find(|n| n.of == l.of).and_then(|n| n.lumens); }; tell(&mut self.lights); if let Some(p) = &mut self.placed { tell(&mut p.lights); } },
            News::Answer { id, stage, lights, words, plan, map, enough, shelf } if id == self.job => {
                self.shelf = shelf; if stage == "final" { self.enough = enough; self.misfit = enough && self.stroked.is_some(); if self.misfit { self.applied = (vec![], -1.0); } }
                // the search only moves the lamps; its light, still full of stray pools, never shows (Axel). Until the last answer one sees the light from before with the new paint on it
                let map = Arc::new(map); self.solving = stage != "final"; if stage != "rough" { self.follow(&lights); self.lights = lights; self.words = words; } self.stage = stage;
                if !self.solving { if !Arc::ptr_eq(&self.based, &self.asked) { self.rebase(self.asked.clone()); } self.answer = Some(map.clone()); if self.lights.is_empty() { self.daylight = Some(map.clone()); } self.dirty = true; }
                let found = (!self.lights.is_empty()).then(|| Placed { plan, lights: self.lights.clone(), words: self.words.clone(), map, base: self.asked.clone() });
                if self.solving { self.half = found.filter(|_| self.stage == "refined"); } else { self.tell_rules(); self.soften = false; self.half = None; self.placed = found; }
            }
            News::Answer { .. } => {}
            News::Moved { id, stage, lights, words, plan, all, fits } => if id == self.job { self.moved_light(stage, lights, words, plan, all, fits); },
            News::Failed(e) => { self.hold = None; self.solving = false; self.trouble = Some(e); }
            News::Gone(_) if self.restart.is_some() => {}
            News::Gone(e) => { self.hold = None; self.solving = false; self.ready = false; self.trouble = Some(e); }
        } }
    }

    /// The pointer on the room: painting, orbiting, zooming.
    /// Turns the view.
    fn turn(&mut self, d: egui::Vec2, k: f32) { let k = k * self.prefs.speed; let g = &mut self.goal; g.yaw -= d.x * k; g.pitch = (g.pitch + d.y * k).clamp(-1.45, if FLAT.load(Relaxed) { std::f32::consts::FRAC_PI_2 } else { 1.5 }); }
    fn hand(&mut self, ui: &egui::Ui, canvas: &egui::Response) {
        if pad::on() && self.fingers(ui, canvas) { return; }
        let (events, alt, space, x) = ui.input(|i| (i.events.clone(), i.modifiers.alt, i.key_down(Key::Space), i.key_down(Key::X)));
        let other = x || alt && self.tool != Tool::Gradient;      // for a gradient Option means free
        let mode = match self.mode { Mode::Add if other => Mode::Subtract, Mode::Subtract if other => Mode::Add, m => m };
        let zoom = if self.prefs.is(prefs::On::Flip) { -1.0 } else { 1.0 };
        // the view turns around what lies under the pointer when a turn begins, or around the room's middle beside it
        let now = ui.input(|i| i.time); let wheel = events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. } | egui::Event::Zoom(_))); let grabbed = canvas.drag_started();
        if (wheel && now - self.moved > 0.25) || grabbed {
            let p = if grabbed { ui.input(|i| i.pointer.press_origin()) } else { ui.input(|i| i.pointer.latest_pos()) };
            self.pivot = p.and_then(|p| { let (eye, d) = self.sight(p); self.room.meet(eye, d, true) }).filter(|_| self.prefs.is(prefs::On::Around)).map_or(self.mid(), |h| h.p);
        }
        if wheel { self.moved = now; }
        // a double click beside the room, or anywhere with no tool in the hand: back to how the view began
        if canvas.contains_pointer() && self.grab.is_none() && self.hold.is_none() && ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)) && let Some(p) = ui.input(|i| i.pointer.latest_pos()) && self.pick(p).is_none_or(|h| self.page == Page::Build && self.over.is_none() && room::owner(&self.room.rects[h.rect].name).is_none()) { let c = ui.ctx().clone(); self.order(&c, Order::Whole); }
        if !self.helping { for e in &events { match e {      // the Help scrolls, the room behind it stays
            egui::Event::MouseWheel { unit, delta, modifiers, .. } if canvas.contains_pointer() || self.script.is_some() => {
                if *unit == egui::MouseWheelUnit::Point && modifiers.shift { self.pan(*delta); }
                else if *unit == egui::MouseWheelUnit::Point && !modifiers.command { self.turn(*delta, 0.006); }
                else { let k = if *unit == egui::MouseWheelUnit::Point { 0.004 } else { 0.08 }; self.goal.dist = (self.goal.dist * (-delta.y * k * zoom).exp()).clamp(2.0, 40.0); }
            }
            egui::Event::Zoom(z) => self.goal.dist = (self.goal.dist / z).clamp(2.0, 40.0),
            _ => {}
        } } }
        // shift or the middle button shifts the view
        if grabbed && self.grab.is_none() && (ui.input(|i| i.modifiers.shift) || canvas.drag_started_by(PointerButton::Middle)) { self.panning = true; }
        if self.panning { if ui.input(|i| i.pointer.any_down()) { self.pan(canvas.drag_delta()); self.moved = now; ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing); return; } self.panning = false; }
        if self.picks_white(ui, canvas) { return; }
        if self.page == Page::Build && !space {                  // the hand takes what lies under it: a light, a thing, a wall; beside them it turns the view
            if self.grab.is_none() && !self.on_point(ui) { if self.light_hand(ui, canvas, true) { self.chosen = None; self.side = None; return; } } else { self.over = None; self.near = None; }
            if self.over.is_none() && self.build_hand(ui, canvas) { return; }
        }
        if self.adjust(ui, canvas) { return; }
        if (self.page == Page::Paint || space) && self.light_hand(ui, canvas, !space) { return; }
        let by = canvas.drag_delta(); if (canvas.dragged_by(PointerButton::Secondary) || self.orbiting) && by != egui::Vec2::ZERO { self.turn(by, 0.007); self.moved = now; }

        if let Some(p) = self.begins(ui, canvas) {
            match self.pick(p) {
                Some(hit) if !space && self.page == Page::Paint && !(pad::finger() && !self.prefs.is(prefs::On::Finger)) => {
                    if pad::on() { self.spare = std::mem::take(&mut self.redo); } self.remember(); self.painted = true;      // two more fingers may follow, and then all of this never was, see pad.rs
                    match self.tool {
                        Tool::Fill => { self.painting.fill(&self.room, hit.rect, self.lux() * 0.5, mode); self.dirty = true; }
                        Tool::Gradient => self.stroke = Some(Stroke3::Gradient { from: hit, to: hit.p, before: self.painting.clone() }),
                        Tool::Brush | Tool::Blur => { self.soften |= self.tool == Tool::Blur; self.dab(&hit, mode, 1.0); self.stroke = Some(Stroke3::Brush { last: hit }); }
                    }
                }
                _ => self.orbiting = true,                       // dragging beside the room turns it
            }
        }
        if self.stroke.is_some() {
            // every reported position counts, not just the last one per frame, so fast strokes stay round
            let path: Vec<Pos2> = events.iter().filter_map(|e| if let egui::Event::PointerMoved(p) = e { Some(*p) } else { None }).collect();
            match self.stroke.take().unwrap() {
                Stroke3::Brush { mut last } => {
                    for p in &path {
                        let Some(hit) = self.pick(*p) else { continue };
                        let (step, way) = ((self.radius() * 0.12).max(0.02), hit.p - last.p);
                        let n = (way.length() / step) as usize;
                        if hit.n.dot(last.n) < 0.9 { self.dab(&hit, mode, 1.0); last = hit; continue; }
                        for k in 1..=n { let p = last.p + way * (k as f32 * step / way.length()); self.dab(&Hit { p, ..hit }, mode, 1.0); }
                        if n > 0 { last = Hit { p: last.p + way * (n as f32 * step / way.length()), ..hit }; }
                    }
                    if path.is_empty() { let dt = ui.input(|i| i.stable_dt).min(0.05); self.dab(&last, mode, dt * 12.0); }   // a resting hand keeps spraying
                    self.stroke = Some(Stroke3::Brush { last });
                }
                Stroke3::Gradient { from, mut to, before } => {
                    if let Some(q) = path.last().and_then(|p| self.on_plane(*p, &from)) {      // straight or at 45 degrees; Option sets it free, like every other snap
                        to = if alt { q } else { from.p + self.room.rects[from.rect].eighth(q - from.p) };
                        self.painting = before.clone(); self.dirty = true;
                        if from.p.distance(to) > 0.08 { self.painting.gradient(&self.room, &from, to, self.lux(), mode); }      // shorter it has no direction yet, and half a wall would flash up
                    }
                    self.stroke = Some(Stroke3::Gradient { from, to, before });
                }
            }
            ui.ctx().request_repaint();
        }
        if !canvas.is_pointer_button_down_on() {
            self.stroke = None; self.orbiting = false;
            if std::mem::take(&mut self.painted) { self.stroked = Some(self.undo.len()); self.solve(false); }        // the hand lifts, the lights follow
        }
    }

    /// Command held (Ctrl on Windows and Linux) while dragging sets the brush instead of painting: sideways its size, up and down its strength.
    /// The ring stays where the drag began, so one sees the brush change in its place. True while the hand does this.
    fn adjust(&mut self, ui: &egui::Ui, canvas: &egui::Response) -> bool {
        if self.sizing.is_none() && self.page == Page::Paint && canvas.drag_started_by(PointerButton::Primary) && ui.input(|i| i.modifiers.command) && let Some(p) = ui.input(|i| i.pointer.press_origin()) && let Some(on) = self.pick(p) { self.sizing = Some(Sizing { from: p, on, size: self.size, strength: self.strength }); }
        let Some(s) = &self.sizing else { return false }; if !ui.input(|i| i.pointer.primary_down()) { self.sizing = None; return true; }
        if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
            let far = |d: f32| (d.abs() - 6.0).max(0.0) * d.signum() / 260.0; let d = p - s.from;            // the first points don't count, so one can be changed without the other
            if matches!(self.tool, Tool::Brush | Tool::Blur) { self.size = (s.size + far(d.x)).clamp(0.0, 1.0); } self.strength = (s.strength - far(d.y)).clamp(0.0, 1.0);
        }
        ui.ctx().request_repaint(); true
    }

    /// Where the pointer meets the endless plane of a surface, so a gradient can be pulled past its edge.
    fn on_plane(&self, p: Pos2, on: &Hit) -> Option<Vec3> {
        let (eye, d) = self.sight(p); across(eye, d, on)
    }
    fn dab(&mut self, hit: &Hit, mode: Mode, flow: f32) {
        let (r, lux) = (self.radius(), self.lux());
        if self.tool == Tool::Blur {
            // where the real light is on show it is that which gets softer, and the painting becomes it: softening only the painting left black smears wherever the lamps give less than was painted (Axel, 31 December 2026)
            let amount = (0.1 + 0.7 * self.strength) * flow; if self.answer.is_some() && !self.clean && self.to_answer > 0.5 { if self.sharp.is_none() { self.sharp = Some(self.based.clone()); } self.painting.blur(&self.room, hit, r, amount, Some((&self.shown, Arc::make_mut(&mut self.based)))); } else { self.painting.blur(&self.room, hit, r, amount, None); }
        } else { self.painting.dab(&self.room, hit, r, lux, FLOW * flow, mode); } self.dirty = true;
    }

    fn pan(&mut self, d: egui::Vec2) { let by = self.cam.slide(d, self.pivot, self.aspect(), self.area.height()); self.pivot += by; self.home = false; self.keep_near(); }
    /// The view never strays so far that the room is lost.
    fn keep_near(&mut self) { let s = self.room.size; let at = self.cam.at.clamp(-0.5 * s, 1.5 * s); self.pivot += at - self.cam.at; self.cam.at = at; }
    /// W A S D and Q E move the view: ahead, sideways, down and up, starting and stopping softly. True while it moves.
    fn walk(&mut self, ui: &egui::Ui, dt: f32) -> bool {
        let to = { ui.input(|i| { let on = |a, b| (i.key_down(a) as i32 - i.key_down(b) as i32) as f32 * !(i.modifiers.command || i.modifiers.shift) as i32 as f32; vec3(on(Key::D, Key::A), on(Key::W, Key::S), on(Key::E, Key::Q)) }) };
        self.fly += (to.normalize_or_zero() - self.fly) * (1.0 - (-dt * 11.0).exp()); if self.fly.length() < 0.01 { self.fly = Vec3::ZERO; return false; }
        let right = self.sideways(); let ahead = Vec3::Z.cross(right); let by = (right * self.fly.x + ahead * self.fly.y + Vec3::Z * self.fly.z) * dt * (0.45 * self.cam.dist).clamp(2.0, 9.0);
        self.cam.at += by; self.pivot += by; self.home = false; self.keep_near(); true
    }

    /// Brings what is chosen close, or the whole room if nothing is.
    fn frame(&mut self, ctx: &egui::Context) {
        let Some(t) = self.chosen.and_then(|id| self.spec.thing(id)) else { self.order(ctx, Order::Whole); return };
        self.focus = Some(vec3(t.x as f32, t.y as f32, (t.z + t.h / 2.0) as f32)); let r = (t.w.hypot(t.d).hypot(t.h) / 2.0) as f32; self.goal.dist = (1.9 * r / self.goal.lens(self.aspect())).clamp(2.0, 40.0); self.home = true; self.pivot = self.cam.at;
    }

    fn keys(&mut self, ui: &egui::Ui) {
        if self.pending.is_some() || self.notice.is_some() || self.heavy.is_some() || self.greeting { return; }      // the question comes first
        for (k, shift, o) in [(Key::N, false, Order::New), (Key::O, false, Order::Open), (Key::S, true, Order::SaveAs), (Key::S, false, Order::Save), (Key::E, false, Order::Jpg), (Key::Z, true, Order::Redo), (Key::Z, false, Order::Undo), (Key::Comma, false, Order::Settings), (Key::Num0, false, Order::Whole),
            (Key::Num1, false, Order::Colours), (Key::Num2, false, Order::Lamps), (Key::Num3, false, Order::Grid), (Key::Num4, false, Order::Values), (Key::Num5, false, Order::Contours), (Key::Num6, false, Order::Lines)] { if ui.input(|i| i.modifiers.command && i.modifiers.shift == shift && i.key_pressed(k)) { let c = ui.ctx().clone(); self.order(&c, o); } }
        for (k, o) in [(Key::Plus, Order::Larger), (Key::Equals, Order::Larger), (Key::Minus, Order::Smaller)] { if ui.input(|i| i.modifiers.command && i.key_pressed(k)) { let c = ui.ctx().clone(); self.order(&c, o); } }
        if ui.input(|i| i.key_pressed(Key::F1)) { let c = ui.ctx().clone(); self.order(&c, Order::Help); }
        if ui.input(|i| i.modifiers.command) || self.helping { return; }
        let c = ui.ctx().clone(); let pressed = |k| ui.input(|i| i.key_pressed(k) && !i.modifiers.shift);
        for (k, o) in [(Key::B, Order::Brush), (Key::U, Order::Blur), (Key::F, Order::Fill), (Key::G, Order::Gradient), (Key::Num1, Order::Lighten), (Key::Num2, Order::Darken), (Key::Num3, Order::Erase), (Key::H, Order::Edit), (Key::L, Order::Lamps), (Key::C, Order::Contours), (Key::N, Order::Values), (Key::V, Order::Colours)] {
            if pressed(k) { if k == Key::F && self.chosen.is_some() { self.frame(&c); } else { self.order(&c, o); } } }
        if pressed(Key::R) { self.over_it.view = View::Render; }
        if pressed(Key::OpenBracket) { self.size = (self.size - 0.05).max(0.0); } if pressed(Key::CloseBracket) { self.size = (self.size + 0.05).min(1.0); }
        // as elsewhere: F brings the chosen thing close (Unreal), shift D makes a second one (Blender), Home shows the whole room
        if pressed(Key::Home) { self.order(&c, Order::Whole); }
        if self.page == Page::Build { if let Some(at) = ui.input(|i| (i.key_pressed(Key::D) && i.modifiers.shift).then(|| i.pointer.latest_pos()).flatten()) { self.twin(at); } }
        if ui.input(|i| i.key_pressed(Key::Enter)) { self.anew(); }
        if ui.input(|i| i.key_pressed(Key::Escape)) && self.pipette.take().is_none() { self.options = false; }
    }

    // ---- the quiet controls: they float over the room and fade while you paint ----

    /// A fine slider in a line of text: name, line, and what it stands at. `t` runs from 0 to 1.
    fn fine(&mut self, ui: &egui::Ui, name: &'static str, at: Pos2, t: f32, says: &str, a: f32) -> (Option<f32>, egui::Response) { self.slide(ui, name, at, (74.0, if says.is_empty() { SIDE - 2.0 * PAD } else { 160.0 }), t, says, a) }
    /// The same with the line from here to there.
    fn slide(&mut self, ui: &egui::Ui, name: &'static str, at: Pos2, (x0, x1): (f32, f32), t: f32, says: &str, a: f32) -> (Option<f32>, egui::Response) {
        let (x0, x1) = (at.x + x0, at.x + x1); let r = egui::Rect::from_min_max(pos2(at.x, at.y - pad::tall(22.0) / 2.0), pos2(x1 + 6.0, at.y + pad::tall(22.0) / 2.0));
        self.spots.push((name, pos2((x0 + x1) / 2.0, at.y)));
        let s = ui.interact(r, ui.scope_id().with(name), Sense::click_and_drag()); let on = s.hovered() || s.dragged(); let p = ui.painter(); let x = x0 + t.clamp(0.0, 1.0) * (x1 - x0);
        p.text(at, egui::Align2::LEFT_CENTER, name, text(), grey(if on { INK } else { MUTED }, a));
        p.line_segment([pos2(x0, at.y), pos2(x1, at.y)], Stroke::new(2.0, grey(0.30, a))); p.line_segment([pos2(x0, at.y), pos2(x, at.y)], Stroke::new(2.5, accent(if on { a } else { 0.75 * a })));
        p.circle_filled(pos2(x, at.y), if on { 6.0 } else { 5.0 }, grey(INK, a));
        p.text(pos2(x1 + 16.0, at.y), egui::Align2::LEFT_CENTER, says, text(), grey(MUTED, a));
        (s.interact_pointer_pos().map(|p| ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0)), s)
    }

    /// A word that can be clicked. Its grey says whether it is active.
    fn word(&mut self, ui: &egui::Ui, name: &'static str, at: Pos2, on: bool, a: f32) -> (bool, egui::Rect) {
        let g = ui.painter().layout_no_wrap(name.into(), if on { medium() } else { text() }, Color32::PLACEHOLDER); let r = egui::Align2::LEFT_CENTER.anchor_size(at, g.size());
        let s = ui.interact(r.expand2(vec2(7.0, if pad::on() { 11.0 } else { 5.0 })), ui.scope_id().with(name), Sense::click()); self.spots.push((name, r.center()));
        ui.painter().galley(r.min, g, grey(if on { INK } else if s.hovered() { MUTED } else { QUIET }, a)); (s.clicked(), r)
    }

    /// A name above something in the bar, with its key or what to do.
    fn tip(ui: &egui::Ui, c: Pos2, name: &str, more: &str) {
        if !TIPS.load(Relaxed) || pad::HUSH.load(Relaxed) { return; }
        let now = ui.ctx().cumulative_frame_nr(); ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("tip"), now));
        note(ui.painter(), c - vec2(0.0, BAR / 2.0 + 20.0), egui::Align2::CENTER_CENTER, name, &pad::keyless(more), ui.ctx().content_rect(), 1.0);
    }

    /// Whether the hand has just pressed somewhere beside all of these: then an open panel closes. Asked here and not of what lies there,
    /// which may be busy and miss it: that is how the panel of a light sometimes stayed.
    fn beside(ui: &egui::Ui, all: &[egui::Rect]) -> bool { ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| !all.iter().any(|r| r.contains(p)))) }
    /// A panel or bar that floats over the room; the room behind it is not painted by accident.
    fn block(&self, ui: &egui::Ui, name: &str, r: egui::Rect, a: f32) { ui.interact(r, ui.scope_id().with(name), Sense::click_and_drag()); glass(ui.painter(), r, a); }

    /// A bar has its glass only where the room lies behind it (Axel's choice, look 11); beside the room its signs stand on the dark. Returns how much of it is there, for the lines inside.
    fn bar(&self, ui: &egui::Ui, name: &'static str, r: egui::Rect, a: f32) -> f32 { ui.interact(r, ui.scope_id().with(name), Sense::click_and_drag()); let g = self.backed(ui, name, r); glass(ui.painter(), r, a * g); g }
    /// How much glass a bar needs, 0 to 1, gliding.
    fn backed(&self, ui: &egui::Ui, name: &'static str, r: egui::Rect) -> f32 {
        let corners: Vec<Pos2> = (0..8).filter_map(|k| self.project(self.room.size * vec3((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32))).collect();
        ui.ctx().animate_bool_with_time(egui::Id::unique(("glass", name)), CLEARER.load(Relaxed) || SOLID.load(Relaxed) || corners.len() < 8 || meets(&corners, r.expand(4.0)), if self.still { 0.0 } else { 0.2 })
    }

    /// At the top right, beside the settings, in one bar because both are about the picture: Analysis on or off, and Display, which holds what can lie over the picture; each picture remembers its own.
    fn view_menu(&mut self, ui: &egui::Ui, right: f32, y: f32, line: f32, a: f32) {
        let bar = egui::Rect::from_min_max(pos2(right - 2.0 * TOP - line, y - TOP / 2.0), pos2(right, y + TOP / 2.0)); let c = pos2(right - TOP / 2.0, y); let below = y + TOP / 2.0 + if self.page == Page::Build { BAR + 28.0 } else { 20.0 };      // clear of the shapes
        if self.stroke.is_some() || self.showing && ui.input(|i| i.key_pressed(Key::Escape)) { self.showing = false; }
        let s = ui.interact(egui::Rect::from_center_size(c, vec2(TOP, TOP)), ui.scope_id().with("Display"), Sense::click()); self.spots.push(("Display", c)); if s.clicked() { self.showing = !self.showing; }
        if self.showing { ui.painter().circle_filled(c, TOP / 2.0 - 4.0, grey(1.0, 0.15 * a)); } icon(ui.painter(), "Display", c, grey(if s.hovered() || self.showing { INK } else { MUTED }, a));
        let quiet = self.options || self.showing; if s.hovered() && !quiet { hint(ui.painter(), pos2(c.x, below), egui::Align2::CENTER_CENTER, "Display", "lights, grid, numbers, outlines", self.area.shrink(M), 1.0); }
        let c = pos2(c.x - TOP - line, y); let s = ui.interact(egui::Rect::from_center_size(c, vec2(TOP, TOP)), ui.scope_id().with("Analysis"), Sense::click()); self.spots.push(("Analysis", c)); if s.clicked() { self.over_it.turn(); } let on = self.over_it.reads();
        if on { ui.painter().circle_filled(c, TOP / 2.0 - 4.0, grey(INK, a)); } icon(ui.painter(), "Analysis", c, grey(if on { 0.086 } else if s.hovered() { INK } else { MUTED }, a));
        if s.hovered() && !quiet { hint(ui.painter(), pos2(c.x, below), egui::Align2::CENTER_CENTER, "Analysis", if on { "back to render  V" } else { "lux in false color  V" }, self.area.shrink(M), 1.0); }
        let a = a * ui.ctx().animate_bool_with_time(egui::Id::unique("display open"), self.showing, 0.12); if a < 0.02 { return; }
        let row = pad::tall(32.0); let rows = if self.debug { 6.0 } else { 5.0 }; let b = egui::Rect::from_min_size(pos2(self.area.right() - M - SIDE, y + TOP / 2.0 + 8.0), vec2(SIDE, rows * row + 16.0)); self.block(ui, "display panel", b, 1.12 * a);
        if Self::beside(ui, &[b, bar]) { self.showing = false; }
        let Over { view, all: each, debug } = &mut self.over_it; let o = &mut each[*view as usize]; let mut all = vec![("Lights", "Lamps", "Bulb", "L", &mut o.lamps), ("Grid", "Grid", "Grid", "", &mut o.grid), ("Numbers", "Numbers", "Values", "N", &mut o.values), ("Isolines", "Isolines", "Contours", "C", &mut o.curves), ("Outlines", "Outlines", "Lines", "", &mut o.lines)];
        if self.debug { all.push(("Debug", "Debug view", "Missed", "", debug)); } let mut wrong = false;
        for (k, (name, spot, sign, key, on)) in all.into_iter().enumerate() {
            let q = egui::Rect::from_min_size(pos2(b.left() + 8.0, b.top() + 8.0 + row * k as f32), vec2(SIDE - 16.0, row)); let y = q.center().y; let s = ui.interact(q, ui.scope_id().with(("over", name)), Sense::click()); self.spots.push((spot, q.center())); if s.clicked() { *on = !*on; wrong |= name == "Debug" && *on; }
            let p = ui.painter(); if s.hovered() { p.rect_filled(q, 10.0, grey(1.0, 0.07 * a)); ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } let ink = grey(if *on || s.hovered() { INK } else { MUTED }, a);
            icon_of(p, sign, pos2(q.left() + 20.0, y), ink, 19.0); p.text(pos2(q.left() + 42.0, y), egui::Align2::LEFT_CENTER, name, text(), ink); p.text(pos2(q.right() - 54.0, y), egui::Align2::RIGHT_CENTER, if pad::on() { "" } else { key }, text(), grey(QUIET, a)); switch(p, egui::Rect::from_center_size(pos2(q.right() - 25.0, y), vec2(30.0, 16.0)), *on, a);
        }
        if wrong { self.over_it.view = View::Analysis; }
    }

    /// Beside the menu: whatever lies in the folder `examples`. It stays open, so one can click through them.
    fn side_list(&mut self, ui: &egui::Ui, menu: egui::Rect, of: &str, a: f32) -> egui::Rect {
        let high = pad::tall(30.0); let scenes = of == "Examples"; let list: Vec<(String, Option<&'static str>, Order)> = if scenes { self.scenes.iter().enumerate().map(|(k, p)| (files::title(p), SCENES.get(k).copied(), Order::Scene(k as u16))).collect() } else { system::EXPORTS.iter().map(|e| (e.0.into(), Some(e.0), e.2)).collect() };
        let m = egui::Rect::from_min_size(menu.right_top() + vec2(8.0, 0.0), vec2(if scenes { 236.0 } else { 140.0 }, 20.0 + high * (list.len().max(1) + !scenes as usize) as f32)); self.block(ui, "side panel", m, 1.1 * a);
        if list.is_empty() { ui.painter().text(m.left_center() + vec2(20.0, 0.0), egui::Align2::LEFT_CENTER, "The folder \u{201c}examples\u{201d} is empty", text(), grey(QUIET, a)); }
        for (k, (name, spot, o)) in list.into_iter().enumerate() {
            let q = egui::Rect::from_min_size(m.min + vec2(8.0, 10.0 + high * k as f32), vec2(m.width() - 16.0, high)); let s = ui.interact(q, ui.scope_id().with(("side", k)), Sense::click()); if let Some(n) = spot { self.spots.push((n, q.center())); }
            if s.hovered() { ui.painter().rect_filled(q, 10.0, grey(1.0, 0.10 * a)); } ui.painter().text(q.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, name, text(), grey(INK, a));
            if s.clicked() { let c = ui.ctx().clone(); self.order(&c, o); self.menu = scenes && self.pending.is_none() && self.notice.is_none(); }
        }
        if !scenes {      // planned (Axel, 30 December 2026)
            let q = egui::Rect::from_min_size(m.min + vec2(8.0, 10.0 + high * system::EXPORTS.len() as f32), vec2(m.width() - 16.0, high)); let s = ui.interact(q, ui.scope_id().with("to ai"), Sense::hover()); self.spots.push(("Send to AI", q.center()));
            ui.painter().text(q.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, "Send to AI", text(), grey(0.30, a)); if s.hovered() { hint(ui.painter(), pos2(m.right() + 10.0, q.center().y), egui::Align2::LEFT_CENTER, "Send to AI", "Planned", self.area.shrink(M), a); }
        }
        m
    }

    /// At the top all that is about the picture: a small menu, what the lights are doing, Analysis, Display and the settings.
    fn top_bar(&mut self, ui: &egui::Ui, a: f32) {
        let r = self.area; let y = r.top() + M + TOP / 2.0;

        let b = egui::Rect::from_min_size(pos2(r.left() + M, y - TOP / 2.0), vec2(TOP, TOP)); self.bar(ui, "history", b, a); let high = pad::tall(30.0); let keys = |m: &str| if pad::on() && m != "\u{203a}" { String::new() } else if system::mac() { m.replace("Ctrl ", "\u{2318}").replace("Shift ", "\u{21e7}") } else { m.into() };
        let s = ui.interact(b, ui.scope_id().with("Menu"), Sense::click()); self.spots.push(("Menu", b.center())); icon(ui.painter(), "Menu", b.center(), grey(if s.hovered() { INK } else { MUTED }, a)); if s.clicked() { self.menu = !self.menu; }
        if s.hovered() && !self.menu { hint(ui.painter(), pos2(b.center().x, b.bottom() + 20.0), egui::Align2::CENTER_CENTER, "Menu", "", r.shrink(M), 1.0); }
        if self.menu {
            let list = [("New", "Ctrl N", Order::New), ("Open\u{2026}", "Ctrl O", Order::Open), ("Save", "Ctrl S", Order::Save), ("Save As\u{2026}", "Shift Ctrl S", Order::SaveAs), ("Export", "\u{203a}", Order::Jpg), ("Examples", "\u{203a}", Order::Scene(u16::MAX)), ("Settings\u{2026}", "Ctrl ,", Order::Settings), ("Help", "F1", Order::Help), ("About", "", Order::About), ("Quit", "", Order::Quit)]; let many = list.len() - cfg!(target_arch = "wasm32") as usize;      // nothing to quit in the browser
            let m = egui::Rect::from_min_size(b.left_bottom() + vec2(0.0, 8.0), vec2(220.0, 20.0 + high * many as f32)); self.block(ui, "menu panel", m, 1.1 * a);
            for (k, (name, key, o)) in list.into_iter().take(many).enumerate() { let q = egui::Rect::from_min_size(m.min + vec2(8.0, 10.0 + high * k as f32), vec2(204.0, high)); let s = ui.interact(q, ui.scope_id().with(("menu", k)), Sense::click()); self.spots.push((name, q.center())); let p = ui.painter();
                if s.hovered() { p.rect_filled(q, 10.0, grey(1.0, 0.10 * a)); } p.text(q.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, name, text(), grey(INK, a)); p.text(q.right_center() - vec2(12.0, 0.0), egui::Align2::RIGHT_CENTER, keys(key), text(), grey(QUIET, a)); if s.clicked() { if matches!(name, "Examples" | "Export") { self.listing = (self.listing != Some(name)).then_some(name); } else { let c = ui.ctx().clone(); self.order(&c, o); } } }
            let side = if let Some(of) = self.listing.filter(|_| self.menu) { self.side_list(ui, m, of, a) } else { egui::Rect::NOTHING };
            if ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.any_pressed() && !i.pointer.interact_pos().is_some_and(|p| m.contains(p) || b.contains(p) || side.contains(p))) { self.menu = false; }
        } else { self.listing = None; }

        self.lights_menu(ui, a);      // in the middle, where the eye goes after a stroke
        let c = pos2(r.right() - M - TOP / 2.0, y); let line = 17.0;      // the thin line stands clearly apart from both signs (Axel, 31 December 2026: it looked inaccurate)
        {      // one bar for all of it. Left of the line what changes the picture over, right of it the two that open a panel (Axel, 31 December 2026)
            let b = egui::Rect::from_min_max(pos2(r.right() - M - 3.0 * TOP - line, y - TOP / 2.0), pos2(r.right() - M, y + TOP / 2.0)); let g = self.bar(ui, "right", b, a);
            let x = b.right() - 2.0 * TOP - line / 2.0; ui.painter().line_segment([pos2(x, y - 11.0), pos2(x, y + 11.0)], Stroke::new(1.0, grey(1.0, 0.13 * a * g)));
        }
        let s = ui.interact(egui::Rect::from_center_size(c, vec2(TOP, TOP)), ui.scope_id().with("Settings"), Sense::click()); self.spots.push(("Settings", c));
        icon(ui.painter(), "Settings", c, grey(if s.hovered() || self.options { INK } else { MUTED }, a));
        if s.clicked() { self.options = !self.options; }
        self.view_menu(ui, r.right() - M - TOP, y, line, a);
        if self.stroke.is_some() { self.options = false; self.ruling = false; }
        if !self.choosing { self.ruling = false; }
        if self.options {
            let b = self.settings_panel(ui, pos2(r.right() - M, y + TOP / 2.0 + 10.0), a); if Self::beside(ui, &[b, egui::Rect::from_center_size(c, vec2(TOP, TOP))]) && self.pipette != Some(true) { self.options = false; }
        }
    }

    /// A rule holds for all lights, so when one changes they are all found anew. The rules that came with a painting (`guest`) stay in it and never replace the user's own.
    fn ruled(&mut self, before: Vec<rules::Rule>) { if !self.guest { rules::save(&self.habits); } self.unsaved |= self.guest || self.file.is_some(); if rules::clear(&self.habits) != before && (!self.lights.is_empty() || self.solving) { self.anew(); } }
    /// The ready-made rules as switches.
    fn rules_panel(&mut self, ui: &egui::Ui, top: Pos2, a: f32) -> egui::Rect {
        let wide = 348.0; let room = self.area.bottom() - top.y - M - BAR - 8.0; let b = egui::Rect::from_min_size(pos2((top.x - wide / 2.0).round(), top.y), vec2(wide, (self.panel + 2.0 * PAD).min(room))); self.block(ui, "rules", b, 1.12 * a);
        let mut u = egui::Ui::new(ui.ctx().clone(), egui::Id::unique("rules"), egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(b.shrink(PAD))); let u = &mut u; u.spacing_mut().item_spacing = vec2(0.0, 0.0); let ctx = ui.ctx().clone();
        u.label(egui::RichText::new("Rules").font(medium()).color(grey(INK, a))); u.add_space(12.0);
        let mut flip = None;
        let head = u.min_rect().height(); let inside = egui::ScrollArea::vertical().max_height((room - 2.0 * PAD - 40.0).max(60.0)).show(u, |u| {
            for (k, h) in self.habits.iter().enumerate() {
                let Some(why) = rules::why(h) else { continue };
                let (w, at) = (u.available_width(), u.cursor().min); let q = egui::Rect::from_min_size(at, vec2(w, 35.0)); let s = u.interact(q, u.scope_id().with(("rule", h.id)), Sense::click()); self.spots.push((rules::READY[k].0, q.center()));
                if s.hovered() { ctx.set_cursor_icon(egui::CursorIcon::PointingHand); } if s.clicked() { flip = Some(k); }
                u.painter().text(at, egui::Align2::LEFT_TOP, &h.text, text(), grey(if h.on || s.hovered() { INK } else { MUTED }, a)); let why = u.painter().layout(why.into(), small(), grey(MUTED, a), w - 44.0); let high = 19.0 + why.size().y; u.painter().galley(pos2(at.x, at.y + 19.0), why, Color32::WHITE);
                switch(u.painter(), egui::Rect::from_center_size(pos2(q.right() - 15.0, at.y + 9.0), vec2(30.0, 16.0)), h.on, a); u.allocate_space(vec2(w, high + 13.0));
            }
        }).content_size.y;
        if let Some(k) = flip { let before = rules::clear(&self.habits); self.habits[k].on ^= true; self.ruled(before); }
        self.panel = head + inside; b
    }

    /// What belongs to the app and not to the painting.
    /// The bars at the bottom hold the pages and what the page needs, and nothing else.
    /// Menu, lights, display, settings, help and the panel of a light: opening one closes the others (Axel).
    fn one_panel(&mut self) {
        let mut all = [&mut self.menu, &mut self.choosing, &mut self.showing, &mut self.options, &mut self.helping, &mut self.tuning];
        if let Some(new) = (0..all.len()).find(|k| *all[*k] && !self.panels[*k]) { for (k, open) in all.iter_mut().enumerate() { **open &= k == new; } } self.panels = all.map(|open| *open);
    }
    fn controls(&mut self, ui: &egui::Ui) {
        let (r, a) = (self.area, if self.prefs.is(prefs::On::Fade) { 1.0 - 0.88 * self.calm } else { 1.0 }); let above = r.bottom() - M - BAR - 24.0; let tools = egui::Rect::from_center_size(pos2(r.center().x, r.bottom() - M - BAR / 2.0), vec2(if pad::on() { 24.0 + 5.0 * TOOL + GAP } else { 24.0 + 3.0 * STEP + 5.0 * TOOL + 2.0 * SLIDE + 3.0 * GAP + AIR.iter().sum::<f32>() }, BAR));
        if self.script.as_ref().is_none_or(|s| !s.barless) { if pad::on() { self.left_bar(ui, a); } self.tools(ui, tools); self.top_bar(ui, a); } else if self.script.as_ref().is_some_and(|s| s.scale > Some(3.0)) { self.lights_menu(ui, a); } self.lamp_panel(ui, a); self.turning_point(ui);
        // a name above a tool takes the place of the line of text there: gone at once, softly back
        let shows = |ui: &egui::Ui| { let now = ui.ctx().cumulative_frame_nr(); let tip = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::unique("tip"))).is_some_and(|f| f + 1 >= now); let k = ui.ctx().animate_bool_with_time(egui::Id::unique("line"), !tip, 0.2); if tip { 0.0 } else { k } };
        match self.page {
            Page::Paint => {}
            Page::Build => {
                self.build_spots();
                let a = a * ui.ctx().animate_bool_with_time(egui::Id::unique("beside settings"), !self.options, 0.12); if a < 0.01 { return; }      // the settings open in the same place
                if self.grab.is_none() { self.resizing = None; }
                if let Some((name, t)) = self.subject() { let high = self.material_height(&t); let b = egui::Rect::from_min_size(pos2(r.right() - M - SIDE, r.center().y - high / 2.0), vec2(SIDE, high)); let b = if self.in_the_way(b) { b.translate(vec2(r.left() + M - b.left(), 0.0)) } else { b }; self.block(ui, "room panel", b, a);
                self.materials(ui, &name, t, b.left() + PAD, b.top() + 26.0, a); if self.chosen.is_some() { let q = pos2(b.right() - TOP / 2.0, b.bottom() + 8.0 + TOP / 2.0); self.bin(ui, q, a); if pad::on() && self.chosen.is_some() { self.twin_button(ui, q - vec2(TOP + 8.0, 0.0), a); } } }
            }
        }
        if self.over_it.missed() { let a = a * shows(ui); self.legend(ui, above, a); } else if self.over_it.colours() || self.to_lux > 0.02 { self.legend(ui, above, a * self.to_lux); }
    }

    /// The lux scale, upright at the right edge, or for Debug what its two colours mean, at y; and the light under the pointer.
    /// Dragging the scale moves it to darker or brighter light, a double click brings it back.
    fn legend(&mut self, ui: &egui::Ui, y: f32, a: f32) {
        let mut held = false; let p = ui.painter();
        if !self.over_it.missed() {
            // beside the material panel and Display, away while the settings lie there
            // under Display where the window is high enough
            let w = WIDE; let under = M + TOP + 24.0 + 12.0 + pad::tall(32.0) * if self.debug { 6.0 } else { 5.0 } + w / 2.0 + 20.0 + 12.0 + SWITCH; let fits = under + w / 2.0 + 20.0 < self.area.height() - M;
            let down = if self.export.is_some() { 0.0 } else { ui.ctx().animate_bool_with_time(egui::Id::unique("scale down"), self.showing && fits, 0.15) }; let mid = self.area.center().y + (self.area.top() + under - self.area.center().y).max(0.0) * down;
            let aside = self.showing && !fits || self.page == Page::Build && self.subject().is_some_and(|(_, t)| { let high = self.material_height(&t); !self.in_the_way(egui::Rect::from_min_size(pos2(self.area.right() - M - SIDE, mid - high / 2.0), vec2(SIDE, high))) });
            let shows = !self.options || self.export.is_some(); let ctx = ui.ctx(); let a = a * ctx.animate_bool_with_time(egui::Id::unique("scale"), shows, 0.12); let x = self.area.right() - M - 14.0 - if self.export.is_some() { 0.0 } else { (SIDE + M) * ctx.animate_bool_with_time(egui::Id::unique("scale aside"), aside, 0.15) };
            if a > 0.01 {
                // a bar like the others, in an exported picture too
                let bar = egui::Rect::from_min_max(pos2(x - 42.0, mid - w / 2.0 - if self.export.is_some() { 40.0 } else { 20.0 }), pos2(x + 14.0, mid + w / 2.0 + 20.0)); let s = ui.interact(bar, ui.scope_id().with("Scale"), Sense::click_and_drag()); self.spots.push(("Scale", pos2(x, mid)));
                let ratio = self.ratio.on; held = s.hovered() || s.dragged(); let range = if ratio { &mut self.ratio.range } else { &mut self.range }; if s.dragged() { *range = pulled(*range, -s.drag_delta().y); } if s.double_clicked() { *range = 1.0; } if held { ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical); }
                glass(p, bar, a * self.backed(ui, "scale", bar));
                let (n, top, low, f) = (130, 1000f32.log2(), mid + w / 2.0, if ratio { 0.1 * self.ratio.range } else { self.range }); let first = if ratio { 0.1 } else { 1.0 }; let half = if held { 3.0 } else { 2.0 }; let at = |l: f32| low - w * (l / f).log2() / top; let colour = |k: usize| { let v = f * (top * (k as f32 + 0.5) / n as f32).exp2(); if ratio { ratio::tint(v, self.ratio.range, a) } else { tint(v, f, a) } };
                p.circle_filled(pos2(x, low), half, colour(0)); p.circle_filled(pos2(x, low - w), half, colour(n - 1));
                for k in 0..n { p.rect_filled(egui::Rect::from_min_size(pos2(x - half, low - w * (k + 1) as f32 / n as f32), vec2(2.0 * half, w / n as f32 + 0.5)), 0.0, colour(k)); }
                for l in if ratio { &ratio::MARKS[..] } else { &MARKS[..] }.iter().copied() { let v = at(l); let k = (1.0 - ((low - w - v).max(v - low) / 8.0).clamp(0.0, 1.0)) * if l == first { ((0.9 - f / first) / 0.2).clamp(0.0, 1.0) } else { 1.0 }; if k > 0.0 { p.text(pos2(x - 9.0, v), egui::Align2::RIGHT_CENTER, if ratio { format!("\u{d7}{l}") } else { format!("{l}") }, small(), grey(if held { INK } else { MUTED }, a * k)); } }      // numbers fade out past the ends
                if self.export.is_some() { p.text(pos2(bar.center().x, bar.top() + 17.0), egui::Align2::CENTER_CENTER, if ratio { "ratio" } else { "lux" }, small(), grey(MUTED, a)); } else {
                    // a bar of its own above the scale, apart from it and with the chosen word filled like the chosen tool: as two small words inside the scale it was easy to miss (Axel)
                    let all = egui::Rect::from_min_size(pos2(bar.right() - 116.0, bar.top() - 12.0 - SWITCH), vec2(116.0, SWITCH)); self.block(ui, "switch", all, a * self.backed(ui, "switch", all));
                    for (k, says) in ["lux", "ratio"].into_iter().enumerate() {
                        let q = egui::Rect::from_min_size(all.min + vec2(58.0 * k as f32, 0.0), vec2(58.0, SWITCH)); let on = (k == 1) == ratio; let s = ui.interact(q, ui.scope_id().with(says), Sense::click()); self.spots.push((["Lux", "Ratio"][k], q.center()));
                        if on { p.rect_filled(q.shrink(4.0), SWITCH / 2.0 - 4.0, grey(INK, a)); } p.text(q.center(), egui::Align2::CENTER_CENTER, says, text(), grey(if on { 0.086 } else if s.hovered() { INK } else { MUTED }, a));
                        if s.hovered() { ctx.set_cursor_icon(egui::CursorIcon::PointingHand); hint(p, pos2(all.left() - 12.0, q.center().y), egui::Align2::RIGHT_CENTER, ["Lux", "Ratio"][k], ["how much light falls there", "how many times brighter than the ring"][k], self.area.shrink(M), 1.0); }
                        if s.clicked() { self.ratio.on = k == 1; }
                    }
                }
            }
        } else {
            let (x, y) = (self.area.center().x, if self.page == Page::Build && self.export.is_none() { y - BAR - 8.0 } else { y }); glass(p, egui::Rect::from_center_size(pos2(x + 8.0, y), vec2(WIDE + 90.0, 30.0)), a);
            let warm = Color32::from_rgba_unmultiplied(255, 150, 80, (255.0 * a) as u8); let cool = Color32::from_rgba_unmultiplied(90, 160, 255, (255.0 * a) as u8);
            for (dx, c, t) in [(-150.0, warm, "brighter than painted"), (30.0, cool, "darker than painted")] { p.circle_filled(pos2(x + dx, y), 4.0, c); p.text(pos2(x + dx + 12.0, y), egui::Align2::LEFT_CENTER, t, text(), grey(MUTED, a)); }
        }
        if self.export.is_none() && self.answer.is_some() && self.over_it.reads() && self.stroke.is_none() && self.over.is_none() && self.hold.is_none() && self.grab.is_none() && !held && let Some(q) = ui.input(|i| i.pointer.hover_pos()) && let Some(h) = self.pick(q) && ui.ctx().layer_id_at(q) == Some(ui.layer_id()) {
            let (e, more) = if self.compares() { self.compared(&h) } else { (lux(self.lux_at(&h)), String::new()) };
            let ring = self.compares() && self.ringed().and_then(|h| self.project(h.p)).is_some_and(|c| self.ratio.held || c.distance(q) < ratio::WIDE + 6.0);      // it has its own words
            if !ring && !self.spots.iter().any(|s| s.1.distance(q) < 40.0) { note(p, q + vec2(18.0, 20.0), egui::Align2::LEFT_CENTER, &e, &more, self.area, 1.0); }
        }
    }
    /// Lux as numbers (what was painted in the drawing, otherwise the light really there) in an even grid on walls, floor, ceiling and the sides of things. One for each square metre.
    fn values(&self, ui: &egui::Ui) {
        let drawing = self.over_it.view == View::Drawing; if self.to_values < 0.02 || self.answer.is_none() && !drawing { return; } let a = self.to_values * (1.0 - 0.7 * self.calm); let eye = self.eye(); let p = ui.painter();
        let ratio = !drawing && self.ratio.to > 0.5;
        for (i, r) in self.room.rects.iter().enumerate().filter(|(_, r)| r.kind == room::Kind::Matt && !r.tri && r.nu * r.nv > 1) {
            let mid = r.corner + (r.u + r.v) / 2.0; if r.n.dot(eye - mid) <= 0.05 { continue; } let (lu, lv) = (r.u.length(), r.v.length()); let (du, dv) = (r.u / lu, r.v / lv);
            // one number in the middle of every cell of the grid, which `cells` in the shader draws: change both. Where a metre is too small on the screen for a number, in every second or fourth cell
            let Some(c) = self.project(mid) else { continue }; let wide = |d: Vec3| self.project(mid + d * 0.5).map_or(0.0, |q| { let v = q - c; v.x.abs().max(2.0 * v.y.abs()) * 2.0 }); let every = |px: f32| [1, 2, 4, 8].into_iter().find(|n| *n as f32 * px > 30.0);
            let (Some(eu), Some(ev)) = (every(wide(du)), every(wide(dv))) else { continue }; let wall = room::owner(&r.name).is_none(); let along = |d: Vec3, long: f32, n: i32| middles(if wall { r.corner.dot(d.abs()) } else { 0.0 }, if wall { d.dot(d.abs()) } else { 1.0 }, long, n);
            for y in along(dv, lv, ev) { for x in along(du, lu, eu) {
                let (s, t) = (x / lu, y / lv); let q = r.corner + r.u * s + r.v * t; let Some(c) = self.project(q) else { continue }; if !self.area.contains(c) || self.room.hidden(eye, q + r.n * 0.01) { continue; }
                let k = r.start + ((t * r.nv as f32) as usize).min(r.nv - 1) * r.nu + ((s * r.nu as f32) as usize).min(r.nu - 1); if drawing && self.painting.decided[k] < 0.3 { continue; } let e = if drawing { self.painting.light[k] } else { 0.2126 * self.shown[3 * k] + 0.7152 * self.shown[3 * k + 1] + 0.0722 * self.shown[3 * k + 2] };
                let e = if ratio { self.times_of(i, k) } else { e }; if e < if ratio { 0.05 } else { 0.5 } { if drawing { p.circle_filled(c, 1.0, grey(INK, 0.35 * a)); } continue; } let a = if e < if ratio { 1.95 } else { 4.5 } { 0.55 * a } else { a }; let says = if ratio { ratio::says(e) } else { format!("{:.0}", if e < 10.0 { e } else { roundly(e) }) }; p.text(c + vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, &says, small(), grey(0.0, 0.75 * a)); p.text(c, egui::Align2::CENTER_CENTER, says, small(), grey(INK, a));
            } }
        }
    }
    /// The nearest of the points where the light is calculated.
    fn patch(&self, h: &Hit) -> usize {
        let r = &self.room.rects[h.rect]; let n = r.nu * r.nv; let near = (r.start..r.start + n).min_by(|a, b| self.room.pos[*a].distance_squared(h.p).total_cmp(&self.room.pos[*b].distance_squared(h.p))).unwrap_or(r.start);
        near
    }
    fn lux_at(&self, h: &Hit) -> f32 { self.lux_of(self.patch(h)) }
    /// The same at one of the points where the light is calculated, with what was painted since.
    fn lux_of(&self, k: usize) -> f32 { let e = &self.shown[3 * k..3 * k + 3]; (0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2] + self.painting.light[k] - self.based.light[k]).max(0.0) }

    /// The one bar at the bottom, with all the hand needs: the tools, size and strength, Edit, undo and redo. Whatever one takes says what happens next; there are no modes to switch.
    /// On an iPad size, strength, undo and redo are elsewhere, see pad.rs.
    /// While one paints it draws together to the tool in use and its sliders.
    fn tools(&mut self, ui: &egui::Ui, bar: egui::Rect) {
        let pad = pad::on(); let k = if self.prefs.is(prefs::On::Fade) && !pad { let c = self.calm.clamp(0.0, 1.0); c * c * (3.0 - 2.0 * c) } else { 0.0 }; let (a, small) = ((1.0 - 2.0 * k).max(0.0), (2.0 * k - 1.0).max(0.0)); let paints = self.page == Page::Paint; let y = bar.center().y;
        let little = egui::Rect::from_center_size(bar.center(), vec2(46.0 + if self.has_size() { 2.0 } else { 1.0 } * SHORT, 42.0)); let g = self.bar(ui, "bar", egui::Rect::from_min_max(bar.min.lerp(little.min, k), bar.max.lerp(little.max, k)), 1.0);
        if small > 0.0 { let name = match self.tool { Tool::Brush => "Brush", Tool::Blur => "Blur", Tool::Fill => "Fill", Tool::Gradient => "Gradient" }; let mut x = little.left() + 12.0; icon_of(ui.painter(), name, pos2(x + 13.0, y), grey(INK, small), 19.0); x += 28.0;
            for name in ["Size", "Strength"] { if name == "Strength" || self.has_size() { self.slider(ui, name, egui::Rect::from_min_size(pos2(x, little.top()), vec2(SHORT, little.height())), small, true); x += SHORT; } } return; }
        let line = |x: f32| { ui.painter().line_segment([pos2(x, y - 11.0), pos2(x, y + 11.0)], Stroke::new(1.0, grey(1.0, 0.13 * a * g))); }; let mut x = bar.left() + 12.0;
        for (name, key, o, tool) in [("Brush", "B", Order::Brush, Tool::Brush), ("Blur", "U", Order::Blur, Tool::Blur), ("Gradient", "G", Order::Gradient, Tool::Gradient), ("Fill", "F", Order::Fill, Tool::Fill)] {
            let c = pos2(x + TOOL / 2.0, y); let on = paints && tool == self.tool; x += TOOL;
            let s = ui.interact(egui::Rect::from_center_size(c, vec2(TOOL, bar.height())), ui.scope_id().with(name), Sense::click()); self.spots.push((name, c));
            if on { ui.painter().circle_filled(c, 23.0, grey(INK, a)); } icon_of(ui.painter(), name, c, grey(if on { 0.086 } else if s.hovered() { INK } else { MUTED }, a), 24.0);
            if s.clicked() { if on { self.page = Page::Build; } else { let c = ui.ctx().clone(); self.order(&c, o); } }
            if s.hovered() { Self::tip(ui, c, name, key); }
        }
        line(x + GAP / 2.0); x += GAP;
        // size and strength, and between them the button that turns the brush round: it takes light away until the next click. What the tool in use doesn't need stays in its place, faint
        if !pad { let slot = |x: f32| egui::Rect::from_min_size(pos2(x, bar.top()), vec2(SLIDE, bar.height())); x += AIR[0]; let sized = paints && self.has_size(); self.slider(ui, "Size", slot(x), a, sized); x += SLIDE;
        self.turner(ui, pos2(x + STEP / 2.0, y), vec2(STEP, bar.height()), a); x += STEP;
        self.slider(ui, "Strength", slot(x), a, paints); x += SLIDE + AIR[1];
        line(x + GAP / 2.0); x += GAP; }
        // apart from them Edit, a pointing finger, for things, lights and walls; the shapes stand above it
        let c = pos2(x + TOOL / 2.0, y); x += TOOL;
        let s = ui.interact(egui::Rect::from_center_size(c, vec2(TOOL, bar.height())), ui.scope_id().with("Edit"), Sense::click()); self.spots.push(("Edit", c));
        if !paints { ui.painter().circle_filled(c, 23.0, grey(INK, a)); } icon_of(ui.painter(), "Edit", c, grey(if !paints { 0.086 } else if s.hovered() { INK } else { MUTED }, a), 24.0);
        if s.clicked() { let c = ui.ctx().clone(); self.order(&c, Order::Edit); } if s.hovered() && paints { Self::tip(ui, c, "Edit", "move objects, lights and walls  H"); }
        if !pad { line(x + GAP / 2.0); x += GAP + AIR[2];
        for (name, key) in [("Undo", "Z"), ("Redo", "Shift Z")] {
            let c = pos2(x + STEP / 2.0, y); if self.step(ui, name, c, vec2(STEP, bar.height()), a) { Self::tip(ui, c, name, &if system::mac() { format!("\u{2318}{}", key).replace("\u{2318}Shift ", "\u{21e7}\u{2318}") } else { format!("Ctrl {key}") }); } x += STEP;
        } }
        self.shapes(ui, bar, a);
    }
    /// Whether the tool has a size.
    fn has_size(&self) -> bool { matches!(self.tool, Tool::Brush | Tool::Blur) }

    /// Lux that one stroke of the tool adds or takes away: a brush drawn across once (measured in its middle), a fill, the bright end of a gradient.
    fn adds(&self) -> f32 { self.lux() * match self.tool { Tool::Fill => 0.5, Tool::Gradient => 1.0, Tool::Blur => 0.0, Tool::Brush => { let r = self.radius(); FLOW * 16.0 / 15.0 * r / (0.12 * r).max(0.02) } } }
    /// One slider, with its sign before it. live: whether it can be pulled now.
    fn slider(&mut self, ui: &egui::Ui, name: &'static str, b: egui::Rect, a: f32, live: bool) {
        let size = name == "Size"; let y = b.center().y; let (x0, x1) = (b.left() + 32.0, b.right() - 14.0);
        let (mut held, mut on) = (false, false); let dim = if live { 1.0 } else { 0.4 };
        if live { let s = ui.interact(b, ui.scope_id().with(("slide", name)), Sense::click_and_drag()); self.spots.push((name, pos2((x0 + x1) / 2.0, y))); held = s.is_pointer_button_down_on(); on = held || s.hovered();
            if held && let Some(p) = s.interact_pointer_pos() { let t = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0); if size { self.size = t; } else { self.strength = t; } } }
        let t = if size { self.size } else { self.strength }; let x = x0 + (x1 - x0) * t; let p = ui.painter(); let c = pos2(b.left() + 12.0, y);
        p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(2.0, grey(if live { 0.30 } else { 0.24 }, a))); p.line_segment([pos2(x0, y), pos2(x, y)], Stroke::new(2.5, grey(dim * INK, if on { a } else { 0.75 * a }))); p.circle_filled(pos2(x, y), if on { 10.0 } else { 0.14 * b.height() }, grey(dim * INK, a));
        self.sign(p, size, c, t, live, a); if held && size { self.true_size(p); }
        if on { Self::tip(ui, pos2(x, y), &self.stands(name, t), if size { "[ ]" } else { "" }); ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); }
    }

    /// Is a lamp at the ceiling hidden under one of the bars at the top, seen like this?
    fn tucked(&self, vp: Mat4) -> bool {
        let r = self.area; self.over_it.now().lamps && self.lights.iter().filter(|l| l.up == 0).any(|l| { let c = vp * Vec3::from(l.at).extend(1.0); if c.w < 0.05 { return true; }
            let (x, y) = ((c.x / c.w * 0.5 + 0.5) * r.width(), (0.5 - c.y / c.w * 0.5) * r.height()); y < M + TOP + 8.0 && (x < M + TOP + 8.0 || x > r.width() - 191.0 || (x - r.width() / 2.0 - 75.0).abs() < 110.0) })
    }
    /// How far away the whole room is seen: like a canvas at first (`far`), a little further back if a lamp would lie under a bar.
    fn clear_far(&self, mm: f32) -> f32 {
        let near = self.air * far(self.room.size, mm, self.aspect(), self.front); (0..30).map(|k| near * (1.0 + 0.02 * k as f32)).find(|d| !self.tucked(Camera { yaw: self.front.0, pitch: self.front.1, dist: *d, at: self.mid(), mm }.matrix(self.aspect()))).unwrap_or(near)
    }
    /// The point the view turns around, while it moves.
    fn turning_point(&self, ui: &egui::Ui) {
        if ui.input(|i| i.time) - self.moved < 0.12 && let Some(q) = self.project(self.pivot) { ui.painter().circle_filled(q, 3.0, grey(INK, 0.8)); ui.painter().circle_stroke(q, 7.0, Stroke::new(1.0, grey(INK, 0.4))); }
    }

    /// Round brush mark lying on the surface under the pointer.
    /// In the film the pointer is a soft disc, fuller while pressed; over the room the ring of the brush does that.
    fn film_hand(&self, ui: &egui::Ui, canvas: &egui::Response) {
        if self.script.as_ref().is_none_or(|s| s.film.is_none()) || self.page == Page::Paint && self.over.is_none() && self.hold.is_none() && canvas.contains_pointer() { return; }
        let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.any_down())); let Some(at) = at else { return }; let k = ui.ctx().animate_bool_with_time(egui::Id::unique("film hand"), down, 0.12);
        let p = ui.painter(); p.circle_filled(at, 13.0 - 3.0 * k, grey(1.0, 0.28 + 0.45 * k)); p.circle_stroke(at, 13.0 - 3.0 * k, Stroke::new(1.5, grey(1.0, 0.9)));
    }
    fn cursor(&self, ui: &egui::Ui, canvas: &egui::Response) {
        if self.pipette.is_some() { if let Some(p) = canvas.hover_pos().or(canvas.interact_pointer_pos()) && !self.orbiting { self.pipette_mark(ui, p); } return; }
        if self.page != Page::Paint || self.over.is_some() || self.hold.is_some() { return; }
        let Some(p) = self.sizing.as_ref().map(|s| s.from).or(canvas.hover_pos()).or(canvas.interact_pointer_pos()) else { return };
        let Some(h) = self.sizing.as_ref().map(|s| s.on).or_else(|| self.pick(p)) else { return };
        if self.orbiting { return; }
        let ink = if self.stroke.is_some() { 0.4 } else { 0.85 };
        match self.tool {
            Tool::Brush | Tool::Blur => {
                let a = h.n.any_orthonormal_vector(); let b = h.n.cross(a); let r = self.radius() * 0.7;
                let ring: Vec<Pos2> = (0..=64).filter_map(|k| { let t = k as f32 / 64.0 * std::f32::consts::TAU; self.project(h.p + (a * t.cos() + b * t.sin()) * r) }).collect();
                // how strong it is, as a soft disc: always a hint, clearer while one sets it (Axel)
                let clear = if self.sizing.is_some() { 1.0 } else if self.stroke.is_some() { 0.0 } else if self.prefs.is(prefs::On::Disc) { 0.35 } else { 0.0 }; if clear > 0.0 { ui.painter().add(egui::Shape::convex_polygon(ring.clone(), mark((0.04 + 0.26 * self.strength) * clear), Stroke::NONE)); }
                dots(ui.painter(), &ring, ink);
                // a short stalk square to the surface, so one feels which way it faces (Axel)
                if let (Some(foot), Some(tip)) = (self.project(h.p), self.project(h.p + h.n * (0.5 * r).clamp(0.12, 0.45))) { ui.painter().line_segment([foot, tip], Stroke::new(3.5, grey(0.0, 0.25 * ink))); ui.painter().line_segment([foot, tip], Stroke::new(1.5, mark(ink))); ui.painter().circle_filled(foot, 2.0, mark(ink)); }
            }
            _ => { ui.painter().circle_filled(p, 2.5, mark(0.8)); }
        }
        if self.sizing.is_some() {
            let strong = if self.tool == Tool::Blur || self.mode == Mode::Undecide { format!("Strength {:.0}", 100.0 * self.strength) } else { format!("{}{:.0} lux", if self.mode == Mode::Add { "+" } else { "\u{2212}" }, roundly(self.adds())) };
            let edge = self.project(h.p + self.sideways() * self.radius() * 0.7).map_or(p.x, |q| q.x.max(p.x)); note(ui.painter(), pos2(edge + 18.0, p.y.min(self.area.bottom() - M - BAR - 22.0)), egui::Align2::LEFT_CENTER, &strong, &if matches!(self.tool, Tool::Brush | Tool::Blur) { format!("Size {:.0}", 100.0 * self.size) } else { String::new() }, self.area.shrink(M), 1.0);
        }
        // the lux show beside the brush while it paints
        if self.stroke.is_some() && self.tool == Tool::Brush && !self.shown.is_empty() { let (e, more) = if self.compares() { self.compared(&h) } else { (lux(self.lux_at(&h)), String::new()) }; let edge = self.project(h.p - self.sideways() * self.radius() * 0.7).map_or(p.x, |q| q.x.min(p.x)); let q = pos2(edge - 14.0, (p.y - 26.0).max(self.area.top() + M + TOP + 20.0)); note(ui.painter(), q, egui::Align2::RIGHT_CENTER, &e, &more, self.area.shrink(M), 1.0); }
        if let Some(Stroke3::Gradient { from, to, .. }) = &self.stroke && let (Some(q), Some(p)) = (self.project(from.p), self.project(*to)) { dots(ui.painter(), &[q, p], 0.85); }
        ui.ctx().set_cursor_icon(if matches!(self.tool, Tool::Brush | Tool::Blur) { egui::CursorIcon::None } else { egui::CursorIcon::Crosshair });
    }

    /// How clearly a lamp shows once it is there: one switched off is faint.
    fn glow(l: &Light) -> f32 { if l.off { 0.45 } else { 1.0 } }
    /// While Solve searches, the lamps on show glide to where it has them now, and new ones fade in. What the hand holds follows at once. True while something moves.
    fn glide(&mut self, near: f32) -> bool {
        if self.still || self.hold.is_some() { self.drawn = self.lights.iter().map(|l| (l.clone(), Self::glow(l))).collect(); return false; }
        if self.drawn.len() == self.lights.len() && self.drawn.iter().zip(&self.lights).all(|(d, l)| d.1 == Self::glow(l) && d.0 == *l) { return false; }
        let mut old = std::mem::take(&mut self.drawn); let off = |a: &[f32; 3], b: &[f32; 3]| Vec3::from(*a).distance(Vec3::from(*b)); let mut moving = false;
        for l in &self.lights {
            let from = (0..old.len()).filter(|k| old[*k].0.kind == l.kind && old[*k].0.up == l.up).min_by(|a, b| off(&old[*a].0.at, &l.at).total_cmp(&off(&old[*b].0.at, &l.at)));
            let Some((was, seen)) = from.map(|k| old.swap_remove(k)) else { self.drawn.push((l.clone(), 0.0)); moving = true; continue };
            let to = |a: f32, b: f32| a + (b - a) * near; let mut d = l.clone(); d.at = std::array::from_fn(|k| to(was.at[k], l.at[k])); d.aim = Vec3::from(was.aim).lerp(l.aim.into(), near).normalize_or(l.aim.into()).to_array();
            (d.beam, d.length, d.open, d.distance) = (to(was.beam, l.beam), to(was.length, l.length), to(was.open, l.open), to(was.distance, l.distance)); let full = Self::glow(l); let seen = to(seen, full);
            if (seen - full).abs() < 0.01 && off(&d.at, &l.at) < 0.004 && off(&d.aim, &l.aim) < 0.004 && (d.beam - l.beam).abs() + (d.length - l.length).abs() + (d.open - l.open).abs() < 0.01 { self.drawn.push((l.clone(), full)); } else { self.drawn.push((d, seen)); moving = true; }
        }
        moving
    }

    /// The found lights: a small ring where each one sits, and a thin fan that shows aim and beam.
    fn luminaires(&self, ui: &egui::Ui) {
        let all = self.to_lamps * (1.0 - 0.3 * self.to_lux); if (all < 0.02 && self.near.is_none()) || self.answer.is_none() { return; }
        let eye = self.eye(); let (long, strong) = (self.prefs.long, self.prefs.strong);      // the lines of light: 1 is as they usually are
        let strongest = self.lights.iter().filter(|l| l.kind == Kind::Spot).map(|l| l.strength).fold(1e-6, f32::max);
        for (l, seen) in &self.drawn {
            let a = if self.near.or(self.picked).is_some_and(|n| n.0 == l.of) { 1.0 } else { all } * seen; let beams = ((seen - 0.45) / 0.55).clamp(0.0, 1.0); if a < 0.02 { continue; }      // beams: its light, gone when it is off
            let (p, d) = (Vec3::from(l.at), Vec3::from(l.aim));
            if self.room.hidden(eye, p) || self.swallowed(l) { continue; }
            let Some(c) = self.project(p) else { continue };
            if l.kind == Kind::Line {                          // line: drawn in its true length, with thin wires if it hangs
                let half = d * l.length / 2.0;
                if l.up == 0 && self.room.size.z - l.at[2] > 0.15 { for s in [-0.8, 0.8] { let q = p + half * s;
                    if let (Some(u), Some(v)) = (self.project(q), self.project(q.with_z(self.room.size.z))) { ui.painter().line_segment([u, v], Stroke::new(1.0, mark(0.35 * a))); } } }
                if let (Some(u), Some(v)) = (self.project(p - half), self.project(p + half)) { ui.painter().line_segment([u, v], Stroke::new(3.0, mark(a))); }
                continue;
            }
            if l.kind == Kind::Pendant {                                        // pendant: cord, and a ring that closes to a shade the less light goes up
                if let Some(v) = self.project(p.with_z(self.room.size.z)) { ui.painter().line_segment([c, v], Stroke::new(1.0, mark(0.35 * a))); }
                let (a0, a1) = (std::f32::consts::PI, std::f32::consts::TAU + std::f32::consts::PI * l.open);
                ui.painter().circle_filled(c, 7.0, grey(0.0, 0.6 * a));
                ui.painter().add(Shape::line((0..=32).map(|k| { let t = a0 + (a1 - a0) * k as f32 / 32.0; c + vec2(t.cos(), t.sin()) * 8.0 }).collect(), Stroke::new(1.5, mark(a))));
                ui.painter().circle_filled(c, 3.0, mark(a));
                continue;
            }
            if l.kind == Kind::Wallwasher {                                        // wallwasher: a bar along its wall, with a faint curtain of light towards what it lights and along it
                let to = vec3(l.aim[0], l.aim[1], 0.0).normalize_or(Vec3::Y); let strip = l.length > 0.0; let along = to.cross(Vec3::Z) * if strip { l.length / 2.0 } else { 0.2 }; let (to, on) = match l.up { 0 => (to, -Vec3::Z), 1 => (to, Vec3::Z), _ => (Vec3::Z, to) };
                if self.prefs.fill > 0.0 && beams > 0.01 { let end = p + to * l.distance * 0.55 * long.min(1.8) + on * 0.55 * long; let wide = if strip { 1.0 } else { 2.6 }; let all: Vec<Pos2> = [p - along, p + along, end + along * wide, end - along * wide].into_iter().filter_map(|q| self.project(q)).collect();
                    if all.len() == 4 { let mut m = egui::Mesh::default(); for (i, q) in all.into_iter().enumerate() { m.colored_vertex(q, if i < 2 { mark(self.prefs.fill * a * beams) } else { Color32::TRANSPARENT }); } m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3); ui.painter().add(Shape::mesh(m)); } }
                // the generic one is one long strip, a real one a short bar for each lamp
                let n = if strip { (l.length / 0.45).round().max(2.0) as usize } else { 2 };
                for k in (0..=n).filter(|_| beams > 0.01) {
                    let s = 2.0 * k as f32 / n as f32 - 1.0; let k = if strip { 0.38 } else { 0.6 - 0.25 * s.abs() }; let (from, end) = (p + along * s, p + to * l.distance * 0.55 * long.min(1.8) + if strip { along * s } else { along * s * 2.6 } + on * 0.55 * long);
                    let pts: Vec<Pos2> = (0..=10).filter_map(|i| self.project(from.lerp(end, i as f32 / 10.0))).collect();
                    for (i, w) in pts.windows(2).enumerate() { ui.painter().line_segment([w[0], w[1]], Stroke::new(1.0, mark((k * strong).min(1.0) * a * beams * (1.0 - i as f32 / 10.0)))); }
                }
                if let (Some(u), Some(v)) = (self.project(p - along), self.project(p + along)) { ui.painter().line_segment([u, v], Stroke::new(3.5, mark(0.95 * a))); }
                continue;
            }
            let side = d.cross(eye - p).normalize_or(Vec3::X); let many = self.lights.iter().filter(|m| m.of == l.of).count() as f32; let thin = (4.0 / many).min(1.0) * self.marked(ui, l, many as usize);      // a grid would be a thicket of lines
            if self.prefs.fill > 0.0 && beams > 0.01 && thin > 0.01 {      // a soft tone over the whole cone: its outline is that of the lamp and a round end
                let far = 0.5 * long * self.room.meet(p + d * 0.02, d, false).map_or(1.0, |h| h.p.distance(p)); let up = d.cross(side); let (s, k) = l.beam.sin_cos();
                let mut all: Vec<Pos2> = (0..40).filter_map(|i| { let (y, x) = (i as f32 / 40.0 * std::f32::consts::TAU).sin_cos(); self.project(p + (d * k + (side * x + up * y) * s) * far) }).collect(); all.push(c); let all = hull(all); let n = all.len() as u32;
                let mut m = egui::Mesh::default(); m.colored_vertex(c, mark(self.prefs.fill * thin.sqrt() * a * beams)); for q in all { m.colored_vertex(q, Color32::TRANSPARENT); } for i in 0..n { m.add_triangle(0, 1 + i, 1 + (i + 1) % n); } ui.painter().add(Shape::mesh(m));      // strongest at the lamp and gone where its lines are gone
            }
            for s in [-1.0, 1.0].into_iter().filter(|_| beams > 0.01 && thin > 0.01) {
                let e = d * l.beam.cos() + side * l.beam.sin() * s;
                let far = self.room.meet(p + e * 0.02, e, false).map_or(1.0, |h| h.p.distance(p));      // half the way to where the light lands
                let pts: Vec<Pos2> = (0..=32).filter_map(|k| self.project(p + e * 0.5 * long * far * k as f32 / 32.0)).collect();
                for (k, w) in pts.windows(2).enumerate() { ui.painter().line_segment([w[0], w[1]], Stroke::new(1.0, mark((0.55 * strong).min(1.0) * thin * a * beams * (1.0 - k as f32 / 32.0).powf(1.4)))); }
            }
            if beams > 0.01 { ui.painter().circle_filled(c, 2.0 + 3.0 * (l.strength / strongest).clamp(0.0, 1.0).sqrt(), mark(0.95 * a * beams)); }
            ui.painter().circle_stroke(c, 8.0, Stroke::new(1.0, mark(0.6 * a)));
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if let Some(mut s) = self.script.take() {
            let spots = self.spots.clone(); let done = self.stage == "final" && !self.solving && !self.waiting;
            let c = self.cam; s.view = [c.yaw, c.pitch, c.dist, c.at.x, c.at.y, c.at.z]; s.play(ctx, input, |p| self.project(p).unwrap_or(Pos2::ZERO), self.ready, done, &spots); if let Some(mm) = s.lens.take() { (self.cam.mm, self.goal.mm) = (mm, mm); } if s.film.is_some() { self.white = 3100.0; } if let Some(v) = s.see.take() { self.over_it.view = match v { "render" => View::Render, "colours" => View::Analysis, _ => View::Drawing }; } if let Some(by) = s.darker.take() { self.exposure -= by; } if let Some(room) = s.grown.take() { self.rebuild(room); } if let Some([yaw, pitch, dist, x, y, z]) = s.flown.take() { self.cam = Camera { yaw, pitch, dist, at: vec3(x, y, z), ..self.cam }; self.goal = self.cam; self.home = false; self.vp = self.matrix(); } self.script = Some(s);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let began = web_time::Instant::now(); self.tick += 1;
        self.area = ui.max_rect(); let ctx = ui.ctx().clone(); self.sized(&ctx, 0.0); self.desk(&ctx); self.listen(); self.keys(ui); self.restart_engine(ui);
        let dt = ui.input(|i| i.stable_dt).min(0.05) / self.script.as_ref().map_or(1.0, |s| s.slower()); let near = |speed: f32| 1.0 - (-dt * speed).exp();

        // everything that moves, moves softly
        if self.glide(if self.fade > 0.0 { (dt / self.fade).min(1.0) } else { near(9.0) }) { ui.ctx().request_repaint(); }
        let k = if self.still { 1.0 } else { near(18.0) }; let shape = self.aspect(); let (f, to) = (self.flat, FLAT.load(Relaxed) as u8 as f32);
        if f != to { let step = if self.still { 1.0 } else { ui.input(|i| i.stable_dt.min(0.03)) / 0.35 }; self.flat = f + (to - f).clamp(-step, step); let f = self.flat; FLATTER.store((f * f * (3.0 - 2.0 * f)).to_bits(), Relaxed); ui.ctx().request_repaint(); }
        if FLAT.load(Relaxed) && !self.orbiting && ui.input(|i| i.time) - self.moved > 0.25 { self.goal.click(); }
        if (shape - self.shape).abs() > 1e-4 {                    // as long as nobody has turned or zoomed, the room keeps filling a window that changes its shape
            let (old, new) = (self.air * far(self.room.size, self.goal.mm, self.shape, self.front), self.air * far(self.room.size, self.goal.mm, shape, self.front)); self.shape = shape;
            if (self.goal.dist - old).abs() < 0.01 && (self.goal.yaw, self.goal.pitch) == self.front { self.goal.dist = new; self.cam.dist = new; }
        }
        let (c, g) = (&mut self.cam, self.goal); let mut moving = false;
        let (mut y, mut p, mut d) = (c.yaw, c.pitch, c.dist);
        for (v, t) in [(&mut y, g.yaw), (&mut p, g.pitch), (&mut d, g.dist)] { *v += (t - *v) * k; if (t - *v).abs() > 1e-4 { moving = true; } else { *v = t; } }
        c.about(self.pivot, y, p, d);
        moving |= self.walk(ui, dt);
        if self.home { let (k, to) = (if self.still { 1.0 } else { near(9.0) }, self.focus.unwrap_or(self.mid())); self.cam.at += (to - self.cam.at) * k; moving = true; if self.cam.at.distance(to) < 0.01 || ui.input(|i| i.time) - self.moved < 0.1 { self.home = false; } }
        let flip = ui.input(|i| i.key_down(Key::Tab)); let on = |b: bool| b as u8 as f32; // held, Tab flips between the wish and the real light
        let o = match (flip, self.over_it.view) { (false, _) => self.over_it, (true, View::Drawing) => Over { view: View::Render, ..self.over_it }, _ => Over { view: View::Drawing, ..self.over_it } };
        // without any light there is nothing to render: the room is the hidden-line drawing with what one paints, and blends into the real light with the first lamp (Axel)
        // the same while the hand moves a light, a thing or a wall, until the light for it is worked out: what is half done never shows (Axel). Not for its dimmer or colour, there one wants to see the light
        let (redo, moves) = (self.answer.is_none() && self.waiting, self.moving_light()); let veiled = self.veiled; self.veiled = self.trouble.is_none() && (redo || moves || self.veiled && (self.solving || self.waiting || self.hold.is_some()));
        // and then without the paint: where lights overlapped, moving one leaves scraps of it (Axel: "a super dirty picture"). Only the light in the hand shows, until one paints again
        let was = self.clean; self.clean = if self.stroke.is_some() || flip { false } else if self.veiled { was || moves || !self.lights.is_empty() } else { was && self.to_answer < 0.99 }; if was != self.clean { self.dirty = true; }
        let bare = o.view == View::Render && (self.veiled || self.answer.is_none() || self.lights.is_empty() && !self.daylit()) || redo && o.view != View::Drawing; let o = if bare { let mut b = o; b.view = View::Drawing; b.all[0] = Layers { lines: true, ..*o.now() }; b } else { o };
        // a switch of the picture or of what lies over it is one soft, quick blend of 0.3 s, slow at both ends (Axel), also out of the calm drawing; into it at once
        if self.turned.0 != self.over_it { self.turned = (self.over_it, 0.0); } if veiled && !self.veiled { self.turned.1 = 0.0; } self.turned.1 += dt; let s = (3.0 + 60.0 * self.turned.1).min(18.0); let quick = if self.veiled { 35.0 } else { s.min(14.0) };
        for (v, t, s) in [(&mut self.plain, on(o.view != View::Render), quick), (&mut self.to_answer, on(o.view != View::Drawing), quick), (&mut self.to_miss, on(o.missed()), s),
            (&mut self.to_lux, on(o.colours()), s), (&mut self.to_contours, on(o.now().curves), s), (&mut self.to_values, on(self.over_it.now().values), s), (&mut self.to_lamps, on(self.over_it.now().lamps), s),
            (&mut self.ink, on(o.now().lines), s), (&mut self.to_cells, on(o.now().grid) * (1.0 - 0.7 * self.calm), s), (&mut self.calm, on(self.stroke.is_some() || self.sizing.is_some()), 9.0)] {
            *v += (t - *v) * near(s); if (t - *v).abs() > 0.002 { moving = true; } else { *v = t; }
        }
        if let Some(a) = &self.answer {
            let k = if self.still { 1.0 } else if self.fade > 0.0 { (dt / self.fade).min(1.0) } else { near(if self.hold.is_some() { 45.0 } else { 9.0 }) }; if self.fade > 0.0 { self.fade = (self.fade - dt).max(0.0); } let mut far = 0.0f32;
            for (s, t) in self.shown.iter_mut().zip(a.iter()) { let d = t - *s; far = far.max(d.abs()); *s += d * k; }
            if far > 0.05 { self.dirty = true; moving = true; } else { self.shown.clone_from(a); }
        }
        if self.redim && self.ready && !self.solving && self.stroke.is_none() && self.hold.is_none() { self.redim = false; self.solve(false); }      // as often as the engine can follow the slider
        self.vp = self.matrix();

        let canvas = ui.interact(self.area, ui.scope_id().with("room"), Sense::drag());
        self.hand(ui, &canvas);
        if self.compare(near(14.0)) { moving = true; }
        let picture = ui.painter().add(Shape::Noop);               // the room, filled in below: the controls may still change it
        let bare = self.script.as_ref().is_some_and(|s| s.bare); if !bare { self.values(ui); self.luminaires(ui); self.one(ui); } self.spots.clear();
        if bare {} else if self.export.is_some() { if self.over_it.reads() { self.legend(ui, self.area.bottom() - M - 12.0, 1.0); } } else {      // a picture has the scale, but no bars
        self.grip_marks(ui); if self.page == Page::Build && self.over.is_none() && self.hold.is_none() { self.build_marks(ui, canvas.hovered()); } self.cursor(ui, &canvas); self.controls(ui); self.one_panel(); self.help_panel(ui); self.question(ui); self.greet(ui); self.film_hand(ui, &canvas); }
        if std::mem::take(&mut self.dirty) { self.packed = {
            // what was painted since the last answer shows at once, on top of the real light, until the lamps for it are found
            let (light, decided) = self.wished(); let e = self.shining(); let mut all: Vec<_> = (0..light.len()).map(|i| view::pack(light[i], decided[i], &e[3 * i..3 * i + 3])).collect();
            all.extend(self.soft.iter().map(|of| { let mut v = [0.0f32; 5]; for &(i, w) in of { v[0] += w * light[i]; v[1] += w * decided[i]; for c in 0..3 { v[2 + c] += w * e[3 * i + c]; } } view::pack(v[0], v[1], &v[2..5]) })); Arc::new(all)
        }; }
        let eye = self.eye(); self.vp = self.matrix();
        let hurry = moving || self.dirty || ui.input(|i| i.pointer.any_down() || i.time - self.moved < 0.12); let gliding = moving; moving |= hurry;       // blurred reflections are the costly part: few rays, and the many only once everything rests, a part of them in each picture
        let look = view::Look { vp: self.vp, eye: eye.extend(self.prefs.punch()), screen: [0.0; 2], exposure: ease(self.exposure, 0.0008, 0.05), answer: self.to_answer, miss: self.to_miss, line: 0.0, ink: self.ink, plain: self.plain, lux: self.to_lux, contours: self.to_contours, range: if self.to_lux > 0.5 { self.range } else { 1.0 }, rays: 48.0, people: { let p = self.room.people(); [p[0], p[1], self.to_cells, on(self.page == Page::Build)] }, white: { let mut m = glam::Mat4::from_mat3(colour::balance(self.white)); m.w_axis.x = self.prefs.is(prefs::On::Film) as u8 as f32; m.w_axis.y = 1.7 * self.prefs.touch; m }, ratio: [self.ratio.to, 1.0 / (std::f32::consts::PI * self.ratio.cd.max(0.01)), self.ratio.range, 0.0] };      // where the people stand in the list, how clearly the cells around the lux values show, and whether the drawing shows materials
        ui.painter().set(picture, egui_wgpu::Callback::new_paint_callback(self.area, view::Frame { look, room: self.room.clone(), light: self.packed.clone(), rest: !hurry }));
        let more = view::MORE.load(Relaxed); if moving || more { ui.ctx().request_repaint(); } self.expose(&ctx, gliding || more);
        if let Some(s) = &mut self.script { s.drawn = true; s.work.push(began.elapsed().as_secs_f32() * 1000.0); }
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { [0.086, 0.086, 0.086, 1.0] }
}

/// In the browser: the page `web/index.html` has a canvas and has made sure that there is WebGPU.
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    let Some(page) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(w) = web_sys::window() { pad::listen(&w); }
    let canvas: web_sys::HtmlCanvasElement = page.get_element_by_id("room").expect("the canvas").unchecked_into();
    let mut options = eframe::WebOptions { renderer: eframe::Renderer::Wgpu, ..Default::default() };
    if let egui_wgpu::WgpuSetup::CreateNew(s) = &mut options.wgpu_options.wgpu_setup { s.instance_descriptor.backends = eframe::wgpu::Backends::BROWSER_WEBGPU; }
    wasm_bindgen_futures::spawn_local(async move {
        let done = eframe::WebRunner::new().start(canvas, options, Box::new(|cc| Ok(Box::new(App::new(cc))))).await;
        if let Some(w) = page.get_element_by_id("wait") { if let Err(e) = done { web_sys::console::error_1(&e); w.set_text_content(Some("Luxpaint couldn\u{2019}t start in this browser.")); } else { w.remove(); } }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Luxpaint").with_icon(egui::IconData::default()).with_inner_size([std::env::var("LUXPAINT_TEST_WIDTH").ok().and_then(|w| w.parse().ok()).unwrap_or(WINDOW.0), std::env::var("LUXPAINT_TEST_HEIGHT").ok().and_then(|w| w.parse().ok()).unwrap_or(WINDOW.1)]).with_min_inner_size(if std::env::var_os("LUXPAINT_TEST").is_some() { [600.0, 600.0] } else { [1040.0, 640.0] }).with_window_level(if std::env::var_os("LUXPAINT_TEST").is_some() { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }),      // a covered test window isn't drawn
        renderer: eframe::Renderer::Wgpu, ..Default::default()
    };
    eframe::run_native("Luxpaint", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_surface_is_reached_from_near_and_from_afar() {
        let floor = Hit { rect: 0, p: vec3(2.0, 2.0, 0.0), n: Vec3::Z }; for far in [5.0, AWAY] { assert!(across(vec3(3.0, 4.0, far), -Vec3::Z, &floor).unwrap().distance(vec3(3.0, 4.0, 0.0)) < 1e-3); }
        assert!(across(vec3(3.0, 4.0, 5.0), Vec3::Z, &floor).is_none() && across(vec3(3.0, 4.0, 5.0), Vec3::X, &floor).is_none() && across(vec3(0.0, 0.0, 1.0), vec3(1.0, 0.0, -0.001).normalize(), &floor).is_none());      // away from it, along it, and too flat
    }
    #[test]
    fn the_flat_view_snaps_to_known_ones() {
        let quarter = std::f32::consts::FRAC_PI_2; let snap = |yaw: f32, pitch: f32| { let mut c = Camera { yaw, pitch, dist: 8.0, at: Vec3::ZERO, mm: 35.0 }; c.click(); (c.yaw, c.pitch) }; let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4;
        assert!(near(snap(-quarter + 0.1, 0.08), (-quarter, 0.0))); assert!(near(snap(0.7, 1.45), (0.0, quarter)) && near(snap(-1.4, -1.45), (-quarter, -quarter)));
        for k in -5..5 { let corner = (k as f32 + 0.5) * quarter; assert!(near(snap(corner + 0.1, 0.70), (corner, ISOMETRIC)) && near(snap(corner - 0.1, -0.55), (corner, -ISOMETRIC)) && near(snap(corner, 0.1), (corner, 0.0))); }
        assert!(near(snap(-1.2, 0.3), (-1.2, 0.3)));      // in between it stays where it is
    }
    #[test]
    fn a_bar_knows_whether_the_room_lies_behind_it() {
        let room = [pos2(100.0, 50.0), pos2(200.0, 100.0), pos2(100.0, 150.0), pos2(0.0, 100.0), pos2(100.0, 100.0)]; let at = |x: f32, y: f32| meets(&room, egui::Rect::from_min_size(pos2(x, y), vec2(20.0, 20.0)));
        assert!(at(90.0, 90.0) && at(90.0, 40.0) && at(170.0, 95.0)); assert!(!at(0.0, 50.0) && !at(180.0, 130.0) && !at(90.0, 160.0) && !at(210.0, 90.0));
        assert!(meets(&room, egui::Rect::from_min_size(pos2(-50.0, 95.0), vec2(400.0, 5.0))));
    }
    #[test]
    fn what_lies_under_the_hand_follows_it_while_panning() {
        let mut c = Camera { yaw: -1.1, pitch: 0.4, dist: 12.0, at: vec3(2.0, 3.0, 1.0), mm: 35.0 }; let (p, aspect, h) = (vec3(3.0, 1.0, 0.5), 1.5, 800.0);
        let on = |c: &Camera| { let q = c.matrix(aspect).project_point3(p); egui::vec2(q.x * aspect, -q.y) * h / 2.0 }; let was = on(&c); c.slide(egui::vec2(40.0, -25.0), p, aspect, h); assert!((on(&c) - was - egui::vec2(40.0, -25.0)).length() < 0.05, "{:?}", on(&c) - was);
    }
    #[test]
    fn the_view_turns_and_zooms_around_a_point() {
        let mut c = Camera { yaw: -1.98, pitch: 0.34, dist: 17.6, at: vec3(2.7, 2.8, 2.1), mm: 35.0 }; let p = vec3(3.7, 1.7, 1.65);
        let see = |c: &Camera| { let q = c.matrix(1.5) * p.extend(1.0); vec2(q.x / q.w, q.y / q.w) }; let was = see(&c);
        c.about(p, 0.7, 1.1, 17.6); assert!((see(&c) - was).length() < 1e-4); c.about(p, -2.5, -0.4, 6.0); assert!((see(&c) - was).length() < 1e-4, "{:?} {was:?}", see(&c));
    }
}

#[cfg(test)]
mod lux_tests {
    use super::*;
    #[test]
    fn the_scale_moves_with_the_hand() {
        let at = |lux: f32, range: f32| WIDE * (lux / range).log2() / 1000f32.log2();
        let f = pulled(1.0, 50.0); assert!((at(100.0, f) - at(100.0, 1.0) - 50.0).abs() < 0.01);
        assert!((pulled(1.0, 9999.0) - 0.1).abs() < 1e-4 && (pulled(1.0, -9999.0) - 10.0).abs() < 1e-3);
        assert_eq!(tint(100.0, 1.0, 1.0), tint(1000.0, 10.0, 1.0)); assert_eq!((roundly(347.0), roundly(18.6), roundly(1119.0)), (350.0, 19.0, 1100.0));
    }
    #[test]
    fn one_stroke_of_the_brush_leaves_the_lux_it_says() {
        let room = Room::build(&room::Spec::cornell()); let mut p = Painting::new(&room); let (r, lux) = (0.5, 200.0); let step = (0.12f32 * r).max(0.02);
        for k in 0..40 { let q = vec3(0.6 + k as f32 * step, 4.8, 0.0); p.dab(&room, &Hit { p: q, n: Vec3::Z, rect: 0 }, r, lux, FLOW, Mode::Add); }
        let most = p.light.iter().cloned().fold(0.0, f32::max); let says = lux * FLOW * 16.0 / 15.0 * r / step; assert!((most / says - 1.0).abs() < 0.03, "{most} {says}");
    }
}
