//! The settings: how the app behaves for this person. Each is kept in a small file beside the rules; New puts them all back. Exposure and white belong to the painting and are saved in it.
use eframe::egui::{self, Pos2, Sense, pos2, vec2};
use std::sync::atomic::Ordering::Relaxed;
use crate::{colour::{WHITE, WHITES}, App, Over, View, FLAT, INK, LENS, M, MARKED, MUTED, PAD, TIPS, ease, grey, hint, medium, pad, rules, switch, system, text};

#[derive(Clone, Copy)] pub enum On { Around, Flip, Disc, Fade, Tips, Rules, Still, Film, Flat, Splash, Finger }
/// The file it is kept in, what the panel says, what it does (at the pointer), what holds until somebody switches. In the order of `On`.
const SWITCHES: [(&str, &str, &str, bool); 11] = [("turn around the pointer", "Orbit on pointer", "Turns the view around the pointer; when off, around the room", false), ("zoom the other way", "Invert zoom", "Swaps the zoom direction", false), ("show the brush", "Brush preview", "Shows size and strength at the pointer", true),
    ("shrink while painting", "Fade toolbars", "While painting, leaves only the tool in use during a stroke", false), ("tooltips", "Tooltips", "Explains a button when you point at it", true), ("name rules", "Rule messages", "Shows a speech bubble when a rule was used", true), ("reduce motion", "Reduce motion", "Turns animations off", false),
    ("rich colours", "Filmic curve", "ACES-style tone map, as in film: deeper shadows, softer highlights; lux values stay", true), ("no perspective", "Orthographic view", "No perspective; snaps to plans, elevations and isometric views when close", false), ("show on startup", "Splash screen", "Shows the first card each time the app starts", true),
    ("paint with a finger", "Paint by finger", "When off, only the pencil paints and one finger turns the view", true)];
/// Steps a size or a place clicks to, in metres; 0 is free.
const SNAPS: [f32; 5] = [0.0, 0.01, 0.05, 0.1, 0.25];
/// The colours of marks, and what each does (Axel, 1 January 2027; it was a switch for yellow).
const INKS: [(&str, &str); 3] = [("White", "Lights and their handles in white"), ("Yellow", "Lights and their handles in yellow"), ("Kelvin", "Each light in its own color, from warm to cool")];
const SPEEDS: (f32, f32) = (0.3, 3.0); const CONTRAST: f32 = 0.4; const ROW: f32 = 26.0;

pub struct Prefs { on: [bool; 11], /** the colour of marks: an entry of `INKS` */ pub ink: usize, pub long: f32, pub strong: f32, pub fill: f32, pub speed: f32, pub contrast: f32, /** how dark it gets where things touch, 0 to 1 */ pub touch: f32, pub snap: f32, size: f32 }
impl Default for Prefs { fn default() -> Self { Self { on: SWITCHES.map(|s| s.3), ink: 0, long: 1.0, strong: 1.0, fill: 0.1, speed: 1.0, contrast: 0.16, touch: 0.5, snap: 0.1, size: 1.0 } } }
impl Prefs {
    pub fn load() -> Self {
        let d = Self::default(); let p = Self { on: SWITCHES.map(|(file, _, _, usual)| rules::kept(file, usual)), ink: (rules::kept_number("markup color", rules::kept("yellow marks", false) as u8 as f32).max(0.0) as usize).min(INKS.len() - 1), long: rules::kept_number("cone length", d.long).clamp(0.0, 2.0), strong: rules::kept_number("cone strength", d.strong).clamp(0.0, 2.0), fill: rules::kept_number("cone fill", d.fill).clamp(0.0, 0.5), speed: rules::kept_number("turning speed", d.speed).clamp(SPEEDS.0, SPEEDS.1), contrast: rules::kept_number("contrast", d.contrast).clamp(0.0, CONTRAST), touch: rules::kept_number("contact shadow", d.touch).clamp(0.0, 1.0), snap: rules::kept_number("snap", d.snap).clamp(0.0, 0.25), size: rules::kept_number("interface size", d.size) };
        p.spread(); p
    }
    pub fn flip(&mut self, s: On) { let on = &mut self.on[s as usize]; *on = !*on; self.keep(); }
    pub fn is(&self, s: On) -> bool { self.on[s as usize] }
    pub fn keep(&self) {
        for (s, on) in SWITCHES.iter().zip(self.on) { rules::keep(s.0, on); }
        for (file, v) in [("markup color", self.ink as f32), ("turning speed", self.speed), ("contrast", self.contrast), ("contact shadow", self.touch), ("snap", self.snap), ("interface size", self.size), ("cone length", self.long), ("cone strength", self.strong), ("cone fill", self.fill)] { rules::keep_number(file, v); } self.spread();
    }
    /// What is asked for in many places.
    fn spread(&self) { TIPS.store(self.is(On::Tips), Relaxed); MARKED.store(self.ink as u8, Relaxed); FLAT.store(self.is(On::Flat), Relaxed); }
    /// How much contrast the picture gets. The rich colours have enough of their own, so there the usual setting adds none.
    pub fn punch(&self) -> f32 { self.contrast - if self.is(On::Film) { Self::default().contrast } else { 0.0 } }
}

