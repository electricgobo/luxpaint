//! Self-test of the real app: LUXPAINT_TEST=<folder> plays a painting session with a pretend hand,
//! saves pictures of the window and measures how smoothly it ran. The real mouse is ignored meanwhile.
use crate::room::{PLAIN, Shape, Spec, Thing};
use std::path::PathBuf;
use web_time::Instant;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, pos2};
use glam::{Vec3, vec3};

pub enum Step {
    Drag(Vec3, Vec3, usize), Along(fn(f32) -> Vec3, usize), Sway(fn(f32) -> Vec3, usize), Adjust(Vec3, f32, f32, usize), LetGo, Down, Tap(Key, Modifiers), Hold(Key, bool), Orbit(f32, f32, usize), Click(&'static str), Point(&'static str), See(&'static str), Pull(&'static str, f32, f32, usize), Tow(&'static str, f32, f32, usize),
    Go(Vec3, usize), Until(&'static str), Press, Bring(&'static str, Vec3, PointerButton, usize), Wait(usize), Ready, Final, Shot(&'static str), Say(&'static str), Quit,
    /// For the film: every frame from here on is saved under this name; the end of that; without bars, lamps and pointer.
    Roll(&'static str), Cut, Bare(bool), Set(fn(f32) -> Spec, usize), Darker(f32), Lens(f32), Barless, Scale(f32), Fly([f32; 6], usize), Swift(&'static str, f32), Toward(&'static str, usize),
}
use Step::*;

/// Slow, fast, slow: a hand and not a machine.
fn soft(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }
fn save(path: &std::path::Path, img: &egui::ColorImage) {
    let mut out = format!("P6\n{} {}\n255\n", img.width(), img.height()).into_bytes(); for p in img.pixels() { out.extend_from_slice(&p.to_array()[..3]); }
    std::fs::write(path, out).expect("picture");
}

pub struct Script {
    /// what shall lie over the drawing: nothing, "render" or "colours"
    pub see: Option<&'static str>, steps: std::vec::IntoIter<Step>, now: Option<(Step, usize)>, pub folder: PathBuf, last: Instant, since: Instant, frames: Vec<f32>, pub work: Vec<f32>, pub drawn: bool, name: &'static str, at: egui::Pos2, held: bool,
    /// the clock of the film, 60 frames per second however long each one takes; which scene is recorded and how many frames it has
    pub film: Option<f64>, roll: Option<(&'static str, usize)>, pub bare: bool, pub barless: bool,
    /// how large the interface is drawn, for close-ups; how fast light is worked out in the film, in frames per second
    pub scale: Option<f32>, pace: f32,
    /// where the camera is (yaw, pitch, distance, what it looks at), and where it glides to in how many frames
    pub view: [f32; 6], fly: Option<([f32; 6], [f32; 6], f32, usize)>, quick: f32, off: egui::Vec2, pub flown: Option<[f32; 6]>, pub grown: Option<Spec>, pub darker: Option<f32>, pub lens: Option<f32> }

impl Script {
    pub fn from_env() -> Option<Self> {
        let folder = PathBuf::from(std::env::var_os("LUXPAINT_TEST")?);
        let cmd = Modifiers::COMMAND;
        let steps = vec![
            Wait(30), Shot("1_empty"), Wait(5), Click("Brush"), Wait(30), Shot("1a_tip"), Wait(5), Click("Gradient"), Wait(20), Shot("1a_tooltip"), Wait(5), Click("Brush"), Ready, Say("brush"),
            Drag(vec3(4.6, 4.4, 0.0), vec3(4.7, 4.5, 0.0), 30), Say(""), Wait(25), Shot("1b_solving"), Final, Wait(60), Shot("2_first_stroke"), Wait(5), Pull("Size", 45.0, 0.0, 20), Wait(10), Shot("2a_size"), Wait(5), Pull("Size", -45.0, 0.0, 20), Wait(10),
            Say("painting, solving behind"), Drag(vec3(1.1, 5.59, 2.6), vec3(1.6, 5.59, 2.9), 40), Drag(vec3(3.4, 1.7, 1.65), vec3(4.0, 1.7, 1.65), 40), Say(""), Wait(10), Final, Wait(60), Shot("3_three_strokes"), Wait(5),
            Hold(Key::X, true), Drag(vec3(4.7, 4.5, 0.0), vec3(5.2, 4.9, 0.0), 25), Hold(Key::X, false), Wait(10), Final, Wait(60), Shot("4_darken"), Tap(Key::Z, cmd), Wait(60),
            Tap(Key::G, Modifiers::NONE), Drag(vec3(5.56, 2.6, 5.2), vec3(5.56, 2.6, 0.4), 30), Wait(10), Final, Wait(90), Shot("5_gradient"), Wait(5),
            Say("to Look"), See("render"), Wait(120), Say(""), Shot("6_look"), Wait(5), Say("orbit"), Orbit(8.0, 1.0, 45), Say(""), Wait(40), Shot("6a_look_turned"), Orbit(-8.0, -1.0, 45), Wait(60),
            Go(vec3(3.7, 1.7, 1.65), 5), Wait(40), Shot("6b_before"), Wait(5), Orbit(9.0, 5.0, 45), Shot("6c_around_block"), Wait(60), Shot("6d_after"), Wait(5), Tap(Key::Home, Modifiers::NONE), Wait(150), Shot("6e_whole"), Wait(5), Say("walking"), Hold(Key::D, true), Wait(30), Hold(Key::D, false), Hold(Key::W, true), Wait(30), Hold(Key::W, false), Say(""), Wait(40), Shot("6f_walked"), Wait(5), Tap(Key::Num0, cmd), Wait(150),
            See("colours"), Wait(90), Shot("7_colours"), Wait(5), Click("Fill"), Wait(30), Shot("7a_tip"), Wait(5), Pull("Strength", 30.0, 0.0, 20), Wait(20), Shot("7b_strength"), Pull("Strength", -30.0, 0.0, 20), Say("pulling the scale"), Pull("Scale", 0.0, -90.0, 40), Say(""), Wait(20), Shot("7c_scale"), Wait(5), Click("Gradient"), Wait(2), Say("painting in Lux"), Drag(vec3(1.0, 1.0, 0.0), vec3(1.1, 1.0, 0.0), 10), Say(""), Shot("7d_painted"), Tap(Key::Z, cmd), Wait(5), Click("Fill"), Pull("Scale", 0.0, 90.0, 40), Wait(30), Tap(Key::C, Modifiers::NONE), Wait(90), Shot("8_both"), Wait(5), See("colours"), Wait(90), Shot("8a_contours_only"), Wait(5), See("render"), Wait(90), Shot("8b_contours_render"), Wait(5), Tap(Key::C, Modifiers::NONE), Wait(60), Shot("8c_lamps_render"), Wait(5), See("render"), Wait(90), Shot("8g_drawing"), Wait(5), See("render"), Wait(60), Wait(5), Tap(Key::L, Modifiers::NONE), Wait(60), Shot("8d_plain_look"), Wait(5), Tap(Key::L, Modifiers::NONE), Wait(5), Click("Display"), Wait(20), Click("Debug view"), Wait(5), Click("Display"), Wait(90), Shot("9_missed"), Wait(5),
            // painting while seeing the real light, and in shaded view
            See("render"), Wait(90), Say("painting in Look"), Drag(vec3(1.0, 1.2, 0.0), vec3(3.4, 0.5, 0.0), 40), Say(""), Shot("9a_painted_in_light"), Wait(2), Final, Wait(90), Shot("9b_answered"), Wait(5), See(""), Wait(90), Shot("9c_lines"), Wait(5), Click("Lights"), Wait(20), Shot("9k_lights"), Click("Find all lights again"), Wait(20), Shot("9d_solving"), Wait(5), Final, Wait(60), Tap(Key::Escape, Modifiers::NONE), Wait(5), Tap(Key::N, cmd), Wait(20), Shot("9e_asked"), Wait(5), Click("Cancel"), Wait(5), Click("Brush"), Wait(20), Shot("9f_sliders"), Wait(5), Tap(Key::S, cmd), Wait(20), Tap(Key::N, cmd), Wait(60), Shot("9g_new"), Wait(5), Tap(Key::O, cmd), Wait(60), Shot("9h_opened"), Wait(5), Click("Menu"), Wait(20), Shot("9j_menu"), Wait(5), Click("Menu"), Wait(5), Click("Settings"), Wait(20), Pull("Lens", -40.0, 0.0, 20), Wait(20), Shot("9i_lens"), Wait(5), Click("Settings"), Wait(5),
            Click("Edit"), Wait(90), Shot("10_build"), Wait(5), Click("Ball"), Wait(3), Go(vec3(4.5, 4.4, 0.0), 30), Wait(5), Shot("10a_carried"), Wait(5), Press, Wait(20), Shot("10b_placed"), Wait(5),
            Say("moving a block"), Drag(vec3(3.7, 1.0, 0.8), vec3(4.6, 1.0, 0.8), 40), Say(""), Wait(20), Shot("10c_moved"), Wait(5),
            Click("Painting"), Wait(3), Go(vec3(3.0, 5.59, 3.3), 30), Press, Wait(5), Click("Ball"), Wait(3), Go(vec3(4.2, 1.7, 1.65), 30), Press, Wait(5), Click("Person"), Wait(3), Go(vec3(1.0, 1.4, 0.0), 30), Press, Wait(20), Shot("10d_more"), Wait(5),
            // the points of the chosen thing: pull the cube wider and turn it, remove the ball, take that back
            Drag(vec3(3.7, 1.0, 0.8), vec3(3.7, 1.0, 0.82), 3), Wait(5), Pull("Top", 0.0, -60.0, 25), Wait(5), Pull("Ring", 30.0, 10.0, 25), Wait(20), Shot("10e_pulled"), Wait(5), Tap(Key::Backspace, Modifiers::NONE), Wait(20), Shot("10f_removed"), Wait(5), Tap(Key::Z, cmd), Wait(5), Tap(Key::Z, cmd), Wait(5), Tap(Key::Z, cmd), Wait(20), Shot("10g_undone"), Ready, Final, Wait(20),
            // two more people, another figure, a coloured wall, a painting of brass, and all of that in its light
            Click("Person"), Wait(3), Go(vec3(3.3, 3.9, 0.0), 30), Press, Wait(5), Click("Person"), Wait(3), Go(vec3(5.0, 3.2, 0.0), 30), Press, Wait(5), Click("Person 6"), Wait(5), Click("Dark grey"), Wait(20), Shot("10h_people"), Wait(5),
            Drag(vec3(5.56, 4.9, 3.0), vec3(5.56, 4.9, 3.0), 2), Wait(5), Click("Terracotta"), Wait(20), Shot("10i_wall"), Wait(5), Say("pulling a wall"), Pull("Wall", 60.0, 0.0, 30), Say(""), Wait(20), Shot("10m_pulled_wall"), Wait(5), Tap(Key::Z, cmd), Wait(20), Drag(vec3(3.0, 5.59, 3.4), vec3(3.0, 5.59, 3.4), 2), Wait(5), Click("Metal"), Wait(5), Click("Brass"), Wait(20), Shot("10j_metal"), Wait(5),
            Ready, Final, Click("Brush"), Wait(5), See(""), Wait(20), Tap(Key::F, Modifiers::NONE), Drag(vec3(3.2, 3.0, 0.0), vec3(3.2, 3.0, 0.0), 2), Wait(5), Tap(Key::B, Modifiers::NONE), Drag(vec3(3.6, 5.59, 2.6), vec3(4.6, 5.59, 2.6), 20), Wait(10), Final, Wait(20), See("render"), Wait(120), Shot("10k_look"), Wait(5), Say("turning with people and metal"), Orbit(8.0, 1.0, 45), Say(""), Wait(40), Shot("10l_look_turned"), Orbit(-8.0, -1.0, 45), Wait(60), Click("Edit"), Wait(90),
            Drag(vec3(1.875, 3.51, 3.30), vec3(1.875, 3.51, 3.30), 2), Wait(5), Click("Glass"), Wait(20), Shot("10n_glass"), Ready, Final, See("render"), Wait(120), Shot("10o_glass_look"), Wait(5), Drag(vec3(1.0, 0.6, 0.0), vec3(1.0, 0.6, 0.0), 2), Wait(5), Pull("Gloss", 40.0, 0.0, 20), Wait(40), Shot("10p_polished"), Wait(5), Say("turning with a polished floor"), Orbit(6.0, 0.0, 45), Say(""), Wait(40), Orbit(-6.0, 0.0, 45), Wait(60), Pull("Gloss", 90.0, 0.0, 20), Wait(40), Shot("10q_mirror"), Wait(2), Say("at rest"), Wait(60), Say(""), Wait(5), Tap(Key::Z, cmd), Wait(5), Tap(Key::Z, cmd), Wait(5), See(""), Wait(60), Tap(Key::Z, cmd), Wait(5),
            Quit,
        ];
        let part = std::env::var("LUXPAINT_TEST_BUILD").unwrap_or_default(); let mut steps = if part == "2" { vec![Wait(90), Shot("0_front"), Wait(5), Click("Menu"), Wait(20), Shot("0_menu"), Wait(5), Click("Help"), Wait(20), Shot("0_help"), Wait(5), Click("Close help"), Wait(5), Ready, Say("painting in the big room"), Drag(vec3(1.5, 3.0, 0.0), vec3(1.6, 3.1, 0.0), 40), Say(""), Final, Wait(60), Shot("1_pool"), Wait(5),
                Drag(vec3(1.4, 6.5, 2.6), vec3(4.6, 6.5, 2.6), 40), Final, Wait(60), Drag(vec3(5.7, 5.5, 1.2), vec3(5.72, 5.48, 1.25), 25), Final, Wait(60), Shot("2_more"), Wait(5), Click("Lights"), Wait(20), Shot("3_lights"), Wait(5), Click("Closer match"), Wait(20), Final, Wait(60), Shot("5_closer"), Wait(5), Click("Balanced"), Wait(20), Final, Wait(30), Click("Lights"), Wait(20),
                Shot("5a_closed"), Wait(5), See(""), Wait(90), Shot("6_lines"), Wait(5), Click("Blur"), Wait(20), Shot("6a_tip"), Say("blurring"), Drag(vec3(0.9, 1.6, 0.0), vec3(2.2, 2.6, 0.0), 50), Drag(vec3(2.2, 1.6, 0.0), vec3(0.9, 2.6, 0.0), 50), Say(""), Shot("7_blurred"), Wait(5), Final, See("render"), Wait(120), Shot("8_look"), Wait(5), Orbit(8.0, 3.0, 40), Wait(60), Shot("9_turned"), Wait(5), Tap(Key::N, cmd), Wait(20), Click("Don\u{2019}t Save"), Wait(90), Shot("9_new"), Wait(5), Quit] } else { steps };                                    // 1: only modelling and rules, 0: only what comes before
        if part == "3" { let undo = Modifiers::COMMAND; steps = vec![Ready, Drag(vec3(1.6, 2.0, 0.0), vec3(1.7, 2.1, 0.0), 40), Final, Wait(40), Drag(vec3(1.8, 6.5, 2.2), vec3(1.9, 6.5, 2.2), 40), Final, Wait(60), Shot("1_two"), Wait(5),
            Pull("Pool", 0.0, 0.0, 1), Wait(20), Shot("2_near"), Wait(5), Say("dragging a pool"), Pull("Pool", 260.0, 20.0, 60), Say(""), Wait(10), Final, Wait(60), Shot("3_dragged"), Wait(5), Say("pulling the edge"), Pull("Edge", 40.0, 0.0, 40), Say(""), Wait(10), Final, Wait(60), Shot("4_wider"), Wait(5),
            Say("dragging the other"), Pull("Pool 2", 200.0, 60.0, 60), Say(""), Wait(10), Final, Wait(60), Shot("5_other"), Wait(5), Pull("Lamp", 80.0, 0.0, 30), Wait(10), Final, Wait(60), Shot("5a_lamp"), Wait(5), See(""), Wait(60), Shot("6_lines"), Wait(5), Drag(vec3(1.2, 1.4, 0.0), vec3(1.3, 1.5, 0.0), 40), Final, Wait(60), Shot("7_new_stroke"), Wait(5), Pull("Pool 2", 0.0, 0.0, 1), Wait(20), Shot("7a_near"), Wait(5), Tap(Key::Backspace, Modifiers::NONE), Wait(10), Final, Wait(60), Shot("7b_removed"), Wait(5), Tap(Key::Z, undo), Wait(30), Shot("7c_back"), Wait(5),
            Tap(Key::Enter, Modifiers::NONE), Wait(5), Final, See("render"), Wait(100), Shot("8_anew"), Wait(5), Tap(Key::Z, undo), Wait(30), Shot("8a_back"), Wait(5), Tap(Key::Z, undo), Wait(5), Tap(Key::Z, undo), Wait(5), Tap(Key::Z, undo), Wait(5), Tap(Key::Z, undo), Wait(5), Tap(Key::Z, undo), Wait(20), See("colours"), Wait(100), Shot("9_undone"), Wait(5), Quit]; }
        if part == "7" { steps = vec![Ready, Drag(vec3(2.0, 6.5, 2.0), vec3(4.4, 6.5, 2.2), 30), Final,      // settings, and rules in the lights menu
            See(""), Wait(120), Click("Settings"), Wait(20), Shot("11_settings"), Wait(5), Click("Settings"), Wait(5), Click("Lights"), Wait(20), Click("Rules\u{2026}"), Wait(20), Shot("11b_rules"), Wait(5), Click("Museum angle, 30\u{b0}"), Wait(20),
            Final, Wait(20), Shot("11a_rules"), Wait(5), Click("Lights"), Wait(5), See("render"), Wait(120), Shot("12_look_built"), Wait(5), Quit]; }
        // a gradient on a wall, two views at once, the tools put down, and New
        if part == "8" { let wall = |z: f32| vec3(3.0, 6.5, z); steps = vec![Ready, Tap(Key::G, Modifiers::NONE), Drag(wall(3.6), wall(2.0), 40), Final, Wait(70), Shot("1_gradient"), Wait(5), See("colours"), Wait(60), Shot("2_both"), Wait(5), See("render"), Wait(60), Shot("3_colours"), Wait(5),
            Click("Edit"), Wait(30), Drag(wall(1.0), vec3(5.0, 6.5, 2.0), 40), Wait(60), Shot("4_put_down"), Wait(5), Hold(Key::D, true), Wait(60), Hold(Key::D, false), Wait(40), Shot("5_moved"), Wait(5), Go(wall(2.0), 5), Press, Press, Wait(150), Shot("6_double_click"), Wait(5),
            Click("Lights"), Wait(40), Shot("7_lights"), Wait(5), Tap(Key::N, cmd), Wait(20), Shot("8_question"), Wait(5), Click("Don\u{2019}t Save"), Wait(150), Shot("9_new"), Wait(5), Quit]; }
        // fills, removing lights at the lamp, at its light and after a click, and lights out of IES files (with LUXPAINT_IES=<folder>)
        if part == "9" { let floor = |x: f32, y: f32| vec3(x, y, 0.0); let none = Modifiers::NONE; steps = vec![Ready, Drag(floor(1.6, 1.8), floor(1.7, 1.9), 30), Final, Wait(40), Tap(Key::F, none), Drag(floor(4.8, 2.0), floor(4.8, 2.0), 2), Final, Wait(70), Shot("1_filled"), Wait(5), Tap(Key::Z, cmd), Wait(60),
            Pull("Lamp", 0.0, 0.0, 1), Wait(10), Shot("2_lamp"), Wait(5), Tap(Key::Backspace, none), Wait(40), Final, Wait(60), Shot("3_removed_at_lamp"), Wait(5), Tap(Key::Z, cmd), Wait(60), Go(vec3(1.7, 1.9, 0.0), 10), Wait(10), Tap(Key::Backspace, none), Wait(40), Final, Wait(60), Shot("4_removed_at_light"), Wait(5), Tap(Key::Z, cmd), Wait(60),
            Pull("Lamp", 0.0, 0.0, 1), Go(vec3(5.5, 6.5, 2.0), 10), Wait(10), Tap(Key::Backspace, none), Wait(40), Final, Wait(60), Shot("5_removed_after_click"), Wait(5), Tap(Key::N, cmd), Wait(40), Click("Don\u{2019}t Save"), Wait(80), Tap(Key::B, none), Wait(20),
            // a circle on the wall in three strokes stays one light, and the search can be watched
            Go(vec3(1.5, 6.5, 2.3), 5), Wait(20), Shot("5a_dots"), Wait(5), Drag(vec3(1.4, 6.5, 2.3), vec3(1.6, 6.5, 2.4), 20), Wait(14), Shot("5b_searching"), Final, Wait(50), Drag(vec3(1.3, 6.5, 2.5), vec3(1.5, 6.5, 2.7), 20), Final, Wait(50), Drag(vec3(1.7, 6.5, 2.6), vec3(1.7, 6.5, 2.3), 20), Final, Wait(70), Shot("5c_one_light"), Wait(5)];
            if std::env::var_os("LUXPAINT_IES").is_some() { steps.extend([Tap(Key::F, none), Drag(vec3(3.0, 6.5, 3.4), vec3(3.0, 6.5, 3.4), 2), Final, Wait(60), Click("Lights"), Wait(40), Shot("6_generic"), Wait(5), Click("Own lights"), Wait(20), Final, Wait(80), Shot("7_real"), Wait(5), Click("Lights"), Wait(40), Go(vec3(1.7, 1.9, 0.0), 10), Wait(20), Shot("8_name"), Wait(5), Click("Settings"), Wait(30), Shot("9_settings"), Wait(5)]); }
            steps.push(Quit); }
        // painting brighter, the panel of a light, picking a kind of light, the three views
        if part == "10" { let floor = |x: f32, y: f32| vec3(x, y, 0.0); let wall = |x: f32, z: f32| vec3(x, 6.5, z); let none = Modifiers::NONE; steps = vec![Ready, Drag(wall(2.0, 2.4), wall(2.2, 2.5), 25), Final, Wait(50), Shot("1_spot"), Wait(5), Drag(wall(2.1, 2.4), wall(2.2, 2.5), 25), Drag(wall(2.1, 2.4), wall(2.2, 2.5), 25), Final, Wait(70), Shot("2_brighter"), Wait(5),
            Pull("Lamp", 0.0, 0.0, 1), Wait(40), Shot("3_panel"), Wait(5), Click("2700 K"), Final, Wait(50), Shot("4_warm"), Wait(5), Click("On"), Final, Wait(50), Shot("5_off"), Wait(5), Click("On"), Final, Wait(30), Tap(Key::Backspace, none), Final, Wait(30), Shot("5a_gone"), Wait(5), Tap(Key::F, none), Drag(floor(5.2, 2.8), floor(5.2, 2.8), 2), Final, Wait(70),
            Pull("Pool", 0.0, 0.0, 1), Wait(40), Shot("6_grid"), Wait(5), Click("Fewer lamps"), Final, Wait(50), Shot("7_fewer"), Wait(5), Click("Luminaire 2"), Final, Wait(50), Shot("7a_luminaire"), Wait(5), Tap(Key::Escape, none), Click("Lights"), Wait(40), Shot("8_menu"), Wait(5), Click("Lights"), Wait(30), Pull("Pool", 0.0, 0.0, 1), Wait(40), Click("To pendant"), Final, Wait(70), Shot("9_pendants"), Wait(5), Tap(Key::Escape, none), Wait(20),
            See("colours"), Wait(10), Go(floor(3.0, 1.0), 5), Wait(60), Shot("11_analysis"), Wait(5), Click("Display"), Wait(20), Shot("11a_display"), Wait(5), Click("Isolines"), Click("Numbers"), Click("Grid"), Go(floor(3.0, 1.0), 5), Wait(60), Shot("12_all"), Wait(5), Click("Debug view"), Go(floor(3.0, 1.0), 5), Wait(60), Shot("13_debug"), Wait(5), See(""), Go(floor(3.0, 1.0), 5), Wait(60), Shot("14_drawing"), Wait(5), Quit]; }
        // a luminaire and back and then the ring, the dimmer, a lamp taken while Solve is still at it, each entry of the lights menu, Display in each view
        if part == "13" { let none = Modifiers::NONE; steps = vec![Ready, Wait(50), Shot("0_empty"), Wait(5), See(""), Wait(60), Shot("1_drawing"), Wait(5), Click("Display"), Wait(20), Click("Grid"), Click("Numbers"), Click("Display"), Wait(20), See("render"), Click("Display"), Wait(20), Tap(Key::Escape, none), Tap(Key::F, none), Click("Fill"),
            Tap(Key::B, none), Drag(vec3(2.6, 6.5, 2.0), vec3(3.8, 6.5, 2.0), 20), Final, Wait(50), Shot("2_grid_numbers"), Wait(5), See(""), Wait(60), Shot("3_grid_drawing"), Wait(5), Click("Fill"), Go(vec3(6.5, 3.0, 2.0), 5), Drag(vec3(6.5, 3.0, 2.0), vec3(6.5, 3.05, 2.0), 3), Final, Wait(50), See("render"), Wait(60), Shot("4_side_wall"), Wait(5), Quit]; }
        // colours and the room before and after the first stroke, a grid under the bars, one undo for finding anew, the lights menu, the empty hand
        // daylight: a window on the left wall, its slider, lamps for what is missing, a stroke that daylight outshines, undo, export
        if part == "19" { let none = Modifiers::NONE; steps = vec![Ready, Wait(30), Click("Edit"), Wait(40), Shot("0_shapes"), Bring("Window", vec3(0.0, 3.6, 1.7), PointerButton::Primary, 40), Wait(20), Shot("1_hung"), Wait(90), Ready, Final, Wait(100), Shot("2_day"), Wait(5),
            Say("pulling the daylight"), Pull("Daylight", 25.0, 0.0, 60), Wait(20), Say(""), Final, Wait(100), Shot("3_brighter"), Pull("Daylight", -40.0, 0.0, 30), Wait(20), Final, Wait(60), Click("Brush"), Wait(30), Drag(vec3(5.0, 1.6, 0.0), vec3(5.1, 1.7, 0.0), 25), Wait(5), Final, Wait(120), Shot("4_lamp"), Wait(5),
            Tap(Key::V, none), Wait(80), Shot("5_analysis"), Tap(Key::V, none), Pull("Strength", -90.0, 0.0, 10), Wait(20), Drag(vec3(1.0, 3.6, 0.0), vec3(1.1, 3.6, 0.0), 8), Wait(5), Final, Wait(60), Shot("6_enough"), Wait(5),
            Tap(Key::Z, Modifiers::COMMAND), Wait(10), Tap(Key::Z, Modifiers::COMMAND), Wait(10), Final, Wait(80), Shot("7_undone"), Click("Display"), Wait(20), Click("Settings"), Wait(40), Shot("8_settings"), Pull("White balance", 45.0, 0.0, 20), Wait(40), Shot("9_white"), Click("Display"), Wait(40), Shot("10_display"),
            Click("Menu"), Wait(20), Shot("11_menu"), Click("Export"), Wait(20), Click("glTF\u{2026}"), Wait(180), Quit]; }
        // open panels close with a press beside them, also while the engine is busy; the calm drawing while something is moved; colours; settings
        // one dab on the ball in a new room: the whole room has to get its bounced light
        if part == "24" { steps = vec![Ready, Drag(vec3(3.1, 2.75, 0.8), vec3(3.2, 2.75, 0.85), 15), Wait(10), Shot("0_painted"), Final, Wait(20), Shot("1_final"), Wait(120), Shot("2_later"), Wait(5), Drag(vec3(3.0, 2.75, 0.8), vec3(3.3, 2.75, 0.85), 60), Drag(vec3(3.0, 2.75, 0.8), vec3(3.3, 2.75, 0.85), 60), Final, Wait(120), Shot("2b_stronger"), Tap(Key::V, Modifiers::NONE), Wait(60), Shot("3_analysis"), Wait(5), Quit]; }
        // switching a light and changing its colour: a short fade, a picture every few frames
        if part == "35" { steps = vec![Ready, Wait(90), Pull("Lamp", 0.0, 0.0, 1), Wait(60), Shot("lumens"), Wait(5), Quit]; }      // with an older painting as the first word: its lamps say their lumens too
        if part == "25" { steps = vec![Ready, Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Final, Wait(90), Pull("Lamp", 0.0, 0.0, 1), Wait(60), Shot("0"), Wait(20), Click("On"), Shot("1"), Wait(2), Shot("2"), Wait(3), Shot("3"), Wait(4), Shot("4"), Wait(8), Shot("5"), Wait(60), Shot("6"), Wait(20), Click("On"), Shot("7"), Wait(3), Shot("8"), Wait(6), Shot("9"), Wait(60), Click("2700 K"), Wait(1), Shot("a"), Wait(4), Shot("b"), Wait(60), Shot("c"), Wait(5), Quit]; }
        // what one sees while light is worked out: after strokes, and while a light is moved
        if part == "26" { steps = vec![Ready, Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Wait(1), Shot("0a"), Wait(6), Shot("0b"), Wait(10), Shot("0c"), Wait(20), Shot("0d"), Final, Wait(80), Shot("0e"), Wait(5),
            Drag(vec3(1.4, 2.0, 0.0), vec3(5.2, 1.6, 0.0), 50), Wait(1), Shot("1a"), Wait(6), Shot("1b"), Wait(10), Shot("1c"), Wait(20), Shot("1d"), Wait(20), Shot("1e"), Final, Wait(80), Shot("1f"), Wait(5),
            Tow("Pool", 120.0, 0.0, 30), Shot("2a"), LetGo, Wait(1), Shot("2b"), Wait(8), Shot("2c"), Final, Wait(60), Shot("2d"), Wait(5), Quit]; }
        // one light changed to other kinds from its panel, and a pendant dragged to another place and up
        if part == "27" { steps = vec![Ready, Drag(vec3(1.4, 2.8, 0.0), vec3(1.5, 2.8, 0.0), 25), Final, Wait(80), Pull("Pool", 0.0, 0.0, 1), Wait(50), Shot("0_panel"), Wait(5), Click("To pendant"), Final, Wait(80), Shot("1_pendant"), Wait(5), Click("To line"), Final, Wait(80), Shot("2_line"), Wait(5), Click("To uplight"), Final, Wait(40), Shot("3_uplight"), Wait(5), Click("To pendant"), Final, Wait(60), Tap(Key::Escape, Modifiers::NONE), Wait(20),
            Tow("Lamp", 260.0, 20.0, 40), Shot("4_dragging"), LetGo, Final, Wait(80), Shot("5_dragged"), Wait(5), Tap(Key::Z, Modifiers::COMMAND), Wait(60), Shot("6_undone"), Wait(5), Click("Lights"), Wait(40), Shot("7_all"), Wait(5), Quit]; }
        // everything set differently, saved, a new painting, opened again: 2 has to look like 0
        if part == "28" { let (none, cmd) = (Modifiers::NONE, Modifiers::COMMAND); steps = vec![Ready, Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Final, Wait(60), Drag(vec3(5.2, 2.6, 0.0), vec3(5.3, 2.6, 0.0), 25), Final, Wait(80), Pull("Lamp", 0.0, 0.0, 1), Wait(40), Click("2700 K"), Wait(60), Click("On"), Wait(60), Tap(Key::Escape, none), Wait(20), Click("Lights"), Wait(40), Click("Rules\u{2026}"), Wait(30), Click("Museum angle, 30\u{b0}"), Wait(20), Final, Wait(80), Tap(Key::Escape, none), Wait(20),
            Tap(Key::V, none), Tap(Key::N, none), Tap(Key::C, none), Orbit(8.0, 4.0, 20), Wait(60), Click("Gradient"), Pull("Strength", 40.0, 0.0, 10), Wait(40), Shot("0_before"), Wait(5), Tap(Key::S, cmd), Wait(30), Tap(Key::N, cmd), Wait(90), Shot("1_new"), Wait(5), Tap(Key::O, cmd), Wait(90), Shot("2_opened"), Wait(5), Tap(Key::V, none), Wait(60), Shot("3_render"), Wait(5), Click("Lights"), Wait(40), Shot("4_list"), Wait(5), Quit]; }
        // one light dimmed: the lux stand where it lands; the menu for all lights; lights moved where they overlap, on Render and again after more strokes
        if part == "23" { let none = Modifiers::NONE; steps = vec![Ready, Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Final, Wait(60), Drag(vec3(5.2, 2.6, 0.0), vec3(5.3, 2.6, 0.0), 25), Final, Wait(60), Drag(vec3(1.4, 2.6, 0.0), vec3(1.5, 2.6, 0.0), 25), Final, Wait(90), Pull("Lamp", 0.0, 0.0, 1), Wait(40), Shot("0_panel"), Wait(5), Tow("Dimmer", -30.0, 0.0, 20), Wait(10), Shot("1_dimming"), LetGo, Wait(60), Tap(Key::Escape, none), Wait(20),
            Orbit(7.0, 3.0, 40), Wait(40), Tow("Pool", 120.0, 0.0, 40), Wait(40), Shot("2_dragging"), LetGo, Final, Wait(60), Tow("Pool", -200.0, -20.0, 40), Wait(40), Shot("3_again"), LetGo, Wait(4), Shot("3a_back"), Final, Wait(60), Shot("4_moved"), Wait(5), Tow("Lamp", 90.0, 20.0, 40), Wait(40), Shot("5_lamp"), LetGo, Final, Wait(60), Hold(Key::Tab, true), Wait(60), Shot("6_painted"), Hold(Key::Tab, false), Wait(40), Click("Lights"), Wait(40), Shot("7_all"), Wait(5), Tap(Key::Escape, none), Tap(Key::V, none), Wait(60), Shot("8_analysis"), Wait(5), Quit]; }
        // a 3D file put into the room (LUXPAINT_MODEL): placed, lit, turned round, made larger, tipped over; the frames while it is carried and while the view turns
        if part == "29" { let none = Modifiers::NONE; steps = vec![Ready, Click("Edit"), Wait(40), Shot("0_plus"), Wait(5), Click("3D file"), Wait(40), Shot("1_loaded"), if std::env::var_os("LUXPAINT_HEAVY").is_some() { Click("Load Anyway") } else { Wait(1) }, Wait(10), Say("carrying"), Go(vec3(1.6, 2.4, 0.0), 40), Say(""), Press, Wait(20), Shot("2_placed"), Ready, Say("ready"), Say(""), Tap(Key::B, none), Drag(vec3(1.5, 2.3, 0.0), vec3(1.7, 2.5, 0.0), 30), Final, Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Final, Wait(80), Shot("3_lit"), Wait(5),
            Say("turning"), Orbit(6.0, 3.0, 60), Say(""), Wait(60), Shot("4_turned"), Wait(5), Hold(Key::Tab, true), Wait(40), Say("turning the drawing"), Orbit(2.0, 0.0, 60), Say(""), Shot("5_drawing"), Hold(Key::Tab, false), Say("painting on it"), Drag(vec3(1.5, 2.4, 0.6), vec3(1.7, 2.4, 0.9), 60), Say(""), Final, Wait(60), Shot("6_painted"), Wait(5), Quit]; }
        // the first view, from above: painting the floor, the ball and a far wall in it, turning away and back
        // the settings of 30 December 2026: yellow marks, lines of light, curves, plan and side view
        if part == "32" { let none = Modifiers::NONE; steps = vec![Ready, Drag(vec3(3.35, 2.75, 2.1), vec3(3.9, 2.72, 1.95), 24), Final, Wait(60), Drag(vec3(1.4, 6.5, 2.4), vec3(5.0, 6.5, 2.4), 40), Final, Wait(80), Shot("0_usual"), Wait(5), Tap(Key::V, none), Wait(60), Shot("0a_usual_lux"), Wait(5), Tap(Key::V, none), Wait(40), Click("Settings"), Wait(40), Shot("1_settings"), Wait(5), Click("Rich colours"), Wait(30), Shot("1_soft"), Wait(5), Click("Rich colours"), Click("Yellow markup"), Pull("Cone length", 60.0, 0.0, 10), Pull("Cone lines", 60.0, 0.0, 10), Pull("Cone opacity", -20.0, 0.0, 10), Wait(30), Shot("2_yellow"), Wait(5),
            Click("Orthogonal view"), Wait(5), Shot("2a_glide"), Wait(5), Shot("2b_glide"), Wait(30), Tap(Key::Escape, none), Wait(40), Shot("3_flat"), Wait(5), Drag(vec3(5.0, 1.2, 0.0), vec3(5.2, 1.4, 0.0), 24), Final, Wait(60), Shot("4_flat_painted"), Wait(5), Orbit(0.0, 9.0, 60), Wait(120), Shot("5_plan"), Wait(5), Drag(vec3(1.2, 1.2, 0.0), vec3(1.2, 4.4, 0.0), 40), Final, Wait(80), Shot("6_plan_painted"), Wait(5),
            Tap(Key::V, none), Wait(80), Shot("7_plan_lux"), Wait(5), Tap(Key::V, none), Click("Menu"), Wait(20), Click("Export"), Wait(20), Toward("Send to AI", 10), Wait(20), Shot("8_export"), Wait(5), Click("About"), Wait(30), Shot("9_about"), Wait(5), Tap(Key::Escape, none), Wait(40), Click("Settings"), Wait(30), Click("Reset settings"), Wait(10), Tap(Key::Escape, none), Tap(Key::Home, none), Wait(60), Click("Fill"), Go(vec3(5.2, 1.2, 0.0), 4), Press, Final, Wait(100), Shot("9a_grid"), Wait(5), Quit]; }
        // what a version for handing out only hints at: the grey IES folder in the settings, which must not open anything
        if part == "34" { steps = vec![Ready, Click("Settings"), Wait(30), Toward("IES folder", 10), Wait(30), Shot("0_folder"), Wait(5), Click("IES folder"), Wait(30), Shot("1_clicked"), Wait(5), Quit]; }
        if part == "31" { steps = vec![Ready, Wait(20), Shot("0_start"), Wait(5), Drag(vec3(1.6, 3.0, 0.0), vec3(1.8, 3.1, 0.0), 30), Final, Wait(80), Shot("1_floor"), Wait(5), Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Final, Wait(80), Shot("2_wall"), Wait(5), Go(vec3(0.0, 5.0, 2.0), 20), Down, Go(vec3(0.0, 2.0, 2.0), 40), Shot("2_painting"), LetGo, Final, Wait(60), Click("Fill"), Wait(30), Go(vec3(2.0, 1.0, 0.0), 10), Wait(20), Shot("2_fill"), Wait(5), Click("Brush"), Orbit(1.0, -1.0, 40), Wait(30), Tap(Key::Home, Modifiers::NONE), Wait(80), Click("Analysis"), Wait(60), Shot("3_back"), Wait(5), Click("Analysis"), Wait(60), Tap(Key::E, Modifiers::COMMAND), Wait(30), Click("Edit"), Wait(60), Shot("4_edit"), Wait(5), Click("Brush"), Hold(Key::W, true), Wait(70), Hold(Key::W, false), Wait(60), Shot("5_close"), Tap(Key::Home, Modifiers::NONE), Wait(150), Wait(5), Quit]; }
        // too many triangles: refused
        if part == "30" { steps = vec![Ready, Click("Edit"), Wait(40), Click("3D file"), Wait(40), Shot("0_answer"), Wait(5), Quit]; }
        // the bars, the button that turns the brush round, lux beside the brush
        if part == "22" { steps = vec![Ready, Wait(30), Shot("1_empty"), Wait(5), Drag(vec3(1.4, 6.5, 2.4), vec3(4.8, 6.5, 2.4), 40), Final, Wait(60), Tow("Strength", 0.0, 0.0, 1), LetGo, Drag(vec3(5.2, 2.6, 0.0), vec3(5.3, 2.6, 0.0), 25), Final, Wait(90), Shot("2_lit"), Wait(5),
            Click("Brush"), Tap(Key::B, Modifiers::NONE), Go(vec3(2.6, 6.5, 1.2), 5), Down, Go(vec3(3.4, 6.5, 1.2), 30), Shot("2a_painting"), Go(vec3(3.5, 6.5, 1.2), 8), LetGo, Final, Wait(40), Click("Turn round"), Wait(30), Shot("3_round"), Wait(5), Click("Turn round"), Wait(10), Tap(Key::F, Modifiers::NONE), Wait(30), Shot("4_fill"), Wait(5), Click("Edit"), Wait(40), Shot("5_edit"), Wait(5), Click("Undo"), Wait(60), Shot("6_undone"), Wait(5), Click("Lights"), Wait(40), Shot("7_lights"), Wait(5), Click("Lights"), Wait(40), Click("Display"), Wait(30), Shot("8_display"), Wait(5), Click("Menu"), Wait(20), Shot("9_menu"), Wait(5), Tap(Key::Escape, Modifiers::NONE), Tap(Key::B, Modifiers::NONE), Tap(Key::Num3, Modifiers::NONE), Wait(30), Shot("10_erase"), Wait(5), Click("Turn round"), Tap(Key::V, Modifiers::NONE), Go(vec3(2.0, 3.0, 0.0), 5), Wait(60), Shot("11_analysis"), Wait(5), Go(vec3(3.0, 3.0, 0.0), 5), Click("Edit"), Wait(20), Drag(vec3(3.25, 3.0, 0.9), vec3(3.25, 3.0, 0.9), 2), Wait(60), Shot("12_material"), Wait(5), Tap(Key::B, Modifiers::NONE), Tap(Key::V, Modifiers::NONE), Tap(Key::Plus, Modifiers::COMMAND), Tap(Key::Plus, Modifiers::COMMAND), Tap(Key::Plus, Modifiers::COMMAND), Wait(40), Shot("13_larger"), Wait(5), Tap(Key::Minus, Modifiers::COMMAND), Tap(Key::Minus, Modifiers::COMMAND), Tap(Key::Minus, Modifiers::COMMAND), Tap(Key::Minus, Modifiers::COMMAND), Wait(40), Shot("14_smaller"), Wait(5), Tap(Key::Plus, Modifiers::COMMAND), Tap(Key::F1, Modifiers::NONE), Wait(30), Shot("15_help"), Orbit(0.0, -34.0, 9), Wait(60), Shot("16_keys"), Wait(5), Quit]; }
        if part == "21" { steps = vec![Ready, Drag(vec3(1.6, 6.5, 2.4), vec3(1.8, 6.5, 2.4), 25), Final, Wait(60), Pull("Lamp", 0.0, 0.0, 1), Wait(40), Shot("1_panel"), Wait(5), Click("Remove light"), Final, Wait(60), Shot("2_gone"), Wait(5), Tap(Key::Z, cmd), Wait(60), Shot("3_back"), Wait(5),
            Click("Edit"), Wait(30), Drag(vec3(3.2, 2.7, 0.9), vec3(3.2, 2.7, 0.9), 2), Wait(40), Shot("4_ball"), Wait(5), Quit]; }      // Remove in the panel of a light
        if part == "20" { let none = Modifiers::NONE; let lamp = || [Pull("Lamp", 0.0, 0.0, 1), Wait(40)]; steps = vec![Ready, Drag(vec3(1.6, 6.5, 2.4), vec3(1.8, 6.5, 2.4), 25), Final, Wait(60)];
            steps.extend(lamp()); steps.extend([Shot("1_panel"), Click("2700 K"), Go(vec3(5.0, 1.5, 0.0), 1), Press, Wait(20), Shot("2_shut"), Final, Wait(40)]); steps.extend(lamp()); steps.extend(lamp()); steps.push(Shot("3_shut"));
            steps.extend(lamp()); steps.extend([Click("Settings"), Wait(40), Go(vec3(2.0, 2.0, 0.0), 5), Shot("4_settings"), Click("Blur"), Wait(20), Shot("5_shut"), Tap(Key::B, none), Click("Lights"), Wait(40), Shot("6_lights"), Drag(vec3(5.0, 1.5, 0.0), vec3(5.1, 1.5, 0.0), 25), Wait(5), Shot("7_shut"), Final, Wait(80), Shot("8_two"),
                Click("Display"), Wait(20), Click("Blur"), Wait(20), Shot("9_shut"), Tap(Key::B, none), Tow("Pool", 90.0, -10.0, 40), Wait(30), Shot("10_dragging"), LetGo, Final, Wait(80), Shot("11_dragged"), Click("Edit"), Wait(30), Click("Lights"), Wait(40), Shot("11a_alone"), Tap(Key::Escape, none), Wait(20), Drag(vec3(3.25, 2.7, 0.6), vec3(4.4, 2.7, 0.6), 40), Wait(40), Shot("12_moving"), Ready, Final, Wait(100), Shot("13_moved"),
                Click("Settings"), Wait(30), Tow("White balance", 25.0, 0.0, 20), LetGo, Go(vec3(2.0, 2.0, 0.0), 1), Wait(40), Shot("14_white"), Tap(Key::Escape, none), Wait(5), Quit]); }
        if part == "18" { let none = Modifiers::NONE; steps = vec![Ready, Wait(30), Shot("0_start"), Wait(5), Drag(vec3(2.0, 6.5, 2.4), vec3(2.2, 6.5, 2.4), 25), Wait(8), Shot("1_ring"), Final, Wait(80), Tap(Key::V, none), Wait(60), Shot("2_analysis"), Wait(5), Click("Menu"), Wait(20), Click("Export"), Wait(20), Shot("2a_export"), Wait(5), Click("JPG\u{2026}"), Wait(120), Shot("2b_back"), Wait(5), Click("Menu"), Wait(20), Click("Export"), Wait(20), Click("glTF\u{2026}"), Wait(180), Tap(Key::V, none), Click("Edit"), Wait(40), Shot("3_edit"), Wait(5), Click("Settings"), Wait(40), Shot("4_settings"), Wait(5),
            Click("Tooltips"), Click("Brush preview"), Drag(vec3(3.0, 5.0, 0.0), vec3(3.1, 5.0, 0.0), 1), Wait(30), Shot("5_switched"), Wait(5), Click("Settings"), Wait(20), Click("Reset settings"), Wait(30), Shot("6_reset"), Wait(5), Tap(Key::Escape, none), Tap(Key::B, none),
            Click("Menu"), Wait(20), Click("Examples"), Wait(20), Click("Scene 5"), Wait(20), Click("Don\u{2019}t Save"), Wait(20), Tap(Key::Escape, none), Ready, Wait(60), Shot("7_shop"), Wait(5), Drag(vec3(1.7, 3.8, 2.0), vec3(4.6, 3.8, 2.0), 40), Final, Wait(90), Shot("8_shop_lit"), Wait(5), Drag(vec3(5.6, 3.0, 0.0), vec3(5.7, 3.0, 0.0), 25), Final, Wait(90), Shot("9_shop_floor"), Wait(5), Quit]; }
        if part == "37" { steps = vec![Ready, Wait(20), Drag(vec3(5.65, 5.6, 1.2), vec3(5.7, 5.6, 1.3), 30), Final, Wait(60), Click("Pool"), Wait(60), Shot("0_person"), Wait(5), Click("Pool"), Wait(30), Pull("Edge", 40.0, 0.0, 30), Final, Wait(60), Shot("1_wider"), Wait(5), Quit]; }      // the outline of a light on a person
        if part == "36" { steps = vec![Wait(40), Shot("0_welcome"), Wait(5), Click("Show on startup"), Wait(10), Shot("1a_unticked"), Drag(vec3(2.0, 6.5, 3.6), vec3(2.6, 6.5, 3.6), 20), Wait(20), Shot("2_start"), Ready, Drag(vec3(2.0, 6.5, 2.4), vec3(4.4, 6.5, 2.4), 30), Final, Wait(80), Shot("3_wall"), Wait(5), Quit]; }      // the welcome, needs LUXPAINT_GREET
        if part == "17" { steps = vec![Wait(15), Shot("0_start"), Ready, Wait(20), Shot("2_room"), Wait(5), Click("Menu"), Wait(20), Shot("3_menu"), Wait(5), Click("About"), Wait(30), Shot("4_about"), Wait(5), Tap(Key::Escape, Modifiers::NONE), Wait(60), Shot("5_closed"), Wait(5), Quit]; }
        if part == "16" { let none = Modifiers::NONE; let wall = |x: f32, z: f32| vec3(x, 6.5, z); steps = vec![Ready, Go(wall(2.2, 2.4), 5), Wait(50), Shot("0_brush"), Wait(5), Drag(wall(2.0, 2.4), wall(2.2, 2.5), 25), Final, Wait(60), Shot("1_stroke"), Wait(5),
            Click("Edit"), Wait(40), Shot("2_hand"), Wait(5), Pull("Pool", 90.0, 10.0, 30), Final, Wait(50), Shot("3_light_by_hand"), Wait(5), Shot("4_shapes"), Wait(5), Click("Box"), Wait(3), Go(vec3(1.4, 3.0, 0.0), 30), Press, Ready, Final, Wait(50), Shot("5_placed"), Wait(5),
            Click("Analysis"), Wait(70), Shot("6_analysis"), Wait(5), Click("Display"), Wait(30), Shot("7_display"), Wait(5), Click("Isolines"), Click("Display"), Click("Analysis"), Wait(60), Shot("8_render"), Wait(5), Click("Analysis"), Wait(60), Shot("9_no_curves"), Wait(5),
            Click("Brush"), Click("Lights"), Wait(50), Shot("10_lights"), Wait(5), Click("Lights"), Wait(30), Hold(Key::Tab, true), Wait(60), Shot("12_painted"), Hold(Key::Tab, false), Wait(5), Tap(Key::Num2, none),
            Click("Menu"), Wait(20), Click("Examples"), Wait(20), Click("Scene 4"), Wait(20), Click("Don\u{2019}t Save"), Wait(60), Tap(Key::Escape, none), Ready, Wait(40), Shot("13_museum_fresh"), Wait(5), Quit]; }
        if part == "15" { let none = Modifiers::NONE; steps = vec![Ready, Click("Menu"), Wait(20), Click("Examples"), Wait(20), Click("Scene 1"), Wait(30), Tap(Key::Escape, none), Ready, Wait(30), Shot("0_colours"), Wait(5), Drag(vec3(2.6, 5.59, 4.2), vec3(2.8, 5.59, 4.3), 25), Final, Wait(60), Shot("1_first_stroke"), Wait(5), Click("Edit"), Wait(20), See(""), Wait(60), Shot("2_build_drawing"), Wait(5),
            Tap(Key::N, cmd), Wait(20), Click("Don\u{2019}t Save"), Wait(30), Ready, Drag(vec3(1.6, 6.5, 2.2), vec3(1.8, 6.5, 2.3), 25), Final, Wait(60), Shot("3_room_stays"), Wait(5), Tap(Key::Z, cmd), Wait(20), Tap(Key::F, none), Drag(vec3(4.8, 2.0, 0.0), vec3(4.8, 2.0, 0.0), 2), Final, Wait(60), Pull("Pool", 0.0, 0.0, 1), Wait(20), Shot("4_grid"), Wait(5), Tap(Key::Escape, none), Tap(Key::Num0, cmd), Wait(150), Shot("5_whole"), Wait(5),
            Tap(Key::Enter, none), Wait(5), Final, Wait(40), Shot("6_anew"), Wait(5), Tap(Key::Z, cmd), Wait(40), Shot("7_undone"), Wait(5), Click("Lights"), Wait(40), Shot("8_menu"), Wait(5), Shot("9_more"), Wait(5), Click("Lights"), Wait(30), Click("Edit"), Wait(40), Shot("10_hand"), Wait(5), Tap(Key::H, none), Wait(5), Tap(Key::B, none), Pull("Pool", 30.0, 0.0, 15), Final, Wait(40), Shot("11_held"), Wait(5), Click("Settings"), Wait(30), Shot("12_settings"), Wait(5), Quit]; }
        if part == "14" { steps = vec![Ready, Wait(30), Click("Menu"), Wait(20), Click("Examples"), Wait(20)];
            for (k, (name, shot)) in crate::SCENES.into_iter().zip(["1_cornell", "2_stele", "3_gallery", "4_museum", "5_shop", "6_corridor", "7_hall"]).enumerate() { steps.extend([Click(name), Wait(30), Ready, Wait(20), Shot(shot), Wait(5)]); if k == 0 { steps.extend([Tap(Key::Escape, Modifiers::NONE), Wait(20), Shot("0_plain"), Wait(5), Click("Menu"), Wait(20), Click("Examples"), Wait(20)]); } }
            steps.push(Quit); }
        // the fullest example: does it turn and take paint as smoothly as the others?
        if part == "33" { steps = vec![Ready, Click("Menu"), Wait(20), Click("Examples"), Wait(20), Click("Scene 4"), Wait(30), Tap(Key::Escape, Modifiers::NONE), Ready, Go(vec3(3.0, 13.9, 3.4), 10), Wait(60), Shot("0_dark"), Wait(5), Say("museum, painting"), Drag(vec3(3.0, 13.9, 3.4), vec3(5.0, 13.9, 3.4), 120), Say(""), Final, Wait(60), Shot("1_lit"), Wait(20),
            Say("museum, turning"), Orbit(3.0, 1.0, 150), Say(""), Wait(60), Shot("2_turned"), Wait(5), Quit]; }
        if part == "11" { let wall = |x: f32, z: f32| vec3(x, 6.5, z); steps = vec![Ready, See(""), Go(wall(3.0, 2.6), 5), Wait(50), Shot("0_drawing"), Wait(5), Drag(wall(2.0, 2.4), wall(2.2, 2.5), 25), Final, Wait(30), See("render"), Wait(50), Pull("Lamp", 0.0, 0.0, 1), Wait(20), Click("Luminaire 2"), Final, Wait(30), Shot("1_ies"), Wait(5), Click("Generic light"), Final, Wait(40), Shot("2_generic"), Wait(5),
            Pull("Edge", 40.0, 0.0, 20), Final, Wait(40), Shot("3_wider"), Wait(5), Pull("Lamp", 0.0, 0.0, 1), Wait(20), Say("dimmer"), Pull("Dimmer", 60.0, 0.0, 30), Say(""), Final, Wait(30), Shot("4_dimmer"), Wait(5), Tap(Key::Escape, Modifiers::NONE),
            Drag(wall(5.0, 2.4), wall(5.0, 2.5), 25), Until("Lamp 2"), Pull("Lamp 2", -40.0, 20.0, 15), Final, Wait(40), Shot("5_taken"), Wait(5),
            Click("Lights"), Wait(40), Click("Fewer lights"), Wait(20), Final, Wait(40), Shot("7_fewer"), Wait(5), Click("Balanced"), Wait(20), Final, Click("Lights"), Wait(70), Shot("8_closed"), Wait(5),
            Click("Display"), Wait(30), Shot("9_display"), Wait(5), Click("Grid"), Click("Numbers"), Click("Outlines"), Wait(50), Shot("10_render"), Wait(5), See(""), Wait(60), Shot("11_drawing"), Wait(5), See("colours"), Click("Isolines"), Wait(60), Shot("12_analysis"), Wait(5), Quit]; }
        // generic wallwashers as one strip: a filled wall, pulled shorter, a gradient, a long stroke; command-drag for the brush; what is only planned
        if part == "12" { let wall = |x: f32, z: f32| vec3(x, 6.5, z); steps = vec![Ready, Say("command-drag"), Adjust(vec3(2.0, 1.5, 0.0), 150.0, -60.0, 30), Say(""), Wait(20), Shot("0_larger"), Wait(5), LetGo, Wait(5), Adjust(wall(3.0, 2.6), -170.0, 90.0, 30), Wait(20), Shot("1_smaller"), Wait(5), LetGo, Wait(5),
            Tap(Key::F, Modifiers::NONE), Drag(wall(5.0, 3.4), wall(5.0, 3.4), 2), Final, Wait(60), Shot("2_wall"), Wait(5), Point("Rule"), Wait(30), Shot("2a_rule"), Wait(5), Click("Rule"), Wait(40), Shot("2b_rules"), Wait(5), Tap(Key::Escape, Modifiers::NONE), Wait(10), Tap(Key::Escape, Modifiers::NONE), Wait(40), Orbit(7.0, 3.0, 40), Wait(40), Pull("Pool", 0.0, 0.0, 1), Wait(10), Tap(Key::Escape, Modifiers::NONE), Wait(5), Go(wall(3.2, 2.0), 10), Wait(20), Shot("3_near"), Wait(5), Pull("Edge", -110.0, 0.0, 40), Final, Wait(50), Shot("4_shorter"), Wait(5), See("colours"), Wait(60), Shot("5_analysis"), Wait(5), See("render"),
            Tap(Key::N, cmd), Wait(20), Click("Don\u{2019}t Save"), Wait(30), Tap(Key::G, Modifiers::NONE), Drag(wall(3.0, 3.9), wall(3.0, 1.0), 30), Final, Wait(60), Shot("6_gradient"), Wait(5), Tap(Key::Z, cmd), Wait(20), Tap(Key::B, Modifiers::NONE), Drag(wall(1.2, 2.2), wall(5.2, 2.2), 60), Final, Wait(60), Shot("7_band"), Wait(5), Click("Lights"), Wait(50), Go(vec3(3.2, 3.2, 0.0), 5), Shot("8_menu"), Wait(5), Click("Own lights"), Wait(30), Shot("9_planned"), Wait(5), Quit]; }
        if part == "4" { let ball = |x: f32, z: f32| { let v = vec3(x, -(0.133 - x * x - (z - 0.5) * (z - 0.5)).max(0.0).sqrt(), z - 0.5); vec3(3.25, 3.25, 1.265) + v };      // strokes from close by: are their edges smooth?
            steps = vec![Wait(30), Shot("0_render_dark"), Wait(5), Ready, Drag(vec3(5.0, 1.6, 0.0), vec3(5.2, 1.8, 0.0), 30), Shot("0a_first_stroke"), Wait(5), Tap(Key::Z, cmd), Wait(5), See("colours"), Wait(30), Drag(ball(-0.2, 0.6), ball(0.15, 0.75), 30), Shot("1_ball"), Wait(5), Drag(vec3(1.6, 2.0, 0.0), vec3(2.4, 2.6, 0.0), 40), Shot("2_floor"), Wait(5), Drag(vec3(2.0, 6.5, 1.6), vec3(4.4, 6.5, 2.4), 40), Shot("3_wall"), Wait(5), Final, Wait(80), Shot("4_answer"), Wait(5),
            See(""), Wait(60), Shot("5_lines"), Wait(5), See("render"), Wait(80), Shot("6_look"), Wait(5), Quit]; }
        if part == "5" { steps = vec![Wait(30), See("colours"), Click("Edit"), Wait(40), Bring("Painting", vec3(1.8, 6.5, 2.6), PointerButton::Secondary, 40), Wait(20), Shot("1_right_drag"), Wait(5), Bring("Painting", vec3(4.6, 6.5, 2.6), PointerButton::Primary, 40), Wait(20), Shot("2_left_drag"), Wait(5), Tap(Key::F, Modifiers::NONE), Wait(100), Shot("3_framed"), Wait(5), Tap(Key::D, Modifiers::SHIFT), Wait(5), Go(vec3(3.2, 6.5, 2.0), 20), Press, Wait(20), Tap(Key::Home, Modifiers::NONE), Wait(120), Shot("4_twin"), Wait(5), Orbit(9.0, 3.0, 40), Wait(40), Shot("5_turned"), Wait(5),
            Go(vec3(-1.5, -1.5, 0.0), 5), Press, Press, Wait(150), Shot("6_double_click"), Wait(5), Click("Box"), Wait(3), Go(vec3(1.6, 2.2, 0.0), 20), Press, Wait(10), Click("Blue"), Wait(10), Click("Ball"), Wait(3), Go(vec3(1.6, 2.2, 1.0), 20), Press, Wait(10), Click("Metal"), Wait(10), Click("Brass"), Wait(10), Shot("9_ball_on_box"), Wait(5), Click("Settings"), Wait(20), Shot("7_settings"), Wait(5), Click("Settings"), Wait(10), Tap(Key::Escape, Modifiers::NONE), Go(vec3(5.0, 6.5, 3.0), 10), Wait(10), Shot("7a_wall"), Wait(5), Go(vec3(6.5, 3.25, 1.12), 10), Wait(10), Shot("7b_point"), Drag(vec3(6.5, 3.25, 1.12), vec3(8.0, 3.25, 1.12), 40), Wait(20), Shot("7c_pulled"), Wait(5),  Click("Lights"), Wait(20), Click("Rules\u{2026}"), Wait(20), Shot("7d_rules"), Wait(5), Tap(Key::Escape, Modifiers::NONE), Wait(5), Tap(Key::Escape, Modifiers::NONE), Wait(5), Click("Settings"), Wait(10), Click("Orbit around the pointer"), Wait(40), Shot("8_changed"), Wait(5), Quit]; }
        // light from below: a filled ceiling, a pool on it moved by hand, numbers, and the note about rules
        if part == "6" { let ceiling = |x: f32, y: f32| vec3(x, y, 4.0); steps = vec![Ready, Shot("0_start"), Wait(5), Tap(Key::F, Modifiers::NONE), Drag(ceiling(3.2, 4.0), ceiling(3.2, 4.0), 2), Final, Wait(70), Shot("1_ceiling"), Wait(5), See("colours"), Wait(60), Pull("Pool", 0.0, 0.0, 1), Wait(20), Shot("1a_near"), Wait(5), Tap(Key::N, Modifiers::NONE), Wait(60), Say("turning with numbers"), Orbit(5.0, 0.0, 40), Say(""), Wait(40), Shot("2_values"), Wait(5), Tap(Key::Home, Modifiers::NONE), Wait(120), See("render"), Wait(80), Shot("3_render_values"), Wait(5), Tap(Key::N, Modifiers::NONE), Wait(5), Click("Lights"), Wait(20), Shot("4_menu"), Wait(5), Click("Lights"), Wait(5), See("colours"), Wait(5),
            Tap(Key::Z, cmd), Wait(20), Tap(Key::B, Modifiers::NONE), Drag(ceiling(2.0, 3.0), ceiling(2.1, 3.1), 40), Final, Wait(70), Shot("5_pool"), Wait(5), Say("dragging an uplight"), Pull("Pool", 200.0, 20.0, 60), Say(""), Final, Wait(60), Shot("6_dragged"), Wait(5),
            Tap(Key::F, Modifiers::NONE), Drag(vec3(3.0, 6.5, 3.2), vec3(3.0, 6.5, 3.2), 2), Final, Wait(40), Shot("7_wall_note"), Wait(5), See("render"), Wait(90), Shot("8_look"), Wait(5), Quit]; }
        if part == "0" { let n = steps.iter().position(|s| matches!(s, Click("Edit"))).unwrap_or(steps.len()); steps.truncate(n); steps.push(Quit); }
        if part.starts_with("film") { steps = film(&part); }
        if std::env::var_os("LUXPAINT_IES").is_none() { steps.retain(|s| !matches!(s, Click("Debug view"))); }      // only there for testing
        let skip = if part == "1" { steps.iter().position(|s| matches!(s, Click("Edit"))).unwrap_or(0) } else { 0 };
        Some(Self { steps: (if skip > 0 { vec![Wait(30), Ready, Drag(vec3(3.4, 1.7, 1.65), vec3(4.0, 1.7, 1.65), 20), Wait(10), Final] } else { vec![] }).into_iter().chain(steps.into_iter().skip(skip)).collect::<Vec<_>>().into_iter(), now: None, folder, last: Instant::now(), since: Instant::now(), frames: vec![], work: vec![], drawn: true, name: "", at: pos2(0.0, 0.0), held: false, see: None, film: part.starts_with("film").then_some(0.0), roll: None, bare: false, barless: false, scale: None, pace: match &part[..] { "film-bulb" | "film-dark" => 60.0, "film-museum" => 14.0, _ => 24.0 }, view: [0.0; 6], fly: None, quick: 1.0, off: egui::Vec2::ZERO, flown: None, grown: None, darker: None, lens: None })
    }

    /// How many times slower things blend while a scene is filmed that the cut runs quicker, so they stay soft there; the first light of the exhibition takes twice as long again (Axel).
    pub fn slower(&self) -> f32 { self.quick * if self.roll.is_some_and(|r| r.0 == "model") { 2.0 } else { 1.0 } }
    pub fn play(&mut self, ctx: &egui::Context, input: &mut egui::RawInput, project: impl Fn(Vec3) -> egui::Pos2, ready: bool, done: bool, spots: &[(&'static str, egui::Pos2)]) {
        ctx.request_repaint();
        input.events.clear(); input.focused = true; ctx.options_mut(|o| o.input_options.max_click_duration = 1e6);      // a covered window makes a click last
       
        if let Some(t) = &mut self.film {
            // never faster than real time, and while light is worked out slower: so that is quicker in the film than it was
            let least = if self.roll.is_none() { 0.0 } else if ready && !done { 1.0 / self.pace } else { 1.0 / 60.0 }; std::thread::sleep(std::time::Duration::from_secs_f32((least - self.last.elapsed().as_secs_f32()).max(0.0)));
            *t = if *t == 0.0 { input.time.unwrap_or(1.0) } else { *t + 1.0 / 60.0 }; input.time = Some(*t); input.predicted_dt = 1.0 / 60.0;
            if let Some((name, n)) = &mut self.roll { let path = self.folder.join(format!("{name}_{n:04}.ppm")); *n += 1; ctx.request_screenshot(move |img| { std::thread::spawn(move || save(&path, &img)); }); }
        }
        // a flight comes nearer by the same share in every picture, or it would seem to get faster and faster
        if self.roll.is_some() || self.fly.is_some_and(|f| f.3 == 1) { if let Some((a, b, k, len)) = &mut self.fly {      // a flight rests between two shots
            *k += 1.0 / self.quick; let t = soft((*k / *len as f32).min(1.0)); self.flown = Some(std::array::from_fn(|i| if i == 2 { a[2] * (b[2] / a[2]).powf(t) } else { a[i] + (b[i] - a[i]) * t })); if *k >= *len as f32 { self.fly = None; }
        } }
        if !std::mem::take(&mut self.drawn) { return; }              // the window is covered and nothing was drawn: wait
        let dt = self.last.elapsed().as_secs_f32() * 1000.0; self.last = Instant::now(); if dt > 1000.0 { println!("covered for {:.0} s", dt / 1000.0); }
        if !self.name.is_empty() { self.frames.push(dt); }
        let (step, n) = match self.now.take().or_else(|| self.steps.next().map(|s| (s, 0))) { Some(s) => s, None => return };
        let from = self.at; let mut go = |p: egui::Pos2, e: &mut Vec<Event>| { self.at = p; e.push(Event::PointerMoved(p)); };
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let key = |key, pressed, modifiers| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        let ev = &mut input.events;
        if std::mem::take(&mut self.held) { ev.push(Event::ModifiersChanged(Modifiers::NONE)); }
        let again = match &step {
            Drag(a, b, len) => {
                if n == 0 { go(project(*a), ev); }
                else if n == 1 { ev.push(button(self.at, true)); }
                else if n <= len + 1 { let t = (n - 1) as f32 / *len as f32; go(project(a.lerp(*b, if self.film.is_some() { soft(t) } else { t })), ev); }
                else { ev.push(button(self.at, false)); }
                n <= len + 1
            }
            // one stroke along a curve
            Along(at, len) => {
                if n == 0 { go(project(at(0.0)), ev); } else if n == 1 { ev.push(button(self.at, true)); } else if n <= len + 1 { go(project(at(soft((n - 1) as f32 / *len as f32))), ev); } else { ev.push(button(self.at, false)); }
                n <= len + 1
            }
            // what lies under the hand is taken and led along a curve, as far beside it as it was at first
            Sway(at, len) => {
                if n == 0 { self.off = from - project(at(0.0)); ev.push(button(self.at, true)); } else if n <= *len { go(project(at(soft(n as f32 / *len as f32))) + self.off, ev); } else { ev.push(button(self.at, false)); }
                n <= *len
            }
            // with command held, from a place in the room so many points across the screen
            Adjust(a, x, y, len) => {
                let b = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::COMMAND };
                if n == 0 { go(project(*a), ev); } else if n == 1 { ev.extend([Event::ModifiersChanged(Modifiers::COMMAND), b(self.at, true)]); }
                else { go(from + egui::vec2(*x, *y) / *len as f32, ev); }
                n <= *len
            }
            LetGo => { ev.push(button(self.at, false)); self.held = true; false }
            Down => { ev.push(button(self.at, true)); false }
            Tap(k, m) => { ev.extend([Event::ModifiersChanged(*m), key(*k, true, *m), key(*k, false, *m)]); self.held = !m.is_none(); false }
            See(v) => { self.see = Some(v); false }
            Hold(k, down) => { ev.push(key(*k, *down, Modifiers::NONE)); false }
            Orbit(x, y, len) => {
                ev.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(*x, *y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Trackpad, modifiers: Modifiers::NONE });
                n < *len
            }
            Point(name) => { go(spots.iter().find(|s| s.0 == *name).unwrap_or_else(|| panic!("no control called {name}")).1, ev); false }
            Click(name) => {
                let p = spots.iter().find(|s| s.0 == *name).unwrap_or_else(|| panic!("no control called {name}")).1;
                match n { 0 => go(p, ev), 1 => ev.push(button(self.at, true)), _ => ev.push(button(self.at, false)) }; n < 2
            }
            Pull(name, x, y, len) | Tow(name, x, y, len) => {      // Tow doesn't let go
                let p = if n == 0 { spots.iter().find(|s| s.0 == *name).unwrap_or_else(|| panic!("no control called {name}")).1 } else { from };
                if n == 0 { go(p, ev); } else if n == 1 { ev.push(button(self.at, true)); } else if n <= len + 1 { let k = if self.film.is_some() { *len as f32 * (soft((n - 1) as f32 / *len as f32) - soft((n - 2) as f32 / *len as f32)) } else { 1.0 }; go(p + egui::vec2(*x, *y) * k / *len as f32, ev); } else if matches!(step, Pull(..)) { ev.push(button(self.at, false)); }
                n <= len + 1
            }
            Go(to, len) => { let k = n.min(len - 1); let t = if self.film.is_some() { let (a, b) = (soft(k as f32 / *len as f32), soft((k + 1) as f32 / *len as f32)); (b - a) / (1.0 - a) } else { 1.0 / (*len - k) as f32 }; go(from + (project(*to) - from) * t, ev); n + 1 < *len }
            // from a bar into the room, with any button
            Bring(name, to, with, len) => {
                let b = |pos, pressed| Event::PointerButton { pos, button: *with, pressed, modifiers: Modifiers::NONE };
                if n == 0 { go(spots.iter().find(|s| s.0 == *name).unwrap_or_else(|| panic!("no control called {name}")).1, ev); } else if n == 1 { ev.push(b(self.at, true)); }
                else if n <= len + 1 { let t = 1.0 / (len + 2 - n) as f32; go(from + (project(*to) - from) * t, ev); } else { ev.push(b(self.at, false)); }
                n <= len + 1
            }
            Until(name) => !spots.iter().any(|s| s.0 == *name),
            Press => { ev.push(button(self.at, n == 0)); n == 0 }
            Wait(k) if self.film.is_some() => n < k / 2,
            Set(room, len) => { self.grown = Some(room((n + 1) as f32 / *len as f32)); n + 1 < *len }      // another room, which may grow over some frames
            Darker(by) => { self.darker = Some(*by); false }      // of the whole exposure slider: 0.17 is one stop
            Roll(name) => { self.roll = Some((name, 0)); false }
// like Roll, for a scene the cut runs so many times quicker: a flight goes on evenly through it. The scene before ends on a whole step of its own pace, or the flight would stumble there
            Swift(name, by) => { if self.roll.is_some_and(|r| r.1 % self.quick as usize != 0) { true } else { self.roll = Some((name, 0)); self.quick = *by; false } }
            Fly(to, len) => { self.fly = Some((self.view, *to, 0.0, *len)); false }      // goes on beside the next steps
            Toward(name, len) => { let k = n.min(len - 1); let (a, b) = (soft(k as f32 / *len as f32), soft((k + 1) as f32 / *len as f32)); let p = spots.iter().find(|s| s.0 == *name).unwrap_or_else(|| panic!("no control called {name}")).1; go(from + (p - from) * ((b - a) / (1.0 - a)), ev); n + 1 < *len }
            Lens(mm) => { self.lens = Some(*mm); false }
            Scale(k) => { self.scale = Some(*k); false }
            Barless => { self.barless = true; false }
            Cut => { self.roll = None; false }
            Bare(on) => { self.bare = *on; false }
            Wait(k) => { if n == 0 { self.since = Instant::now(); } n < (*k).min(4) || self.since.elapsed().as_secs_f32() < *k as f32 / 120.0 }      // in real time: a hidden window runs far too fast or far too slowly
            Ready | Final => { if n == 0 { self.since = Instant::now(); } let wait = if matches!(step, Ready) { !ready } else { !done }; if !wait && self.since.elapsed().as_secs() > 5 { println!("waited {} s for the engine", self.since.elapsed().as_secs()); } wait }
            Shot(name) => {
                let path = self.folder.join(format!("{name}.ppm"));
                ctx.request_screenshot(move |img| save(&path, &img));
                false
            }
            Say(name) => {
                if name.is_empty() {
                    let show = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); if v.is_empty() { return "-".into() } format!("typical {:.2} ms, slowest 1 % {:.2} ms, worst {:.2} ms", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]) };
                    println!("{:24} {} frames | between frames: {} | own work: {}", self.name, self.frames.len(), show(&mut self.frames), show(&mut self.work));
                }
                self.frames.clear(); self.work.clear(); self.name = name; false
            }
            Quit => { if n > 10 { ctx.send_viewport_cmd(egui::ViewportCommand::Close); } n <= 10 }
        };
        if again { self.now = Some((step, n + 1)); }
    }
}

