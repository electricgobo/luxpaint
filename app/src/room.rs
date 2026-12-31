//! The room, the painting on its surfaces, and the brushes. No graphics and no engine in here.
use glam::{DVec3, Vec3, dvec3};
use crate::model::Model;
use serde::{Deserialize, Serialize};

/// What the room is like: everything the room options can change. The engine gets the same description.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Spec {
    pub width: f64, pub length: f64, pub height: f64, pub colours: [[f64; 3]; 6], pub gloss: [f64; 6],      // floor, ceiling, north, west, east, south
    pub panel: bool, pub glass: bool, pub things: Vec<Thing>,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub models: Vec<Model>,      // the shapes that came from files; a thing says which one by `figure`
}
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape { Box, Painting, Window, Ball, Person, Model }
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish { Matt, Metal, Glass }
/// Something that stands, lies or hangs in the room. x, y: its middle; z: its bottom; deg: turned by. A ball is w across.
/// Its id never changes, so its paint stays on it.
/// gloss: 0 matt to 1 like a mirror; only the picture shows it, the light is calculated as if it were matt.
/// A painting is a box without a back, and so is a window, whose front gives daylight (day: lumens per square metre). figure: which of the people, or of the models.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Thing { pub id: u32, pub shape: Shape, pub x: f64, pub y: f64, pub z: f64, pub w: f64, pub d: f64, pub h: f64, pub deg: f64, pub rgb: [f64; 3], pub look: Finish, pub gloss: f64, pub figure: usize, pub day: f64 }
pub const WHITE: [f64; 3] = [0.74; 3];
/// How much light the pane of a window sends back.
pub const PANE: [f64; 3] = [0.15; 3];
pub const PLAIN: Thing = Thing { id: 0, shape: Shape::Box, x: 0.0, y: 0.0, z: 0.0, w: 1.0, d: 1.0, h: 1.0, deg: 0.0, rgb: WHITE, look: Finish::Matt, gloss: 0.0, figure: 0, day: 0.0 };
impl Default for Thing { fn default() -> Self { PLAIN } }
impl Thing {
    pub fn axes(&self) -> (DVec3, DVec3) { let (s, c) = self.deg.to_radians().sin_cos(); (dvec3(c, s, 0.0), dvec3(-s, c, 0.0)) }
    /// Whether it is made of triangles, each with one value of light.
    pub fn mesh(&self) -> bool { matches!(self.shape, Shape::Person | Shape::Model) }
    /// Whether it hangs flat on a wall.
    pub fn flat(&self) -> bool { matches!(self.shape, Shape::Painting | Shape::Window) }
    /// How far it reaches from its middle in a level direction.
    pub fn reach(&self, n: DVec3) -> f64 { let (u, v) = self.axes(); if self.shape == Shape::Ball { self.w / 2.0 } else { u.dot(n).abs() * self.w / 2.0 + v.dot(n).abs() * self.d / 2.0 } }
    /// Whether a point seen from above lies on it.
    pub fn under(&self, x: f64, y: f64) -> bool { let (u, v) = self.axes(); let p = dvec3(x - self.x, y - self.y, 0.0); if self.shape == Shape::Ball { p.length() < self.w / 2.0 } else { u.dot(p).abs() <= self.w / 2.0 && v.dot(p).abs() <= self.d / 2.0 } }
    fn surface(&self) -> f64 { match self.shape { Shape::Box => 2.0 * (self.w * self.d + self.w * self.h + self.d * self.h), Shape::Painting | Shape::Window => self.w * self.h, Shape::Ball => std::f64::consts::PI * self.w * self.w, Shape::Person | Shape::Model => 2.0 } }
    /// Whether a painting or a window hangs on this thing.
    pub fn holds(&self, q: &Thing) -> bool { let (_, v) = q.axes(); q.flat() && self.shape == Shape::Box && q.id != self.id && q.z < self.z + self.h && q.z + q.h > self.z && { let p = dvec3(q.x, q.y, 0.0) + v * (q.d / 2.0 + 0.01); self.under(p.x, p.y) } }
}
impl Spec {
    /// The same room, all matt and at night: what stays when only gloss and daylight change.
    pub fn dull(&self) -> Spec { let mut s = self.clone(); s.gloss = [0.0; 6]; for t in &mut s.things { t.gloss = 0.0; t.day = 0.0; } s }
    /// Without the models that are no longer used.
    pub fn tidy(&self) -> Spec {
        let mut s = self.clone(); s.models.clear(); for t in s.things.iter_mut().filter(|t| t.shape == Shape::Model) { let Some(m) = self.models.get(t.figure) else { continue }; t.figure = s.models.iter().position(|q| q == m).unwrap_or_else(|| { s.models.push(m.clone()); s.models.len() - 1 }); } s
    }
    /// How many triangles the models in the room have together.
    pub fn triangles(&self) -> usize { self.things.iter().filter(|t| t.shape == Shape::Model).filter_map(|t| self.models.get(t.figure)).map(Model::count).sum() }
    /// How bright each window is.
    pub fn days(&self) -> Vec<f64> { self.things.iter().filter(|t| t.shape == Shape::Window).map(|t| t.day).collect() }
    pub fn thing(&self, id: u32) -> Option<&Thing> { self.things.iter().find(|t| t.id == id) }
    /// Everything that stands on a thing, and on that, and so on: it moves along.
    pub fn riders(&self, id: u32) -> Vec<u32> {
        let mut all = vec![id]; let mut k = 0;
        while k < all.len() { let Some(t) = self.thing(all[k]).copied() else { break }; k += 1;
            for q in &self.things { if !all.contains(&q.id) && (t.holds(q) || !q.flat() && (q.z - t.z - t.h).abs() < 0.011 && t.under(q.x, q.y)) { all.push(q.id); } } }
        all.remove(0); all
    }
    /// Keeps a thing inside the room, whatever its size and turn.
    pub fn inside(&self, t: &mut Thing) {
        if t.shape == Shape::Ball { t.w = t.w.min(self.height).min(self.width).min(self.length); t.d = t.w; t.h = t.w; }
        if t.shape == Shape::Model { let k = (self.height / t.h).min(self.width.min(self.length) / t.w.max(t.d)).min(1.0); (t.w, t.d, t.h) = (t.w * k, t.d * k, t.h * k); }      // never out of shape
        t.h = t.h.min(self.height); t.z = t.z.clamp(0.0, self.height - t.h);
        let (a, b) = (t.reach(DVec3::X).min(self.width / 2.0), t.reach(DVec3::Y).min(self.length / 2.0)); t.x = t.x.clamp(a, self.width - a); t.y = t.y.clamp(b, self.length - b);
    }
}
/// Ten standing people, each a list of triangle corners around the place where they stand, looking to the front.
pub fn people() -> &'static [Vec<[f64; 3]>] {
    static PEOPLE: std::sync::OnceLock<Vec<Vec<[f64; 3]>>> = std::sync::OnceLock::new();
    PEOPLE.get_or_init(|| serde_json::from_str::<Vec<Vec<f64>>>(include_str!("../people.json")).expect("people.json").iter().map(|m| m.chunks(3).map(|p| [p[0], p[1], p[2]]).collect()).collect())
}
/// The thing a surface belongs to.
pub fn owner(surface: &str) -> Option<u32> { let s = surface.split('_').next()?; s.strip_prefix("box").or(s.strip_prefix("ball")).or(s.strip_prefix("person")).or(s.strip_prefix("model")).or(s.strip_prefix("bounds"))?.parse().ok() }
impl Default for Spec {
    /// A white room with a ball in the middle and a woman in the far corner, for scale. The back wall, 6.5 x 4 m, is a golden rectangle.
    fn default() -> Self { Self { width: 6.5, length: 6.5, height: 4.0, things: vec![Thing { id: 1, shape: Shape::Person, x: 5.7, y: 5.7, w: 0.6, d: 0.4, h: 1.8, deg: -35.0, figure: 1, ..PLAIN }, 
        Thing { id: 2, shape: Shape::Ball, x: 3.25, y: 3.25, w: 1.2, d: 1.2, h: 1.2, ..PLAIN }], ..Self::cornell() } }
}
impl Spec {
    /// The test room of radianceWeb, a Cornell box. The tests and the self-test use it.
    pub fn cornell() -> Self { Self { width: 5.56, length: 5.59, height: 5.49, colours: [[0.55; 3], WHITE, WHITE, WHITE, WHITE, WHITE], gloss: [0.0; 6], panel: false, glass: false, models: vec![], things: vec![
        Thing { id: 1, shape: Shape::Box, x: 3.705, y: 1.69, z: 0.0, w: 1.67, d: 1.67, h: 1.65, deg: -17.0, ..PLAIN }, Thing { id: 2, shape: Shape::Box, x: 1.875, y: 3.51, z: 0.0, w: 1.65, d: 1.67, h: 3.30, deg: 17.2, ..PLAIN }] } }
}

