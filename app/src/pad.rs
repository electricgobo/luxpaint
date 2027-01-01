//! The version for an iPad, a trial beside the usual one (Axel, 31 December 2026): the same app, larger to hit, size and strength at the left, and hands instead of keys.
//! It comes by itself on a tablet, `?ipad` forces it and `?mac` the usual one; the gestures work in both, wherever a screen can be touched.
//! One finger paints, as in Procreate; two turn the view and zoom at the same time (Axel, 1 January 2027, with a real iPad), three shift it; two tapping undo, three redo. A setting leaves the painting to the pencil, then one finger turns the view too.
use std::{collections::BTreeMap, sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed}};
use eframe::egui::{self, Pos2, Sense, Stroke, TouchPhase, pos2, vec2};
use crate::{App, INK, M, MUTED, Mode, Order, QUIET, STEP, TOP, Tool, accent, build::Grab, grey, icon, icon_of, note, prefs, roundly, tint};

pub static PAD: AtomicBool = AtomicBool::new(false);
/// What touched the page last: 0 a mouse, 1 a finger, 2 a pencil. Told by the page, because the window library doesn't tell a pencil from a finger.
pub static HAND: AtomicU8 = AtomicU8::new(0);
/// No names while a finger only taps; they come when it stays on a button.
pub static HUSH: AtomicBool = AtomicBool::new(false);
const HOLD: f64 = 0.4;       // seconds until the name shows
const TAP: f64 = 0.35;       // a touch of several fingers shorter than this is a tap
const STILL: f32 = 9.0;      // points the fingers may stray meanwhile
const LATE: f64 = 0.08;      // so long a finger waits before it paints: a second one may follow, and then nobody wants a dab

pub fn on() -> bool { PAD.load(Relaxed) }
pub fn finger() -> bool { HAND.load(Relaxed) == 1 }
/// Height of a line one can tap: 44 points on the screen, as everything is drawn 1.2 times as large.
pub fn tall(usual: f32) -> f32 { if on() { usual.max(37.0) } else { usual } }
/// How much larger than usual everything is drawn.
pub fn larger() -> f32 { if on() { 1.2 } else { 1.0 } }
/// Keys mean nothing here: the second part of a hint without them.
pub fn keyless(more: &str) -> String {
    if !on() { return more.into(); } let m = more.split("  ").next().unwrap_or("");
    if m.chars().count() < 3 || m.starts_with(['[', '\u{2318}', '\u{21e7}']) || ["Ctrl", "Shift", "hold", "Enter", "Backspace"].iter().any(|k| m.starts_with(k)) { String::new() } else { m.replace("click", "tap") }
}

pub const HELP: &str = "# Luxpaint
You paint the light, the app finds the source.
## Hands
| Gesture | Does |
| One finger or the pencil | Paints; on a lamp or its light it moves the light |
| Two fingers | Turn the view, pinched or spread they zoom too |
| Three fingers | Shift the view |
| Two fingers tap | Undo |
| Three fingers tap | Redo |
| Double tap beside the room | The whole room again |
| Finger resting on a button | Shows its name |
## Lights
| The dot in the light | Aims it, the lamp follows |
| The edge around the light | Wider or narrower |
| The lamp | Moves it, its light stays; a tap opens its options |
| The ring around a pendant or linear light | Shines down, all around or up |
| The smaller dot of a wallwasher | A softer or sharper fade |
| Height of a pendant or linear light | Drag it in a side view without perspective, down to the floor if you like |
| Orthographic view, top right | No perspective; turn the view until it clicks into a side view |
## Only the pencil
Settings, Paint by finger: when off, only the pencil paints and one finger turns the view.
## Buttons
| Half circle | Brighten, darken, erase, in turn |
";

#[derive(Default)]
pub struct Fingers { on: BTreeMap<u64, Pos2>, most: usize, began: f64, room: bool, off: bool, middle: Option<(usize, Pos2, f32)>, turns: bool, zooms: bool, shifts: bool, sum: egui::Vec2, wide: f32, pub wait: Option<(Pos2, f64)>, /** how far a single finger went since the last picture */ pub step: egui::Vec2 }
impl Fingers { fn under_way(&self) -> bool { self.turns || self.zooms || self.shifts } }