/// The rooms of the teaser, each of another size and with people in it.
fn someone(id: u32, x: f64, y: f64, deg: f64, figure: usize) -> Thing { Thing { id, shape: Shape::Person, x, y, w: 0.6, d: 0.4, h: 1.8, deg, figure, ..PLAIN } }
fn ball(id: u32, x: f64, y: f64, w: f64) -> Thing { Thing { id, shape: Shape::Ball, x, y, w, d: w, h: w, ..PLAIN } }
/// The rooms of the teaser, each of another shape. Seen from the front they fill the picture to its corners.
fn block(id: u32, x: f64, y: f64, w: f64, d: f64, h: f64) -> Thing { Thing { id, x, y, w, d, h, ..PLAIN } }
fn art(id: u32, x: f64, y: f64, z: f64, w: f64, h: f64, deg: f64, rgb: [f64; 3]) -> Thing { Thing { id, shape: Shape::Painting, x, y, z, w, d: 0.05, h, deg, rgb, ..PLAIN } }
/// On the ball in the start room as seen from the corner at 45 degrees, across and up from its middle, 1 being its edge.
fn on_ball(x: f32, z: f32) -> Vec3 { let (s, k) = ((1.0 - x * x - z * z).sqrt(), std::f32::consts::FRAC_1_SQRT_2); vec3(3.25, 3.25, 1.1) + 1.1 * vec3(k * (x + s), k * (x - s), z) }
/// Calm circles near its top, a little to the left, that close in: where the laps overlap the light adds up, so it is dim at the rim and white in the middle.
fn left(t: f32) -> Vec3 { let (a, r) = ((90.0 + 360.0 * LAPS * t).to_radians(), 0.36 * (1.0 - t.powf(1.1)) + 0.02); on_ball(-0.16 + r * a.cos(), 0.34 + r * a.sin()) }
const LAPS: f32 = 4.0;
/// The start room with a ball of 1 m and someone looking at it.
fn plain(_: f32) -> Spec { Spec { width: 6.5, length: 6.5, height: 4.0, things: vec![ball(1, 3.25, 3.25, 1.0), someone(31, 4.9, 4.3, -57.0, 1)], ..Spec::default() } }
/// Two rooms after paintings by Axel, still dark: a ball between two black mirrors with someone looking at it; and three balls with three people.
fn mirrors(_: f32) -> Spec {
    let mut r = Spec { width: 6.5, length: 6.5, height: 4.0, things: vec![ball(1, 3.25, 3.25, 1.2), someone(31, 5.2, 3.6, -80.0, 1)], ..Spec::default() }; for k in [2, 5] { r.colours[k] = [0.04; 3]; r.gloss[k] = 1.0; } r
}
fn three(_: f32) -> Spec {
    let things = vec![ball(1, 3.25, 3.25, 1.2), ball(2, 4.6, 4.8, 0.6), ball(3, 4.4, 2.9, 0.8), someone(31, 5.5, 5.4, -46.0, 1), someone(32, 2.3, 5.1, 27.0, 2), someone(33, 2.05, 2.6, 118.0, 4)];
    let mut r = Spec { width: 6.5, length: 6.5, height: 4.0, things, ..Spec::default() }; for k in [2, 5] { r.gloss[k] = 1.0; } r
}
/// A long museum room, all in greys, loosely after a photograph of Tate Britain: sculptures on plinths, benches, pictures on three walls, ten visitors.
/// How many steps of the key the brush grows for a picture.
const PICTURE: usize = 4;
/// The light on a picture pushed aside and put back, a little further up.
fn nudge(y: f32, t: f32) -> Vec3 { let u = t * std::f32::consts::TAU; vec3(0.05, y + 1.0 * u.sin() * (1.0 - 0.35 * t), 1.85 - 0.10 * (0.5 * u).sin()) }
/// The museum building itself: its walls go up, then pictures and plinths, spheres and people spring up from front to back.
fn building(t: f32) -> Spec {
    let whole = museum(1.0); let t = t as f64; let spring = |u: f64| { let v = u.clamp(0.0, 1.0) - 1.0; 1.0 + 2.2 * v * v * v + 1.2 * v * v };
    let things = whole.things.iter().filter_map(|&a| {
        let group = match a.shape { Shape::Ball => 1.0, Shape::Person => 2.0, _ => 0.0 }; let s = spring((t - 0.22 - 0.18 * group - 0.26 * a.y / 14.0) / 0.16); if s < 0.04 { return None; }
        let (w, h) = (a.w * s, a.h * s); Some(match a.shape { Shape::Painting => Thing { w, h, z: a.z + (a.h - h) / 2.0, ..a }, Shape::Ball => Thing { w, h, d: a.d * s, ..a }, _ => Thing { h, ..a } })
    }).collect();
    Spec { height: 0.6 + (whole.height - 0.6) * soft((t as f32 / 0.24).min(1.0)) as f64, things, ..whole }
}
fn museum(_: f32) -> Spec {
    let mut all = vec![]; let mut id = 0; let mut add = |all: &mut Vec<Thing>, t: Thing| { id += 1; all.push(Thing { id, ..t }); }; let grey = |g: f64| [g; 3];
    for (k, (y, w, h, g)) in [(1.9, 1.5, 1.1, 0.50), (4.4, 1.1, 1.5, 0.30), (6.8, 1.0, 1.2, 0.55), (9.2, 1.1, 1.5, 0.35), (11.8, 1.6, 1.3, 0.45)].into_iter().enumerate() {
        let z = 1.85 - h / 2.0; add(&mut all, art(0, 0.03, y, z, w, h, 90.0, grey(g))); add(&mut all, art(0, 7.97, 13.6 - y, 1.85 - (h - 0.1) / 2.0, w * 0.9, h - 0.1, -90.0, grey(0.75 - g))); if k % 2 == 0 { add(&mut all, art(0, 0.03, y + w / 2.0 + 0.22, 1.35, 0.16, 0.12, 90.0, grey(0.8))); }
    }
    for (x, w, h, g) in [(1.5, 1.2, 1.6, 0.30), (4.0, 2.6, 1.9, 0.20), (6.5, 1.2, 1.6, 0.45)] { add(&mut all, art(0, x, 13.97, 1.95 - h / 2.0, w, h, 0.0, grey(g))); }
    for (x, y, w, h, top) in [(2.6, 6.7, 1.1, 0.9, 0.9), (5.6, 4.6, 0.5, 1.15, 0.42), (5.4, 8.6, 1.5, 0.35, 1.2), (2.4, 10.6, 0.45, 1.2, 0.38), (5.9, 11.6, 0.8, 0.8, 0.66)] { add(&mut all, block(0, x, y, w, w, h)); add(&mut all, Thing { z: h, rgb: grey(0.85), ..ball(0, x, y, top) }); }
    for (x, y) in [(4.0, 6.6), (4.0, 10.2)] { add(&mut all, block(0, x, y, 0.5, 1.7, 0.45)); }
    for (x, y, deg, f) in [(1.5, 5.0, -90.0, 1), (1.2, 8.7, -90.0, 3), (3.4, 5.4, 148.0, 4), (6.7, 5.3, 90.0, 2), (4.6, 3.6, 135.0, 6), (6.8, 8.0, -65.0, 5), (3.6, 12.6, 180.0, 0), (4.4, 12.5, 180.0, 7), (6.9, 10.2, 90.0, 8), (1.5, 11.8, -90.0, 9)] { add(&mut all, someone(0, x, y, deg, f)); }
    let mut r = Spec { width: 8.0, length: 14.0, height: 4.8, things: all, ..Spec::default() }; r.gloss[0] = 1.0; r
}
fn tower(_: f32) -> Spec { Spec { width: 7.0, length: 7.0, height: 4.5, things: vec![block(1, 1.2, 5.6, 0.5, 1.8, 0.45), art(2, 0.03, 3.9, 1.5, 1.5, 1.7, 90.0, [0.55, 0.10, 0.06]), someone(31, 1.5, 2.9, 20.0, 3)], ..Spec::default() } }
/// The plain room. t: how large the ball is, 0 to 1.
fn hall(t: f32) -> Spec {
    let wide = (2.2 * soft(t)) as f64; let mut things = vec![someone(31, 1.5, 4.6, -20.0, 1)]; if wide > 0.05 { things.push(ball(1, 3.7, 3.4, wide)); }
    Spec { width: 6.5, length: 6.5, height: 4.0, things, ..Spec::default() }
}
fn empty(_: f32) -> Spec { hall(0.0) }
/// One view three times: as it was painted, lit, and measured.
fn states() -> Vec<Step> { [("", "drawn"), ("render", "lit"), ("colours", "measured")].into_iter().flat_map(|(v, name)| [See(v), Wait(150), Shot(name), Wait(5)]).collect() }
/// The scenes of the teaser, see film/make.py. test.lxp in the folder is the painting that is opened.
fn film(part: &str) -> Vec<Step> {
    let cmd = Modifiers::COMMAND; let mut all = vec![Ready, Wait(60)];
    match part {
        // the start room: a dab on the ball, then two walls, the camera moving in
        "film-paint" => all.extend([Fly([-0.785, 0.2456, 12.6, 3.25, 3.25, 1.75], 1), Pull("Size", 8.0, 0.0, 4), Go(vec3(4.9, 1.2, 0.0), 1), Wait(20),
            Roll("paint"), Fly([-0.85, 0.14, 8.4, 3.25, 3.4, 1.8], 130), Wait(40), Go(vec3(3.45, 2.75, 2.1), 24), Drag(vec3(3.45, 2.75, 2.1), vec3(3.9, 2.72, 1.95), 24), Final, Wait(60),
            Toward("Gradient", 20), Click("Gradient"), Fly([-1.0, 0.03, 8.6, 3.0, 4.2, 2.0], 110), Go(vec3(4.4, 6.5, 3.7), 24), Drag(vec3(4.4, 6.5, 3.7), vec3(4.4, 6.5, 0.6), 38), Final, Wait(50),
            Fly([-0.6, 0.04, 8.8, 2.7, 3.7, 2.0], 110), Go(vec3(0.0, 2.6, 3.7), 24), Drag(vec3(0.0, 2.6, 3.7), vec3(0.0, 2.6, 0.6), 38), Go(vec3(4.6, 0.9, 0.0), 24), Final, Wait(130), Cut, Wait(5)]),
        // one slow take: close to the ball in the dark, a dab, then a wall, while the camera draws back
        "film-dark" => all.extend([Lens(24.0), Fly([-0.785, 0.03, 3.7, 3.25, 3.25, 1.3], 1), Pull("Strength", -8.0, 0.0, 4), Pull("Size", -12.0, 0.0, 4), Barless, Go(on_ball(-0.1, 0.5), 1), Wait(20),
            Roll("dark"), Wait(36), Go(left(0.0), 18), Along(left, 190), Go(vec3(3.25, 3.25, 40.0), 2), Final, Fly([-0.785, 0.03, 5.35, 2.85, 2.85, 2.15], 100), Wait(200), Cut, Wait(5)]),
        // close-ups, the interface drawn larger: the bulb while it works, the panel of a light
        "film-bulb" => all.extend([Fly([-0.85, 0.42, 6.4, 4.8, 4.8, 1.6], 1), Pull("Strength", 14.0, 0.0, 4), Scale(5.2), Barless, Wait(60), Drag(vec3(3.45, 2.75, 2.1), vec3(3.9, 2.72, 1.95), 24), Roll("bulb"), Final, Wait(120), Cut, Wait(5)]),
        "film-panel" => all.extend([Fly([-0.85, 0.12, 7.6, 3.1, 3.25, 2.0], 1), Pull("Strength", 40.0, 0.0, 4), Pull("Size", 12.0, 0.0, 4), Drag(vec3(3.45, 2.75, 2.1), vec3(3.7, 2.7, 2.05), 24), Final, Wait(80), Scale(1.6), Barless, Fly([-0.85, 0.04, 6.8, 3.35, 3.45, 2.5], 1), Wait(40), Pull("Lamp", 0.0, 0.0, 1), Wait(80),
            Roll("panel"), Wait(20), Toward("To pendant", 26), Click("To pendant"), Go(vec3(30.0, 90.0, 3.0), 2), Final, Wait(36), Tap(Key::Escape, Modifiers::NONE), Wait(130), Cut, Wait(5)]),
        // a filled floor gets a grid of downlights, and their cones open and close
        "film-grid" => all.extend([Set(plain, 1), Wait(100), Ready, Scale(0.82), Fly([-1.5708, 0.0, 6.0, 3.25, 3.25, 1.62], 1), Pull("Strength", 14.0, 0.0, 4), Go(vec3(4.6, 1.6, 0.0), 1), Wait(30),
            Roll("grid"), Fly([-1.5708, 0.0, 5.7, 3.25, 3.25, 1.62], 600), Wait(8), Toward("Fill", 20), Click("Fill"), Go(vec3(4.6, 1.6, 0.0), 18), Press, Final, Wait(36), Go(vec3(1.0833, 3.25, 0.0), 16), Wait(4), Toward("Edge", 8), Pull("Edge", -250.0, -14.0, 44), Final, Wait(24),
            Go(vec3(2.4375, 2.4375, 0.0), 14), Press, Wait(20), Toward("Fewer lamps", 14), Click("Fewer lamps"), Final, Wait(16), Toward("Fewer deep", 12), Click("Fewer deep"), Final, Wait(20), Tap(Key::Escape, Modifiers::NONE), Wait(110), Go(vec3(1.0833, 3.25, 0.0), 18), Wait(10), Tap(Key::Backspace, Modifiers::NONE), Wait(24),
            Toward("Gradient", 18), Click("Gradient"), Go(vec3(2.0, 6.5, 3.8), 20), Drag(vec3(2.0, 6.5, 3.8), vec3(2.0, 6.5, 0.5), 46), Final, Wait(110), Toward("Analysis", 20), Click("Analysis"), Wait(190), Cut, Wait(5)]),
        // the standard room in the false colours: one wall, then the ball
        "film-lines" => all.extend([Set(three, 1), Wait(100), Ready, Lens(24.0), Pull("Strength", 14.0, 0.0, 4), Pull("Size", 2.0, 0.0, 4), Tap(Key::G, Modifiers::NONE), Scale(0.82), Fly([-1.5708, 0.0, 4.0, 3.25, 4.2, 1.5], 1), Wait(10),
            Drag(vec3(0.0, 6.1, 3.7), vec3(0.0, 6.1, 0.6), 20), Final, Wait(60), Tap(Key::B, Modifiers::NONE), Tap(Key::V, Modifiers::NONE), Go(vec3(3.2, 1.9, 0.0), 1), Wait(60), Roll("lines"), Fly([-0.92, 0.0, 4.1, 2.5, 3.9, 1.5], 300), Wait(14),
            Go(vec3(3.1, 2.85, 1.05), 24), Drag(vec3(3.1, 2.85, 1.05), vec3(3.4, 2.85, 1.05), 44), Final, Wait(30), Go(vec3(4.3, 2.6, 0.65), 26), Drag(vec3(4.3, 2.6, 0.65), vec3(4.5, 2.6, 0.65), 30), Final, Wait(150), Cut, Wait(5)]),
        // two lit walls: a box set down and pulled up, then the ball and the floor become glossy
        "film-things" => all.extend([Set(tower, 1), Wait(100), Ready, Fly([-0.80, 0.0, 5.0, 3.5, 3.5, 2.2], 1), Scale(0.82), Wait(10), Pull("Strength", 16.0, 0.0, 4), Pull("Size", 16.0, 0.0, 4), Drag(vec3(0.06, 3.7, 2.4), vec3(0.06, 4.1, 2.4), 30), Final, Wait(60), Click("Edit"), Wait(60),
            Roll("box"), Fly([-0.80, 0.0, 4.6, 3.5, 3.5, 2.2], 260), Toward("Box", 10), Click("Box"), Go(vec3(4.0, 4.6, 0.0), 26), Press, Wait(8), Pull("Top", 0.0, -60.0, 40), Tap(Key::Escape, Modifiers::NONE), Tap(Key::B, Modifiers::NONE), Wait(4), Go(vec3(3.8, 3.98, 0.8), 20), Drag(vec3(3.8, 3.98, 0.8), vec3(4.3, 3.98, 0.8), 30), Go(vec3(2.2, 4.0, 0.0), 10), Final, Wait(60), Cut, Wait(40),
            Click("Edit"), Wait(20), Drag(vec3(2.2, 4.0, 0.0), vec3(2.2, 4.0, 0.0), 2), Wait(60), Shot("picked"), Wait(5), Roll("floor"), Fly([-0.80, 0.0, 4.6, 3.5, 3.5, 2.2], 260), Pull("Gloss", 80.0, 0.0, 50), Tap(Key::Escape, Modifiers::NONE), Tap(Key::B, Modifiers::NONE), Go(vec3(1.4, 7.0, 2.8), 20), Drag(vec3(1.4, 7.0, 2.8), vec3(3.4, 7.0, 2.8), 40), Final, Wait(120), Cut, Wait(5)]),
        // one picture to judge colours by: a warm and a cold lamp on one wall
        "film-tone" => all.extend([Darker(-0.28), Fly([-1.5708, 0.02, 7.6, 3.25, 3.4, 1.8], 1), Pull("Size", 20.0, 0.0, 4), Pull("Strength", 25.0, 0.0, 4), Drag(vec3(1.5, 6.5, 1.9), vec3(1.52, 6.5, 1.9), 30), Final, Drag(vec3(5.0, 6.5, 1.9), vec3(5.02, 6.5, 1.9), 30), Final, Wait(60), Shot("lamps"), Wait(5),
            Drag(vec3(1.51, 6.5, 1.9), vec3(1.51, 6.5, 1.9), 2), Wait(40), Shot("warm"), Wait(5), Click("2700 K"), Final, Wait(40), Tap(Key::Escape, Modifiers::NONE), Wait(20), Drag(vec3(5.01, 6.5, 1.9), vec3(5.01, 6.5, 1.9), 2), Wait(40), Click("4000 K"), Final, Wait(40), Tap(Key::Escape, Modifiers::NONE), Bare(true), Wait(200), Shot("tone"), Wait(10)]),
        // a sphere grows in a large hall, a quick wash on the back wall, a spot on the sphere; then the same from above
        "film-hall" => all.extend([Set(empty, 1), Wait(100), Ready, Pull("Strength", 14.0, 0.0, 4), Pull("Size", 14.0, 0.0, 4), Fly([-1.5708, 0.0, 6.7, 3.25, 3.25, 1.95], 1), Tap(Key::G, Modifiers::NONE), Barless, Go(vec3(4.6, 6.5, 3.8), 1), Wait(20), Roll("hall"), Fly([-1.5708, 0.0, 6.0, 3.25, 3.25, 1.95], 460), Wait(6),
            Drag(vec3(4.6, 6.5, 3.8), vec3(4.6, 6.5, 0.6), 48), Final, Wait(40), Tap(Key::B, Modifiers::NONE), Set(hall, 60), Wait(6), Go(vec3(3.2, 2.45, 1.7), 20), Drag(vec3(3.2, 2.45, 1.7), vec3(3.9, 2.42, 1.75), 40), Final, Wait(170), Cut, Wait(5)]),
        // the same room, still dark: things put into it
        "film-build" => { all.extend([Fly([-0.785, 0.2, 11.0, 2.9, 3.0, 1.6], 1), Click("Edit"), Wait(60), Roll("build"), Fly([-0.72, 0.16, 9.8, 2.9, 3.1, 1.6], 230)]);
            for (name, at) in [("Box", vec3(1.3, 1.7, 0.0)), ("Ball", vec3(1.3, 1.7, 1.0)), ("Painting", vec3(3.9, 6.5, 2.6)), ("Person", vec3(3.3, 0.9, 0.0))] { all.extend([Toward(name, 14), Click(name), Go(at, 26), Press, Wait(14)]); } all.extend([Wait(60), Cut, Wait(5)]); }
        // one lamp on the ball: moved, another kind, another white, dimmed
        "film-lights" => all.extend([Fly([-0.85, 0.12, 7.6, 3.1, 3.25, 2.0], 1), Pull("Strength", 40.0, 0.0, 4), Pull("Size", 22.0, 0.0, 4), Drag(vec3(3.45, 2.75, 2.1), vec3(3.7, 2.7, 2.05), 24), Final, Wait(80), Go(vec3(4.6, 1.2, 0.0), 1), Wait(40),
            Roll("move"), Fly([-0.75, 0.08, 7.0, 3.1, 3.25, 2.0], 170), Toward("Lamp", 20), Wait(6), Pull("Lamp", -170.0, 20.0, 46), Final, Wait(20), Pull("Lamp", 260.0, 0.0, 56), Final, Wait(70), Cut,
            Pull("Lamp", 0.0, 0.0, 1), Wait(60), Roll("tone"), Wait(10), Toward("2700 K", 16), Click("2700 K"), Final, Wait(50), Toward("4000 K", 16), Click("4000 K"), Final, Wait(50), Toward("3000 K", 14), Click("3000 K"), Final, Wait(30), Toward("Dimmer", 14), Tow("Dimmer", -40.0, 0.0, 30), Tow("Dimmer", 60.0, 0.0, 40), LetGo, Final, Wait(50), Cut,
            Roll("kind"), Toward("To pendant", 16), Click("To pendant"), Final, Wait(60), Toward("To line", 16), Click("To line"), Final, Wait(60), Toward("To downlight", 16), Click("To downlight"), Final, Wait(70), Cut, Wait(5)]),
        // painting in the false colours, over the soft light of one wall
        "film-lux" => all.extend([Set(mirrors, 1), Wait(100), Ready, Lens(24.0), Pull("Strength", 14.0, 0.0, 4), Pull("Size", 2.0, 0.0, 4), Tap(Key::G, Modifiers::NONE), Scale(0.82), Fly([1.115, 0.0, 4.2, 3.35, 2.9, 1.5], 1), Go(vec3(0.0, 2.9, 3.8), 1), Wait(20),
            Roll("wash"), Fly([0.72, 0.0, 3.9, 3.1, 3.0, 1.5], 400), Wait(10), Drag(vec3(0.0, 2.9, 3.8), vec3(0.0, 2.9, 0.6), 54), Final, Wait(30), Toward("Brush", 26), Click("Brush"), Tap(Key::B, Modifiers::NONE), Wait(4),
            Go(vec3(3.3, 3.62, 1.07), 26), Drag(vec3(3.3, 3.62, 1.07), vec3(3.55, 3.55, 1.05), 44), Final, Wait(170), Cut, Wait(5)]),
        // the museum: a model seen from outside, lit light by light (quick motion in the cut), then at eye level between the visitors
        "film-museum" => { all.extend([Lens(28.0), Pull("Strength", 16.0, 0.0, 4), Pull("Size", 4.0, 0.0, 4), Tap(Key::G, Modifiers::NONE), Barless, Set(|_| building(0.0), 1), Wait(60), Go(vec3(4.0, 14.0, 40.0), 1), Fly([-0.56, 0.56, 29.0, 4.0, 7.0, 1.3], 1), Wait(20),
                Roll("build"), Fly([-1.5708, 0.12, 9.6, 4.0, 8.2, 1.5], 510), Set(building, 120), Wait(16), Cut, Wait(140), Ready, Go(vec3(4.0, 14.0, 4.6), 1), Wait(30),
                Swift("model", 3.0), Wait(10), Drag(vec3(4.0, 14.0, 4.6), vec3(4.0, 14.0, 0.6), 44), Wait(40), Tap(Key::B, Modifiers::NONE), Wait(4)]);
            // every stroke gets its answer at once, so one sees lamp after lamp join in; for pictures the brush is as wide as they are, so its light fills them.
            // One picture first, its light nudged by hand while it is well in view (more of it would break the flow); then the spheres, as long as people and plinths aren't in the way, the far ones first
            let picture = |y: f32| [Go(vec3(0.05, y - 0.15, 1.85), 10), Drag(vec3(0.05, y - 0.15, 1.85), vec3(0.05, y + 0.15, 1.85), 22), Final, Wait(8)]; let brush = |k| (0..PICTURE).map(move |_| Tap(k, Modifiers::NONE));
            all.push(Final); all.extend(brush(Key::CloseBracket)); all.extend(picture(4.4));
            all.extend([Swift("nudge", 1.0), Toward("Pool 2", 14), Sway(|t| nudge(4.4, t), 48), Final, Swift("rest", 3.0), Wait(4)]); all.extend(brush(Key::OpenBracket));
            for (x, y, z, r) in [(5.9, 11.6, 1.13, 0.33), (5.4, 8.6, 0.95, 0.6), (2.4, 10.6, 1.39, 0.19), (5.6, 4.6, 1.36, 0.21), (2.6, 6.7, 1.35, 0.45)] { let c = vec3(x + 0.45 * r, y - 0.5 * r, z + 0.74 * r); all.extend([Go(c, 10), Drag(c, c + vec3(0.12, 0.05, 0.0), 18), Drag(c + vec3(0.12, 0.05, 0.0), c, 18), Final, Wait(8)]); }
            all.extend(brush(Key::CloseBracket)); for y in [1.9, 6.8, 9.2, 11.8] { all.extend(picture(y)); }
            all.extend([Go(vec3(4.0, 7.0, 40.0), 2), Final, Wait(4),
                Swift("dive", 1.0), Wait(260), Cut, Wait(5)]); all.extend(states()); }
        // any painting, as it was saved
        "film-open" => all.extend([Tap(Key::O, cmd), Wait(60), Ready, Wait(120), Tap(Key::Enter, Modifiers::NONE), Wait(5), Final, Wait(60), Lens(24.0), Barless, Fly([-1.5708, 0.0, 4.1, 3.25, 3.4, 1.6], 1), Go(vec3(3.3, 5.0, 3.9), 2), Wait(40), Roll("open"), Fly([-1.5708, 0.0, 3.6, 3.25, 3.4, 1.6], 180), Wait(180), Cut, Wait(5)]),
        // Axel's painting: a slow look round it, then the lux
        "film-last" => all.extend([Tap(Key::O, cmd), Wait(60), Ready, Wait(200), Darker(0.12), Tap(Key::B, Modifiers::NONE), Lens(24.0), Barless, Tap(Key::V, Modifiers::NONE), Fly([7.60, 0.03, 3.7, 3.2, 3.2, 1.5], 1), Wait(8), Go(vec3(3.25, 3.25, 40.0), 2), Wait(60),
            Roll("last"), Fly([7.431, 0.0386, 5.91, 3.286, 3.128, 1.715], 390), Wait(190), Tap(Key::V, Modifiers::NONE), Wait(660), Cut, Wait(5)]),
        // painting in the false colours, over the soft light of one wall, as in the cut of 23 s
        "film-false" => all.extend([Fly([-0.95, 0.1, 8.2, 3.0, 3.8, 1.9], 1), Click("Gradient"), Pull("Strength", -20.0, 0.0, 4), Drag(vec3(0.0, 2.6, 3.7), vec3(0.0, 2.6, 0.8), 30), Final, Wait(80), Click("Analysis"), Wait(60), Click("Brush"), Pull("Strength", 30.0, 0.0, 4), Pull("Size", 10.0, 0.0, 4), Barless, Go(vec3(1.2, 6.5, 1.5), 1), Wait(40),
            Roll("false"), Fly([-0.78, 0.13, 7.6, 3.0, 3.6, 1.8], 200), Wait(12), Drag(vec3(1.2, 6.5, 2.0), vec3(5.2, 6.5, 2.9), 43), Final, Wait(38), Go(vec3(3.45, 2.75, 2.1), 18), Drag(vec3(3.45, 2.75, 2.1), vec3(3.9, 2.72, 1.95), 23), Final, Wait(92), Cut, Wait(5)]),
        // the end of "hero" as three pictures for film/titles.py
        "film-visitors" => { all.extend([Tap(Key::O, cmd), Wait(60), Ready, Wait(200), Darker(0.12), Tap(Key::B, Modifiers::NONE), Barless, Go(vec3(30.0, 90.0, 3.0), 2), Wait(5), Fly([7.39, 0.03, 6.1, 3.3, 3.1, 1.7], 1), Wait(40)]); all.extend(states()); }
        "film-hero" => all.extend([Tap(Key::O, cmd), Wait(60), Ready, Wait(200), Darker(0.12), Tap(Key::B, Modifiers::NONE), Barless, Go(vec3(30.0, 90.0, 3.0), 2), Wait(5), Fly([7.10, 0.05, 6.5, 3.3, 3.1, 1.75], 1), Wait(20), Roll("hero"), Fly([7.39, 0.03, 6.1, 3.3, 3.1, 1.7], 270), Wait(420), Cut, Wait(5),
            Lens(24.0), Fly([1.30, 0.0, 3.0, 3.1, 3.4, 1.1], 1), Wait(40), Roll("near"), Fly([1.42, 0.0, 2.6, 3.1, 3.4, 1.1], 260), Wait(110), Tap(Key::V, Modifiers::NONE), Wait(160), Cut, Tap(Key::V, Modifiers::NONE), Wait(40),
            Fly([2.45, 0.03, 3.6, 3.3, 3.3, 1.35], 1), Wait(40), Roll("walker"), Fly([2.30, 0.03, 3.4, 3.3, 3.3, 1.35], 120), Wait(140), Cut, Wait(5)]),
        // painting in false colour, with the bars
        "film-ulux" => all.extend([Tap(Key::O, cmd), Wait(60), Ready, Wait(200), Darker(0.12), Tap(Key::B, Modifiers::NONE), Lens(24.0), Scale(0.82), Wait(5), Pull("Strength", 16.0, 0.0, 4), Tap(Key::V, Modifiers::NONE), Fly([1.45, 0.05, 4.4, 3.0, 3.2, 1.5], 1), Go(vec3(3.5, 3.95, 1.0), 1), Wait(60), Roll("ulux"), Fly([1.30, 0.05, 4.1, 3.0, 3.2, 1.5], 260), Wait(12), Drag(vec3(3.5, 3.95, 1.0), vec3(3.05, 3.9, 1.15), 50), Final, Wait(110), Cut, Wait(5)]),
        _ => {}
    }
    all.push(Quit); all
}