/// Something solid: middle x, y, width, depth, top, turned by degrees, bottom, reflectance.
struct Solid { name: String, flat: bool, x: f64, y: f64, w: f64, d: f64, top: f64, deg: f64, low: f64, shade: DVec3, kind: Kind }

#[derive(Clone, Copy, PartialEq, Debug)]
/// Metal and Mirror (a ball of metal) hold light like matt ones but show reflections. Bounds: a box around a person or a part of one, so rays that miss it can skip the triangles behind it in the list.
pub enum Kind { Matt, Gloss, Glass, Ball, Metal, Mirror, Window, Bounds }              // Ball: corner = middle, length of u = radius; its patches run around and from pole to pole

#[derive(Clone)]
pub struct Rect {
    pub name: String,
    pub corner: Vec3, pub u: Vec3, pub v: Vec3, pub n: Vec3,
    pub kind: Kind, pub tri: bool, pub gloss: f32, pub reflectance: Vec3, pub start: usize, pub nu: usize, pub nv: usize,
}

impl Rect {
    pub fn paintable(&self) -> bool { matches!(self.kind, Kind::Matt | Kind::Ball) }
    /// A triangle of a model: light runs over its edges.
    pub fn smooth(&self) -> bool { self.tri && self.name.starts_with("model") }
    pub fn lit(&self) -> bool { matches!(self.kind, Kind::Matt | Kind::Ball | Kind::Metal | Kind::Mirror | Kind::Window) }
    /// A way across this surface, turned to the nearest of eight directions: along its edges or at 45 degrees. On round things it stays as it is.
    pub fn eighth(&self, way: Vec3) -> Vec3 {
        if self.tri || matches!(self.kind, Kind::Ball | Kind::Mirror) { return way; } let (u, v) = (self.u.normalize(), self.v.normalize()); let (x, y) = (way.dot(u), way.dot(v));
        let step = std::f32::consts::FRAC_PI_4; let (s, c) = ((y.atan2(x) / step).round() * step).sin_cos(); (u * c + v * s) * (x * c + y * s)
    }
    fn facing(&self, p: Vec3) -> Vec3 { if matches!(self.kind, Kind::Ball | Kind::Mirror) { (p - self.corner).normalize() } else { self.n } }
    /// Distance along the ray, only where the ray meets the front (glass: either side).
    pub fn hit(&self, o: Vec3, d: Vec3) -> Option<f32> {
        if self.kind == Kind::Bounds { return None; }
        if matches!(self.kind, Kind::Ball | Kind::Mirror) {
            let (q, a) = (o - self.corner, d.length_squared()); let near = -q.dot(d) / a; let root = self.u.length_squared() - (q + d * near).length_squared();      // from the nearest point, so it stays exact for an eye far away
            return (root > 0.0).then(|| near - (root / a).sqrt()).filter(|t| *t > 1e-4);
        }
        let facing = d.dot(self.n);
        if facing.abs() < 1e-7 || (facing > 0.0 && self.kind != Kind::Glass) { return None; }
        let t = (self.corner - o).dot(self.n) / facing;
        let p = o + d * t - self.corner;
        let (mut a, mut b) = (p.dot(self.u) / self.u.length_squared(), p.dot(self.v) / self.v.length_squared());
        if self.tri { let (uu, uv, vv) = (self.u.length_squared(), self.u.dot(self.v), self.v.length_squared()); let k = 1.0 - uv * uv / (uu * vv); (a, b) = ((a - b * uv / uu) / k, (b - a * uv / vv) / k); }      // the sides of a triangle aren't square to each other
        (t > 1e-4 && !(self.tri && a + b > 1.0) && (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b)).then_some(t)
    }
}

