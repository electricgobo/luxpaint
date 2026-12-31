//! The lights: the main menu at the top middle. It says what is placed, and holds what is for all lights together: how closely Solve follows the painting, finding all again, the rules.
use eframe::egui::{self, Key, Sense, Stroke, pos2, vec2};
use serde::{Deserialize, Serialize};
use crate::{App, INK, M, MUTED, TOP, glass, grey, icon, icon_of, medium, hint, engine::{Kind, Light}, pane, rules, text};

/// What the user wants of Solve. detail: 0 few lights, 1 balanced, 2 as close as possible; real: only luminaires out of the folder with IES files.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish { pub detail: u8, pub real: bool }
impl Default for Wish { fn default() -> Self { Self { detail: 1, real: false } } }
impl Wish {
    /// Everything Solve has to keep to, the last word last: how things usually are, what the user wrote, and `only`, the kind a light is changed to in its panel. Before
    /// 29 December 2026 all of this came first, so "Museum angle" brought spotlights back that had been left out. For Solve a downlight
    /// is a spot that shines straight down: the floor gets downlights, anything aimed is a spotlight.
    /// Uplights are a kind of their own, whatever they are (spots, lines, wallwashers), so the others are only left out "above".
    pub fn rules(only: Option<usize>, written: Vec<rules::Rule>) -> Vec<rules::Rule> {
        let rule = |light: &str, place: &str, what: &str, relation: &str, value: f64, unit: &str| rules::Rule { light: light.into(), place: place.into(), what: what.into(), relation: relation.into(), value: value as _, unit: unit.into() }; let never = |light: &str| rule(light, if light == "uplights" { "anywhere" } else { "above" }, "forbidden", "exactly", 0.0, "none"); let uses: [bool; 6] = std::array::from_fn(|k| only.is_none_or(|i| i == k)); let [down, spot, .., up] = uses;
        let mut all = if down && spot { vec![rule("spots", "floor", "tiltFromVertical", "exactly", 0.0, "degrees")] } else { vec![] }; if up { all.push(rule("uplights", "ceiling", "tiltFromVertical", "exactly", 0.0, "degrees")); } all.extend(written);
        match (down, spot) { (true, true) => {} (true, false) => all.push(rule("spots", "above", "tiltFromVertical", "exactly", 0.0, "degrees")), (false, true) => all.push(rule("spots", "above", "tiltFromVertical", "atLeast", 15.0, "degrees")), _ => all.push(never("spots")) }
        for (light, on) in ["wallwashers", "lines", "pendants", "uplights"].into_iter().zip(&uses[2..]) { if !on { all.push(never(light)); } } all
    }
}

/// Which of the six a found lamp is.
pub fn kind(l: &Light) -> usize { if l.up > 0 { return 5; } match l.kind { Kind::Spot if l.aim[0].hypot(l.aim[1]) < 0.02 * l.aim[2].abs() => 0, k => k as usize + 1 } }

