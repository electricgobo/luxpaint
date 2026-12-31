//! Help: the README of the project, shown inside the app, so there is only one text to keep right. What is only for the project's page (picture, links, how to build it) stands between two comments there and is left out.
use eframe::egui::{self, Key, Sense, Stroke, pos2, vec2};
use crate::{App, INK, M, MUTED, glass, grey, medium, text};

const README: &str = include_str!("../../README.md");

/// The lines of the README that are for the help.
fn told() -> Vec<&'static str> { let mut apart = false; README.lines().filter(|l| { let mark = l.starts_with("<!--"); if mark { apart = *l != "<!-- end -->"; } !mark && !apart }).collect() }

impl App {
    pub fn help_panel(&mut self, ui: &egui::Ui) {
        if !self.helping { return; } let r = self.area; ui.interact(r, ui.scope_id().with("behind help"), Sense::click_and_drag()); ui.painter().rect_filled(r, 0.0, grey(0.0, 0.45));
        let b = egui::Rect::from_center_size(r.center(), vec2(560.0f32.min(r.width() - 2.0 * M), 640.0f32.min(r.height() - 2.0 * M))); glass(ui.painter(), b, 1.15);
        let c = b.right_top() + vec2(-26.0, 26.0); let inner = b.shrink2(vec2(34.0, 28.0));
        let mut u = egui::Ui::new(ui.ctx().clone(), egui::Id::unique("help"), egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(inner)); u.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut u, |u| {
            let wide = inner.width() - 14.0;
            for l in (if crate::pad::on() { crate::pad::HELP.lines().collect() } else { told() }).into_iter().filter(|l| !l.is_empty() && !l.starts_with("|--") && !l.starts_with("| Key |") && !l.starts_with("| Gesture |")) {
                // the list of keys: a table of two columns, the key and what it does
                if let Some((key, what)) = l.strip_prefix("| ").and_then(|l| l.trim_end_matches(" |").split_once(" | ")) {
                    let (key, what) = (u.painter().layout(key.into(), medium(), grey(INK, 1.0), 170.0), u.painter().layout(what.into(), text(), grey(MUTED, 1.0), wide - 186.0)); u.add_space(7.0);
                    let (q, _) = u.allocate_exact_size(vec2(wide, key.size().y.max(what.size().y)), Sense::hover()); u.painter().galley(q.min, key, egui::Color32::WHITE); u.painter().galley(pos2(q.left() + 186.0, q.top()), what, egui::Color32::WHITE); continue;
                }
                let (words, font, tone, left, over) = if let Some(t) = l.strip_prefix("# ") { (t, medium(), INK, 0.0, 0.0) } else if let Some(t) = l.strip_prefix("## ") { (t, medium(), INK, 0.0, 20.0) } else if let Some(t) = l.strip_prefix("- ") { (t, text(), MUTED, 14.0, 7.0) } else { (l, text(), MUTED, 0.0, 9.0) };
                u.add_space(over); let g = u.painter().layout(words.into(), font, grey(tone, 1.0), wide - left); let (q, _) = u.allocate_exact_size(vec2(wide, g.size().y), Sense::hover());
                if left > 0.0 { u.painter().circle_filled(q.min + vec2(4.0, 8.5), 1.6, grey(MUTED, 1.0)); } u.painter().galley(pos2(q.left() + left, q.top()), g, egui::Color32::WHITE);
            }
        });
        let s = ui.interact(egui::Rect::from_center_size(c, vec2(crate::pad::tall(32.0), crate::pad::tall(32.0))), ui.scope_id().with("close help"), Sense::click()); self.spots.push(("Close help", c));
        for d in [vec2(5.0, 5.0), vec2(5.0, -5.0)] { ui.painter().line_segment([c - d, c + d], Stroke::new(1.5, grey(if s.hovered() { INK } else { MUTED }, 1.0))); }
        if s.clicked() || ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.any_pressed() && !i.pointer.interact_pos().is_some_and(|p| b.contains(p))) { self.helping = false; }
    }
}

#[cfg(test)] mod tests {
    #[test] fn help_leaves_out_what_is_only_for_the_projects_page() {
        let all = super::told().join("\n"); for gone in ["<!--", "![", "```", "cargo", "github.io"] { assert!(!all.contains(gone), "{gone}"); }
        for there in ["# Luxpaint", "## Keys", "## Licence", "Norgeot", "no replacement"] { assert!(all.contains(there), "{there}"); }
    }
}

#[cfg(test)]
mod version {
    /// The project's page names the same version as the first card.
    #[test] fn the_readme_names_this_version() { let v = concat!("version ", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"), ","); assert!(super::README.contains(v), "README.md should say {v}"); }
}