#[derive(Clone)]
pub struct Room { pub rects: Vec<Rect>, pub size: Vec3, pub pos: Vec<Vec3>, pub normal: Vec<Vec3>, #[allow(dead_code)] buried: Vec<bool>, shut: Vec<bool>, /** something less than a centimetre in front: nobody sees it, and no light is worked out there, as behind a picture */ dark: Vec<bool> }

#[derive(Clone, Copy, Debug)]
pub struct Hit { pub rect: usize, pub p: Vec3, pub n: Vec3 }

impl Room {
    /// Builds the room. engine/room.py does the same for the engine; a test below compares the two.
    pub fn build(spec: &Spec) -> Self {
        let (w, d, h) = (spec.width, spec.length, spec.height);
        // bigger or fuller rooms get bigger patches, in steps of 10 %, so that paint isn't moved to new patches with every small change
        let surface = 2.0 * (w * d + w * h + d * h) + spec.things.iter().map(Thing::surface).sum::<f64>(); let patch = 0.06 * 1.1f64.powi((((surface / 240.0).ln() / 2.0 / 1.1f64.ln() - 1e-9).ceil() as i32).max(0));
        let grey = DVec3::splat; let shade = |k: usize| DVec3::from(spec.colours[k]);
        let (o, ex, ey, ez) = (DVec3::ZERO, dvec3(w, 0.0, 0.0), dvec3(0.0, d, 0.0), dvec3(0.0, 0.0, h));
        let mut faces: Vec<(String, DVec3, DVec3, DVec3, DVec3, Kind)> = vec![("floor".into(), o, ex, ey, shade(0), Kind::Matt), ("ceiling".into(), ez, ey, ex, shade(1), Kind::Matt), ("north".into(), ey, ex, ez, shade(2), Kind::Matt), ("west".into(), o, ey, ez, shade(3), Kind::Matt), ("east".into(), ex, ez, ey, shade(4), Kind::Matt), ("south".into(), o, ez, ex, shade(5), Kind::Matt)];

        let (x, y) = (w / 5.56, d / 5.59);                          // panel and glass keep their place in proportion
        let solids: Vec<Solid> = spec.things.iter().filter(|t| (t.shape == Shape::Box || t.flat()) && t.look != Finish::Glass).map(|t| Solid { name: format!("box{}", t.id), flat: t.flat(), x: t.x, y: t.y, w: t.w, d: t.d, top: t.z + t.h, deg: t.deg, low: t.z, shade: t.rgb.into(), kind: if t.shape == Shape::Window { Kind::Window } else if t.look == Finish::Metal { Kind::Metal } else { Kind::Matt } }).collect();
        let mut panes = vec![];
        for t in spec.things.iter().filter(|t| t.look == Finish::Glass && t.shape == Shape::Box) { let (u, v) = t.axes(); let (u, v, z) = (u * t.w, v * t.d, DVec3::Z * t.h); let o = dvec3(t.x, t.y, t.z) - u / 2.0 - v / 2.0;
            for (side, c, u, v) in [("top", o + z, u, v), ("front", o, u, z), ("back", o + v, z, u), ("left", o, z, v), ("right", o + u, v, z)] { panes.push((format!("box{}_{side}", t.id), c, u, v)); } }
        for b in &solids {
            let (sin, cos) = b.deg.to_radians().sin_cos(); let (u, v, z) = (dvec3(cos, sin, 0.0) * b.w, dvec3(-sin, cos, 0.0) * b.d, dvec3(0.0, 0.0, b.top - b.low));
            let at = |i: f64, j: f64| dvec3(b.x, b.y, b.low) + u * (i / 2.0) + v * (j / 2.0);
            let mut face = |side: &str, c, u, v| faces.push((format!("{}_{side}", b.name), c, u, v, b.shade, b.kind));
            face("top", at(-1.0, -1.0) + z, u, v); face("front", at(-1.0, -1.0), u, z);
            if !b.flat { face("back", at(-1.0, 1.0), z, u); }
            face("left", at(-1.0, -1.0), z, v); face("right", at(1.0, -1.0), v, z);
            if b.low > 0.0 { face("under", at(-1.0, -1.0), v, u); }
        }

        for b in &solids {                                       // each box in a box around it, for the rays
            let at = faces.iter().position(|f| f.0.starts_with(&format!("{}_", b.name))).unwrap(); let n = faces[at..].iter().take_while(|f| f.0.starts_with(&format!("{}_", b.name))).count(); let (s, c) = b.deg.to_radians().sin_cos();
            let e = dvec3((c * b.w).abs() + (s * b.d).abs(), (s * b.w).abs() + (c * b.d).abs(), 0.0) / 2.0 + DVec3::splat(1e-3);
            faces.insert(at, (b.name.replace("box", "bounds"), dvec3(b.x, b.y, b.low) - e, dvec3(b.x, b.y, b.top) + e, dvec3(n as f64, 0.0, 0.0), grey(0.0), Kind::Bounds));
        }
        for t in spec.things.iter().filter(|t| t.shape == Shape::Ball) { let r = t.w / 2.0; faces.push((format!("ball{}", t.id), dvec3(t.x, t.y, t.z + r), dvec3(r, 0.0, 0.0), dvec3(0.0, 0.0, r), t.rgb.into(), if t.look == Finish::Metal { Kind::Mirror } else { Kind::Ball })); }
        let people = people();
        for who in spec.things.iter().filter(|t| t.mesh() && (t.shape == Shape::Person || t.figure < spec.models.len())) {
            let model = who.shape == Shape::Model; let f = if model { who.figure } else { who.figure % people.len() }; let body: Vec<DVec3> = if model { spec.models[f].points().map(|p| p * dvec3(who.w, who.d, who.h)).collect() } else { people[f].iter().map(|m| DVec3::from(*m)).collect() }; let kind = if model { "model" } else { "person" }; let (s, c) = who.deg.to_radians().sin_cos(); let at: Vec<DVec3> = body.iter().map(|m| dvec3(m.x * c - m.y * s + who.x, m.x * s + m.y * c + who.y, m.z + who.z)).collect();
            // boxes within boxes, each followed by its triangles: the file is sorted so that every half lies close together
            fn nest(at: &[DVec3], first: usize, whole: usize, above: usize, out: &mut Vec<(Option<usize>, DVec3, DVec3, DVec3)>) {
                let (low, high) = at.iter().fold((at[0], at[0]), |(a, b), p| (a.min(*p), b.max(*p))); let here = out.len(); out.push((None, low, high, DVec3::ZERO)); let n = at.len() / 3;
                if n > 8 { let h = n / 2; nest(&at[..3 * h], first, whole, n, out); nest(&at[3 * h..], first + h, whole, n, out); } else { for (i, t) in at.chunks(3).enumerate() { out.push((Some(first + i), t[0], t[1] - t[0], t[2] - t[0])); } }
                // y: the whole person; z: a part of at most 20 triangles, which stands for them in blurred reflections
                out[here].3 = dvec3((out.len() - here - 1) as f64, (n == whole) as u32 as f64, (n <= 20 && above > 20) as u32 as f64);
            }
            let mut parts = vec![]; nest(&at, 0, at.len() / 3, usize::MAX, &mut parts);
            for (i, a, b, c) in parts { faces.push(match i { Some(i) => (format!("{kind}{}_{f}_{i:03}", who.id), a, b, c, who.rgb.into(), Kind::Matt), None => (format!("bounds{}", who.id), a, b, c, who.rgb.into(), Kind::Bounds) }); }
        }

        let rect = |name: String, c: DVec3, u: DVec3, v: DVec3, kind, reflectance: DVec3, start, nu, nv| Rect { tri: name.starts_with("person") || name.starts_with("model"), gloss: 0.0, name, corner: c.as_vec3(), u: u.as_vec3(), v: v.as_vec3(), n: u.cross(v).normalize().as_vec3(), kind, reflectance: reflectance.as_vec3(), start, nu, nv };
        let pieces = |a: DVec3| (((a.length() / patch * 1e5).round() / 1e5 + 0.5).floor() as usize).max(1);
        let (mut rects, mut pos, mut normal) = (vec![], vec![], vec![]);
        for (name, c, u, v, shade, kind) in faces {
            if kind == Kind::Bounds { rects.push(Rect { n: Vec3::Z, ..rect(name, c, u, v, kind, shade, pos.len(), 0, 0) }); continue; }
            if name.starts_with("ball") {
                let steps = (((std::f64::consts::PI * u.x / patch * 1e5).round() / 1e5 + 0.5).floor() as usize).clamp(12, 48); let r = rect(name, c, u, v, kind, shade, pos.len(), 2 * steps, steps);
                for j in 0..r.nv { for i in 0..r.nu {
                    let ((s, k), (up, flat)) = (((i as f32 + 0.5) / r.nu as f32 * std::f32::consts::TAU).sin_cos(), (((j as f32 + 0.5) / r.nv as f32 - 0.5) * std::f32::consts::PI).sin_cos());
                    let n = Vec3::new(flat * k, flat * s, up); pos.push(r.corner + n * r.u.length()); normal.push(n);
                } }
                rects.push(r); continue;
            }
            let one = name.starts_with("person") || name.starts_with("model"); let r = rect(name, c, u, v, kind, shade, pos.len(), if one { 1 } else { pieces(u) }, if one { 1 } else { pieces(v) });
            if one { pos.push(r.corner + (r.u + r.v) / 3.0); normal.push(r.n); }
            else { for j in 0..r.nv { for i in 0..r.nu {
                pos.push(r.corner + r.u * ((i as f32 + 0.5) / r.nu as f32) + r.v * ((j as f32 + 0.5) / r.nv as f32)); normal.push(r.n);
            } } }
            rects.push(r);
        }
        let panel = (dvec3(3.4 * x, d - 0.02, 1.0), dvec3(1.6 * x.min(1.0), 0.0, 0.0), dvec3(0.0, 0.0, 2.0));
        // patches inside something solid or behind the panel can't be seen, so they can't be painted
        let within = |away: f32| -> Vec<bool> { pos.iter().zip(&normal).map(|(p, n)| { let p = (*p + *n * away).as_dvec3();
            let behind = spec.panel && p.y > panel.0.y && p.x > panel.0.x && p.x < panel.0.x + panel.1.x && p.z > panel.0.z && p.z < panel.0.z + panel.2.z;
            let outside = p.min_element() < 0.0 || p.x > w || p.y > d || p.z > h;
            behind || outside || solids.iter().any(|b| { let (s, c) = b.deg.to_radians().sin_cos(); let (dx, dy) = (p.x - b.x, p.y - b.y);
                (dx * c + dy * s).abs() < b.w / 2.0 - 1e-4 && (dy * c - dx * s).abs() < b.d / 2.0 - 1e-4 && p.z < b.top - 1e-4 && p.z > b.low + 1e-4 }) }).collect() }; let (buried, dark) = (within(1e-3), within(1e-2));
        let mut shut: Vec<bool> = buried; let buried = shut.clone(); for r in rects.iter().filter(|r| matches!(r.kind, Kind::Metal | Kind::Mirror | Kind::Window)) { shut[r.start..r.start + r.nu * r.nv].fill(true); }       // metal and windows can't be painted either
        if spec.panel { rects.push(rect("panel".into(), panel.0, panel.1, panel.2, Kind::Gloss, grey(0.9), 0, 0, 0)); }
        if spec.glass { rects.push(rect("glass".into(), dvec3(1.5 * x, 0.0, 0.0), dvec3(0.0, 2.0 * y.min(1.0), 0.0), dvec3(0.0, 0.0, 2.4), Kind::Glass, grey(1.0), 0, 0, 0)); }
        for (name, c, u, v) in panes { rects.push(rect(name, c, u, v, Kind::Glass, grey(1.0), 0, 0, 0)); }                         // glass comes last: it is drawn over the rest
        let mut room = Self { rects, size: dvec3(w, d, h).as_vec3(), pos, normal, buried, shut, dark }; room.polish(spec); room
    }
    /// Sets how glossy everything is. Nothing else about the room depends on that.
    pub fn polish(&mut self, spec: &Spec) {
        for (k, r) in self.rects.iter_mut().enumerate() { r.gloss = if k < 6 { spec.gloss[k] } else if r.tri { 0.0 } else { owner(&r.name).and_then(|id| spec.thing(id)).map_or(0.0, |t| t.gloss) } as f32; }
    }

