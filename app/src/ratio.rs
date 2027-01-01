//! Ratio: Analysis doesn't tell how much light falls somewhere, but how many times brighter one sees a place than another (Axel, 31 December 2026: "Use lux for lux and brightness cd/m for ratio").
//! Brightness is what a matt surface sends back, lux times reflectance over pi, in cd/m²; gloss is not in it. The place that counts as 1 has a ring one can drag. It begins somewhere typical for the room.
use eframe::egui::{self, Color32, Pos2, Sense, Stroke, Vec2, pos2, vec2};
use glam::Vec3;
use crate::{App, INK, grey, note, roundly, room::{Hit, Kind, owner}};

/// The place that counts as 1 (where it lies and which way the surface looks), and how bright it is, gliding.
/// range: where its scale stands. Everything else works as for lux, only the metric and the colours differ (Axel).
pub struct Ratio { pub on: bool, pub at: Option<(Vec3, Vec3)>, pub cd: f32, pub to: f32, pub held: bool, pub range: f32, /** from where the hand took the ring to its middle, so that it doesn't jump */ pub by: Vec2 }
impl Default for Ratio { fn default() -> Self { Self { on: false, at: None, cd: 0.0, to: 0.0, held: false, range: 1.0, by: Vec2::ZERO } } }
/// How many times and colour, the same as TIMES in view.wgsl. Not those of lux, so that nobody takes one for the other, and none a lamp has: it shall read as a diagram, not as light (Axel, 31 December 2026).
/// Magma, a scale from science, chosen by Axel among four (31 December 2026): near black and violet darker than the ring, purple around it, red, orange and pale yellow brighter; each is also lighter than the one before, so it reads without seeing colours.
const STEPS: [(f32, [f32; 3]); 8] = [(0.1, [0.001, 0.000, 0.014]), (0.3, [0.219, 0.061, 0.425]), (1.0, [0.557, 0.163, 0.505]), (3.0, [0.863, 0.284, 0.412]), (5.0, [0.958, 0.411, 0.360]), (10.0, [0.995, 0.639, 0.437]), (20.0, [0.994, 0.863, 0.619]), (30.0, [0.987, 0.991, 0.750])];
/// How far the ring reaches from its middle: large, so that nobody misses what everything is compared with (Axel, 31 December 2026; it was 9). Its middle point is the place that counts.
pub const WIDE: f32 = 32.0;
/// From the darkest to the brightest: 300 times, 0.1 to 30. Up to 100 was too wide, a clear accent is 5, a strong one 10, from 30 on it is theatre (Axel, 1 January 2027).
pub const SPAN: f32 = 300.0;
/// The numbers on its scale, in even steps; it can be pulled like the one for lux.
pub const MARKS: [f32; 10] = [0.01, 0.03, 0.1, 0.3, 1.0, 3.0, 10.0, 30.0, 100.0, 300.0];
pub fn tint(times: f32, range: f32, a: f32) -> Color32 {
    let l = (times / range).clamp(0.1, 0.1 * SPAN).log2(); let i = (1..STEPS.len()).find(|i| STEPS[*i].0.log2() >= l).unwrap_or(STEPS.len() - 1); let (u, v) = (STEPS[i - 1], STEPS[i]); let t = (l - u.0.log2()) / (v.0.log2() - u.0.log2());
    let c = |j: usize| ((u.1[j] + (v.1[j] - u.1[j]) * t) * 255.0) as u8; Color32::from_rgba_unmultiplied(c(0), c(1), c(2), (255.0 * a) as u8)
}
/// As one would say it: 0.4, 1, 1.5, 7, 120.
pub fn says(times: f32) -> String { if times < 2.95 { let t = (10.0 * times).round() / 10.0; format!("{t}") } else { format!("{:.0}", roundly(times)) } }
fn candela(cd: f32) -> String { format!("{} cd/m\u{b2}", if cd < 9.95 { format!("{cd:.1}") } else { format!("{:.0}", roundly(cd)) }) }

