//! A pendant pulled down by hand stands on the floor or on a thing, the search still hangs it above the heads.
use glam::vec3;
use light::{light::{To::*, *}, space::Space};

#[test]
fn a_pendant_can_stand() {
    let s = Space::new(&serde_json::from_str(r#"{"width":6.5,"length":6.5,"height":4.0,"things":[{"id":1,"shape":"box","x":5.0,"y":5.0,"z":0.0,"w":1.0,"d":1.0,"h":0.75,"deg":0.0}]}"#).unwrap()); let st = Stage::new(&s); let l = Light::new(Kind::Pendant, &[2.0, 2.0, 3.0, 0.0]);
    let to = |l: &Light, q: [f64; 3]| st.dragged(l, "lamp", 0, [l.t[0], l.t[1], l.t[2]], q, Ceiling, Ceiling, [0.0; 3]);
    let globe = to(&l, [2.0, 2.0, -1.0]); assert_eq!((globe.t[2], globe.t[3]), (GLOBE, 1.0)); let stem = to(&l, [2.0, 2.0, 1.5]); assert_eq!((stem.t[2], stem.t[3]), (1.5, 0.0));
    let shut = st.dragged(&globe, "edge", 0, [2.5, 2.0, 0.0], [5.0, 2.0, 0.0], Floor, Floor, [5.0, 2.0, 0.0]); assert!(shut.t[3] == 0.0 && st.free(&shut) == shut);      // the ring closes it also down there
    let table = to(&l, [5.0, 5.0, 0.2]); assert!((table.t[2] - 0.95).abs() < 1e-9 && table.t[3] == 1.0, "{table:?}"); assert_eq!(st.free(&globe), globe);      // as it is opened again from a file
    assert!(st.fit(&globe).t[2] >= 2.1);
}

#[test]
fn a_line_can_lie_down() {
    let s = Space::new(&serde_json::from_str(r#"{"width":6.5,"length":6.5,"height":4.0,"things":[]}"#).unwrap()); let st = Stage::new(&s); let l = st.by_hand().fit(&Light::line([3.0, 3.0, 3.0, 2.0], 0, 0));
    let to = |l: &Light, z: f64| st.dragged(l, "lamp", 0, [l.t[0], l.t[1], l.t[2]], [l.t[0], l.t[1], z], Ceiling, Ceiling, [0.0; 3]);
    let low = to(&l, 1.2); assert!(low.up == 0 && (low.t[2] - 1.2).abs() < 1e-9 && st.free(&low) == low, "{low:?}"); let down = to(&low, 0.2); assert!(down.up == 0 && down.t[4] == 2.0 && down.t[3] == 2.0 && st.free(&down) == down); assert_eq!(to(&down, 0.3).t[4], 2.0);
    let up = to(&down, 2.5); assert!(up.t[4] == 0.0 && (up.t[2] - 2.5).abs() < 1e-9);
}

#[test]
fn a_ring_opens_lines_and_pendants() {
    let s = Space::new(&serde_json::from_str(r#"{"width":6.5,"length":6.5,"height":4.0,"things":[]}"#).unwrap()); let st = Stage::new(&s);
    for (l, k) in [(Light::line([3.0, 3.0, 2.5, 2.0], 0, 0), 4), (Light::new(Kind::Pendant, &[3.0, 3.0, 2.5, 0.0]), 3)] {
        let to = |far: f64| st.dragged(&l, "open", 0, [3.0, 3.0, 0.0], [3.0 + 0.8 * far, 3.0, 0.0], Floor, Floor, [3.0, 3.0, 0.0]); assert!((to(0.5).t[k] - 0.5).abs() < 1e-9); assert_eq!((to(1.03).t[k], to(5.0).t[k]), (1.0, 2.0));
        let up = to(2.0); assert_eq!(Light::from_plan(&up.pack()).unwrap(), up);
        // as much light in every position: all that arrives in the whole empty room
        let all = |l: &Light| { let lamp = &st.lamps(l)[0]; (0..s.count()).map(|k| lamp.lux(s.mid[k], s.normal[k], st.lamp_z as f32) * s.area[k]).sum::<f32>() as f64 / lamp.lumens(st.lamp_z) }; for o in [0.0, 0.5, 1.0, 1.5, 2.0] { let v = all(&to(o)); assert!((v - 1.0).abs() < 0.03, "{o}: {v}"); }
        let lamp = &st.lamps(&up)[0]; let down = vec3(0.0, 0.0, 1.0); assert_eq!(lamp.lux(vec3(3.0, 3.0, 0.0), down, 3.9), 0.0); assert!(lamp.lux(vec3(3.0, 3.0, 4.0), -down, 3.9) > 10.0);
    }
}