    /// What the panes of the windows look like: as bright as a surface of their colour would be in this much light. Only for the picture, it is not light that falls on them.
    pub fn glow(&self, spec: &Spec, light: &mut [f32]) {
        for r in self.rects.iter().filter(|r| r.kind == Kind::Window && r.name.ends_with("_front")) { let day = owner(&r.name).and_then(|id| spec.thing(id)).map_or(0.0, |t| t.day) as f32; let e = crate::colour::tone(crate::colour::DAY) * day / r.reflectance.max(Vec3::splat(0.02));
            for v in light[3 * r.start..3 * (r.start + r.nu * r.nv)].chunks_mut(3) { for c in 0..3 { v[c] += e[c]; } } }
    }

    /// Where in the list people begin and end.
    pub fn people(&self) -> [f32; 4] { let of = |r: &Rect| r.kind == Kind::Bounds && r.v.y > 0.5; let last = self.rects.iter().rposition(of).map_or(0, |k| k + 1 + self.rects[k].v.x as usize); [self.rects.iter().position(of).unwrap_or(0) as f32, last as f32, 0.0, 0.0] }
    /// The light on the soft bodies that stand for people in blurred reflections: for each, seen from six sides (right, left,
    /// back, front, above, below), the patches it stands for and how much each counts.
    pub fn soft(&self) -> Vec<Vec<(usize, f32)>> {
        let mut all = vec![];
        for (k, b) in self.rects.iter().enumerate().filter(|(_, r)| r.kind == Kind::Bounds && r.v.z > 0.5) {
            let tri: Vec<&Rect> = self.rects[k + 1..k + 1 + b.v.x as usize].iter().filter(|r| r.tri).collect();
            for side in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
                let w: Vec<f32> = tri.iter().map(|r| r.u.cross(r.v).dot(side).max(0.0) + 1e-9).collect(); let sum: f32 = w.iter().sum(); all.push(tri.iter().zip(&w).map(|(r, w)| (r.start, w / sum)).collect());
            }
        }
        // then the light at the corners of models: what lies around each, as far as it faces nearly the same way, so that light runs smoothly over them. People keep their facets
        let key = |p: Vec3| (p * 2000.0).round().as_ivec3(); let mut around: std::collections::HashMap<(u32, glam::IVec3), Vec<&Rect>> = Default::default(); let tri: Vec<(u32, &Rect)> = self.rects.iter().filter(|r| r.smooth()).filter_map(|r| Some((owner(&r.name)?, r))).collect(); let ends = |r: &Rect| [r.corner, r.corner + r.u, r.corner + r.v];
        for (id, r) in &tri { for p in ends(r) { around.entry((*id, key(p))).or_default().push(r); } }
        for (id, r) in &tri { for p in ends(r) { let near: Vec<(usize, f32)> = around[&(*id, key(p))].iter().filter(|q| q.n.dot(r.n) > 0.77).map(|q| (q.start, q.u.cross(q.v).length() + 1e-9)).collect(); let sum: f32 = near.iter().map(|q| q.1).sum(); all.push(near.into_iter().map(|(k, w)| (k, w / sum)).collect()); } }
        all
    }

    /// A painting from another version of this room: every surface keeps its light, stretched to its new size.
    pub fn carry(&self, old: &Room, p: &Painting) -> Painting {
        let mut out = Painting::new(self);
        let known: std::collections::HashMap<&str, &Rect> = old.rects.iter().filter(|r| r.lit()).map(|r| (r.name.as_str(), r)).collect();
        for r in self.rects.iter().filter(|r| r.lit()) {
            let Some(q) = known.get(r.name.as_str()) else { continue };
            for j in 0..r.nv { for i in 0..r.nu {
                let (a, b) = (((i as f32 + 0.5) * q.nu as f32 / r.nu as f32) as usize, ((j as f32 + 0.5) * q.nv as f32 / r.nv as f32) as usize);
                let (to, from) = (r.start + j * r.nu + i, q.start + b.min(q.nv - 1) * q.nu + a.min(q.nu - 1));
                if !self.shut[to] { out.light[to] = p.light[from]; out.decided[to] = p.decided[from]; }
            } }
        }
        out
    }

