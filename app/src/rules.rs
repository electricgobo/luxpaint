//! The ready-made rules for Solve, as switches, and the small settings kept beside them.
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use crate::{disk, engine::{Kind, Light}};

/// One rule as Solve reads it; engine/refine.py explains the words.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Rule { pub light: String, pub place: String, pub what: String, pub relation: String, pub value: f64, pub unit: String }
/// Only Clear is used here. The others can stand in paintings of the Mac app, where rules are also written in one's own words; such rules are left out when a painting is opened.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)] pub enum State { Reading, Clear(Vec<Rule>), Unclear(String) }
/// A rule in the list: its name and what it asks of Solve.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)] pub struct Habit { pub id: u64, pub text: String, pub state: State, #[serde(default = "yes")] pub on: bool }
fn yes() -> bool { true }

/// The ready-made rules: what the switch is called, what it does and why, and whether it is on at first.
pub const READY: [(&str, &str, bool); 5] = [("Wallwashers 1/3 height from the wall", "The usual distance for even light.", true), ("Spots face the wall straight on", "Never aimed along the wall.", true), ("Museum angle, 30\u{b0}", "Spots for walls and objects, against glare and long shadows.", true),
    ("Pendants above head height", "At least 2.2 m above the floor.", false), ("Lines along the walls", "Never diagonal through the room.", false)];
fn meant(k: usize) -> Vec<Rule> { match k {
    0 => vec![rule("wallwashers", "walls", "distanceFromWall", "exactly", 1.0 / 3.0, "partOfRoomHeight")], 1 => vec![rule("spots", "walls", "squareToWall", "exactly", 0.0, "none")], 2 => vec![rule("spots", "walls", "tiltFromVertical", "exactly", 30.0, "degrees"), rule("spots", "objects", "tiltFromVertical", "exactly", 30.0, "degrees"), rule("spots", "walls", "squareToWall", "exactly", 0.0, "none")],
    3 => vec![rule("pendants", "anywhere", "heightAboveFloor", "atLeast", 2.2, "metres")], _ => vec![rule("lines", "anywhere", "parallelToWalls", "exactly", 0.0, "none")] } }
/// What a ready-made rule does.
pub fn why(h: &Habit) -> Option<&'static str> { READY.iter().find(|r| r.0 == h.text).map(|r| r.1) }
fn rule(light: &str, place: &str, what: &str, relation: &str, value: f64, unit: &str) -> Rule { Rule { light: light.into(), place: place.into(), what: what.into(), relation: relation.into(), value, unit: unit.into() } }
/// Every rule Solve has to follow.
pub fn clear(habits: &[Habit]) -> Vec<Rule> { habits.iter().filter(|h| h.on).filter_map(|h| if let State::Clear(r) = &h.state { Some(r.clone()) } else { None }).flatten().collect() }
/// Rules in plain words, for the tests.
#[cfg(test)]
pub fn told(rules: &[Rule]) -> String { rules.iter().map(say).collect::<Vec<_>>().join(" \u{b7} ") }

/// How the rules are switched is the user's own habit, so it stays when the app closes. The self-test neither reads nor writes it.
fn file() -> Option<PathBuf> {
    if cfg!(target_arch = "wasm32") { return Some("settings/rules.json".into()); } if cfg!(test) || std::env::var_os("LUXPAINT_TEST").is_some() { return None; } let of = |v: &str| std::env::var_os(v).map(PathBuf::from);
    Some(if cfg!(target_os = "macos") { of("HOME")?.join("Library/Application Support") } else if cfg!(windows) { of("APPDATA")? } else { of("XDG_CONFIG_HOME").or_else(|| Some(of("HOME")?.join(".config")))? }.join("Luxpaint/rules.json"))
}
pub fn own_examples() -> Option<PathBuf> { file().map(|f| f.with_file_name("examples")) }
/// The ready-made rules as they were switched. Before 29 December 2026 some had other names.
pub fn load() -> Vec<Habit> { file().and_then(|f| disk::kept(&f)).and_then(|t| serde_json::from_str(&t).ok()).map_or_else(first, sorted) }
pub fn sorted(saved: Vec<Habit>) -> Vec<Habit> {
    let now = |t: &str| match t { "Wallwashers a third of the room height from the wall" | "Wall wash" => READY[0].0, "Spots square to the wall" => READY[1].0, _ => t }.to_string();
    // the museum angle was off at first and had another name; on by default since 30 December 2026, whatever was kept from before
    let mut all = first(); for h in &mut all { if h.text != READY[2].0 || saved.iter().any(|s| s.text == h.text) { h.on = saved.iter().any(|s| s.on && now(&s.text) == h.text); } } all
}
pub fn save(all: &[Habit]) { if let Some(f) = file() { disk::keep(&f, &serde_json::to_string_pretty(all).unwrap_or_default()); } }
/// Switches of the settings, each kept in a small file beside the rules. usual: what holds until somebody switches.
pub fn kept(name: &str, usual: bool) -> bool { file().and_then(|f| disk::kept(&f.with_file_name(format!("{name}.txt")))).map_or(usual, |t| t.trim() == "on") }
pub fn keep(name: &str, on: bool) { if let Some(f) = file() { disk::keep(&f.with_file_name(format!("{name}.txt")), if on { "on" } else { "off" }); } }
/// The folder with IES files, for testing: a setting on this computer only, never in a painting or a release. The self-test brings its own.
pub fn ies_folder() -> Option<PathBuf> { std::env::var_os("LUXPAINT_IES").map(PathBuf::from).or_else(|| Some(disk::kept(&file()?.with_file_name("ies folder.txt"))?.trim().into())).filter(|p| p.is_dir()) }
pub fn keep_ies_folder(p: &std::path::Path) { if let Some(f) = file() { disk::keep(&f.with_file_name("ies folder.txt"), &p.to_string_lossy()); } }
/// A number in the settings.
pub fn kept_number(name: &str, usual: f32) -> f32 { file().and_then(|f| disk::kept(&f.with_file_name(format!("{name}.txt")))).and_then(|t| t.trim().parse().ok()).filter(|v: &f32| v.is_finite()).unwrap_or(usual) }
pub fn keep_number(name: &str, v: f32) { if let Some(f) = file() { disk::keep(&f.with_file_name(format!("{name}.txt")), &v.to_string()); } }