/// The groups that ERCO, iGuzzini and Zumtobel share for indoors (29 December 2026), without the special cases.
pub const KINDS: [(&str, &str, &str); 6] = [("Downlight", "Downlights", "Shines straight down from the ceiling, a round pool on the floor."), ("Spot", "Spotlights", "Aimed at a wall, an object or a person."), ("Wallwasher", "Wallwashers", "Lights a whole wall evenly from the ceiling."), ("Line", "Linear", "A long, slim luminaire or a continuous row that glows evenly along its length."), ("Pendant", "Pendants", "Hangs from the ceiling and lights what is around it."), ("Uplight", "Uplights", "Lights the ceiling or a wall from below: from the floor, or a row on a side wall.")];
/// How a light is called, or several of its kind.
pub fn name(k: usize, n: usize) -> String { let (one, many, _) = KINDS[k]; if n > 1 { format!("{n} {}", if k == 3 { "lines".into() } else { many.to_lowercase() }) } else { one_of(one).into() } }
fn one_of(name: &'static str) -> &'static str { match name { "Spot" => "Spotlight", "Line" => "Linear", n => n } }

/// Luxpaint always finds the light itself (Axel, 29 December 2026: kinds to pick from said "Auto does not work"). So the menu only shows what is there: closed one bar
/// with a ring and the numbers, open the same bar with the list below it, and behind the three dots what is for all lights together.
const GAP: f32 = 8.0; const STEP: f32 = 86.0; const KNOB: f32 = 42.0;

impl App {
    /// How far the ring has come. The engine answers in stages (rough, refined, final), so it glides from one to the next; how long a stage takes nobody knows.
    fn progress(&mut self, ui: &egui::Ui) -> bool {
        let busy = self.solving || self.waiting; if busy && !self.busy { self.ring = 0.0; } self.busy = busy; let dt = ui.input(|i| i.stable_dt).min(0.05);
        let (to, speed) = if self.waiting { (0.8, 0.5) } else if self.solving { match self.stage.as_str() { "" => (0.35, 2.0), "rough" => (0.65, 2.0), _ => (0.9, 2.0) } } else { (if self.lights.is_empty() { 0.0 } else { 1.0 }, 5.0) };
        let goal = if busy { f32::max(to, self.ring) } else { to }; self.ring += (goal - self.ring) * (1.0 - (-dt * speed).exp()); if (goal - self.ring).abs() < 0.004 { self.ring = goal; } else { ui.ctx().request_repaint(); } busy
    }
    /// The bulb in a faint ring, which fills while light is being worked out and goes faint again when it is done (Axel).
    fn draw_ring(&self, ui: &egui::Ui, c: egui::Pos2, rad: f32, ink: f32, faint: f32, a: f32) {
        let p = ui.painter(); icon_of(p, "Bulb", c, grey(ink, a), 24.0); let full = a * ui.ctx().animate_bool_with_time(egui::Id::unique("ring"), self.busy, if self.busy { 0.1 } else { 0.7 }); p.circle_stroke(c, rad, Stroke::new(2.0, grey(1.0, 0.20 * full.max(faint * a))));
         let n = (self.ring * 72.0).ceil() as usize; if n == 0 || full < 0.01 { return; }
        let dots: Vec<egui::Pos2> = (0..=n).map(|k| { let t = std::f32::consts::TAU * (k as f32 / n as f32 * self.ring - 0.25); c + vec2(t.cos(), t.sin()) * rad }).collect(); p.add(egui::Shape::line(dots, Stroke::new(2.0, grey(INK, full))));
    }
    pub fn no_fit(&self) -> String { if self.enough { "Daylight is already brighter here".into() } else { format!("No {} fits here", one_of(KINDS[self.turning].0).to_lowercase().replace("linear", "line")) } }
    pub fn lights_menu(&mut self, ui: &egui::Ui, a: f32) {
        let r = self.area; let busy = self.progress(ui); let was_open = self.choosing;
        let count: [usize; 6] = std::array::from_fn(|k| self.lights.iter().filter(|l| kind(l) == k).count()); let all = self.lights.len(); let some = !self.waiting && self.trouble.is_none() && all > 0;
        let open = if self.still { self.choosing as u8 as f32 } else { ui.ctx().animate_bool_with_time(egui::Id::unique("lights open"), self.choosing, 0.18) }; let open = open * open * (3.0 - 2.0 * open);
        // the bulb in its ring and what is placed; words only when something went wrong or no light was found. The ring runs along the round end of the bar, so the bulb can be as large as the other icons (Axel)
        let says = if let Some(t) = &self.trouble { format!("No lights: {t}") } else if some || busy { String::new() } else { self.words.replace('\n', ", ") };
        let g = ui.painter().layout(says, medium(), grey(INK, a), (r.width() - 560.0).min(560.0)); let each = 60.0; let n = if some { count.iter().filter(|c| **c > 0).count() } else { 0 };
        let size = vec2(65.0 + if n > 0 { each * n as f32 } else if g.is_empty() { -9.0 } else { g.size().x + 14.0 } + 38.0, TOP.max(g.size().y + 20.0)); // The bulb stays exactly in the middle, whatever comes and goes beside it (Axel); only a very long bar in a small window moves aside for the one at the right
        let mid = r.center().x; let b = egui::Rect::from_min_size(pos2((mid - TOP / 2.0).min(if self.script.as_ref().is_some_and(|s| s.barless) { f32::MAX } else { r.right() - M - if crate::pad::on() { 4.0 } else { 3.0 } * TOP - 21.0 - size.x }).round(), r.top() + M), size);
        let s = ui.interact(b, ui.scope_id().with("Lights"), Sense::click_and_drag()); self.spots.push(("Lights", b.left_center() + vec2(TOP / 2.0, 0.0))); let on = s.hovered();      // drag too, or the room behind takes the press for a stroke
        // a rule had a say in the new lights: its speech bubble comes and goes beside the bulb (Axel); pointing at it names the rule, a click opens the rules
        let news = self.news(ui) * a; if news > 0.0 && self.misfit { crate::note(ui.painter(), pos2(mid, b.bottom() + 30.0), egui::Align2::CENTER_CENTER, &self.no_fit(), "", r, news); }
        else if news > 0.0 && self.prefs.is(crate::prefs::On::Rules) {
            let q = egui::Rect::from_min_size(pos2(b.left() - GAP - TOP, b.top()), vec2(TOP, TOP)); let s = ui.interact(q, ui.scope_id().with("rule"), Sense::click_and_drag()); self.spots.push(("Rule", q.center())); let clear = self.backed(ui, "rule", q);
            pane(ui.painter(), q, TOP / 2.0, 0.0, news * clear); icon(ui.painter(), "Words", q.center(), grey(if s.hovered() { INK } else { MUTED }, news));
            if s.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); self.applied.1 = ui.input(|i| i.time) - 1.0; hint(ui.painter(), q.center_bottom() + vec2(0.0, 20.0), egui::Align2::CENTER_CENTER, if self.applied.0.len() > 1 { "Rules" } else { "Rule" }, &self.applied.0.join(" \u{b7} "), r.shrink(M), news); }
            if s.clicked() { self.one_panel(); self.choosing = true; self.ruling = true; }
        }
        // while something is being worked out the whole menu breathes, very softly (Axel, 29 December 2026)
        let work = ui.ctx().animate_bool_with_time(egui::Id::unique("breath"), busy && !self.still, 0.35); let breath = work * (0.5 - 0.5 * (ui.input(|i| i.time) as f32 * std::f32::consts::TAU / 1.6).cos()); if work > 0.0 { ui.ctx().request_repaint(); }
        let clear = self.backed(ui, "lights", b).max(open); pane(ui.painter(), b, b.height() / 2.0, if on && !self.choosing { 0.04 } else { 0.0 } + 0.07 * breath, a * clear); let hand = || ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let y = b.center().y; self.draw_ring(ui, pos2(b.left() + TOP / 2.0, y), 20.5, MUTED + (INK - MUTED) * ui.ctx().animate_bool_with_time(egui::Id::unique("bulb"), on || busy || self.choosing, 0.3), clear, a); let mut x = b.left() + 62.0;
        if some { for (k, (name, ..)) in KINDS.iter().enumerate().filter(|k| count[k.0] > 0) { icon_of(ui.painter(), name, pos2(x + 10.0, y), grey(INK, a), 22.0); ui.painter().text(pos2(x + 29.0, y), egui::Align2::LEFT_CENTER, count[k].to_string(), medium(), grey(INK, a)); x += each; } }
        else { ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, egui::Color32::WHITE); }
        if on && !self.choosing && !busy && !(self.misfit && news > 0.0) { hint(ui.painter(), pos2(b.left() + TOP / 2.0, b.bottom() + 20.0), egui::Align2::CENTER_CENTER, "Lights", "settings for all lights", r.shrink(M), a); }
        icon(ui.painter(), if self.choosing { "Close" } else { "Open" }, pos2(b.right() - 24.0, y), grey(if on { INK } else { MUTED }, a)); if on { hand(); }
        let mut told: Option<(f32, String, String)> = None; let full = a; let a = a * (2.0 * open - 1.0).max(0.0); let live = was_open && self.choosing;
        if s.clicked() { self.choosing = !self.choosing; } if a <= 0.0 || full <= 0.0 { return; }

        // ---- open: what is for all lights. A single one is changed in the room, by clicking it (a list of all of them was tried for an evening, git tag `light-list`) ----
        let before = self.wish.clone(); let painted = self.painting.decided.iter().any(|d| *d > 0.0); let sense = if live { Sense::click() } else { Sense::hover() };
        let mut under = b.bottom(); let mut mine = vec![b];
        // generic lights or real luminaires. A planned feature (Axel, 29 December 2026): grey until then, and only alive for testing, with Debug on and a folder
        let ready = self.debug && self.ies.is_some(); let own = ["Generic", "IES"]; let wides: Vec<f32> = own.iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), medium(), grey(INK, 1.0)).size().x + 28.0).collect(); let extra = wides.iter().sum::<f32>() + 13.0;
        let lead = ui.painter().layout_no_wrap("All lights".into(), text(), grey(MUTED, a)); let inset = 4.0; let wide = lead.size().x + 28.0 + extra + 3.0 * STEP + 2.0 * KNOB + 2.0 * inset + 13.0; let m = egui::Rect::from_min_size(pos2((mid - wide / 2.0).round(), under + GAP), vec2(wide, TOP)); if live { ui.interact(m, ui.scope_id().with("lights panel"), Sense::click_and_drag()); }
        glass(ui.painter(), m, a); let y = m.center().y; let mut x = m.left() + inset + lead.size().x + 28.0; ui.painter().galley(pos2(m.left() + 20.0, y - lead.size().y / 2.0), lead, egui::Color32::WHITE);      // this row is about all of them
        for (k, (short, w)) in own.into_iter().zip(&wides).enumerate() {
            let q = egui::Rect::from_min_size(pos2(x, m.top() + inset), vec2(*w, TOP - 2.0 * inset)); x += w; let s = ui.interact(q, ui.scope_id().with(("palette", k)), sense); if live { self.spots.push((["Generic", "Own lights"][k], q.center())); } let on = (self.wish.real && ready) as usize == k; let can = ready || k == 0;
            if on { ui.painter().rect_filled(q, q.height() / 2.0, grey(1.0, 0.15 * a)); } if s.hovered() { if ready { hand(); } let (says, more) = if !can { ("Planned", "your own IES files") } else { (["Ideal lights, no manufacturer", "Only lights from your IES folder"][k], "") }; told = Some((q.center().x, says.into(), more.into())); }
            ui.painter().text(q.center(), egui::Align2::CENTER_CENTER, short, if on { medium() } else { text() }, grey(if !can { 0.30 } else if on || s.hovered() { INK } else { MUTED }, a)); if ready && s.clicked() { self.wish.real = k == 1; }
        }
        ui.painter().line_segment([pos2(x + 6.0, m.top() + 16.0), pos2(x + 6.0, m.bottom() - 16.0)], Stroke::new(1.0, grey(1.0, 0.12 * a))); x += 13.0;
        for (k, (name, short, what)) in [("Fewer lights", "Fewer", "As few lights as possible"), ("Balanced", "Balanced", "A good match with few lights"), ("Closer match", "Closer", "More lights for a closer match")].into_iter().enumerate() {
            let q = egui::Rect::from_min_size(pos2(x, m.top() + inset), vec2(STEP, TOP - 2.0 * inset)); x += STEP; let s = ui.interact(q, ui.scope_id().with(("detail", k)), sense); if live { self.spots.push((name, q.center())); } let on = self.wish.detail as usize == k;
            if on { ui.painter().rect_filled(q, q.height() / 2.0, grey(1.0, 0.15 * a)); } if s.hovered() { hand(); told = Some((q.center().x, what.into(), String::new())); }
            ui.painter().text(q.center(), egui::Align2::CENTER_CENTER, short, if on { medium() } else { text() }, grey(if on || s.hovered() { INK } else { MUTED }, a)); if s.clicked() { self.wish.detail = k as u8; }
        }
        ui.painter().line_segment([pos2(x + 6.0, m.top() + 16.0), pos2(x + 6.0, m.bottom() - 16.0)], Stroke::new(1.0, grey(1.0, 0.12 * a))); x += 13.0;
        for (k, (name, sign, says, key)) in [("Find all lights again", "Anew", "Find all lights again", "Enter".to_string()), ("Rules\u{2026}", "Words", "Rules", self.habits.iter().filter(|h| h.on).count().to_string())].into_iter().enumerate() {
            let q = egui::Rect::from_min_size(pos2(x, m.top() + inset), vec2(KNOB, TOP - 2.0 * inset)); x += KNOB; let s = ui.interact(q, ui.scope_id().with(("lights row", k)), sense); if live { self.spots.push((name, q.center())); }
            if s.hovered() { hand(); told = Some((q.center().x, says.into(), key)); ui.painter().rect_filled(q, q.height() / 2.0, grey(1.0, 0.10 * a)); } let here = k == 1 && self.ruling; if here { ui.painter().rect_filled(q, q.height() / 2.0, grey(1.0, 0.15 * a)); } icon(ui.painter(), sign, pos2(q.center().x, y), grey(if here || s.hovered() { INK } else { MUTED }, a));
            if s.clicked() { if k == 1 { self.ruling = !self.ruling; } else if painted { self.anew(); } }
        }
        under = m.bottom(); mine.push(m);
        if told.is_none() && self.misfit && !busy { told = Some((mid, self.no_fit(), String::new())); }
        if let Some((x, name, more)) = told.filter(|_| live && !self.ruling) {      // what the pointer rests on, just below
            hint(ui.painter(), pos2(x, under + 20.0), egui::Align2::CENTER_CENTER, &name, &more, r.shrink(M), a);
        }
        if self.ruling && live { mine.push(self.rules_panel(ui, pos2(mid, under + GAP), a)); }
        if live && App::beside(ui, &mine) { self.choosing = false; }      // painting closes it too: one goes on painting at once
        if self.wish != before { self.unsaved = true; if painted { self.anew(); } }
        if ui.input(|i| i.key_pressed(Key::Escape)) { if self.ruling { self.ruling = false; } else { self.choosing = false; } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_picked_kind_has_the_last_word() {
        assert_eq!(rules::told(&Wish::rules(None, vec![])), "Spots on the floor: straight down \u{b7} Uplights on the ceiling: straight up");
        assert_eq!(rules::told(&Wish::rules(Some(3), vec![])), "Spots: never \u{b7} Wallwashers: never \u{b7} Pendants: never \u{b7} Uplights: never"); assert_eq!(Wish::rules(Some(0), vec![])[0].what, "tiltFromVertical");
        let museum = rules::Rule { light: "spots".into(), place: "walls".into(), what: "tiltFromVertical".into(), relation: "exactly".into(), value: 30.0, unit: "degrees".into() };
        let all = Wish::rules(Some(0), vec![museum.clone()]); assert!(all[0].value == 30.0 && all[1].value == 0.0);
        let all = Wish::rules(None, vec![museum]); assert!(all[0].value == 0.0 && all[2].value == 30.0);      // but a written rule wins over what is usual
        let old: Wish = serde_json::from_str("{\"uses\":[true,false,true,true,true],\"kind\":2,\"detail\":2}").unwrap(); assert!(old.detail == 2);
    }
}