impl App {
    pub fn compares(&self) -> bool { self.ratio.on && self.over_it.colours() }
    /// The brightness of one of the points where the light is calculated, with what was painted since.
    pub fn cd_of(&self, rect: usize, k: usize) -> f32 {
        let own = self.room.rects[rect].reflectance; let more = self.painting.light[k] - self.based.light[k]; let e = Vec3::new(self.shown[3 * k], self.shown[3 * k + 1], self.shown[3 * k + 2]) + more;
        (own * e).dot(Vec3::new(0.2126, 0.7152, 0.0722)).max(0.0) / std::f32::consts::PI
    }
    pub fn times_of(&self, rect: usize, k: usize) -> f32 { self.cd_of(rect, k) / self.ratio.cd.max(0.01) }
    /// Where the ring lies now. If the thing under it was moved away, on what is behind.
    pub fn ringed(&self) -> Option<Hit> { let (p, n) = self.ratio.at?; self.room.pick(p + n * 0.02, -n) }
    /// A place in sight, free of the bars, that is as bright as the middle one of all: half of what one sees is brighter, half is darker.
    fn typical(&self) -> Option<(Vec3, Vec3)> {
        let eye = self.eye(); let free = self.area.shrink2(vec2(110.0, 100.0)); let mut all = vec![];
        for (i, r) in self.room.rects.iter().enumerate().filter(|(_, r)| r.kind == Kind::Matt && !r.tri && r.nu * r.nv > 1 && r.n.dot(eye - r.corner) > 0.0) {
            for v in (r.nv / 16..r.nv).step_by((r.nv / 8).max(1)) { for u in (r.nu / 16..r.nu).step_by((r.nu / 8).max(1)) {
                let k = r.start + v * r.nu + u; let p = self.room.pos[k]; if let Some(q) = self.project(p).filter(|q| free.contains(*q)) { all.push((self.cd_of(i, k), p, r.n, q, owner(&r.name).is_some())); }
            } }
        }
        all.retain(|a| !self.room.hidden(eye, a.1 + a.2 * 0.01)); if all.is_empty() { return None; } all.sort_by(|a, b| a.0.total_cmp(&b.0)); let mid = all[all.len() / 2].0.max(0.01); let c = free.center();
        // rather a wall than a thing, rather near the middle
        let off = |a: &(f32, Vec3, Vec3, Pos2, bool)| (a.0.max(0.01) / mid).ln().abs() + 0.3 * a.3.distance(c) / free.width() + if a.4 { 0.5 } else { 0.0 };
        all.iter().min_by(|a, b| off(a).total_cmp(&off(b))).map(|a| (a.1, a.2))
    }
    /// How bright the place of the ring is, softly. near: how much of the way in this picture. True while it still moves.
    pub fn compare(&mut self, near: f32) -> bool {
        let to = self.compares() as u8 as f32; let mut moving = (to - self.ratio.to).abs() > 0.002; self.ratio.to = if moving { self.ratio.to + (to - self.ratio.to) * near } else { to };
        if !self.ratio.on || self.answer.is_none() || self.shown.len() != 3 * self.room.pos.len() { return moving; }
        if self.ringed().is_none() { self.ratio.at = self.typical(); self.ratio.cd = 0.0; }
        let Some(h) = self.ringed() else { return moving }; let cd = self.cd_of(h.rect, self.patch(&h)); let was = self.ratio.cd;
        self.ratio.cd = if was <= 0.0 || (cd - was).abs() < 0.002 * cd.max(0.01) { cd } else { moving = true; was + (cd - was) * near }; moving
    }
    /// The ring. It is drawn into an exported picture too, there nobody can pull it.
    pub fn one(&mut self, ui: &egui::Ui) {
        let a = self.ratio.to * self.to_lux; if a < 0.02 || self.answer.is_none() || self.stroke.is_some() { return; } let Some(h) = self.ringed() else { return };
        let Some(c) = self.project(h.p).filter(|c| self.area.contains(*c)) else { return }; if !self.ratio.held && self.room.hidden(self.eye(), h.p + h.n * 0.01) { return; }
        let mut on = false;
        if self.export.is_none() && self.compares() {
            let s = ui.interact(egui::Rect::from_center_size(c, Vec2::splat(2.0 * WIDE + 8.0)), ui.scope_id().with("ring"), Sense::drag()); on = s.hovered() || s.dragged(); self.ratio.held = s.dragged(); if s.drag_started() { self.ratio.by = ui.input(|i| i.pointer.press_origin()).map_or(Vec2::ZERO, |q| c - q); }
            if on { ui.ctx().set_cursor_icon(if s.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }); }
            // under the hand, but never onto glass or out of the room
            if s.dragged() && let Some(q) = s.interact_pointer_pos() && let Some(h) = self.pick(q + self.ratio.by).filter(|h| matches!(self.room.rects[h.rect].kind, Kind::Matt | Kind::Ball)) { self.ratio.at = Some((h.p, h.n)); ui.ctx().request_repaint(); }
        }
        let p = ui.painter(); p.circle_stroke(c, WIDE, Stroke::new(4.5, Color32::from_black_alpha((110.0 * a) as u8))); p.circle_stroke(c, WIDE, Stroke::new(if on { 2.6 } else { 2.0 }, grey(INK, a))); p.circle_filled(c, 2.4, grey(INK, a));
        let more = if on { candela(self.ratio.cd) } else { String::new() }; note(p, if on { pos2(c.x, c.y - WIDE - 25.0) } else { c + vec2(WIDE + 9.0, 0.0) }, if on { egui::Align2::CENTER_CENTER } else { egui::Align2::LEFT_CENTER }, "\u{d7}1", &more, self.area, a);      // above the finger while it is pulled
    }
    /// What the pointer rests on, compared with the ring.
    pub fn compared(&self, h: &Hit) -> (String, String) { let k = self.patch(h); (format!("\u{d7}{}", says(self.times_of(h.rect, k))), candela(self.cd_of(h.rect, k))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn said_shortly() { assert_eq!([0.04, 0.42, 1.0, 1.52, 2.96, 7.4, 47.3, 123.0].map(says), ["0", "0.4", "1", "1.5", "3", "7", "47", "120"]); assert_eq!((candela(0.95), candela(123.0)), ("0.9 cd/m\u{b2}".into(), "120 cd/m\u{b2}".into())); }
    #[test]
    fn colours_as_in_the_shader() {
        let text = include_str!("view.wgsl"); let line = text.lines().find(|l| l.starts_with("const TIMES")).unwrap();
        for (t, c) in STEPS { let s = format!("vec4f({t}, {:.3}, {:.3}, {:.3})", c[0], c[1], c[2]); assert!(line.contains(&s), "{s}"); let q = tint(t, 1.0, 1.0); assert!((q.r() as f32 - 255.0 * c[0]).abs() < 2.5); }
        assert_eq!(tint(10.0, 1.0, 1.0), tint(100.0, 10.0, 1.0)); assert!(STEPS.windows(2).all(|w| { let l = |c: [f32; 3]| 0.2126 * c[0].powf(2.2) + 0.7152 * c[1].powf(2.2) + 0.0722 * c[2].powf(2.2); l(w[1].1) > l(w[0].1) }));      // each lighter than the one before
    }
}
