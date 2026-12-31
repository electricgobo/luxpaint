//! The one card of the app: it greets at each start and comes again under "About" (Axel, 31 December 2026: "About and splash could be the same, no?").
//! Laid out like the LinkedIn pictures of Axel's design system "Groß und Gobo" (theme gobo): title and light subtitle at the top, picture, small print at the bottom.
//! No button: a click anywhere closes it, as in Blender (Axel, 31 December 2026), and so do Escape, Enter and Space. That click paints nothing yet. Only its small switch, whether it comes at the next start, leaves it open.
use eframe::egui::{self, Color32, FontFamily, FontId, Key, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use crate::{App, prefs::On};

const SIZE: egui::Vec2 = vec2(640.0, 654.0); const EDGE: f32 = 46.3; const COLUMN: f32 = 62.0;      // from the edge to the words, and to the second column of the small print
const INK: u8 = 0xf2; const QUIET: u8 = 0xa3; const FAINT: u8 = 0x78;      // the small print is quieter than the title (Axel, 31 December 2026)

impl App {
    pub fn greet(&mut self, ui: &egui::Ui) {
        if !self.greeting { return; }
        let behind = ui.interact(self.area, ui.scope_id().with("behind welcome"), Sense::click_and_drag()); let p = ui.painter(); p.rect_filled(self.area, 0.0, Color32::from_black_alpha(150));
        let short = (SIZE.y - (self.area.height() - 40.0)).clamp(0.0, 180.0);      // a low window takes it from the picture
        let b = Rect::from_center_size(self.area.center(), SIZE - vec2(0.0, short)); let card = ui.interact(b, ui.scope_id().with("welcome"), Sense::click_and_drag()); p.rect_filled(b, 0.0, Color32::BLACK); let x = b.left() + EDGE;
        let cover = self.cover.get_or_insert_with(|| {      // made by film/titles.py
            let i = image::load_from_memory(include_bytes!("../welcome.jpg")).unwrap().to_rgb8(); let i = egui::ColorImage::from_rgb([i.width() as usize, i.height() as usize], &i);
            ui.ctx().load_texture("welcome", i, egui::TextureOptions::LINEAR)
        });
        let cut = short / 580.0; p.image(cover.id(), Rect::from_min_size(pos2(x, b.top() + 135.0), vec2(SIZE.x - 2.0 * EDGE, 290.0 - short)), Rect::from_min_max(pos2(0.0, cut), pos2(1.0, 1.0 - cut)), Color32::WHITE);
        // base: the line the letters stand on
        let line = |says: &str, x: f32, base: f32, size: f32, family: FontFamily, close: f32, ink: u8| {
            let format = egui::TextFormat { font_id: FontId::new(size, family), extra_letter_spacing: close * size, color: Color32::from_gray(ink), ..Default::default() };
            let g = p.layout_job(egui::text::LayoutJob::single_section(says.into(), format)); p.galley(pos2(x, b.top() + base - 0.36377 * size - g.size().y / 2.0), g, Color32::WHITE);
        };
        line("Luxpaint", x, 67.0, 26.0, FontFamily::Name("title".into()), -0.02, INK); line("What if you could paint light", x, 103.0, 26.0, FontFamily::Name("light".into()), -0.025, INK);
        line("For artistic and educational purposes only. No replacement for a lighting planning tool.", x, 463.0 - short, 13.0, FontFamily::Proportional, 0.0, QUIET);
        let s = &self.spec; let n = self.room.pos.len(); let room = if let Some(t) = &self.trouble { t.clone() } else { format!("{:.2} \u{d7} {:.2} \u{d7} {:.2} m, light at {},{:03} points", s.width, s.length, s.height, n / 1000, n % 1000) };
        for (k, (what, says)) in [("Version", concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"), ", preview")), ("Light", if cfg!(target_arch = "wasm32") { "Luxpaint\u{2019}s own engine, average light within 5 % of Radiance" } else { "Mitsuba 3, BSD licence" }), ("People", "Lo\u{ef}c Norgeot, CC BY 4.0, changed"), ("Font", "Inter, SIL Open Font License"), ("Room", &room), ("Made by", "Axel Gro\u{df} with Claude")].into_iter().enumerate() {
            let y = 497.0 + 18.0 * k as f32 - short; for (says, x, ink) in [(what, x, FAINT), (says, x + COLUMN, QUIET)] { line(says, x, y, 11.0, FontFamily::Proportional, 0.0, ink); }
        }
        line("\u{a9} 2026 Axel Gro\u{df} | Electric Gobo. All rights reserved.", x, SIZE.y - EDGE - short, 11.0, FontFamily::Proportional, 0.0, FAINT);
        // small, in the corner: whether the card comes again at the next start
        let on = self.prefs.is(On::Splash); let g = p.layout_no_wrap("Show on startup".into(), FontId::proportional(11.0), Color32::PLACEHOLDER); let y = b.bottom() - EDGE - 4.0; let tick = Rect::from_center_size(pos2(b.right() - EDGE - g.size().x - 13.0, y), vec2(12.0, 12.0));
        let s = ui.interact(Rect::from_min_max(tick.min, pos2(b.right() - EDGE, tick.max.y)).expand(if crate::pad::on() { 12.0 } else { 7.0 }), ui.scope_id().with("show on startup"), Sense::click()); self.spots.push(("Show on startup", s.rect.center())); let ink = Color32::from_gray(if s.hovered() { INK } else { QUIET });
        p.rect_stroke(tick, 3.0, Stroke::new(1.0, ink), StrokeKind::Inside); if on { p.add(egui::Shape::line(vec![tick.min + vec2(2.8, 6.2), tick.min + vec2(5.2, 8.6), tick.min + vec2(9.4, 3.6)], Stroke::new(1.4, ink))); }
        p.galley(pos2(b.right() - EDGE - g.size().x, y - g.size().y / 2.0), g, ink); if s.clicked() { self.prefs.flip(On::Splash); }
        // when the finger or button is let go, so that nothing is painted
        if [behind, card].iter().any(|r| r.clicked() || r.drag_stopped()) || ui.input(|i| [Key::Escape, Key::Enter, Key::Space].iter().any(|k| i.key_pressed(*k))) { self.greeting = false; self.cover = None; }
    }
}
