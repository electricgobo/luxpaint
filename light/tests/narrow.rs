//! What a wallwasher throws back from the narrow top edges of pictures onto the wall behind them, against the slow way that looks everywhere. Each place once looked at such an edge from one point only, and neighbours differed by half (1 January 2027).
use glam::vec3;
use light::{bounce::Bounce, lamps::*, space::Space};

#[test]
fn edges_of_pictures_leave_no_blotches() {
    let s = Space::new(&serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/4 Museum.json")).unwrap()).unwrap()); let mut b = Bounce::new(&s); while b.prepare(&s, 4000) {}
    let to = Points { p: s.mid.clone(), n: s.normal.clone(), eu: s.eu.clone(), ev: s.ev.clone(), cut: s.cut(), tri: s.tri.clone(), body: vec![] }; let a = 1.5;
    let l = Lamp { what: What::Strip, up: 0, at: vec3(s.w / 2.0, s.d - a, s.h - 0.1), a: 0.0, b: 1.0, c: a, long: s.w - 0.3, slope: 0.7 / a, tail: 4.5 / a, open: 0.0 }; let mut e = vec![]; s.direct(&l, &to, Fine { sub: 4, along: 8 }, &mut e, None);
    let r = s.face("north").range(); let truth = b.truth(&s, &e, r.clone(), 48); let ours = &b.bounced(&s, &[e.clone()], true)[0]; let mut off: Vec<f32> = r.clone().filter(|k| s.open[*k]).map(|k| (ours[k] - truth[k - r.start]).abs()).collect(); off.sort_by(f32::total_cmp);
    let (half, most, worst) = (off[off.len() / 2], off[off.len() * 95 / 100], off[off.len() - 1]); println!("off by {half:.1}, {most:.1}, {worst:.1} lx"); assert!(half < 2.0 && most < 12.0 && worst < 60.0, "off by {half:.1}, {most:.1}, {worst:.1} lx");
}