impl App {
    /// Several fingers on the room. True while they have the say, so nothing gets painted or moved.
    pub fn fingers(&mut self, ui: &egui::Ui, canvas: &egui::Response) -> bool {
        let (now, all, any, since) = ui.input(|i| (i.time, i.events.iter().filter_map(|e| if let egui::Event::Touch { id, phase, pos, .. } = e { Some((id.0, *phase, *pos)) } else { None }).collect::<Vec<_>>(), i.any_touches(), i.pointer.press_start_time()));
        let hush = HAND.load(Relaxed) != 0 && since.is_none_or(|t| now - t < HOLD); HUSH.store(hush, Relaxed); if hush && since.is_some() { ui.ctx().request_repaint_after_secs(0.1); }
        let mut f = std::mem::take(&mut self.fingers); let gone = f.on.is_empty(); f.step = egui::Vec2::ZERO;
        for (id, phase, pos) in &all { match phase {
            TouchPhase::Start => { if f.on.is_empty() { f = Fingers { began: now, off: HAND.load(Relaxed) == 2, wait: f.wait, ..Default::default() }; } f.on.insert(*id, *pos); f.most = f.most.max(f.on.len()); }
            TouchPhase::Move => { if let Some(p) = f.on.get_mut(id) { f.step += *pos - *p; *p = *pos; } }
            _ => { f.on.remove(id); }
        } }
        if gone && f.most > 0 && !all.is_empty() { f.room = canvas.contains_pointer() || canvas.is_pointer_button_down_on() || canvas.drag_started(); }
        if !any { f.on.clear(); }
        let ours = f.most > 1 && f.room && !f.off; if !ours { self.fingers = f; return false; }
        if f.middle.is_none() && !f.under_way() {      // the second finger has just come: what the first one began is undone, unless it has been at it for a while
            let young = now - f.began < 0.5; let busy = self.stroke.is_some() || self.hold.as_ref().is_some_and(|h| h.busy()) || self.grab.as_ref().is_some_and(|g| !matches!(g, Grab::Carry { free: true, .. } | Grab::Carry { moved: false, .. } | Grab::Wall { moved: false, .. }));
            if busy && !young { f.off = true; self.fingers = f; return false; }
            f.wait = None; self.orbiting = false; self.tapped = None; if self.hold.as_ref().is_some_and(|h| !h.busy()) { self.hold = None; }
            if self.stroke.take().is_some() { self.painted = false; self.step_back(false); self.redo = std::mem::take(&mut self.spare); }
            match &self.grab { Some(Grab::Carry { free: true, .. }) | None => {} Some(Grab::Wall { moved, .. }) => { let back = *moved; self.grab = None; self.resizing = None; if back { self.step_back(false); self.redo.pop(); } }
                Some(g) => { if !matches!(g, Grab::Carry { .. }) { self.undo.pop(); } self.grab = None; self.resizing = None; } }
        }
        if f.on.is_empty() {
            if now - f.began < TAP && !f.under_way() { let c = ui.ctx().clone(); self.order(&c, if f.most == 2 { Order::Undo } else { Order::Redo }); }
            self.fingers = Fingers::default(); return true;
        }
        let n = f.on.len(); let mid = (f.on.values().fold(egui::Vec2::ZERO, |s, p| s + p.to_vec2()) / n as f32).to_pos2(); let wide = f.on.values().map(|p| p.distance(mid)).sum::<f32>() / n as f32;
        if n > 1 && let Some((m, was, old)) = f.middle && m == n {
            let (by, k) = (mid - was, if old > 1.0 { wide / old } else { 1.0 }); f.sum += by; f.wide += wide - old;
            // turning and zooming each begin once the fingers clearly mean it, and then go on together; the second of the two needs a little more, so a plain pinch hardly tilts the room
            let was = (f.turns, f.zooms, f.shifts);
            if f.most > 2 { f.shifts |= f.sum.length() > STILL; f.turns = false; f.zooms = false; } else { f.turns |= f.sum.length() > if f.zooms { 2.5 * STILL } else { STILL }; f.zooms |= f.wide.abs() > if f.turns { 1.3 * STILL } else { 0.7 * STILL }; }
            if was != (f.turns, f.zooms, f.shifts) {
                self.pivot = Some(()).filter(|_| self.prefs.is(prefs::On::Around) || f.zooms || f.shifts).and_then(|_| { let (eye, d) = self.sight(mid); self.room.meet(eye, d, true) }).map_or(self.mid(), |h| h.p);
            }
            if f.shifts { self.pan(by); } if f.turns { self.turn(by, 0.007); } if f.zooms { self.goal.dist = (self.goal.dist / k).clamp(2.0, 40.0); if !f.turns { self.pan(by); } }
            if f.under_way() { self.moved = now; }
        }
        f.middle = Some((n, mid, wide)); self.fingers = f; ui.ctx().request_repaint(); true
    }
    /// Where a stroke begins. A finger waits a moment, see `LATE`; a mouse and a pencil begin at once.
    pub fn begins(&mut self, ui: &egui::Ui, canvas: &egui::Response) -> Option<Pos2> {
        let p = canvas.drag_started_by(egui::PointerButton::Primary).then(|| canvas.interact_pointer_pos()).flatten().filter(|_| self.stroke.is_none()); if !finger() { return p; }
        let now = ui.input(|i| i.time); if let Some(p) = p { if self.panels.iter().any(|open| *open) { return None; }      // a tap beside an open panel only closes it
            if self.page != crate::Page::Paint || !self.prefs.is(prefs::On::Finger) || self.pick(p).is_none() { return Some(p); } self.fingers.wait = Some((p, now)); }
        let (p, t) = self.fingers.wait?; let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down())); ui.ctx().request_repaint();
        if now - t > LATE || !down || at.is_some_and(|q| q.distance(p) > 6.0) { self.fingers.wait = None; Some(p) } else { None }
    }

    /// Size and strength at the left, for the other hand, and between them the button that turns the brush round; undo and redo below, under the thumb, as in Procreate (Axel didn't want them at the top left).
    pub fn left_bar(&mut self, ui: &egui::Ui, a: f32) {
        let r = self.area; let back = 2.0 * STEP + 14.0; let long = ((r.height() - 2.0 * (M + TOP + 14.0) - STEP - back) / 2.0).clamp(100.0, 170.0); let high = 2.0 * long + STEP + back; let b = egui::Rect::from_min_size(pos2(r.left() + M, r.center().y - high / 2.0), vec2(TOP, high));
        let g = self.bar(ui, "left", b, a); let paints = self.page == crate::Page::Paint; let sized = paints && self.has_size();
        self.upright(ui, "Size", egui::Rect::from_min_size(b.min, vec2(TOP, long)), a, sized); self.turner(ui, pos2(b.center().x, b.top() + long + STEP / 2.0), vec2(TOP, STEP), a);
        self.upright(ui, "Strength", egui::Rect::from_min_size(b.min + vec2(0.0, long + STEP), vec2(TOP, long)), a, paints);
        let y = b.bottom() - back + 2.0; ui.painter().line_segment([pos2(b.center().x - 11.0, y), pos2(b.center().x + 11.0, y)], Stroke::new(1.0, grey(1.0, 0.13 * a * g)));
        for (k, name) in ["Undo", "Redo"].into_iter().enumerate() { let c = pos2(b.center().x, y + 4.0 + (k as f32 + 0.5) * STEP); if self.step(ui, name, c, vec2(TOP, STEP), a) { crate::hint(ui.painter(), pos2(b.right() + 14.0, c.y), egui::Align2::LEFT_CENTER, name, if k == 0 { "or tap with two fingers" } else { "or tap with three fingers" }, r, 1.0); } }
    }
    /// A slider that stands: its sign above it, more is up.
    fn upright(&mut self, ui: &egui::Ui, name: &'static str, b: egui::Rect, a: f32, live: bool) {
        let size = name == "Size"; let x = b.center().x; let (y0, y1) = (b.bottom() - 22.0, b.top() + 44.0); let dim = if live { 1.0 } else { 0.4 }; let mut held = false; let mut on = false;
        if live { let s = ui.interact(b, ui.scope_id().with(("slide", name)), Sense::click_and_drag()); self.spots.push((name, pos2(x, (y0 + y1) / 2.0))); held = s.is_pointer_button_down_on(); on = held || s.hovered();
            if held && let Some(p) = s.interact_pointer_pos() { let t = ((y0 - p.y) / (y0 - y1)).clamp(0.0, 1.0); if size { self.size = t; } else { self.strength = t; } } }
        let t = if size { self.size } else { self.strength }; let y = y0 + (y1 - y0) * t; let p = ui.painter();
        p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(2.5, grey(if live { 0.30 } else { 0.24 }, a))); p.line_segment([pos2(x, y0), pos2(x, y)], Stroke::new(3.0, grey(dim * INK, if on { a } else { 0.75 * a }))); p.circle_filled(pos2(x, y), if on { 12.0 } else { 10.0 }, grey(dim * INK, a));
        self.sign(p, size, pos2(x, b.top() + 20.0), t, live, a); if held && size { self.true_size(p); } if on { note(p, pos2(b.right() + 14.0, y), egui::Align2::LEFT_CENTER, &self.stands(name, t), "", self.area, a); }
    }
    /// What a slider stands at, in words: with the lux colours on the strength says how much light it adds.
    pub fn stands(&self, name: &str, t: f32) -> String {
        if name == "Strength" && self.tool != Tool::Blur && self.over_it.colours() && self.mode != Mode::Undecide { format!("{name} {}{:.0} lux", if self.mode == Mode::Add { "+" } else { "\u{2212}" }, roundly(self.adds())) } else { format!("{name} {:.0}", t * 100.0) }
    }
    /// The sign of a slider: a ring that grows, or a disc that gets brighter.
    pub fn sign(&self, p: &egui::Painter, size: bool, c: Pos2, t: f32, live: bool, a: f32) {
        let dim = if live { 1.0 } else { 0.4 }; let lux = self.tool != Tool::Blur && self.over_it.colours() && self.mode != Mode::Undecide;
        if size { p.circle_stroke(c, 2.0 + 5.5 * t, Stroke::new(1.4, grey(dim * MUTED, a))); } else { p.circle_filled(c, 6.0, if !live { grey(0.24, a) } else if lux && !self.compares() { tint(self.adds(), self.range, a) } else { accent((0.12 + 0.88 * t) * a) }); p.circle_stroke(c, 6.5, Stroke::new(1.0, grey(dim * QUIET, a))); }
    }
    /// The brush at its true size in the room, while one sets it.
    pub fn true_size(&self, p: &egui::Painter) {
        if let Some(e) = self.project(self.mid()) && let Some(f) = self.project(self.mid() + self.sideways() * self.radius()) { p.circle_filled(e, e.distance(f), grey(1.0, 0.06 + 0.5 * self.strength)); p.circle_stroke(e, e.distance(f), Stroke::new(1.2, accent(1.0))); }
    }
    /// The button that turns the brush round: it takes light away until the next click. Here it also comes by the eraser, which has a key on the Mac.
    pub fn turner(&mut self, ui: &egui::Ui, c: Pos2, field: egui::Vec2, a: f32) {
        let s = ui.interact(egui::Rect::from_center_size(c, field), ui.scope_id().with("turn round"), Sense::click()); self.spots.push(("Turn round", c)); let (on, erases, can) = (self.mode != Mode::Add, self.mode == Mode::Undecide, self.page == crate::Page::Paint && self.tool != Tool::Blur);
        if on && can { ui.painter().circle_filled(c, 20.0, grey(1.0, 0.15 * a)); } icon_of(ui.painter(), if erases { "Erase" } else { "Turn round" }, c, grey(if !can { 0.40 } else if on || s.hovered() { INK } else { MUTED }, a), 24.0);
        let next = match self.mode { Mode::Add => ("Darken", Order::Darken), Mode::Subtract if crate::pad::on() => ("Erase", Order::Erase), _ => ("Lighten", Order::Lighten) };
        if s.clicked() && can { let c = ui.ctx().clone(); self.order(&c, next.1); }
        if s.hovered() && can { if on_pad_note(ui, c, field, next.0, self.area) { return; } Self::tip(ui, c, next.0, if crate::system::mac() { "hold \u{2325} to switch" } else { "hold Alt to switch" }); }
    }
    /// Undo or redo.
    pub fn step(&mut self, ui: &egui::Ui, name: &'static str, c: Pos2, field: egui::Vec2, a: f32) -> bool {
        let (can, o) = if name == "Undo" { (!self.undo.is_empty(), Order::Undo) } else { (!self.redo.is_empty(), Order::Redo) };
        let s = ui.interact(egui::Rect::from_center_size(c, field), ui.scope_id().with(name), Sense::click()); self.spots.push((name, c)); icon(ui.painter(), name, c, grey(if !can { 0.40 } else if s.hovered() { INK } else { MUTED }, a));
        if s.clicked() { let c = ui.ctx().clone(); self.order(&c, o); } s.hovered()
    }
    /// A second one of the chosen thing, below its materials beside Remove. It hangs on the hand until the next tap.
    pub fn twin_button(&mut self, ui: &egui::Ui, c: Pos2, a: f32) {
        let q = egui::Rect::from_center_size(c, vec2(TOP, TOP)); self.block(ui, "twin", q, a); let s = ui.interact(q, ui.scope_id().with("Duplicate"), Sense::click()); self.spots.push(("Duplicate", c));
        icon(ui.painter(), "Duplicate", c, grey(if s.hovered() { INK } else { MUTED }, a)); if s.hovered() { crate::hint(ui.painter(), c - vec2(30.0, 0.0), egui::Align2::RIGHT_CENTER, "Duplicate", "tap where it goes", self.area, 1.0); } if s.clicked() { self.twin(c); }
    }
}
/// The name of a button in the bar at the left stands beside it, not above.
fn on_pad_note(ui: &egui::Ui, c: Pos2, field: egui::Vec2, name: &str, within: egui::Rect) -> bool { if !on() { return false; } crate::hint(ui.painter(), pos2(c.x + field.x / 2.0 + 14.0, c.y), egui::Align2::LEFT_CENTER, name, "", within, 1.0); true }

