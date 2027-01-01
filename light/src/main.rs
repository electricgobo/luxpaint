//! The engine on its own. It speaks through stdin and stdout exactly like engine/worker.py, with the room in LUXPAINT_ROOM, so that the same tests can ask both.
//! `engine light room.json out.bin` works out seven lamps for tests/compare_light.py and tests/compare_radiance.py, `engine shape room.json` tells the room to the latter.
use light::{bounce::Bounce, engine::Engine, lamps::*, room::Spec, space::Space};
use glam::vec3;
use std::{io::{BufRead, Read, Write}, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect(); 
    if args.get(1).is_some_and(|a| a == "light") { return seven(&args[2], &args[3]); }
    if args.get(1).is_some_and(|a| a == "shape") { return shape(&args[2]); }
    if args.len() > 4 && args[1] == "bounce" {      // what bounces for this direct light, for tests/test_cie.py
        let s = Space::new(&serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap()); let d: Vec<f32> = std::fs::read(&args[3]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect(); std::fs::write(&args[4], bytemuck::cast_slice::<f32, u8>(&Bounce::new(&s).bounced(&s, &[d], true)[0])).unwrap(); return;
    }
    if args.len() > 6 && args[1] == "truth" {      // room.json, direct light, what we say, the slow way, names of surfaces: for tests/check_shadows.py
        let s = Space::new(&serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap()); let d: Vec<f32> = std::fs::read(&args[3]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect(); let mut b = Bounce::new(&s); while b.prepare(&s, 4000) {} let t = Instant::now(); let ours = &b.bounced(&s, &[d.clone()], true)[0]; eprintln!("bounced {:.1?}", t.elapsed());
        let pick = |v: &[f32]| args[6..].iter().flat_map(|f| v[s.face(f).range()].to_vec()).collect::<Vec<f32>>(); std::fs::write(&args[4], bytemuck::cast_slice::<f32, u8>(&pick(ours))).unwrap(); if args[5] != "-" { let slow: Vec<f32> = args[6..].iter().flat_map(|f| b.truth(&s, &d, s.face(f).range(), 64)).collect(); std::fs::write(&args[5], bytemuck::cast_slice::<f32, u8>(&slow)).unwrap(); } return;
    }
    let given = std::env::var("LUXPAINT_ROOM").unwrap_or_default(); let given = given.strip_prefix('@').map(|f| std::fs::read_to_string(f).unwrap()).unwrap_or(given); let spec: Spec = if given.is_empty() { Spec::default() } else { serde_json::from_str(&given).unwrap() };
    let t = Instant::now(); let mut out = std::io::stdout().lock(); let mut e = Engine::new(&spec); e.log = std::env::var("LOG").is_ok(); if e.log { eprintln!("ready after {:.0?}", t.elapsed()); } writeln!(out, "{{\"kind\": \"ready\"}}").unwrap(); out.flush().unwrap(); if std::env::var("BUSY").is_err() { while e.idle() {} } if e.log { eprintln!("rested after {:.0?}, {}", t.elapsed(), e.world.b.numbers()); }
    let (tx, rx) = std::sync::mpsc::channel(); std::thread::spawn(move || {      // reads on its own, or both sides could wait for each other
        let mut input = std::io::BufReader::new(std::io::stdin()); let mut line = String::new();
        while { line.clear(); input.read_line(&mut line).unwrap_or(0) > 0 } { let head: serde_json::Value = serde_json::from_str(&line).unwrap(); let mut data = vec![0f32; head["floats"].as_u64().unwrap_or(0) as usize]; input.read_exact(bytemuck::cast_slice_mut(&mut data)).unwrap(); if tx.send((head, data)).is_err() { return; } }
    });
    while let Ok((head, data)) = rx.recv() {
        if let Some(room) = head.get("room") { let t = Instant::now(); let log = e.log; e = Engine::after(&serde_json::from_value(room.clone()).unwrap(), Some(e)); e.log = log; if log { eprintln!("moved after {:.0?}", t.elapsed()); } writeln!(out, "{{\"kind\": \"ready\"}}").unwrap(); out.flush().unwrap(); continue; }      // things moved, as in the app
        e.ask(&head, &data, &mut |mut h, d| { if !d.is_empty() { h["floats"] = d.len().into(); } writeln!(out, "{h}").unwrap(); out.write_all(bytemuck::cast_slice(d)).unwrap(); out.flush().unwrap(); });
    }
}
/// The room as text, for tests/compare_radiance.py: every surface with its colour, and where its patches lie.
fn shape(room: &str) {
    let s = Space::new(&serde_json::from_str(&std::fs::read_to_string(room).unwrap()).unwrap()); let cut = s.cut(); let v = |v: glam::Vec3| v.to_array();
    let faces: Vec<_> = s.faces.iter().map(|f| serde_json::json!({ "name": f.name, "start": f.start, "form": format!("{:?}", f.form), "corner": v(f.corner), "u": v(f.u), "v": v(f.v), "rgb": s.rgb[f.start] })).collect();
    let patches: Vec<_> = (0..s.count()).map(|k| serde_json::json!([v(s.mid[k]), v(s.normal[k]), v(s.eu[k]), v(s.ev[k]), s.area[k], s.open[k], cut[k], s.tri[k]])).collect(); println!("{}", serde_json::json!({ "size": [s.w, s.d, s.h], "faces": faces, "patches": patches }));
}
fn seven(room: &str, out: &str) {
    let spec: Spec = serde_json::from_str(&std::fs::read_to_string(room).unwrap()).unwrap(); let t = Instant::now(); let s = Space::new(&spec); let a = t.elapsed(); let mut b = Bounce::new(&s); let ready = t.elapsed(); while b.prepare(&s, 4000) {} let all = t.elapsed();
    eprintln!("{} patches, {}; room {a:.1?}, bounces {:.1?}, small things {:.1?}", s.count(), b.numbers(), ready - a, all - ready);
    let (w, d, h) = (s.w, s.d, s.h); let base = Lamp { what: What::Pendant, up: 0, at: vec3(0.0, 0.0, h - 0.1), a: 0.0, b: 0.0, c: 0.0, long: 0.0, slope: 0.5, tail: 3.2, open: 0.0 }; let deg = |v: f32| v.to_radians();
    let lamps = [Lamp { what: What::Spot { crisp: true }, at: vec3(w * 0.4, d * 0.45, h - 0.1), a: 0.1, b: 0.2, c: deg(18.0), ..base }, Lamp { what: What::Spot { crisp: false }, at: vec3(w * 0.6, d * 0.6, h - 0.1), a: 0.55, b: -0.3, c: deg(30.0), ..base },
        Lamp { what: What::Strip, at: vec3(w * 0.5, d - h / 3.0, h - 0.1), b: 1.0, c: h / 3.0, long: w * 0.8, ..base }, Lamp { what: What::Line, at: vec3(w * 0.5, d * 0.5, h - 0.5), a: 1.0, c: 2.4, ..base }, Lamp { at: vec3(w * 0.35, d * 0.3, h - 1.2), c: 0.5, ..base },
        Lamp { what: What::Spot { crisp: true }, up: 1, at: vec3(w * 0.8, d * 0.2, 0.1), c: deg(25.0), ..base }, Lamp { what: What::Strip, up: 2, at: vec3(0.1, d * 0.5, h - 0.6), a: 1.0, c: 0.6, long: d * 0.7, ..base }];
    let to = Points { p: s.mid.clone(), n: s.normal.clone(), eu: s.eu.clone(), ev: s.ev.clone(), cut: s.cut(), tri: s.tri.clone(), body: vec![] }; let mut file = std::io::BufWriter::new(std::fs::File::create(out).unwrap()); let mut e = vec![];
    for l in &lamps { let t = Instant::now(); s.direct(l, &to, Fine { sub: 4, along: 12 }, &mut e, None); let a = t.elapsed(); let f = b.bounced(&s, &[e.clone()], true); eprintln!("{:?}: direct {a:.1?}, bounced {:.1?}", l.what, t.elapsed() - a);
        file.write_all(bytemuck::cast_slice(&e)).unwrap(); for k in 0..s.count() { for c in 0..3 { file.write_all(&(e[k] + f[c][k]).to_le_bytes()).unwrap(); } } }
}