impl App {
    /// How large the interface is drawn, and one step larger or smaller. Never so large that the bars would meet in this window.
    pub fn sized(&mut self, ctx: &egui::Context, step: f32) {
        let now = ctx.zoom_factor(); let window = self.area.size() * now; let k = pad::larger(); let most = if pad::on() { (window.x / 860.0).min(window.y / 600.0).clamp(0.8, 2.4) } else { (window.x / 1000.0).min(window.y / 680.0).clamp(1.0, 2.0) }; let fits = |v: f32| (v * k).clamp(0.8, most.max(0.8)) / k;
        if step != 0.0 { self.prefs.size = fits(((fits(self.prefs.size) + step) * 10.0).round() / 10.0); self.prefs.keep(); } let v = self.script.as_ref().and_then(|s| s.scale).unwrap_or(k * fits(self.prefs.size)); if (v - now).abs() > 1e-3 { ctx.set_zoom_factor(v); }
    }
    pub fn settings_panel(&mut self, ui: &egui::Ui, corner: Pos2, a: f32) -> egui::Rect {
        let pad = pad::on(); let more = self.debug as usize; let gap = 0.55; let wide = 320.0; let high = self.area.bottom() - M - corner.y - 2.0 * PAD + 6.0; let one = (33 + more) as f32 + 5.0 * gap;
        let two = pad || high / one < 21.0; let first = if two { 17 + more } else { 99 }; let rows = if two { first as f32 + 2.0 * gap } else { one };      // an iPad has larger lines and a low window no room for all of them, so there they stand in two columns
        let row = (high / rows).min(pad::tall(ROW)); let full = if two { 2.0 * wide - PAD } else { wide }; let b = egui::Rect::from_min_size(pos2(corner.x - full, corner.y), vec2(full, rows * row + 2.0 * PAD - 6.0)); self.block(ui, "settings", b, a);
        let x = b.left() + PAD; let y = b.top() + PAD - 3.0 + row / 2.0; let (line, gaps) = (std::cell::Cell::new(0), std::cell::Cell::new(0.0f32)); let next = || { let k = line.replace(line.get() + 1); if k == first { gaps.set(0.0); } let (k, x) = if k < first { (k, x) } else { (k - first, x + wide - PAD) }; pos2(x, y + row * (k as f32 + gaps.get())) };
        // each group stands apart: a fine line, some air, and its name in a heavier hand (Axel: hard to recognize)
        let head = |says: &str| { let begins = line.get() == 0 || line.get() == first; if !begins { gaps.set(gaps.get() + gap); } let at = next(); if !begins { ui.painter().hline(at.x..=at.x + wide - 2.0 * PAD, at.y - row * (0.5 + 0.5 * gap), egui::Stroke::new(1.0, grey(0.30, a))); } ui.painter().text(at, egui::Align2::LEFT_CENTER, says, medium(), grey(INK, a)); };
        let mut changed = false;

        // every slider: its name, where it stands, and in a few words at the pointer what it does
        let slide = |app: &mut App, name: &'static str, why: &str, t: f32, says: &str| { let at = next(); let (new, s) = app.slide(ui, name, at, (120.0, 220.0), t, says, a); if s.hovered() && !s.dragged() { why_of(app, ui, b, at.y, name, why, a); } new };

        // what one uses most comes first; each group is about one thing (Axel, 31 December 2026)
        head("Overlays");      // what lies over the picture; light and analysis each remember their own (Axel, 31 December 2026: on top)
        let Over { view, all: each, debug } = &mut self.over_it; let o = &mut each[*view as usize];
        let mut all = vec![("Lights", "Lamps", "The lamps and their cones", "L", &mut o.lamps), ("Grid", "Grid", "Lines every metre", "", &mut o.grid), ("Numbers", "Numbers", "The light as numbers", "N", &mut o.values), ("Isolines", "Isolines", "Curves of equal light", "C", &mut o.curves), ("Outlines", "Outlines", "The edges of the room and of things", "", &mut o.lines)];
        if self.debug { all.push(("Debug", "Debug view", "Where the light differs from the painting", "", debug)); } let (mut wrong, mut why) = (false, None);
        for (name, spot, says, key, on) in all { let at = next(); let (s, middle) = line_of(ui, name, *on, at, a); self.spots.push((spot, middle)); if s.clicked() { *on = !*on; wrong |= name == "Debug" && *on; } if s.hovered() { why = Some((at.y, name, if pad || key.is_empty() { says.to_string() } else { format!("{says}  {key}") })); } }
        if let Some((y, name, says)) = why { why_of(self, ui, b, y, name, &says, a); } if wrong { self.over_it.view = View::Analysis; }
        head("Image");
        let (low, high) = WHITES; let v = self.white; let at = next(); let (t, s) = self.slide(ui, "White balance", at, (120.0, 196.0), (v / low).ln() / (high / low).ln(), "", a); ui.painter().text(at + vec2(236.0, 0.0), egui::Align2::LEFT_CENTER, format!("{v:.0} K"), text(), grey(MUTED, a)); if let Some(t) = t { self.white = (ease(t, low, high) / 100.0).round() * 100.0; }
        if self.pipette_button(ui, b, at + vec2(217.0, 0.0), a) {} else if s.hovered() && !s.dragged() { why_of(self, ui, b, at.y, "White balance", "Light of this color appears white", a); }
        let v = self.exposure; if let Some(t) = slide(self, "Exposure", "Image brightness in stops, lux values stay", v, &if v == 0.5 { "0".into() } else { format!("{:+.1}", (v - 0.5) * (0.05f32 / 0.0008).log2()) }) { self.exposure = if (t - 0.5).abs() < 0.02 { 0.5 } else { t }; }
        let v = self.prefs.contrast; if let Some(t) = slide(self, "Contrast", "Image contrast, lux values stay", v / CONTRAST, &format!("{:.0} %", 100.0 * v / CONTRAST)) { self.prefs.contrast = (t * 20.0).round() / 20.0 * CONTRAST; changed = true; }
        changed |= self.toggle(ui, On::Film, next(), b, a);
        let v = self.prefs.touch; if let Some(t) = slide(self, "Contact shadow", "Darker where things touch, lux values stay", v, &if v > 0.0 { format!("{:.0} %", 100.0 * v) } else { "Off".into() }) { self.prefs.touch = (t * 20.0).round() / 20.0; changed = true; }
        head("View");
        let (low, high) = LENS; let mm = self.goal.mm;
        if let Some(t) = slide(self, "Focal length", "A shorter lens shows more of the room", (mm / low).ln() / (high / low).ln(), &format!("{mm:.0} mm")) { let mm = ease(t, low, high).round(); if mm != self.goal.mm { self.goal.fit(mm); self.cam.fit(mm); rules::keep_number("lens", mm); } }
        let (low, high) = SPEEDS; let v = self.prefs.speed; if let Some(t) = slide(self, "Orbit speed", "How fast the view turns", (v / low).ln() / (high / low).ln(), &format!("{:.0} %", 100.0 * v)) { self.prefs.speed = (ease(t, low, high) * 10.0).round() / 10.0; changed = true; }
        for s in [On::Around, On::Flip] { changed |= self.toggle(ui, s, next(), b, a); }
        head("Lights"); changed |= self.inks(ui, next(), b, a);
        let v = self.prefs.long; if let Some(t) = slide(self, "Cone length", "How far the lines of light reach, at most to where it lands", v / 2.0, &format!("{:.0} %", 100.0 * v)) { self.prefs.long = (t * 40.0).round() / 20.0; changed = true; }
        let v = self.prefs.strong; if let Some(t) = slide(self, "Line opacity", "How clearly the edges of the cones show", v / 2.0, &format!("{:.0} %", 100.0 * v)) { self.prefs.strong = (t * 40.0).round() / 20.0; changed = true; }
        let v = self.prefs.fill; if let Some(t) = slide(self, "Fill opacity", "Fills the cones with a soft tone that fades like their lines", v / 0.5, &if v > 0.0 { format!("{:.0} %", 100.0 * v) } else { "Off".into() }) { self.prefs.fill = (t * 25.0).round() / 50.0; changed = true; }
        head("Tools"); for s in [On::Disc, On::Finger].into_iter().filter(|s| pad || !matches!(s, On::Finger)) { changed |= self.toggle(ui, s, next(), b, a); }
        let v = self.prefs.snap; let k = SNAPS.iter().position(|s| (s - v).abs() < 1e-3).unwrap_or(3); let n = SNAPS.len() as f32 - 1.0;
        if let Some(t) = slide(self, "Snap step", if crate::pad::on() { "Step for moving and resizing" } else { "Step for moving and resizing, hold Option to turn it off" }, k as f32 / n, &if v > 0.0 { format!("{:.0} cm", 100.0 * v) } else { "Off".into() }) { self.prefs.snap = SNAPS[(t * n).round() as usize]; changed = true; }
        head("General"); for s in [On::Tips, On::Rules, On::Fade, On::Still, On::Splash] { changed |= self.toggle(ui, s, next(), b, a); }
        {   // the folder with IES files: only alive for testing, with Debug; in a version for handing out it stands there in grey as a hint of what comes (Axel, 30 December 2026)
            let live = self.debug;
            let q = egui::Rect::from_min_size(next() - vec2(0.0, ROW / 2.0), vec2(wide - 2.0 * PAD, ROW)); let s = ui.interact(q, ui.scope_id().with("ies"), Sense::click()); self.spots.push(("IES folder", q.center()));
            let name = self.ies.as_ref().and_then(|p| p.file_name()).map_or("Choose\u{2026}".into(), |n| n.to_string_lossy()); let p = ui.painter(); if s.hovered() && live { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
            p.text(q.left_center(), egui::Align2::LEFT_CENTER, if live { "IES folder (testing)" } else { "IES folder" }, text(), grey(if !live { 0.30 } else if s.hovered() { INK } else { MUTED }, a)); p.text(q.right_center(), egui::Align2::RIGHT_CENTER, if live { name } else { "Choose\u{2026}".into() }, medium(), grey(if live { INK } else { 0.30 }, a));
            if s.hovered() && !live { hint(p, pos2(b.left() - 10.0, q.center().y), egui::Align2::RIGHT_CENTER, "IES folder", "Planned: luminaires from your own IES files", self.area.shrink(M), a); }
            if live && s.clicked() && let Some(f) = system::choose_folder() { rules::keep_ies_folder(&f); self.ies = Some(f); if self.wish.real { self.solve(true); } }
        }
        if self.word(ui, "Reset settings", next(), false, a).0 { let flat = self.prefs.is(On::Flat); self.prefs = Prefs::default(); self.prefs.on[On::Flat as usize] = flat; self.over_it = Over::just(self.over_it.view); self.goal.fit(35.0); self.cam.fit(35.0); rules::keep_number("lens", 35.0); (self.exposure, self.white) = (0.5, WHITE); changed = true; }
        if changed { self.prefs.keep(); self.looked = -9.0; }      // Reduce motion is asked for together with the system's own wishes
        b
    }
    fn toggle(&mut self, ui: &egui::Ui, which: On, at: Pos2, b: egui::Rect, a: f32) -> bool {
        let (_, says, why, _) = SWITCHES[which as usize]; let (s, middle) = line_of(ui, says, self.prefs.is(which), at, a); self.spots.push((says, middle));
        if s.clicked() { let on = &mut self.prefs.on[which as usize]; *on = !*on; } if s.hovered() { why_of(self, ui, b, at.y, says, why, a); } s.clicked()
    }

    /// The colour of marks: three words, the chosen one filled like the chosen tool.
    fn inks(&mut self, ui: &egui::Ui, at: Pos2, b: egui::Rect, a: f32) -> bool {
        let (wide, high) = (56.0, pad::tall(ROW)); let right = at.x + 320.0 - 2.0 * PAD; ui.painter().text(at, egui::Align2::LEFT_CENTER, "Markup color", text(), grey(MUTED, a)); let was = self.prefs.ink;
        for (k, (says, why)) in INKS.into_iter().enumerate() {
            let q = egui::Rect::from_min_size(pos2(right - wide * (INKS.len() - k) as f32, at.y - high / 2.0), vec2(wide, high)); let on = k == was; let s = ui.interact(q, ui.scope_id().with(("ink", k)), Sense::click()); self.spots.push((says, q.center()));
            if on { ui.painter().rect_filled(egui::Rect::from_center_size(q.center(), vec2(wide, 22.0)), 11.0, grey(INK, a)); } ui.painter().text(q.center(), egui::Align2::CENTER_CENTER, says, text(), grey(if on { 0.086 } else if s.hovered() { INK } else { MUTED }, a));
            if s.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); why_of(self, ui, b, at.y, says, why, a); } if s.clicked() { self.prefs.ink = k; }
        }
        self.prefs.ink != was
    }
    /// The pipette in the line of the white balance (Axel, 31 December 2026). It needs light to look at. True while the pointer is on it.
    fn pipette_button(&mut self, ui: &egui::Ui, b: egui::Rect, c: Pos2, a: f32) -> bool {
        let lit = self.answer.is_some() && !self.shown.is_empty(); let s = ui.interact(egui::Rect::from_center_size(c, vec2(if pad::on() { 38.0 } else { 26.0 }, pad::tall(ROW))), ui.scope_id().with("pipette"), Sense::click_and_drag()); self.spots.push(("Pipette", c));
        if s.clicked() && lit { self.pipette = if self.pipette.is_some() { None } else { Some(false) }; } let on = self.pipette.is_some();
        crate::icon_of(ui.painter(), "Pipette", c, grey(if !lit { 0.30 } else if on || s.hovered() { INK } else { MUTED }, a), 16.0);
        if s.hovered() { why_of(self, ui, b, c.y, "Pick white", if lit { "Click something in the room that should look white" } else { "Needs light in the room first" }, a); if lit { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } } s.hovered()
    }
    /// The white balance with which the place under the pointer looks as white as it can: the light there, in the colour of its surface, as a camera would see it.
    fn white_at(&self, p: Pos2) -> Option<f32> {
        let h = self.pick(p)?; if self.answer.is_none() || self.shown.len() != 3 * self.room.pos.len() { return None; } let k = self.patch(&h); let e = glam::Vec3::from_slice(&self.shown[3 * k..3 * k + 3]) + (self.painting.light[k] - self.based.light[k]);
        crate::colour::white_of(self.room.rects[h.rect].reflectance * e.max(glam::Vec3::ZERO))
    }
    /// With the pipette in the hand a press on the room sets the white balance, at once and as long as one moves; letting go puts it back. True while nothing else may take the hand.
    pub fn picks_white(&mut self, ui: &egui::Ui, canvas: &egui::Response) -> bool {
        if !self.options || self.answer.is_none() { self.pipette = None; } let Some(held) = self.pipette else { return false }; if canvas.dragged_by(egui::PointerButton::Secondary) { return false; }
        self.orbiting = false; let (down, at) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos())); if held && !down { self.pipette = None; return true; }
        if down && canvas.is_pointer_button_down_on() { self.pipette = Some(true); if let Some(k) = at.and_then(|p| self.white_at(p)) { self.white = k; } } true
    }
    /// The pipette at the pointer, its tip on the place, and what it would set.
    pub fn pipette_mark(&self, ui: &egui::Ui, p: Pos2) {
        crate::icon_of(ui.painter(), "Pipette", p + vec2(9.0, -9.0), grey(0.0, 0.6), 26.0); crate::icon_of(ui.painter(), "Pipette", p + vec2(9.0, -9.0), crate::mark(0.95), 24.0); ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        let says = self.white_at(p).map_or("too dark".into(), |k| format!("{k:.0} K")); crate::note(ui.painter(), p + vec2(-14.0, -14.0), egui::Align2::RIGHT_CENTER, &says, "", self.area.shrink(M), 1.0);
    }
}
/// A line with a name and a switch, and where its middle is.
fn line_of(ui: &egui::Ui, says: &str, on: bool, at: Pos2, a: f32) -> (egui::Response, Pos2) {
    let q = egui::Rect::from_min_size(at - vec2(0.0, pad::tall(ROW) / 2.0), vec2(320.0 - 2.0 * PAD, pad::tall(ROW))); let s = ui.interact(q, ui.scope_id().with(says), Sense::click()); if s.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    ui.painter().text(at, egui::Align2::LEFT_CENTER, says, text(), grey(if on || s.hovered() { INK } else { MUTED }, a)); switch(ui.painter(), egui::Rect::from_center_size(pos2(q.right() - 15.0, at.y), vec2(30.0, 16.0)), on, a); (s, q.center())
}
/// What a setting does, beside the panel at its line.
fn why_of(app: &App, ui: &egui::Ui, b: egui::Rect, y: f32, name: &str, why: &str, a: f32) { hint(ui.painter(), pos2(b.left() - 12.0, y), egui::Align2::RIGHT_CENTER, name, why, app.area, a); }
