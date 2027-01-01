//! A wallwasher moved by hand: its dot aims it, its lamp goes close to the wall, and the light stays where it was.
use light::{lamps::{HALF, fall}, light::{To::*, *}, space::Space};

#[test]
fn a_wallwasher_is_aimed_and_grazes() {
    let s = Space::new(&serde_json::from_str(r#"{"width":6.5,"length":6.5,"height":4.0}"#).unwrap()); let st = Stage::new(&s); let l = Light::strip([3.2, 1.3, 2.0, WASH[0], WASH[1]], North, 0); let depth = |l: &Light| l.t[1] * l.t[3];
    let low = st.dragged(&l, "pool", 0, [3.2, 6.5, 3.25], [3.2, 6.5, 1.25], North, North, [0.0; 3]); assert!((depth(&low) - depth(&l) - 2.0).abs() < 1e-6 && low.t[1] == 1.3);
    let near = st.dragged(&low, "lamp", 0, [3.2, 5.2, 3.9], [3.2, 6.3, 3.9], Ceiling, Ceiling, [0.0; 3]); assert!((near.t[1] - 0.2).abs() < 1e-6 && (depth(&near) - depth(&low)).abs() < 1e-6, "{near:?}");
    let (steep, tail) = (near.t[3] as f32, near.t[4] as f32); for k in 1..10 { assert!(fall(steep, tail, steep * k as f32 / 10.0) > 0.99); }
    let soft = st.dragged(&low, "fade", 0, [0.0; 3], [3.2, 6.5, 0.6], North, North, [0.0; 3]); let (a, slope, tail) = (soft.t[1], soft.t[3], soft.t[4]); assert!((st.lamp_z - a * (slope + HALF * tail) - 0.6).abs() < 1e-6 && (fall(slope as f32, tail as f32, (slope + HALF * tail) as f32) - 0.5).abs() < 1e-3 && slope == low.t[3]);
    let all = st.dragged(&near, "pool", 0, [3.2, 6.5, 1.25], [3.2, 6.5, -3.0], North, North, [0.0; 3]); assert!(depth(&all) <= st.lamp_z + 1e-6);
}