#[cfg(test)]
fn say(r: &Rule) -> String {
    let who = match r.light.as_str() { "spots" => "Spots", "wallwashers" => "Wallwashers", "lines" => "Lines", "pendants" => "Pendants", "uplights" => "Uplights", _ => "All lamps" };
    let whom = format!("{who}{}", match r.place.as_str() { "floor" => " on the floor", "ceiling" => " on the ceiling", "walls" if !matches!(r.what.as_str(), "distanceFromWall" | "squareToWall") => " on walls", "objects" => " on objects", _ => "" });
    let v = format!("{:.2}", r.value); let v = v.trim_end_matches('0').trim_end_matches('.');
    let much = match r.relation.as_str() { "atLeast" => "at least ", "atMost" => "at most ", _ => "" };
    let much = match r.unit.as_str() { "degrees" => format!("{much}{v}\u{b0}"), "centimetres" => format!("{much}{v} cm"), "partOfRoomHeight" => { let part = [(1.0 / 3.0, "a third"), (0.5, "half"), (0.25, "a quarter"), (2.0 / 3.0, "two thirds"), (0.75, "three quarters")].into_iter().find(|p| (p.0 - r.value).abs() < 0.005); match part { Some((_, p)) => format!("{much}{p} of the room height"), None => format!("{much}{v} of the room height") } }, "pieces" => format!("{much}{v}"), _ => format!("{much}{v} m") };
    match r.what.as_str() {
        "forbidden" => format!("{whom}: never"), "distanceFromWall" => format!("{who}: {much} from the wall"), "heightAboveFloor" => format!("{who}: {much} above the floor"),
        "tiltFromVertical" if r.value == 0.0 => format!("{whom}: straight {}", if r.light == "uplights" { "up" } else { "down" }), "tiltFromVertical" => format!("{whom}: tilted {much}"), "beamAngle" => format!("{whom}: beam {much}"),
        "spacingBetweenLamps" => format!("{whom}: {much} apart"), "numberOfLamps" => format!("{who}: {much}"), "squareToWall" => format!("{who}: facing the wall straight on"), _ => format!("{who}: along the walls"),
    }
}

