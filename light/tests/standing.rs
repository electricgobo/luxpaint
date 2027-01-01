//! A pendant pulled down by hand stands on the floor or on a thing, the search still hangs it above the heads.
use light::{light::{To::*, *}, space::Space};

#[test]
fn a_pendant_can_stand() {
    let s = Space::new(&serde_json::from_str(r#"{"width":6.5,"length":6.5,"height":4.0,"things":[{"id":1,"shape":"box","x":5.0,"y":5.0,"z":0.0,"w":1.0,"d":1.0,"h":0.75,"deg":0.0}]}"#).unwrap()); let st = Stage::new(&s); let l = Light::new(Kind::Pendant, &[2.0, 2.0, 3.0, 0.0]);
    let to = |l: &Light, q: [f64; 3]| st.dragged(l, "lamp", 0, [l.t[0], l.t[1], l.t[2]], q, Ceiling, Ceiling, [0.0; 3]);
    let globe = to(&l, [2.0, 2.0, -1.0]); assert_eq!((globe.t[2], globe.t[3]), (GLOBE, 1.0)); let stem = to(&l, [2.0, 2.0, 1.5]); assert_eq!((stem.t[2], stem.t[3]), (1.5, 0.0));
    let table = to(&l, [5.0, 5.0, 0.2]); assert!((table.t[2] - 0.95).abs() < 1e-9 && table.t[3] == 1.0, "{table:?}"); assert_eq!(st.free(&globe), globe);      // as it is opened again from a file
    assert!(st.fit(&globe).t[2] >= 2.1);
}

#[test]
fn a_line_can_lie_down() {
    let s = Space::new(&serde_json::from_str(r#"{"width":6.5,"length":6.5,"height":4.0,"things":[]}"#).unwrap()); let st = Stage::new(&s); let l = st.by_hand().fit(&Light::line([3.0, 3.0, 3.0, 2.0], 0, 0));
    let to = |l: &Light, z: f64| st.dragged(l, "lamp", 0, [l.t[0], l.t[1], l.t[2]], [l.t[0], l.t[1], z], Ceiling, Ceiling, [0.0; 3]);
    let low = to(&l, 1.2); assert!(low.up == 0 && (low.t[2] - 1.2).abs() < 1e-9 && st.free(&low) == low, "{low:?}"); let down = to(&low, 0.2); assert!(down.up == 1 && down.t[3] == 2.0 && st.free(&down) == down); assert_eq!(to(&down, 0.3).up, 1);
    let up = to(&down, 2.5); assert!(up.up == 0 && (up.t[2] - 2.5).abs() < 1e-9);
}
