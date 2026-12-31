//! Paintings on disk: `.lxp`. A line that says what it is, a line of readable text (room, lights, view), then exact numbers:
//! painted lux and how decided per patch, and if there was an answer its lux in red, green and blue and the painting it was found for.
use crate::{disk, colour::{WARM, WHITES}, Moment, Placed, engine::Light, grip::held_only, lights::Wish, room::{Mode, Painting, Room, Spec}, rules::Habit, Over, Page, Tool};
use serde::{Deserialize, Serialize};
use std::{path::{Path, PathBuf}, sync::Arc};

const FIRST: &str = "Luxpaint painting, version 1";
#[derive(Serialize, Deserialize)]
struct Head { room: Spec, patches: Vec<(String, usize, usize)>, exposure: f32, #[serde(default = "warm")] white: f32, view: [f32; 7], words: String, #[serde(deserialize_with = "either")] lights: Vec<Light>, plan: String, answered: bool, #[serde(default)] wish: Wish, #[serde(default)] show: Option<Show> }
/// How everything stood when it was saved, so a painting opens just as one left it (Axel, 29 December 2026): the picture and what lies over it, the lux scale, the tool
/// in the hand, the way back to the whole room, and the rules. Files from before don't have it and open like a new painting.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Show { pub over: Over, pub range: f32, /** ratio instead of lux: where its ring lies, which way that surface looks, and where its scale stands */ #[serde(default)] pub ratio: Option<[[f32; 3]; 3]>, pub page: Page, pub tool: Tool, pub mode: Mode, pub size: f32, pub strength: f32, pub front: (f32, f32), pub home: bool, pub rules: Vec<Habit> }
/// Lights by name, or as nine plain numbers in older files.
fn either<'a, D: serde::Deserializer<'a>>(d: D) -> Result<Vec<Light>, D::Error> {
    #[derive(Deserialize)] #[serde(untagged)] enum Either { Numbers([f32; 9]), Names(Light) }
    Ok(Vec::<Either>::deserialize(d)?.into_iter().map(|e| match e { Either::Numbers(v) => Light { of: usize::MAX, ..Light::from_numbers(v) }, Either::Names(l) => l }).collect())
}
/// Older files don't say which lamps belong together; the plan does, in the same order.
fn sorted(mut lights: Vec<Light>, plan: &str) -> Vec<Light> {
    if lights.iter().all(|l| l.of != usize::MAX) { return lights; }
    let all: Vec<serde_json::Value> = serde_json::from_str(plan).unwrap_or_default(); let mut of = all.iter().enumerate().flat_map(|(i, e)| vec![i; if e[0] == "Row" || e[0] == "Run" { e[3].as_u64().unwrap_or(1).min(1000) as usize } else { 1 }]);
    for l in &mut lights { l.of = of.next().unwrap_or(0); } lights
}
/// The name without its ending, also if that stands there more than once.
pub fn bare(path: &Path, kind: &str) -> String {
    let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()); let end = format!(".{kind}"); let mut s = name.as_str();
    while s.len() > end.len() && s.is_char_boundary(s.len() - end.len()) && s[s.len() - end.len()..].eq_ignore_ascii_case(&end) { s = &s[..s.len() - end.len()]; } s.into()
}
/// The path with its ending exactly once: macOS adds one that it doesn't know even if it is there already. If that would hit another file, which the save window didn't ask about, the path stays.
pub fn ending(path: PathBuf, kind: &str) -> PathBuf { let one = path.with_file_name(format!("{}.{kind}", bare(&path, kind))); if one != path && path.extension().is_some_and(|e| e == kind) && one.exists() { path } else { one } }
fn warm() -> f32 { WARM }      // files from before there was a white balance
/// The painting, how bright and with which white it is shown, and from where it is seen.
pub struct Sheet { pub moment: Moment, pub exposure: f32, pub white: f32, pub view: [f32; 7], pub wish: Wish, pub show: Option<Show> }

fn patches(room: &Room) -> Vec<(String, usize, usize)> { room.rects.iter().map(|r| (r.name.clone(), r.nu, r.nv)).collect() }