/// An iPad calls itself a Mac, but no Mac has a screen one can touch. Others say that a finger is what mostly points; on a laptop with such a screen that is the trackpad.
#[cfg(target_arch = "wasm32")]
fn tablet(window: &web_sys::Window) -> bool {
    use wasm_bindgen::JsValue; let n: JsValue = window.navigator().into(); let of = |k: &str| js_sys::Reflect::get(&n, &k.into()).unwrap_or(JsValue::UNDEFINED); let touch = of("maxTouchPoints").as_f64().unwrap_or(0.0) > 1.0; let name = of("platform").as_string().unwrap_or_default();
    touch && (name.starts_with("Mac") || name == "iPad" || js_sys::eval("matchMedia('(pointer: coarse)').matches").is_ok_and(|m| m.as_bool() == Some(true)))
}
/// Reads the address and listens to what touches the page.
#[cfg(target_arch = "wasm32")]
pub fn listen(window: &web_sys::Window) {
    use wasm_bindgen::{JsCast, prelude::*};
    let asked = window.location().search().unwrap_or_default(); let asks = |p: &str| asked.trim_start_matches('?').split('&').any(|q| q.split('=').next() == Some(p)); PAD.store(asks("ipad") || !asks("mac") && tablet(window), Relaxed);
    let hear = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| { let kind = js_sys::Reflect::get(&e, &"pointerType".into()).ok().and_then(|k| k.as_string()).unwrap_or_default(); HAND.store(match &kind[..] { "touch" => 1, "pen" => 2, _ => 0 }, Relaxed); });
    let _ = window.add_event_listener_with_callback_and_bool("pointerdown", hear.as_ref().unchecked_ref(), true); hear.forget();      // for as long as the page is there
}

#[cfg(test)]
mod tests {
    #[test]
    fn hints_lose_their_keys() {
        super::PAD.store(true, super::Relaxed); let all: Vec<String> = ["B", "back to render  V", "\u{2318}Z", "click, then place it", "Backspace", "OBJ, STL or glTF"].iter().map(|m| super::keyless(m)).collect(); super::PAD.store(false, super::Relaxed);
        assert_eq!(all, ["", "back to render", "", "tap, then place it", "", "OBJ, STL or glTF"]); assert_eq!(super::keyless("B"), "B");
    }
}
