//! The small panel beside a light one has clicked: switch it off, give it another colour, another number of lamps or another luminaire.
//! The engine makes the change (`set` in engine/worker.py); from then on the light counts as changed by hand and Solve leaves it alone.
use eframe::egui::{self, Color32, Key, Pos2, Sense, Stroke, pos2, vec2};
use serde_json::{Value, json};
use crate::{App, INK, M, MUTED, PAD, QUIET, SIDE, engine::Kind, grey, icon_of, lights, medium, text};

/// The whites real luminaires are sold in, as at ERCO (Axel, 31 December 2026), and the glow of a filament lamp for a living room (1 January 2027). Another colour in an older painting stays as it is.
pub const TONES: [u32; 5] = [2200, 2700, 3000, 3500, 4000];
fn row() -> f32 { if crate::pad::on() { 36.0 } else { 30.0 } }

/// Two digits that count, as more would sound measured: 172 is 170, 3412 is 3,400.
pub fn rounded(v: f32) -> String {
    if v < 10.0 { return format!("{v:.0}"); } let step = 10f32.powf(v.log10().floor() - 1.0); let n = ((v / step).round() * step).round() as u32;
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

impl App {
    pub fn lamp_panel(&mut self, ui: &egui::Ui, a: f32) {
        if self.picked.is_none() || self.stroke.is_some() { self.tuning = false; }
        if !self.tuning { return; } let Some((of, at)) = self.picked.and_then(|p| self.anchor(p)) else { if self.hold.is_none() && !self.solving { self.tuning = false; } return };      // out of sight: gone, or it would pop up again later
        let mine: Vec<_> = self.lights.iter().filter(|l| l.of == of).cloned().collect(); let Some(l) = mine.first() else { return };
        let wash = l.kind == Kind::Wallwasher; let shelf: Vec<String> = if wash && l.up > 0 || matches!(l.kind, Kind::Line | Kind::Pendant) { vec![] } else { self.shelf.iter().filter(|s| (s.1 == "wash") == wash).map(|s| s.0.clone()).collect() };
        // how wide it shines, only for lights with a beam: lines, pendants and wallwashers have none
        let angle = (l.kind == Kind::Spot).then(|| match &l.ies { None => Some(2.0 * l.beam.to_degrees()), Some(n) => self.shelf.iter().find(|s| s.0 == *n).map(|s| s.2) }).flatten().filter(|v| *v > 0.0);
        let counts = l.by.map_or(0, |b| if b[1] > 1 { 2 } else { 1 }); let high = 2.0 * PAD + row() * (4.75 + counts as f32 + l.lumens.is_some() as u8 as f32 + angle.is_some() as u8 as f32) + if shelf.is_empty() { 0.0 } else { 14.0 + 24.0 * (shelf.len() + 1) as f32 } - 6.0 + row() * 0.85;
        // beside the light and what it lights, clear of the bars
        let r = self.area; let x = if at.1 + 64.0 + SIDE < r.right() - M { at.1 + 64.0 } else { at.0.x - 34.0 - SIDE }; let at = at.0; let (top, low) = (r.top() + M + 64.0, r.bottom() - M - crate::BAR - 12.0 - high);
        let b = egui::Rect::from_min_size(pos2(x.clamp(r.left() + M + 60.0, r.right() - M - SIDE), (at.y - 40.0).clamp(top, low.max(top))), vec2(SIDE, high)); self.block(ui, "lamp panel", b, 1.12 * a); if App::beside(ui, &[b]) { self.tuning = false; }
        let (x, w) = (b.left() + PAD, SIDE - 2.0 * PAD); let mut y = b.top() + PAD + 6.0; let mut new: Option<Value> = None; let hand = || ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);

        // what it is, and whether it is on
        let head = pos2(x, y); let q = egui::Rect::from_center_size(pos2(x + w - 15.0, y), vec2(30.0, 16.0));
        let s = ui.interact(q.expand(12.0), ui.scope_id().with("lamp on"), Sense::click()); self.spots.push(("On", q.center())); crate::switch(ui.painter(), q, !l.off, a); if s.hovered() { hand(); } if s.clicked() { new = Some(json!({ "off": !l.off })); }
        y += row() * 1.15;

        // what kind it is; another one takes over the same paint
        let is = lights::kind(l); let step = w / 6.0; let mut turn = None; let mut name = (lights::name(is, mine.len()), INK);
        for (k, (icon, ..)) in lights::KINDS.iter().enumerate() {
            let q = pos2(x + step * (k as f32 + 0.5), y); let s = ui.interact(egui::Rect::from_center_size(q, vec2(step, crate::pad::tall(34.0))), ui.scope_id().with(("kind", k)), Sense::click()); self.spots.push((["To downlight", "To spotlight", "To wallwasher", "To line", "To pendant", "To uplight"][k], q));
            if k == is || s.hovered() { ui.painter().circle_filled(q, 16.5, grey(1.0, if k == is { 0.15 } else { 0.08 } * a)); } icon_of(ui.painter(), icon, q, grey(if k == is || s.hovered() { INK } else { MUTED }, a), 22.0);
            if s.hovered() && k != is { hand(); name = (lights::name(k, 1), MUTED); } if s.clicked() && k != is { turn = Some(k); }
        }
        ui.painter().text(head, egui::Align2::LEFT_CENTER, name.0, medium(), grey(name.1, a));
        y += row() * 1.25; if let Some(k) = turn { self.turn_light(k); return; }

        // its colour, like the swatches of a paint box
        let now = l.kelvin.unwrap_or(3000); let mut says = now;
        for (k, kelvin) in TONES.into_iter().enumerate() { let c = crate::colour::swatch(kelvin as f32);
            let q = pos2(x + 11.0 + if crate::pad::on() { 34.0 } else { 30.0 } * k as f32, y); let s = ui.interact(egui::Rect::from_center_size(q, vec2(crate::pad::tall(29.0), crate::pad::tall(29.0))), ui.scope_id().with(("kelvin", k)), Sense::click()); self.spots.push((["2200 K", "2700 K", "3000 K", "3500 K", "4000 K"][k], q));
            let p = ui.painter(); p.circle_filled(q, 9.5, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (255.0 * a) as u8)); if kelvin == now || s.hovered() { p.circle_stroke(q, 13.0, Stroke::new(if kelvin == now { 1.6 } else { 1.0 }, grey(if kelvin == now { INK } else { MUTED }, a))); }
            if s.hovered() { says = kelvin; hand(); } if s.clicked() && kelvin != now { new = Some(json!({ "kelvin": kelvin })); }
        }
        ui.painter().text(pos2(x + w, y), egui::Align2::RIGHT_CENTER, format!("{says} K"), text(), grey(MUTED, a)); y += row() * 1.1;

        // how bright: 100 % is how it was found, a real luminaire says below how far it is turned up
        let dim = l.dim.unwrap_or(1.0); if let Some(t) = self.fine(ui, "Dimmer", pos2(x, y), dim / 2.0, &format!("{:.0} %", 100.0 * dim), a).0 { let to = (200.0 * t).round().max(1.0) / 100.0; self.dim_light(if (to - 1.0).abs() < 0.04 { 1.0 } else { to }); } y += row() * 1.1;

        // how much light that is, in lumens: what one compares real luminaires by
        if let Some(v) = l.lumens { let n = mine.len(); let says = format!("{}{} lm", if n > 1 { format!("{n} × ") } else { String::new() }, rounded(v));
            for (at, side, says, ink) in [(x, egui::Align2::LEFT_CENTER, "Light output", MUTED), (x + w, egui::Align2::RIGHT_CENTER, &says[..], if l.off { MUTED } else { INK })] { ui.painter().text(pos2(at, y), side, says, text(), grey(ink, a)); } y += row(); }

        if let Some(v) = angle { let says = format!("{v:.0}\u{b0}"); for (at, side, says, ink) in [(x, egui::Align2::LEFT_CENTER, "Beam angle", MUTED), (x + w, egui::Align2::RIGHT_CENTER, &says[..], if l.off { MUTED } else { INK })] { ui.painter().text(pos2(at, y), side, says, text(), grey(ink, a)); } y += row(); }

        // how many lamps, over the same stretch
        if let Some(by) = l.by { for k in 0..counts {
            ui.painter().text(pos2(x, y), egui::Align2::LEFT_CENTER, ["Lamps", "Across", "Deep"][if counts == 1 { 0 } else { k + 1 }], text(), grey(MUTED, a)); let n = by[k];
            for (sign, dx, id) in [(-1i32, -62.0, ["Fewer lamps", "Fewer deep"][k]), (1, -8.0, ["More lamps", "More deep"][k])] {
                let to = n as i32 + sign; let can = to >= if wash { 1 } else { 2 } && to <= 8; let q = pos2(x + w + dx, y); let s = ui.interact(egui::Rect::from_center_size(q, vec2(crate::pad::tall(28.0), crate::pad::tall(28.0))), ui.scope_id().with(id), Sense::click()); self.spots.push((id, q)); let p = ui.painter();
                let ink = Stroke::new(1.6, grey(if !can { 0.30 } else if s.hovered() { INK } else { MUTED }, a)); p.line_segment([q - vec2(5.0, 0.0), q + vec2(5.0, 0.0)], ink); if sign > 0 { p.line_segment([q - vec2(0.0, 5.0), q + vec2(0.0, 5.0)], ink); }
                if can && s.hovered() { hand(); } if can && s.clicked() { let mut by = by; by[k] = to as u8; new = Some(json!({ "by": by })); }
            }
            ui.painter().text(pos2(x + w - 35.0, y), egui::Align2::CENTER_CENTER, n.to_string(), medium(), grey(INK, a)); y += row();
        } }

        // which luminaire: the generic one or one of the user's own
        if !shelf.is_empty() {
            y += 2.0; ui.painter().line_segment([pos2(x, y - 8.0), pos2(x + w, y - 8.0)], Stroke::new(1.0, grey(1.0, 0.10 * a))); y += 10.0;
            for (k, name) in std::iter::once("").chain(shelf.iter().map(|s| &s[..])).enumerate() {
                let on = l.ies.as_deref().unwrap_or("") == name; let q = egui::Rect::from_min_size(pos2(x, y - 12.0), vec2(w, 24.0)); let s = ui.interact(q, ui.scope_id().with(("luminaire", k)), Sense::click()); if k < 4 { self.spots.push((["Generic light", "Luminaire 1", "Luminaire 2", "Luminaire 3"][k], q.center())); }
                let ink = grey(if on || s.hovered() { INK } else { MUTED }, a); let level = l.level.filter(|_| on && !name.is_empty()).map_or(String::new(), |v| format!("{:.0} %", 100.0 * v)); let p = ui.painter(); let g = p.layout_no_wrap(level, text(), grey(MUTED, a)); let free = w - 16.0 - if g.size().x > 0.0 { g.size().x + 8.0 } else { 0.0 };
                if on { p.circle_filled(pos2(x + 4.0, y), 4.0, ink); } else { p.circle_stroke(pos2(x + 4.0, y), 3.5, Stroke::new(1.2, grey(QUIET, a))); }
                let mut job = egui::text::LayoutJob::simple_singleline(if name.is_empty() { "Generic".into() } else { name.into() }, if on { medium() } else { text() }, ink); job.wrap = egui::text::TextWrapping::truncate_at_width(free); let t = p.layout_job(job);
                p.galley(pos2(x + 16.0, y - t.size().y / 2.0), t, ink); p.galley(pos2(x + w - g.size().x, y - g.size().y / 2.0), g, ink); if s.hovered() { hand(); } if s.clicked() && !on { new = Some(json!({ "ies": name })); } y += 24.0;
            }
        }
        // out with it, written out so that nobody has to know the key
        ui.painter().line_segment([pos2(x, y - 10.0), pos2(x + w, y - 10.0)], Stroke::new(1.0, grey(1.0, 0.10 * a))); y += 9.0;
        let q = egui::Rect::from_center_size(pos2(x + w / 2.0, y), vec2(w + 12.0, crate::pad::tall(32.0))); let s = ui.interact(q, ui.scope_id().with("lamp gone"), Sense::click()); self.spots.push(("Remove light", q.center())); let ink = grey(if s.hovered() { INK } else { MUTED }, a); if s.hovered() { hand(); }
        icon_of(ui.painter(), "Remove", pos2(x + 8.0, y), ink, 17.0); ui.painter().text(pos2(x + 25.0, y), egui::Align2::LEFT_CENTER, "Remove", text(), ink); ui.painter().text(pos2(x + w, y), egui::Align2::RIGHT_CENTER, if crate::pad::on() { "" } else { "Backspace" }, text(), grey(QUIET, a));
        if s.clicked() && let Some(n) = self.picked { if self.remove_light(n) { self.tuning = false; } return; }
        if let Some(v) = new { self.set_light(v); }
        if ui.input(|i| i.key_pressed(Key::Escape)) { self.tuning = false; self.picked = None; }
    }
    /// Which light was clicked, where it is on the screen, and how far right its lamp and the place it lights reach.
    fn anchor(&self, picked: (usize, usize)) -> Option<(usize, (Pos2, f32))> { self.where_is(picked).map(|p| (picked.0, p)) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lumens_keep_two_digits() { for (v, says) in [(4.4, "4"), (95.0, "95"), (99.6, "100"), (172.6, "170"), (999.0, "1,000"), (3412.0, "3,400"), (12_600.0, "13,000")] { assert_eq!(super::rounded(v), says); } }
}