pub fn write(sheet: &Sheet) -> Vec<u8> {
    let m = &Moment { spec: sheet.moment.spec.tidy(), ..sheet.moment.clone() }; let placed = m.placed.as_ref().filter(|p| p.map.len() == 3 * m.painting.light.len()); let answered = placed.is_some();
    let held = if answered { None } else { m.placed.as_ref().and_then(|p| held_only(p, Painting { light: vec![], decided: vec![] })) }; let known = placed.or(held.as_ref());      // while Solve is working only the lights held by hand are sure
    let head = Head { room: m.spec.clone(), patches: patches(&Room::build(&m.spec)), exposure: sheet.exposure, white: sheet.white, view: sheet.view, words: known.map_or(String::new(), |p| p.words.clone()),
        lights: known.map_or(vec![], |p| p.lights.clone()), plan: known.map_or(String::new(), |p| p.plan.clone()), answered, wish: sheet.wish.clone(), show: sheet.show.clone() };
    let mut out = format!("{FIRST}\n{}\n", serde_json::to_string(&head).expect("painting as text")).into_bytes();
    let mut add = |v: &[f32]| for x in v { out.extend_from_slice(&x.to_le_bytes()); };
    add(&m.painting.light); add(&m.painting.decided); if let Some(p) = placed { add(&p.map); add(&p.base.light); add(&p.base.decided); }
    out
}

fn sane(s: &Spec) -> bool {
    let fine = |v: f64, low: f64, high: f64| v.is_finite() && v >= low && v <= high;
    [s.width, s.length, s.height].iter().all(|v| fine(*v, 1.0, 40.0)) && s.things.len() <= 300 && s.things.iter().all(|t| [t.w, t.d, t.h].iter().all(|v| fine(*v, 0.001, 40.0)) && [t.x, t.y, t.z].iter().all(|v| fine(*v, -40.0, 80.0)) && t.deg.is_finite() && fine(t.day, 0.0, 1e5) && match t.shape { crate::room::Shape::Model => t.figure < s.models.len(), _ => t.figure < crate::room::people().len() }) && s.models.iter().all(crate::model::Model::sane)
}

/// What lies in the folder `examples`, by name: rooms as readable text (.json, the same as `room` in a painting) and whole paintings (.lxp).
/// The user's own come after them, out of the folder `examples` beside the rules, because nobody can put anything into a packed app.
pub fn scenes() -> Vec<PathBuf> {
    [Some(crate::engine::home().join("examples")), crate::rules::own_examples()].into_iter().flatten().flat_map(|f| {
        let mut all: Vec<PathBuf> = disk::list(&f).into_iter().filter(|p| p.extension().is_some_and(|e| e == "json" || e == "lxp")).collect(); all.sort(); all
    }).collect()
}
/// Its name in the menu: a number in front only puts the files in order.
pub fn title(p: &Path) -> String { let s = p.file_stem().unwrap_or_default().to_string_lossy(); let t = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' '); if t.is_empty() { s.into_owned() } else { t.into() } }
/// An empty room to paint in, and how many times further away than usual it is seen at first (`air` in the file, if it is there).
pub fn scene(p: &Path) -> Result<(Spec, f32), String> {
    #[derive(serde::Deserialize)] struct Seen { #[serde(default = "usual")] air: f32 } fn usual() -> f32 { 1.0 }
    let text = String::from_utf8_lossy(&disk::read(p).map_err(|e| format!("Couldn't open the file: {e}"))?).into_owned(); serde_json::from_str::<Spec>(&text).ok().filter(sane).map(|s| (s, serde_json::from_str::<Seen>(&text).map_or(1.0, |v| v.air.clamp(0.5, 3.0)))).ok_or(format!("\u{201c}{}\u{201d} is not a room Luxpaint can read.", title(p)))
}