/// The rules that have just shaped lights: for each rule whether one of `new` stands right where the rule wants it.
/// on: the surface each of them lights. A ban is never told: nobody can say what would have come without it.
pub fn applied(habits: &[Habit], new: &[Light], on: &[String], all: &[Light], size: [f32; 3]) -> Vec<String> {
    let kind = |l: &Light| match l.kind { Kind::Spot => "spots", Kind::Wallwasher => "wallwashers", Kind::Line => "lines", Kind::Pendant => "pendants" }; let side = |s: &str| ["north", "south", "west", "east"].contains(&s);
    let holds = |r: &Rule| {
        let v = (r.value * match r.unit.as_str() { "centimetres" => 0.01, "partOfRoomHeight" => size[2] as f64, _ => 1.0 }) as f32; let mine = |l: &Light| r.light == "all" || r.light == kind(l) || (r.light == "uplights" && l.up > 0); let near = |x: f32| (x - v).abs() <= 0.03 * v.abs() + if r.unit == "degrees" { 0.5 } else { 0.01 };
        if r.what == "numberOfLamps" { return all.iter().filter(|l| mine(l)).count() as f32 == v && !new.is_empty(); }
        new.iter().zip(on).any(|(l, to)| {
            if !mine(l) || !match r.place.as_str() { "floor" => to == "floor", "ceiling" => to == "ceiling", "walls" => side(to), "objects" => !side(to) && to != "floor" && to != "ceiling", _ => true } { return false; }
            let flat = l.aim[0].hypot(l.aim[1]); let walls = [l.at[0], size[0] - l.at[0], l.at[1], size[1] - l.at[1]];
            match r.what.as_str() {
                "distanceFromWall" => l.up < 2 && near(if l.kind == Kind::Wallwasher { l.distance } else { walls.into_iter().fold(f32::MAX, f32::min) }),
                "heightAboveFloor" => l.up == 0 && matches!(l.kind, Kind::Line | Kind::Pendant) && near(l.at[2]), "beamAngle" => l.kind == Kind::Spot && near(2.0 * l.beam.to_degrees()),
                "tiltFromVertical" => l.kind == Kind::Spot && near(flat.atan2(l.aim[2].abs()).to_degrees()), "squareToWall" => l.kind == Kind::Spot && side(to) && flat > 0.03 && l.aim[0].abs().min(l.aim[1].abs()) < 0.02 * flat,
                "spacingBetweenLamps" => new.iter().any(|m| m.of == l.of && m.at != l.at && near((0..3).map(|k| (m.at[k] - l.at[k]).powi(2)).sum::<f32>().sqrt())), "parallelToWalls" => l.kind == Kind::Line, _ => false }
        })
    };
    habits.iter().filter(|h| h.on && matches!(&h.state, State::Clear(r) if r.iter().any(&holds))).map(|h| h.text.clone()).collect()
}

/// The ready-made rules as they are at first.
pub fn first() -> Vec<Habit> { READY.iter().enumerate().map(|(k, r)| Habit { id: k as u64 + 1, text: r.0.into(), state: State::Clear(meant(k)), on: r.2 }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_which_rules_shaped_the_lights() {
        let wash = |d: f32| Light { kind: Kind::Wallwasher, at: [3.0, 6.5 - d, 3.9], aim: [0.0, 0.4, -0.9], distance: d, ..Default::default() }; let spot = Light { at: [3.0, 5.0, 3.9], aim: [0.0, 0.5, -0.866], ..Default::default() };
        let told = |l: &Light, on: &str| applied(&first(), &[l.clone()], &[on.into()], &[l.clone()], [6.5, 6.5, 4.0]); assert_eq!(told(&wash(1.333), "north"), [READY[0].0]); assert!(told(&wash(1.6), "north").is_empty()); assert_eq!(told(&spot, "north"), [READY[1].0, READY[2].0]);
        assert!(told(&Light { aim: [0.3, 0.5, -0.8], ..spot.clone() }, "north").is_empty() && told(&spot, "floor").is_empty()); let two = Habit { id: 9, text: "at most one".into(), state: State::Clear(vec![rule("all", "anywhere", "numberOfLamps", "atMost", 1.0, "pieces")]), on: true }; assert_eq!(applied(&[two], &[spot.clone()], &["floor".into()], &[spot], [6.5, 6.5, 4.0]).len(), 1);
    }
    #[test]
    fn the_museum_angle_is_on_unless_switched_off() {
        let kept = |text: &str, on: bool| sorted(vec![Habit { id: 1, text: text.into(), state: State::Clear(meant(2)), on }]); assert!(first()[2].on);
        let old = kept("Museum angle", false); assert!(old[2].on && old.len() == READY.len()); assert!(!kept(READY[2].0, false)[2].on && kept(READY[2].0, true)[2].on);
    }
    #[test]
    fn older_lists_become_switches() {
        let old = |t: &str| serde_json::from_value::<Habit>(serde_json::json!({ "id": 7, "text": t, "state": "Reading" })).unwrap(); let on = |all: &[Habit]| all.iter().filter(|h| h.on).map(|h| h.text.clone()).collect::<Vec<_>>();
        let all = sorted(vec![old("Wall wash"), old("Downlights"), old("no lines on walls")]); assert_eq!(on(&all), [READY[0].0, READY[2].0]); assert_eq!(all.len(), READY.len());      // a rule in own words is left out
        let mut mine = first(); mine[1].on = false; mine[2].on = true; assert_eq!(sorted(mine.clone()).iter().map(|h| h.on).collect::<Vec<_>>(), [true, false, true, false, false]); assert_eq!(clear(&mine).len(), 4);
    }
}
