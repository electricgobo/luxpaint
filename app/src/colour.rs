//! The colour of white light by its temperature in kelvin. engine/lamps.py works it out in the same way; the test compares.
use glam::{DMat3, DVec3, Mat3, Vec3, dvec3};

/// Colour temperatures white balance can be set to, and the usual one: a little above the 3000 K of the lamps, so their light keeps a trace of warmth (as in radianceWeb).
pub const WHITES: (f32, f32) = (2200.0, 6500.0);
pub const WHITE: f32 = 3200.0;
/// The lamps' own colour. In every calculation it counts as neutral.
pub const WARM: f32 = 3000.0;
/// Daylight through a window: cool, but far less blue than a real sky, because the eye gets used to it (`Window.KELVIN` in the engine).
pub const DAY: f32 = 3600.0;

/// XYZ to the eye's three kinds of cones (Bradford), and XYZ to red, green and blue (sRGB). By columns.
const CONES: DMat3 = DMat3::from_cols(dvec3(0.8951, -0.7502, 0.0389), dvec3(0.2664, 1.7135, -0.0685), dvec3(-0.1614, 0.0367, 1.0296));
const SRGB: DMat3 = DMat3::from_cols(dvec3(3.2406, -0.9689, 0.0557), dvec3(-1.5372, 1.8758, -0.2040), dvec3(-0.4986, 0.0415, 1.0570));
const D65: DVec3 = dvec3(0.95047, 1.0, 1.08883);

/// What the cones see of light glowing at this temperature (Planck). Colour matching curves: Wyman, Sloan and Shirley 2013.
fn seen(kelvin: f32) -> DVec3 {
    let mut sum = DVec3::ZERO;
    for i in 0..=80 {
        let w = 380.0 + 5.0 * i as f64; let g = |m: f64, a: f64, b: f64| (-0.5 * ((w - m) / if w < m { a } else { b }).powi(2)).exp(); let glow = w.powi(-5) / ((1.4388e7 / (w * kelvin as f64)).exp() - 1.0);
        sum += glow * dvec3(1.056 * g(599.8, 37.9, 31.0) + 0.362 * g(442.0, 16.0, 26.7) - 0.065 * g(501.1, 20.4, 26.2), 0.821 * g(568.8, 46.9, 40.5) + 0.286 * g(530.9, 16.3, 31.1), 1.217 * g(437.0, 11.8, 36.0) + 0.681 * g(459.0, 26.0, 13.8));
    }
    CONES * (sum / sum.y)
}
/// Red, green and blue of light of this temperature, for an eye used to 3000 K, always equally bright.
pub fn tone(kelvin: f32) -> Vec3 {
    let c = (SRGB * CONES.inverse() * (seen(kelvin) / seen(WARM) * (CONES * D65))).max(DVec3::ZERO).as_vec3(); c / c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}
/// White balance: turns the colours of the calculation into those an eye sees that is used to this temperature.
pub fn balance(kelvin: f32) -> Mat3 {
    let to = CONES * SRGB.inverse(); (to.inverse() * DMat3::from_diagonal(seen(WARM) / seen(kelvin)) * to).as_mat3()
}
/// The white balance that makes this colour look the least coloured, in steps of 100 K. None if it is too dark to tell.
pub fn white_of(c: Vec3) -> Option<f32> {
    if !(c.max_element() > 0.3) { return None; } let off = |k: f32| { let c = (balance(k) * c).max(Vec3::splat(1e-4)); (c.x / c.z).ln().abs() };      // warm or cool is all it can change, green or pink stays
    (0..=((WHITES.1 - WHITES.0) / 100.0) as usize).map(|i| WHITES.0 + 100.0 * i as f32).min_by(|a, b| off(*a).total_cmp(&off(*b)))
}
/// How light of this temperature looks in the picture as it usually is: for the swatches.
pub fn swatch(kelvin: f32) -> [u8; 3] {
    let c = (balance(WHITE) * tone(kelvin)).max(Vec3::ZERO); (c / c.max_element()).powf(1.0 / 2.2).to_array().map(|v| (255.0 * v).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_are_those_of_the_engine_and_balance_makes_them_white() {
        for (k, c) in [(2200.0, [1.54512, 0.89664, 0.41868]), (4000.0, [0.64805, 1.03486, 1.69105]), (4500.0, [0.53793, 1.03701, 1.99401]), (6500.0, [0.29009, 1.01719, 2.92017])] { assert!(tone(k).distance(c.into()) < 1e-3, "{k} {}", tone(k)); }
        assert!(tone(WARM).distance(Vec3::ONE) < 1e-3 && (balance(WARM) * Vec3::ONE).distance(Vec3::ONE) < 1e-5);
        for k in [2200.0, 2700.0, 3000.0, 3500.0, 4000.0, 6500.0] { assert_eq!(white_of(tone(k) * 40.0), Some(k)); } assert!(white_of(Vec3::splat(0.01)).is_none() && white_of(Vec3::new(9.0, 1.0, 0.5)) == Some(WHITES.0) && white_of(Vec3::new(1.0, 2.0, 40.0)) == Some(WHITES.1));      // the pipette finds a lamp's own colour, and stops at the ends
        for k in [2200.0, 4000.0, 6500.0] { let c = balance(k) * tone(k); assert!((c / c.y).distance(Vec3::ONE) < 2e-3, "{k} {c}"); }      // its own light looks white
    }
}