pub fn read(data: &[u8]) -> Result<Sheet, String> {
    let broken = || "This file is damaged or incomplete.".to_string();
    let mut parts = data.splitn(3, |b| *b == b'\n'); let first = parts.next().unwrap_or(&[]);
    if first != FIRST.as_bytes() { return Err(if first.starts_with(b"Luxpaint painting") { "This painting was made with a newer Luxpaint." } else { "This is not a Luxpaint painting." }.into()); }
    let head: Head = serde_json::from_slice(parts.next().ok_or_else(broken)?).map_err(|_| broken())?; let body = parts.next().ok_or_else(broken)?;
    let s = &head.room; if !sane(s) || !head.view.iter().all(|v| v.is_finite()) || !head.exposure.is_finite() || !head.white.is_finite() || !head.lights.iter().all(Light::sane) { return Err(broken()); }
    let room = Room::build(s); if patches(&room) != head.patches { return Err("This painting was made with a different version of Luxpaint and can't be opened.".into()); }
    let n = room.pos.len(); if body.len() != 4 * n * if head.answered { 7 } else { 2 } { return Err(broken()); }
    let all: Vec<f32> = body.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(); if !all.iter().all(|v| v.is_finite()) { return Err(broken()); }
    let painting = |k: usize| Painting { light: all[k * n..(k + 1) * n].to_vec(), decided: all[(k + 1) * n..(k + 2) * n].to_vec() };
    let lights = sorted(head.lights, &head.plan); let (map, base) = if head.answered { (all[2 * n..5 * n].to_vec(), painting(5)) } else { (vec![], Painting::new(&room)) };
    let placed = (head.answered || !lights.is_empty()).then(|| Placed { plan: head.plan, lights, words: head.words, map: Arc::new(map), base: Arc::new(base) });
    Ok(Sheet { moment: Moment { spec: head.room, painting: painting(0), placed }, exposure: head.exposure.clamp(0.0, 1.0), white: head.white.clamp(WHITES.0, WHITES.1), view: head.view, wish: head.wish, show: head.show })
}

pub fn save(path: &Path, sheet: &Sheet) -> Result<(), String> { disk::write(path, &write(sheet)).map_err(|e| format!("Couldn't save the file: {e}")) }
pub fn open(path: &Path) -> Result<Sheet, String> { read(&disk::read(path).map_err(|e| format!("Couldn't open the file: {e}"))?) }