    /// All patches that belong to a surface: a flat one alone, or the whole person.
    fn whole(&self, rect: usize) -> std::ops::Range<usize> {
        let r = &self.rects[rect]; if !r.tri { return r.start..r.start + r.nu * r.nv; }
        let who = owner(&r.name); let mut all = self.rects.iter().filter(|q| q.tri && owner(&q.name) == who); let first = all.next().unwrap().start; first..first + 1 + all.count()
    }

    /// The thing a surface belongs to; None for the room itself.
    pub fn thing_of(&self, rect: usize) -> Option<u32> { owner(&self.rects[rect].name) }

    /// What the eye meets first. Glass is looked through; the panel covers the wall but can't be painted.
    pub fn pick(&self, o: Vec3, d: Vec3) -> Option<Hit> { self.meet(o, d, false).filter(|h| self.rects[h.rect].paintable()) }
    /// The same, but metal counts too, and if asked for also things of glass.
    pub fn meet(&self, o: Vec3, d: Vec3, glass: bool) -> Option<Hit> {
        let (rect, t) = self.along(o, d).filter(|(_, r)| r.kind != Kind::Glass || (glass && r.name != "glass" && d.dot(r.n) < 0.0))
            .filter_map(|(i, r)| r.hit(o, d).map(|t| (i, t))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let p = o + d * t; Some(Hit { rect, p, n: self.rects[rect].facing(p) })
    }

    /// The surfaces a line of sight can meet: what lies in a box that it misses is left out. Nearly everything in a room full of people (Axel, 31 December 2026: turning the view stuttered).
    fn along(&self, o: Vec3, d: Vec3) -> impl Iterator<Item = (usize, &Rect)> {
        let way = d.recip(); let mut i = 0; std::iter::from_fn(move || loop {
            let r = self.rects.get(i)?; i += 1; if r.kind != Kind::Bounds { return Some((i - 1, r)); }
            let (a, b) = ((r.corner - 1e-3 - o) * way, (r.u + 1e-3 - o) * way); if a.min(b).max_element().max(0.0) > a.max(b).min_element() { i += r.v.x as usize; }
        })
    }
    pub fn hidden(&self, eye: Vec3, p: Vec3) -> bool {
        let d = p - eye; let most = 1.0 - 0.016 / d.length().max(0.02);
        self.along(eye, d).any(|(_, r)| r.kind != Kind::Glass && r.hit(eye, d).is_some_and(|t| t < most))
    }
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Mode { Add, Subtract, Undecide }

/// Light in lux on every patch, and how much the painter has decided there (0 = undecided).
#[derive(Clone, PartialEq)]
pub struct Painting { pub light: Vec<f32>, pub decided: Vec<f32> }

impl Painting {
    pub fn new(room: &Room) -> Self { Self { light: vec![0.0; room.pos.len()], decided: vec![0.0; room.pos.len()] } }

    /// sure: how soon a faint touch counts as a full decision; 1 fades as softly as the light itself.
    fn touch(&mut self, i: usize, amount: f32, lux: f32, sure: f32, mode: Mode) {
        match mode {
            Mode::Add => { self.light[i] += lux * amount; self.decided[i] = self.decided[i].max((amount * sure).min(1.0)); }
            Mode::Subtract => { self.light[i] = (self.light[i] - lux * amount).max(0.0); self.decided[i] = self.decided[i].max((amount * sure).min(1.0)); }
            Mode::Undecide => {
                self.decided[i] *= 1.0 - amount;
                self.light[i] *= 1.0 - amount;
                if self.decided[i] < 0.02 { self.decided[i] = 0.0; self.light[i] = 0.0; }
            }
        }
    }

    /// One soft dab. The spray comes from just above the surface, so it wraps into corners but not through things. Where a surface turns
    /// away from the spray the light thins out: a hard end there shows the patches as steps, on balls most of all. And a brush is never
    /// finer than the patches can show without steps.
    pub fn dab(&mut self, room: &Room, hit: &Hit, radius: f32, lux: f32, flow: f32, mode: Mode) {
        let nozzle = hit.p + hit.n * (0.35 * radius).min(0.5);
        for r in &room.rects {
            let cell = if r.tri || r.nu * r.nv == 0 { 0.0 } else if r.kind == Kind::Ball { std::f32::consts::PI * r.u.length() / r.nv as f32 } else { (r.u.length() / r.nu as f32).max(r.v.length() / r.nv as f32) };
            let wide2 = radius * radius + 2.0 * cell * cell; let flow = flow * radius / wide2.sqrt();
            for i in r.start..r.start + r.nu * r.nv {
                let d2 = room.pos[i].distance_squared(hit.p) / wide2; if d2 >= 1.0 || room.shut[i] { continue; }
                let to = nozzle - room.pos[i]; let turned = (room.normal[i].dot(to) / to.length().max(1e-6) / 0.25).clamp(0.0, 1.0); if turned <= 0.0 { continue; }
                let f = (1.0 - d2) * (1.0 - d2) * turned * turned * (3.0 - 2.0 * turned);
                // the whole footprint counts as decided at once, while the light builds up softly
                self.touch(i, f * flow, lux, 8.0, mode);
                if mode != Mode::Undecide { self.decided[i] = self.decided[i].max((f * 4.0).min(1.0)); }
            }
        }
    }

    /// Softens what is painted under the brush: every patch moves towards the average of its neighbours on the same surface
    /// (on a person: of the triangles nearby). Even light stays as it is, and nothing appears where nothing was near.
    /// real: the light on show (red, green, blue) and the painting it belongs to. Then what one sees gets softer, light minus that painting plus this one, and the painting becomes what one sees.
    pub fn blur(&mut self, room: &Room, hit: &Hit, radius: f32, amount: f32, real: Option<(&[f32], &mut Painting)>) {
        let real = real.filter(|r| r.0.len() == 3 * self.light.len()); let seen = |i: usize| real.as_ref().map_or(self.light[i], |(e, on)| (0.2126 * e[3 * i] + 0.7152 * e[3 * i + 1] + 0.0722 * e[3 * i + 2] + self.light[i] - on.light[i]).max(0.0));
        let nozzle = hit.p + hit.n * (0.35 * radius).min(0.5); let reach = |i: usize| { let d2 = room.pos[i].distance_squared(hit.p) / (radius * radius); (d2 < 1.0 && !room.shut[i] && room.normal[i].dot(nozzle - room.pos[i]) > 0.0).then_some((1.0 - d2) * (1.0 - d2)) };
        let mut new: Vec<(usize, f32, f32, f32)> = vec![]; let bell = |x: f32| (-0.5 * x * x).exp();
        for r in room.rects.iter().filter(|r| r.paintable() && !r.tri) {
            let round = r.kind == Kind::Ball; let (du, dv) = if round { (std::f32::consts::TAU * r.u.length() / r.nu as f32, std::f32::consts::PI * r.u.length() / r.nv as f32) } else { (r.u.length() / r.nu as f32, r.v.length() / r.nv as f32) };
            let (mut i0, mut i1, mut j0, mut j1) = (r.nu, 0, r.nv, 0); let mut under = vec![];
            for k in 0..r.nu * r.nv { if let Some(f) = reach(r.start + k) { let (i, j) = (k % r.nu, k / r.nu); (i0, i1, j0, j1) = (i0.min(i), i1.max(i), j0.min(j), j1.max(j)); under.push((i, j, f)); } }
            if under.is_empty() { continue; }
            let wide = (0.12 * radius).max(0.7 * du.max(dv)); let (ku, kv) = ((2.5 * wide / du).ceil() as i32, (2.5 * wide / dv).ceil() as i32); let (low, high) = ((j0 as i32 - kv).max(0) as usize, (j1 + kv as usize).min(r.nv - 1));
            // first along the rows, then along the columns
            let w = i1 - i0 + 1; let mut rows = vec![[0.0f32; 3]; w * (high - low + 1)];
            for j in low..=high { for i in i0..=i1 { let sum = &mut rows[(j - low) * w + i - i0]; for k in -ku..=ku {
                let at = i as i32 + k; let at = if round { at.rem_euclid(r.nu as i32) } else { at }; if at < 0 || at >= r.nu as i32 { continue; } let at = r.start + j * r.nu + at as usize; if room.shut[at] || room.dark[at] { continue; }
                let b = bell(k as f32 * du / wide); sum[0] += b * seen(at); sum[1] += b * self.decided[at]; sum[2] += b;
            } } }
            for (i, j, f) in under { let mut sum = [0.0f32; 3];
                for k in -kv..=kv { let at = j as i32 + k; if at < low as i32 || at > high as i32 { continue; } let b = bell(k as f32 * dv / wide); for (s, v) in sum.iter_mut().zip(rows[(at as usize - low) * w + i - i0]) { *s += b * v; } }
                if sum[2] > 0.0 { new.push((r.start + j * r.nu + i, f, sum[0] / sum[2], sum[1] / sum[2])); } }
        }
        let wide = (0.12 * radius).max(0.08); let mut k = 0;
        while k < room.rects.len() {
            if !room.rects[k].tri { k += 1; continue; } let body = room.whole(k); k += 1; while k < room.rects.len() && (room.rects[k].tri && body.contains(&room.rects[k].start) || room.rects[k].kind == Kind::Bounds) { k += 1; }
            for i in body.clone() { let Some(f) = reach(i) else { continue }; let mut sum = [0.0f32; 3];
                for q in body.clone() { let side = room.normal[i].dot(room.normal[q]).max(0.0); if side > 0.0 { let b = side * bell(room.pos[i].distance(room.pos[q]) / wide); sum[0] += b * seen(q); sum[1] += b * self.decided[q]; sum[2] += b; } }
                if sum[2] > 0.0 { new.push((i, f, sum[0] / sum[2], sum[1] / sum[2])); } }
        }
        let new: Vec<_> = new.into_iter().map(|(i, f, light, decided)| (i, f, light, decided, seen(i))).collect(); let mut on = real.map(|r| (r.0, r.1));
        for (i, f, light, decided, was) in new {
            let t = (f * amount).min(1.0); self.light[i] += (light - self.light[i]) * t; self.decided[i] = self.decided[i].max(self.decided[i] + (decided - self.decided[i]) * t);
            if let Some((e, on)) = &mut on {      // light of a lamp where nothing was painted counts too, as far as it really gets softer
                on.light[i] = 0.2126 * e[3 * i] + 0.7152 * e[3 * i + 1] + 0.0722 * e[3 * i + 2] + self.light[i] - (was + (light - was) * t); let c = ((light - was).abs() / (0.1 * light.max(was) + 1.0)).min(1.0); self.decided[i] = self.decided[i].max(t * c);
            }
        }
    }

    pub fn fill(&mut self, room: &Room, rect: usize, lux: f32, mode: Mode) {
        for i in room.whole(rect) { if !room.shut[i] { self.touch(i, 1.0, lux, 8.0, mode); } }
    }

    /// Full strength at `a`, fading to nothing at `b`, across one surface. It fades into what was there: the far end stays undecided, not black.
    pub fn gradient(&mut self, room: &Room, a: &Hit, b: Vec3, lux: f32, mode: Mode) {
        let d = b - a.p;
        let len2 = d.length_squared().max(1e-4);
        for i in room.whole(a.rect) {
            if room.shut[i] { continue; }
            let t = 1.0 - ((room.pos[i] - a.p).dot(d) / len2).clamp(0.0, 1.0);
            self.touch(i, t * t * (3.0 - 2.0 * t), lux, 1.0, mode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STELE: Thing = Thing { id: 3, shape: Shape::Box, x: 4.67, y: 3.7, z: 0.0, w: 0.3, d: 0.3, h: 1.5, deg: 0.0, ..PLAIN };
    const HEAD: Thing = Thing { id: 4, shape: Shape::Ball, z: 1.5, h: 0.3, ..STELE };
    const PERSON: Thing = Thing { id: 5, shape: Shape::Person, x: 0.75, y: 1.1, z: 0.0, w: 0.6, d: 0.4, h: 1.8, deg: 160.0, ..PLAIN };
    #[derive(Deserialize)] struct Face { name: String, corner: [f64; 3], u: [f64; 3], v: [f64; 3], reflectance: [f64; 3], start: usize, nu: usize, nv: usize }
    #[derive(Deserialize)] struct Other { surfaces: Vec<Face>, gloss: [[f64; 3]; 3], glass: [[f64; 3]; 3], hidden: usize }
    /// app/rooms/*.json is what engine/room.py makes of the same descriptions (written by app/rooms/export.sh).
    #[test]
    fn app_and_engine_build_the_same_rooms() {
        let specs = include_str!("../rooms/specs.txt"); let files = [include_str!("../rooms/room1.json"), include_str!("../rooms/room2.json"), include_str!("../rooms/room3.json"), include_str!("../rooms/room4.json"), include_str!("../rooms/room5.json")];
        assert_eq!(specs.lines().count(), files.len());
        for (spec, file) in specs.lines().zip(files) {
            let spec: Spec = serde_json::from_str(spec).unwrap(); let room = Room::build(&spec); let other: Other = serde_json::from_str(file).unwrap();
            let near = |a: Vec3, b: [f64; 3]| assert!(a.as_dvec3().distance(DVec3::from(b)) < 1e-5, "{a} {b:?} {spec:?}");
            let matt: Vec<&Rect> = room.rects.iter().filter(|r| r.lit()).collect(); assert_eq!(matt.len(), other.surfaces.len());
            for (a, b) in matt.iter().zip(&other.surfaces) {
                assert_eq!((&a.name, a.start, a.nu, a.nv), (&b.name, b.start, b.nu, b.nv)); near(a.corner, b.corner); near(a.u, b.u); near(a.v, b.v); near(a.reflectance, b.reflectance);
            }
            for (kind, on, b) in [(Kind::Gloss, spec.panel, other.gloss), (Kind::Glass, spec.glass, other.glass)] {
                let a = room.rects.iter().find(|r| r.kind == kind && matches!(r.name.as_str(), "panel" | "glass")); assert_eq!(a.is_some(), on);
                if let Some(a) = a { near(a.corner, b[0]); near(a.u, b[1]); near(a.v, b[2]); }
            }
            assert_eq!(room.buried.iter().filter(|b| **b).count(), other.hidden);
        }
    }
    #[test]
    fn painting_stays_on_its_surface_when_the_room_changes() {
        let room = Room::build(&Spec::cornell()); let mut p = Painting::new(&room); let h = floor_hit(&room, 4.6, 4.4); p.dab(&room, &h, 0.5, 100.0, 1.0, Mode::Add);
        assert!(room.carry(&room, &p) == p);
        let wide = Room::build(&{ let mut s = Spec { width: 8.0, ..Spec::cornell() }; s.things.push(PERSON); s }); let q = wide.carry(&room, &p); let k = (0..q.light.len()).max_by(|a, b| q.light[*a].total_cmp(&q.light[*b])).unwrap();
        assert!(wide.normal[k] == Vec3::Z && wide.pos[k].distance(Vec3::new(4.6 * 8.0 / 5.56, 4.4, 0.0)) < 0.15, "{}", wide.pos[k]);
    }
    fn floor_hit(room: &Room, x: f32, y: f32) -> Hit { room.pick(Vec3::new(x, y, 2.0), Vec3::NEG_Z).unwrap() }

    #[test]
    fn looking_down_meets_floor_and_blocks_and_never_the_ceiling() {
        let room = Room::build(&Spec::cornell()); let down = |x, y| room.pick(Vec3::new(x, y, 9.0), Vec3::NEG_Z).unwrap().p.z;     // from outside, through the ceiling's back
        assert!(down(5.1, 3.5).abs() < 1e-5 && (down(3.7, 1.7) - 1.65).abs() < 1e-5 && (down(1.9, 3.5) - 3.3).abs() < 1e-5);
    }
    #[test]
    fn panel_blocks_the_brush_glass_does_not_and_walls_are_open_from_behind() {
        let room = Room::build(&Spec { panel: true, glass: true, ..Spec::cornell() });
        assert!(room.pick(Vec3::new(4.4, 4.5, 2.0), Vec3::Y).is_none());
        assert!(room.pick(Vec3::new(2.5, 1.0, 1.2), Vec3::NEG_X).unwrap().p.x < 0.1);
        assert!(room.pick(Vec3::new(5.0, 3.0, 4.0), Vec3::NEG_Y).unwrap().p.y.abs() < 1e-5);          // the front is a wall
        assert!(room.pick(Vec3::new(5.0, -9.0, 4.0), Vec3::Y).unwrap().p.y > 5.0);                    // but not from outside
    }
    #[test]
    fn the_stele_carries_a_round_ball_that_can_be_painted() {
        let room = Room::build(&Spec { things: vec![STELE, HEAD], ..Spec::cornell() }); let h = room.pick(Vec3::new(4.67, 3.7, 4.0), Vec3::NEG_Z).unwrap(); assert!((h.p.z - 1.8).abs() < 1e-4 && h.n.z > 0.999);
        let side = room.pick(Vec3::new(5.4, 3.7, 1.65), Vec3::new(-3.0, 0.0, 0.0)).unwrap(); assert!((side.p.x - 4.82).abs() < 1e-4 && side.n.x > 0.999);
        let mut p = Painting::new(&room); p.dab(&room, &side, 0.2, 100.0, 1.0, Mode::Add); let r = &room.rects[side.rect]; let on = |i: usize| p.light[r.start + 6 * r.nu + i];
        assert!(on(0) > 50.0 && on(23) > 50.0 && on(12) == 0.0);                 // the light wraps around the seam and leaves the far side dark
    }
    #[test]
    fn what_stands_on_a_thing_rides_along_and_nothing_leaves_the_room() {
        let s = Spec { things: vec![STELE, HEAD, PERSON], ..Spec::cornell() }; assert_eq!((s.riders(3), s.riders(4), s.riders(5)), (vec![4], vec![], vec![]));
        let mut t = Thing { x: 9.0, y: -3.0, z: 7.0, w: 2.0, deg: 45.0, ..STELE }; s.inside(&mut t); let e = 2.3 / 2.0 / 2f64.sqrt();
        assert!((t.x - (5.56 - e)).abs() < 1e-9 && (t.y - e).abs() < 1e-9 && (t.z + t.h - 5.49).abs() < 1e-9);
        let room = Room::build(&s); let h = room.pick(Vec3::new(4.67, 3.7, 5.0), Vec3::NEG_Z).unwrap(); assert_eq!(room.thing_of(h.rect), Some(4)); assert_eq!(room.thing_of(0), None);
    }
    #[test]
    fn a_painting_goes_with_the_box_it_hangs_on_and_people_are_told_apart() {
        let cube = Thing { id: 1, x: 2.0, y: 2.0, ..PLAIN }; let art = Thing { id: 2, shape: Shape::Painting, x: 2.0, y: 1.475, z: 0.2, w: 0.6, d: 0.05, h: 0.6, ..PLAIN }; let far = Thing { id: 3, y: 0.5, ..art };
        let s = Spec { things: vec![cube, art, far, PERSON, Thing { id: 6, x: 4.0, figure: 3, ..PERSON }], ..Spec::cornell() }; assert_eq!(s.riders(1), vec![2]);
        let room = Room::build(&s); let top = |x: f32, y: f32| room.pick(Vec3::new(x, y, 5.0), Vec3::NEG_Z).and_then(|h| room.thing_of(h.rect).map(|t| (t, room.whole(h.rect).len()))); let (a, b) = (top(0.75, 1.1).unwrap(), top(4.0, 1.1).unwrap());
        assert_eq!((a.0, b.0), (5, 6)); assert!(a.1 > 300 && b.1 > 300 && room.rects.iter().filter(|r| r.name.starts_with("box2")).count() == 5);
    }
    #[test]
    fn gloss_is_only_a_matter_of_looks() {
        let mut s = Spec::cornell(); s.gloss[0] = 0.6; s.things[0].gloss = 0.3; let (a, b) = (Room::build(&s), Room::build(&s.dull())); assert!(s != s.dull() && s.dull() == Spec::cornell());
        assert!(a.pos == b.pos && a.shut == b.shut && a.rects[0].gloss == 0.6 && a.rects.iter().filter(|r| r.name.starts_with("box1_")).all(|r| r.gloss == 0.3) && b.rects.iter().all(|r| r.gloss == 0.0));
    }
    #[test]
    fn glass_things_are_looked_through_but_can_be_taken_hold_of() {
        let s = Spec { things: vec![Thing { id: 1, x: 2.0, y: 2.0, look: Finish::Glass, ..PLAIN }, Thing { id: 2, x: 4.0, y: 2.0, look: Finish::Metal, ..PLAIN }], ..Spec::cornell() }; let room = Room::build(&s); let down = |x| (Vec3::new(x, 2.0, 5.0), Vec3::NEG_Z);
        assert!(room.pick(down(2.0).0, down(2.0).1).unwrap().p.z.abs() < 1e-5 && room.pick(down(4.0).0, down(4.0).1).is_none()); assert_eq!(room.meet(down(2.0).0, down(2.0).1, true).and_then(|h| room.thing_of(h.rect)), Some(1));
    }
    #[test]
    fn dab_adds_subtracts_never_negative_and_undecide_returns_to_nothing() {
        let room = Room::build(&Spec::cornell()); let blank = Painting::new(&room); let mut p = blank.clone(); let h = floor_hit(&room, 4.4, 4.0);
        p.dab(&room, &h, 0.6, 100.0, 1.0, Mode::Add);
        assert!(p.light.iter().cloned().fold(0.0, f32::max) > 95.0);
        p.dab(&room, &h, 0.6, 500.0, 1.0, Mode::Subtract);
        assert!(p.light.iter().all(|&l| l >= 0.0) && p.decided.iter().any(|&d| d == 1.0));
        for _ in 0..400 { p.dab(&room, &h, 0.9, 0.0, 0.5, Mode::Undecide); }
        assert!(p == blank);
    }
    #[test]
    fn dab_on_the_floor_beside_the_block_leaves_its_top_and_the_floor_below_alone() {
        let room = Room::build(&Spec::cornell()); let mut p = Painting::new(&room);
        p.dab(&room, &floor_hit(&room, 5.0, 1.7), 1.6, 100.0, 1.0, Mode::Add);
        assert!(p.light.iter().any(|&l| l > 50.0));
        for (i, q) in room.pos.iter().enumerate() {                      // well inside the short block, which is turned by 17 degrees
            let inside = (q.x - 3.705).hypot(q.y - 1.69) < 0.8;
            if inside && (q.z == 0.0 || (q.z - 1.65).abs() < 1e-5) { assert_eq!(p.light[i], 0.0, "{q}"); }
        }
    }
    #[test]
    fn blur_softens_edges_and_leaves_even_light_and_darkness_alone() {
        let room = Room::build(&Spec { things: vec![PERSON], ..Spec::cornell() }); let floor = &room.rects[0]; let mut p = Painting::new(&room); let h = floor_hit(&room, 2.8, 2.8); let none = p.clone(); p.blur(&room, &h, 1.0, 1.0, None); assert!(p == none);
        for i in floor.start..floor.start + floor.nu * floor.nv { if room.pos[i].x < 2.8 { p.light[i] = 100.0; } p.decided[i] = 1.0; } let hard = p.clone(); for _ in 0..12 { p.blur(&room, &h, 1.0, 0.6, None); }
        let at = |q: &Painting, x: f32, y: f32| q.light[floor.start + (y / room.size.y * floor.nv as f32) as usize * floor.nu + (x / room.size.x * floor.nu as f32) as usize]; let steep = |q: &Painting| at(q, 2.74, 2.8) - at(q, 2.86, 2.8);
        assert!(steep(&hard) == 100.0 && steep(&p) < 25.0 && (at(&p, 2.0, 2.8) - 100.0).abs() < 0.5 && at(&p, 2.74, 0.5) == 100.0, "{} {}", steep(&p), at(&p, 2.0, 2.8));
        let sum = |q: &Painting| q.light.iter().sum::<f32>(); assert!((sum(&p) / sum(&hard) - 1.0).abs() < 0.01); assert!(p.light[floor.start + floor.nu * floor.nv..].iter().all(|v| *v == 0.0));
        let body = room.whole(room.rects.iter().position(|r| r.tri).unwrap()); let mut p = Painting::new(&room); let one = body.start + 40; p.light[one] = 100.0; let h = Hit { p: room.pos[one], n: room.normal[one], rect: 0 }; p.blur(&room, &h, 0.5, 1.0, None); assert!(p.light[one] < 90.0 && p.light[body].iter().filter(|v| **v > 0.0).count() > 3);
    }
    #[test]
    fn leaving_out_boxes_changes_nothing_one_sees() {
        let room = Room::build(&Spec { things: vec![PERSON, Thing { id: 7, x: 1.5, y: 1.5, deg: 30.0, ..crate::build::kit("Box") }, Thing { id: 8, x: 4.0, y: 1.2, ..crate::build::kit("Ball") }], ..Spec::cornell() }); let mut some = 0;
        for k in 0..4000 { let f = |m: f32| (k as f32 * m).fract(); let o = Vec3::new(f(0.618), f(0.414), f(0.732)) * room.size; let mut d = (Vec3::new(f(0.317), f(0.871), f(0.553)) - 0.5).normalize_or(Vec3::X); if k % 10 == 0 { d = Vec3::X; }
            let all = room.rects.iter().enumerate().filter(|(_, r)| r.kind != Kind::Glass).filter_map(|(i, r)| r.hit(o, d).map(|t| (i, t))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|h| h.0); let new = room.meet(o, d, false).map(|h| h.rect); assert_eq!(all, new, "{o} {d}"); some += new.is_some_and(|k| k > 5) as i32; }
        assert!(some > 50, "{some}");
    }
    #[test]
    fn blur_of_real_light_never_gets_darker_than_what_lies_around() {
        // far more was painted than the lamps give, with a hard edge: what one sees must stay between the darkest and the brightest place around
        let room = Room::build(&Spec::cornell()); let floor = &room.rects[0]; let n = room.pos.len(); let h = floor_hit(&room, 2.8, 2.8); let mut p = Painting::new(&room); let mut e = vec![0.0f32; 3 * n];
        for i in floor.start..floor.start + floor.nu * floor.nv { let inside = room.pos[i].x < 2.8; p.light[i] = if inside { 500.0 } else { 0.0 }; p.decided[i] = inside as u8 as f32; e[3 * i..3 * i + 3].fill(if inside { 80.0 } else { 20.0 }); }
        let mut on = p.clone(); for _ in 0..40 { p.blur(&room, &h, 1.0, 0.8, Some((&e, &mut on))); let all: Vec<f32> = (floor.start..floor.start + floor.nu * floor.nv).filter(|i| !room.shut[*i]).map(|i| e[3 * i] + p.light[i] - on.light[i]).collect(); assert!(all.iter().all(|v| *v > 19.9 && *v < 80.1)); }
        let at = |x: f32| floor.start + (2.8 / room.size.y * floor.nv as f32) as usize * floor.nu + (x / room.size.x * floor.nu as f32) as usize; let see = |x: f32| e[3 * at(x)] + p.light[at(x)] - on.light[at(x)]; assert!(see(2.74) - see(2.86) < 15.0 && (p.light[at(2.74)] - see(2.74)).abs() < 1.0 && p.light[at(0.4)] == 500.0, "{} {}", see(2.74), see(2.86));
    }
    #[test]
    fn a_way_across_a_wall_clicks_to_eight_directions() {
        let room = Room::build(&Spec::cornell()); let floor = &room.rects[0]; let vec3 = Vec3::new; let near = |a: Vec3, b: Vec3| assert!(a.distance(b) < 1e-5, "{a} {b}");
        near(floor.eighth(vec3(2.0, 0.3, 0.0)), vec3(2.0, 0.0, 0.0)); near(floor.eighth(vec3(-1.1, 0.9, 0.0)), vec3(-1.0, 1.0, 0.0)); near(room.rects[2].eighth(vec3(0.1, 0.0, -1.5)), vec3(0.0, 0.0, -1.5)); near(floor.eighth(Vec3::ZERO), Vec3::ZERO);
    }
    #[test]
    fn gradient_runs_from_full_to_nothing() {
        let room = Room::build(&Spec::cornell()); let mut p = Painting::new(&room); let a = floor_hit(&room, 0.5, 5.2);
        p.gradient(&room, &a, Vec3::new(5.2, 5.2, 0.0), 200.0, Mode::Add);
        let at = |x: f32| { let r = &room.rects[a.rect]; p.light[r.start + (5.2 / room.size.y * r.nv as f32) as usize * r.nu + (x / room.size.x * r.nu as f32) as usize] };
        assert!(at(0.2) > 199.0 && at(5.4) < 1.0 && at(2.0) > at(4.0));
    }
}