#[cfg(test)]
mod tests {
    use super::*;
    fn sheet(answered: bool) -> Sheet {
        let mut spec = Spec::cornell(); spec.gloss[0] = 0.4; let n = Room::build(&spec).pos.len(); let v = |a: f32, k: usize| (0..k).map(|i| a + i as f32 * 0.37).collect::<Vec<_>>();
        let placed = answered.then(|| Placed { plan: "[1]".into(), lights: vec![Light::from_numbers([1.5; 9])], words: "1 spot".into(), map: Arc::new(v(3.0, 3 * n)), base: Arc::new(Painting { light: v(5.0, n), decided: v(6.0, n) }) });
        Sheet { moment: Moment { spec, painting: Painting { light: v(1.0, n), decided: v(2.0, n) }, placed }, exposure: 0.3, white: 4100.0, view: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 35.0], wish: Wish { detail: 2, real: false }, show: answered.then(|| { let mut over = Over::just(crate::View::Analysis); over.all[1].lamps = false; Show { over, range: 2.5, ratio: Some([[1.0, 6.5, 2.0], [0.0, -1.0, 0.0], [2.0, 0.0, 0.0]]), page: Page::Build, tool: Tool::Gradient, mode: Mode::Subtract, size: 0.2, strength: 0.9, front: (0.1, 0.2), home: true, rules: crate::rules::first() } }) }
    }
    #[test]
    fn an_ending_stands_once() {
        for (from, to) in [("/a/room", "/a/room.lxp"), ("/a/room.lxp", "/a/room.lxp"), ("/a/room.lxp.lxp", "/a/room.lxp"), ("/a/v1.2", "/a/v1.2.lxp"), ("/a/K\u{fc}che.LXP", "/a/K\u{fc}che.lxp"), ("/a/.lxp", "/a/.lxp.lxp")] { assert_eq!(ending(from.into(), "lxp"), PathBuf::from(to)); }
        assert_eq!(bare(Path::new("/a/room.lxp.lxp"), "lxp"), "room");
    }
    #[test]
    fn a_painting_comes_back_exactly() {
        for answered in [false, true] {
            let a = sheet(answered); let b = read(&write(&a)).unwrap(); assert!(a.moment.spec == b.moment.spec && a.moment.painting == b.moment.painting && a.view == b.view && a.exposure == b.exposure && a.white == b.white && a.wish == b.wish && a.show == b.show);
            match (a.moment.placed, b.moment.placed) { (None, None) => {} (Some(p), Some(q)) => assert!(p.plan == q.plan && p.lights == q.lights && p.words == q.words && p.map == q.map && p.base == q.base), _ => panic!() }
        }
    }
    /// A model travels in the painting; one that is no longer used stays behind, and one that is broken is refused.
    #[test]
    fn models_come_back_too() {
        let mesh = |name: &str| crate::model::Model(Arc::new(crate::model::Mesh { name: name.into(), corners: vec![-0.5, -0.5, 0.0, 0.5, -0.5, 0.0, 0.0, 0.5, 1.0] })); let mut a = sheet(false); let spec = &mut a.moment.spec; spec.models = vec![mesh("gone"), mesh("chair")];
        spec.things.push(crate::room::Thing { id: 77, shape: crate::room::Shape::Model, figure: 1, ..spec.things[0] }); let n = Room::build(spec).pos.len(); a.moment.painting = Painting { light: vec![1.0; n], decided: vec![1.0; n] };
        let b = read(&write(&a)).unwrap().moment; assert!(b.spec.models == [mesh("chair")] && b.spec.thing(77).unwrap().figure == 0 && b.painting == a.moment.painting);
        a.moment.spec.models[1] = crate::model::Model(Arc::new(crate::model::Mesh { name: "chair".into(), corners: vec![9.0; 9] })); assert!(read(&write(&a)).is_err());
    }
    #[test]
    fn every_scene_opens_and_everything_is_inside() {
        let all = scenes(); assert!(all.len() >= 7);
        for p in all.iter().filter(|p| p.extension().is_some_and(|e| e == "json")) {
            let (s, air) = scene(p).unwrap(); assert!((1.0..2.0).contains(&air)); let mut ids: Vec<u32> = s.things.iter().map(|t| t.id).collect(); ids.sort(); ids.dedup(); assert!(ids.len() == s.things.len() && !title(p).starts_with(|c: char| c.is_ascii_digit()));
            for t in &s.things { let mut q = *t; s.inside(&mut q); assert!((q.x - t.x).abs() + (q.y - t.y).abs() + (q.z - t.z).abs() + (q.h - t.h).abs() < 1e-6, "{} {t:?}", p.display()); }
        }
    }
    #[test]
    fn older_lights_and_held_ones() {
        let head = |lights: &str| serde_json::from_str::<Head>(&serde_json::to_string(&Head { room: Spec::cornell(), patches: vec![], exposure: 0.5, white: 3000.0, view: [0.0; 7], words: String::new(), lights: vec![], plan: String::new(), answered: true, wish: Wish::default(), show: None }).unwrap().replace("\"lights\":[]", &format!("\"lights\":{lights}"))).unwrap();
        let l = sorted(head("[[1,2,3,0,0,-1,5,0.3,0],[1,2,3,0,1,-2,5,1.3,1],[1,2,3,0,1,-2,5,1.3,1],[1,2,3,1,0,0,5,2.4,2]]").lights, "[[\"Spot\",[1],0.48,\"\"],[\"Row\",[1],\"north\",2],[\"Line\",[1],0]]");
        assert_eq!(l.iter().map(|l| l.of).collect::<Vec<_>>(), [0, 1, 1, 2]); assert!(l[0].beam == 0.3 && l[1].distance == 1.3 && l[3].length == 2.4);
        let mut a = sheet(true); let p = a.moment.placed.as_mut().unwrap(); p.map = Arc::new(vec![]); p.plan = "[[\"Held\",2.0,[\"Spot\",[1],0.48,\"\"]],[\"Pendant\",[1]]]".into(); p.lights = vec![Light { held: true, ..Default::default() }, Light { of: 1, ..Default::default() }];
        let b = read(&write(&a)).unwrap().moment.placed.unwrap(); assert!(b.lights.len() == 1 && b.lights[0].held && b.plan.starts_with("[[\"Held\"") && !b.plan.contains("Pendant") && b.map.is_empty());
    }
    #[test]
    fn broken_files_are_refused() {
        let good = write(&sheet(true)); for bad in [&b""[..], b"hello", &good[..good.len() - 1], &good[..60], &good[..FIRST.len() + 1]] { assert!(read(bad).is_err()); }
        let mut nan = good.clone(); let k = nan.len() - 4; nan[k..].copy_from_slice(&f32::NAN.to_le_bytes()); assert!(read(&nan).is_err());
        let text = String::from_utf8_lossy(&good[..2000]).into_owned(); assert!(text.contains("\"width\":5.56"));
    }
}
