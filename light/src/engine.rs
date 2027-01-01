//! Questions and answers: the same messages as engine/worker.py, described at its top. Real luminaires (IES files) are not part of this engine.
use crate::{bounce::dot, colour::{DAY, tone}, grab::*, lamps::*, light::{To, *}, refine::*, room::{Shape, Spec}, set::*, solver::nnls, space::Form};
use glam::{Vec3, vec3};
use serde_json::{Map, Value, json};

/// How much a light has to improve the picture, and how many there may be: few, balanced, close.
const DETAIL: [(f64, usize); 3] = [(0.06, 5), (0.02, 8), (0.006, 16)];
/// CALM: undecided surfaces are free, but with a slight wish to stay dark, so no glaring spots appear there. POOR: a light changed to another kind that misses more of its paint than this is no answer.
const CALM: f32 = 0.04; const POOR: f64 = 0.9;
const LIVE: Fine = Fine { sub: 1, along: 5 }; const BEST: Fine = Fine { sub: 4, along: 8 }; const LONG: Fine = Fine { sub: 2, along: 16 };
/// What is noted about a light changed by hand: its colour, off, its dimmer ("full"), and the rest untouched.
type Note = Map<String, Value>;
pub type Tell<'a> = &'a mut dyn FnMut(Value, &[f32]);

#[derive(Clone)] struct One { l: Light, k: f64, note: Note }
#[derive(Default)] struct Hand { part: String, nth: usize, was: To_, from: P, pool: P, mine: Vec<One>, rest: Vec<One>, held: usize, others: Vec<f32>, full: Vec<f32>, wish: (Vec<f32>, Vec<f32>), gone: Vec<f32>, new: Value }
#[derive(Clone, Copy)] struct To_(To); impl Default for To_ { fn default() -> Self { To_(To::Nothing) } }
pub struct Engine { pub world: World, places: (Vec<Vec3>, Vec<Vec3>, Vec<To>), windows: Vec<Lamp>, panes: Vec<Vec<f32>>, clear: bool, days: Vec<f64>, day: Vec<f32>, lum: Vec<f32>, known: Vec<(Light, bool, Vec<f32>)>, held: Vec<One>, hand: Hand, enough: bool, ready: bool, pub log: bool }

fn point(v: &Value) -> P { let g = |k: usize| v.get(k).and_then(Value::as_f64).unwrap_or(0.0); [g(0), g(1), g(2)] }
fn peak(v: &[f32]) -> f32 { v.iter().fold(0f32, |a, b| a.max(*b)) }
fn lum(c: &[f32]) -> Vec<f32> { c.chunks_exact(3).map(|c| bright([c[0], c[1], c[2]])).collect() }
fn off(n: &Note) -> bool { n.get("off").and_then(Value::as_bool).unwrap_or(false) }
fn kelvin(n: &Note) -> f64 { n.get("kelvin").and_then(Value::as_f64).unwrap_or(3000.0) }

impl Engine {
    pub fn new(spec: &Spec) -> Self { Self::after(spec, None) }
    /// The room after a change. If only things were moved, what they have nothing to do with is taken over; the answers are the same, but sooner.
    pub fn after(spec: &Spec, old: Option<Engine>) -> Self {
        let world = World::after(spec, old.map(|o| o.world)); let places = coarse_places(&world); let n = world.s.count();
        let windows: Vec<Lamp> = spec.things.iter().filter(|t| t.shape == Shape::Window).map(|t| { let (s, c) = t.deg.to_radians().sin_cos(); let far = t.d / 2.0 + 0.002; Lamp { open: 0.0, what: What::Pane, up: 0, at: vec3((t.x + s * far) as f32, (t.y - c * far) as f32, (t.z + t.h / 2.0) as f32), a: s as f32, b: -c as f32, c: t.w as f32, long: t.h as f32, slope: 0.0, tail: 0.0 } }).collect();
        let mut e = Self { world, places, windows, panes: vec![], clear: false, days: vec![], day: vec![0.0; 3 * n], lum: vec![0.0; n], known: vec![], held: vec![], hand: Hand::default(), enough: false, ready: false, log: false }; let days: Vec<f64> = spec.days(); e.shine(&days); e
    }
    /// Looks at small things while nothing else is to be done; true while there is more.
    pub fn idle(&mut self) -> bool { self.world.guess(12) || self.look() }
    /// The shadows of small things, a part at a time; true while there is more.
    fn look(&mut self) -> bool { if !self.ready { self.ready = !self.world.b.prepare(&self.world.s, 1500); } !self.ready }
    fn shine(&mut self, day: &[f64]) {
        let better = self.ready && !self.clear && !self.panes.is_empty(); if day == self.days && !better { return; } if better { self.panes.clear(); }      // the first daylight goes without the shadows of small things, so that the room is there at once
        self.days = day.to_vec(); let n = self.world.s.count(); self.day = vec![0.0; 3 * n];
        if day.iter().any(|d| *d > 0.0) && self.panes.is_empty() { self.clear = self.ready; let t = tone(DAY); for l in self.windows.clone() { let mut e = vec![]; self.world.s.direct(&l, &self.world.points, LONG, &mut e, None); let d: Vec<Vec<f32>> = (0..3).map(|c| e.iter().map(|e| e * t[c]).collect()).collect(); let p = self.together(&d, self.ready); self.panes.push(p); } }
        for (p, k) in self.panes.iter().zip(day) { for (d, p) in self.day.iter_mut().zip(p) { *d += *k as f32 * p; } } self.lum = lum(&self.day);
    }
    /// Direct light in one or three colours with all that bounces, as red, green and blue per patch.
    fn together(&self, d: &[Vec<f32>], fine: bool) -> Vec<f32> { let b = self.world.b.bounced(&self.world.s, d, fine); let n = d[0].len(); let mut out = vec![0f32; 3 * n]; for k in 0..n { for c in 0..3 { out[3 * k + c] = d[c % d.len()][k] + b[c][k]; } } out }
    /// The direct light of one light on every fine patch, at strength 1. The last ones are remembered.
    fn straight(&mut self, l: &Light, best: bool) -> Vec<f32> {
        if let Some(k) = self.known.iter().position(|(o, b, _)| o == l && (*b || !best)) { let e = self.known.remove(k); let f = e.2.clone(); self.known.push(e); return f; }
        let mut out = vec![0f32; self.world.s.count()]; let mut e = vec![]; for lamp in self.world.stage.lamps(l) { let fine = if !best { LIVE } else if lamp.length() > 0.0 { LONG } else { BEST }; self.world.s.direct(&lamp, &self.world.points, fine, &mut e, None); for (o, e) in out.iter_mut().zip(&e) { *o += e; } }
        if self.known.len() > 40 { self.known.remove(0); } self.known.push((l.clone(), best, out.clone())); out
    }
    /// The light of these lights as it is seen: in their colours, and without those switched off.
    fn lamplight(&mut self, all: &[One], best: bool, plain: bool) -> Vec<f32> {
        let n = self.world.s.count(); let on: Vec<&One> = all.iter().filter(|o| plain || !off(&o.note)).collect(); if on.is_empty() { return vec![0.0; 3 * n]; } let dyed = !plain && on.iter().any(|o| kelvin(&o.note) != 3000.0); let mut d = vec![vec![0f32; n]; if dyed { 3 } else { 1 }];
        for o in on { let f = self.straight(&o.l, best); let t = if dyed { tone(kelvin(&o.note) as f32).to_array() } else { [1.0; 3] }; for (c, d) in d.iter_mut().enumerate() { let k = o.k as f32 * t[c]; if k > 0.0 { for (d, f) in d.iter_mut().zip(&f) { *d += k * f; } } } }
        if best { while self.look() {} } self.together(&d, best)
    }
    fn picture(&mut self, all: &[One], best: bool) -> Vec<f32> { let mut e = self.lamplight(all, best, false); for (e, d) in e.iter_mut().zip(&self.day) { *e += d; } self.tidy(&mut e); e }
    /// Patches whose middle is hidden under something are dark, which shows as a jagged edge along its foot. For the picture they take the light of their open neighbours.
    fn tidy(&self, e: &mut [f32]) {
        let s = &self.world.s; for f in &s.faces { if f.form != Form::Flat || f.count() < 2 || f.range().all(|k| s.open[k]) { continue; } let (nu, nv) = (f.nu, f.nv); let mut know: Vec<bool> = f.range().map(|k| s.open[k]).collect();
            for _ in 0..5 { let was = know.clone(); for j in 0..nv { for i in 0..nu { let k = j * nu + i; if was[k] { continue; } let (mut sum, mut n) = ([0f32; 3], 0f32); for b in j.saturating_sub(1)..(j + 2).min(nv) { for a in i.saturating_sub(1)..(i + 2).min(nu) { let q = b * nu + a; if was[q] { n += 1.0; for c in 0..3 { sum[c] += e[3 * (f.start + q) + c]; } } } } if n > 0.0 { know[k] = true; for c in 0..3 { e[3 * (f.start + k) + c] = sum[c] / n; } } } } } }
    }

    /// The lights as the app gets them: one by one, in words, and to be handed back. The first `held` were changed by hand.
    fn told(&self, all: &[One], held: usize) -> Map<String, Value> {
        let st = &self.world.stage; let mut rows = vec![]; let mut words: Vec<String> = vec![];
        for (i, o) in all.iter().enumerate() {
            let l = &o.l; let lamps = st.lamps(l); let mut more = Map::new(); for k in ["kelvin", "off"] { if let Some(v) = o.note.get(k) { more.insert(k.into(), v.clone()); } } if let Some(f) = o.note.get("full").and_then(Value::as_f64) { more.insert("dim".into(), json!(o.k / f)); }
            if l.kind == Kind::Grid { more.insert("by".into(), json!(l.by)); } if l.kind == Kind::Run { more.insert("by".into(), json!([l.n, 1])); } if l.kind == Kind::Line { more.insert("open".into(), json!(l.t[4])); } if l.kind == Kind::Strip { more.insert("length".into(), json!(l.t[2])); if l.up < 2 { more.insert("fade".into(), json!(HALF * l.t[4] * l.t[1])); } } more.insert("lumens".into(), json!(o.k * lamps[0].lumens(st.lamp_z)));      // of one lamp; a line or a strip is one
            for (kind, what, at, aim, c) in st.drawn(l) { let n = (aim[0] * aim[0] + aim[1] * aim[1] + aim[2] * aim[2]).sqrt(); let mut r = more.clone(); r.extend(json!({ "of": i, "kind": kind, "at": at, "aim": aim.map(|a| a / n), "strength": o.k, "up": l.up, "held": i < held }).as_object().unwrap().clone()); r.insert(what.into(), json!(c)); rows.push(Value::Object(r)); }
        }
        for o in all { let l = &o.l; match l.kind { Kind::Run => words.push(format!("{} {} in a row", l.n, if l.up > 0 { "uplights" } else { "spots" })), Kind::Grid => words.push(format!("{} downlights in a grid", l.lamps_in())), Kind::Strip => words.push(format!("wallwasher, {:.1} m{}", l.t[2], ["", " on the floor", " on the wall, for the ceiling"][l.up as usize])), _ => {} } }
        for (kind, up, one, many) in [(Kind::Line, 0, "line", "lines"), (Kind::Line, 1, "line on the floor", "lines on the floor"), (Kind::Pendant, 0, "pendant", "pendants"), (Kind::Spot, 0, "spot", "spots"), (Kind::Spot, 1, "uplight", "uplights")] { let k = all.iter().filter(|o| o.l.kind == kind && o.l.up == up).count(); if k > 0 { words.push(format!("{k} {}", if k == 1 { one } else { many })); } }
        let plan: Vec<Value> = all.iter().enumerate().map(|(i, o)| if i < held { json!(["Held", o.k, o.l.pack(), o.note]) } else if o.l.asked { json!(["Asked", o.l.pack()]) } else { o.l.pack() }).collect();
        json!({ "lights": rows, "text": words.join("\n"), "plan": Value::Array(plan).to_string(), "shelf": [] }).as_object().unwrap().clone()
    }
    fn show(&mut self, id: &Value, stage: &str, t: Vec<Light>, q: Vec<f64>, best: bool, fits: bool, tell: Tell) {
        let held = self.held.len(); let mut all = self.held.clone(); all.extend(t.into_iter().zip(q).map(|(l, k)| One { l, k, note: Note::new() })); let e = self.picture(&all, best); let mut h = json!({ "kind": "answer", "id": id, "stage": stage, "fits": fits, "enough": self.enough }).as_object().unwrap().clone(); h.extend(self.told(&all, held)); tell(Value::Object(h), &e);
    }
    /// The lights of a plan, in its order: changed by hand or not, and None for what can't be read.
    fn recall(&self, plan: &Value, free: bool) -> Vec<(bool, One)> {
        let st = &self.world.stage; plan.as_array().map(|a| a.iter().filter_map(|e| { let a = e.as_array()?; let name = a.first()?.as_str()?; match name {
            "Held" => Some((true, One { l: st.free(&Light::from_plan(a.get(2)?)?), k: a.get(1)?.as_f64()?, note: a.get(3).and_then(Value::as_object).cloned().unwrap_or_default() })),
            _ => { let asked = name == "Asked"; let l = Light::from_plan(if asked { a.get(1)? } else { e })?; let mut l = if free { st.free(&l) } else { st.settle(st.fit(&l)) }; l.asked = asked; Some((false, One { l, k: 1.0, note: Note::new() })) } } }).collect()).unwrap_or_default()
    }

    /// One question, answered through `tell`, sometimes in several stages.
    pub fn ask(&mut self, head: &Value, data: &[f32], tell: Tell) {
        let n = self.world.s.count(); let id = &head["id"]; if let Some(d) = head["day"].as_array() { let d: Vec<f64> = d.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect(); self.shine(&d); }
        if let Some(r) = head.get("rules") { self.world.stage.rules = r.as_array().map(|a| a.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect()).unwrap_or_default(); }
        if head.get("to").is_some() { return self.drag(head, tell); }
        if head.get("tell").is_some() { let mut all: Vec<One> = self.recall(&head["plan"], false).into_iter().map(|a| a.1).collect(); for (o, k) in all.iter_mut().zip(head["strengths"].as_array().into_iter().flatten()) { o.k = k.as_f64().unwrap_or(1.0); } return tell(json!({ "kind": "told", "id": id, "lights": self.told(&all, 0)["lights"] }), &[]); }
        if data.len() < 2 * n { return tell(json!({ "kind": "failed", "id": id, "text": "The painting doesn't fit the room." }), &[]); } let part = |k: usize| data[k * n..(k + 1) * n].to_vec();
        if head.get("grab").is_some() { self.take(head, part(0), part(1)); match head["grab"]["part"].as_str() { Some("remove") => self.remove(head, tell), Some("set") => self.set(head, tell), Some("turn") => self.turn(head, tell), _ => {} } return; }
        let before = (data.len() >= 4 * n && head["plan"].as_array().is_some_and(|p| !p.is_empty())).then(|| (part(2), part(3))); self.solve(head, part(0), part(1), before, tell);
    }

    /// A small painted surface is as much a decision as a big one: large painted areas count less per square metre.
    fn fair(&self, decided: &[f32]) -> Vec<f32> {
        let s = &self.world.s; let mut out = vec![1f32; decided.len()]; for f in &s.faces { let sum: f32 = f.range().map(|k| s.area[k] * decided[k]).sum(); out[f.range()].fill(sum.max(0.3).powf(-0.5)); }
        let (mut a, mut b) = (0f64, 0f64); for k in 0..out.len() { let v = (s.area[k] * decided[k]) as f64; b += v; a += v * out[k] as f64; } let k = (a / b.max(1e-9)).max(1e-9) as f32; out.iter_mut().for_each(|v| *v /= k); out
    }
    /// The patches of a search for this painting, and how much each counts.
    fn measure(&self, decided: &[f32], was: Option<&[f32]>) -> (Set, Vec<f32>, Vec<f32>) {
        let w = &self.world; let on: Vec<bool> = decided.iter().enumerate().map(|(k, d)| *d > 0.02 || was.is_some_and(|w| w[k] > 0.02)).collect(); let set = Set::new(&w.s, &w.b, &w.points, &w.face, &on); let fair = self.fair(decided); let fine: Vec<f32> = (0..on.len()).map(|k| if w.s.open[k] { w.s.area[k] * (decided[k] * fair[k]).max(CALM) } else { 0.0 }).collect(); let sum = set.total(&fine); (set, fine, sum)
    }

    fn solve(&mut self, head: &Value, mut painting: Vec<f32>, decided: Vec<f32>, before: Option<(Vec<f32>, Vec<f32>)>, tell: Tell) {
        let id = head["id"].clone(); let n = painting.len(); let started = web_time::Instant::now(); let (mut before, was) = match before { Some((a, b)) => (Some(a), Some(b)), None => (None, None) }; let fresh_start = was.as_ref().is_some_and(|w| w.iter().all(|w| *w == 0.0)); let only = head.get("only").is_some_and(|o| !o.is_null() && o != &json!(false));
        let (held, keep): (Vec<_>, Vec<_>) = self.recall(&head["plan"], only).into_iter().partition(|a| a.0); self.held = held.into_iter().map(|h| h.1).collect(); let mut keep: Vec<Light> = keep.into_iter().map(|k| k.1.l).collect(); let asked: f64 = (0..n).map(|k| (painting[k] * decided[k]) as f64).sum(); let full = painting.clone(); let first = before.clone(); self.enough = false; let much = |p: &[f32]| (0..n).map(|k| (p[k] * decided[k]) as f64).sum::<f64>();
        if peak(&self.lum) > 0.0 {      // daylight is there anyway: lamps only for what is missing
            let fresh = |now: &[f32], old: Option<&Vec<f32>>| (0..n).map(|k| ((now[k] - old.map_or(0.0, |o| o[k])).max(0.0) * decided[k]) as f64).sum::<f64>(); let more = fresh(&painting, before.as_ref()); for (p, l) in painting.iter_mut().zip(&self.lum) { *p = (*p - l).max(0.0); } if let Some(b) = &mut before { for (p, l) in b.iter_mut().zip(&self.lum) { *p = (*p - l).max(0.0); } }
            self.enough = more > 1e-3 * asked && fresh(&painting, before.as_ref()) <= 0.05 * more; if much(&painting) <= 0.02 * asked { return self.show(&id, "final", vec![], vec![], true, true, tell); }
        }
        let (set, fine, weight) = self.measure(&decided, was.as_deref()); let m = set.len(); let mean = |v: &[f32]| { let mut o = set.total(&v.iter().zip(&fine).map(|(v, w)| v * w).collect::<Vec<_>>()); for (o, w) in o.iter_mut().zip(&weight) { *o /= w.max(1e-12); } o }; let any = |on: &dyn Fn(usize) -> bool| { let mut o = vec![false; m]; for k in 0..n { if on(k) { o[set.of[k] as usize] = true; } } o };
        let dec = { let mut o = set.total(&(0..n).map(|k| if self.world.s.open[k] { decided[k] * self.world.s.area[k] } else { 0.0 }).collect::<Vec<_>>()); for (o, a) in o.iter_mut().zip(&set.area) { *o /= a.max(1e-9); } o };
        if !self.held.is_empty() {      // their light is there already; Solve looks after the rest
            let w = &self.world; let items: Vec<Field> = self.held.iter().map(|o| w.field(&set, &o.l, 2)).collect(); let mut covered: Option<Vec<bool>> = None;
            if let (Some(b), Some(was), false) = (&before, &was, fresh_start) { let top = 1e-3 * peak(&painting); let changed = any(&|k| (painting[k] - b[k]).abs() > top || (decided[k] - was[k]).abs() > 0.02); covered = self.brighter(&set, &items, &mean(&painting), &dec, &changed, &keep); }
            let mut there = vec![0f32; m]; for (o, f) in self.held.iter().zip(&items) { for (t, f) in there.iter_mut().zip(&f.all) { *t += o.k as f32 * f; } } for k in 0..n { let t = there[set.of[k] as usize]; painting[k] = (painting[k] - t).max(0.0); if let Some(b) = &mut before { b[k] = (b[k] - t).max(0.0); } }
            if let (Some(first), Some(was), false) = (&first, &was, fresh_start) {      // what such a light never quite matched was good enough before this stroke: it gets no helpers now
                let near = |all: Vec<&[f32]>| { let mut o = vec![0f32; m]; for f in all { let p = peak(f).max(1e-9); for (o, f) in o.iter_mut().zip(f) { *o = o.max(f / p); } } o }; let top = 1e-3 * peak(&full); let new = any(&|k| (full[k] - first[k]).abs() > top || (decided[k] - was[k]).abs() > 0.02); let mut old: Vec<bool> = new.iter().map(|n| !n).collect(); if old.iter().all(|o| *o) { old.fill(false); }      // no new stroke: a light was taken while Solve was still searching, and the rest is looked for now
                if !keep.is_empty() { let fields: Vec<Vec<f32>> = keep.iter().map(|l| self.world.direct(&set, l, 1).0).collect(); let (a, b) = (near(items.iter().map(|f| &f.direct[..]).collect()), near(fields.iter().map(|f| &f[..]).collect())); for k in 0..m { old[k] &= a[k] >= b[k]; } }
                covered = match covered { None => old.contains(&true).then_some(old), Some(c) => Some(c.iter().zip(&old).map(|(a, b)| *a || *b).collect()) };
            }
            if before.is_some() && fresh_start { covered = Some(self.served(&set, &items, &mean(&full), &there)); }      // everything anew: what these lights nearly match is theirs
            if let Some(c) = &covered { for k in 0..n { if c[set.of[k] as usize] { painting[k] = 0.0; if let Some(b) = &mut before { b[k] = 0.0; } } } }
            let part = 0.05 * asked / decided.iter().map(|d| *d as f64).sum::<f64>().max(1e-9); let fresh = before.as_ref().is_some_and(|b| (0..n).filter(|k| painting[*k] - b[*k] > 0.3 * full[*k] && (painting[*k] * decided[*k]) as f64 > part).map(|k| self.world.s.area[k]).sum::<f32>() > 0.1);      // a new stroke counts by its own size, not beside all that was painted before
            if !fresh && much(&painting) <= 0.02 * asked || asked <= 0.0 { return self.show(&id, "final", vec![], vec![], true, true, tell); }
        }
        if much(&painting) <= 0.0 { return self.show(&id, "final", vec![], vec![], false, true, tell); }
        let stage = self.world.stage.clone(); let detail = head["detail"].as_u64().unwrap_or(1).min(2) as usize; let anew = !keep.is_empty() && fresh_start; let p = mean(&painting); let (t, q); let old; let tries;
        {
            let w = &self.world; let mut r = Refiner::new(w, &stage, &set, &weight, &self.places); r.blank = set.total(&(0..n).map(|k| if decided[k] < 0.05 && w.s.open[k] { w.s.area[k] } else { 0.0 }).collect::<Vec<_>>());
            if !self.held.is_empty() { r.least = 0.03 * (0..n).map(|k| (full[k] * full[k] * fine[k]) as f64).sum::<f64>().sqrt(); }
            let mut lack = p.clone(); let b4 = before.as_ref().map(|b| mean(b)); let mut items = vec![];
            if anew { for l in &mut keep { l.asked = true; } items = r.items(keep.clone()); let b: Vec<f32> = p.iter().zip(&r.sw).map(|(p, w)| p * w).collect(); let q = r.fit(&items, &b).q; let changed: Vec<bool> = (0..m).map(|k| p[k] * dec[k] > 0.0 && items.iter().zip(&q).map(|(i, q)| i.f.all[k] * *q as f32).sum::<f32>() < 0.5 * p[k]).collect(); lack = r.hold(items.clone(), &p, &p, &changed); }
            else if !keep.is_empty() && let (Some(b), Some(was)) = (&before, &was) {
                let top = 1e-3 * peak(&painting); let mut changed = any(&|k| (painting[k] - b[k]).abs() > top || (decided[k] - was[k]).abs() > 0.02); items = r.items(keep.clone()); let part = |f: &[f32], c: &mut Vec<bool>| { let p = 0.05 * peak(f); for (c, f) in c.iter_mut().zip(f) { *c |= *f > p; } };
                if head["loosen"].as_bool() == Some(true) { let go: Vec<bool> = items.iter().map(|i| { let (mut a, mut b) = (0f64, 0f64); for k in 0..m { let v = (i.f.all[k] * set.area[k]) as f64; b += v; if changed[k] { a += v; } } a > 0.25 * b }).collect(); for (i, g) in items.iter().zip(&go) { if *g { part(&i.f.all, &mut changed); } } let mut g = go.iter(); items.retain(|_| !g.next().unwrap()); }
                if detail < 2 { let go: Vec<bool> = items.iter().map(|i| painted_on(&i.l, &i.f.direct, &changed, &set.area)).collect(); for (i, g) in items.iter().zip(&go) { if *g { part(&i.f.all, &mut changed); } } let mut g = go.iter(); items.retain(|_| !g.next().unwrap()); }      // painting on in the light of a lamp: it is found again for all of the paint there, instead of getting a second one beside it
                if !items.is_empty() { lack = r.hold(items.clone(), b4.as_ref().unwrap(), &p, &changed); }
            }
            old = items.len(); let mut start = vec![]; let sum = |v: &[f32]| v.iter().zip(&weight).map(|(v, w)| (v * w) as f64).sum::<f64>();
            if sum(&lack) > 0.02 * sum(&p) {      // begin with lights that suit the painted surfaces
                let c = w.b.coarse.count; let (mut cw, mut cp, mut cl) = (vec![1e-12f32; c], vec![0f32; c], vec![0f32; c]); for k in 0..m { let i = set.coarse[k] as usize; cw[i] += weight[k]; cp[i] += weight[k] * p[k]; cl[i] += weight[k] * lack[k]; } let up: Vec<f32> = self.places.1.iter().map(|n| n.z).collect(); let sw: Vec<f32> = cw.iter().map(|w| w.sqrt()).collect();
                let guesses = w.guesses(); let fits: Vec<usize> = (0..w.start.len()).filter(|k| r.same[*k] && misfit(&w.start[*k], &guesses[*k], &cp, &up) < 0.5).collect(); let a: Vec<Vec<f32>> = fits.iter().map(|k| guesses[*k].iter().zip(&sw).map(|(g, w)| g * w).collect()).collect(); let b: Vec<f32> = cl.iter().zip(&sw).map(|(l, w)| l / w).collect();
                let (s, _) = crate::solver::choose(&a, &b, 8, 0.02); start = s.iter().map(|k| w.start[fits[*k]].clone()).collect();
            }
            if self.log { eprintln!("  {m} patches, rough after {:.0?}: {} lights", started.elapsed(), start.len()); }
            if detail == 2 { start = r.solve(&p, &painting, start, DETAIL[1].1, DETAIL[1].0).0.split_off(items.len()); }      // begins with the balanced answer, so it never ends up behind it
            (t, q) = r.solve(&p, &painting, start, DETAIL[detail].1, DETAIL[detail].0); tries = r.rounds.get();
        }
        if self.log { eprintln!("  found after {:.0?}, {tries} rounds", started.elapsed()); }
        let most = q.iter().fold(0f64, |a, b| a.max(*b)); if most <= 0.0 { let some = !self.held.is_empty(); return self.show(&id, "final", vec![], vec![], some, some, tell); }
        let mut kept = 0; let (mut a, mut b) = (vec![], vec![]); for (i, (mut l, q)) in t.into_iter().zip(q).enumerate() { if q <= 1e-4 * most { continue; } if i < old { kept += 1; } else if only { l.asked = true; } a.push(l); b.push(q); }
        let fits = a.len() > kept; if !self.ready { self.show(&id, "refined", a.clone(), b.clone(), false, fits, tell); } self.show(&id, "final", a, b, true, fits, tell); if self.log { eprintln!("  shown after {:.0?}", started.elapsed()); }
    }

    /// Painting in the light of a lamp changed by hand makes it brighter or darker, where it is; it gets no second one beside it. Returns the patches that are looked after by that.
    fn brighter(&mut self, set: &Set, items: &[Field], painting: &[f32], dec: &[f32], changed: &[bool], keep: &[Light]) -> Option<Vec<bool>> {
        let on: Vec<usize> = (0..items.len()).filter(|i| !off(&self.held[*i].note)).collect(); if on.is_empty() || !changed.contains(&true) { return None; } let go: Vec<usize> = on.iter().copied().filter(|i| painted_on(&self.held[*i].l, &items[*i].direct, changed, &set.area)).collect(); if go.is_empty() { return None; }
        let m = set.len(); let more: Vec<Field> = keep.iter().map(|l| self.world.field(set, l, 1)).collect(); let mut near = vec![false; m]; for i in &go { let p = 0.15 * peak(&items[*i].direct); for k in 0..m { near[k] |= items[*i].direct[k] > p; } } let w: Vec<f32> = (0..m).map(|k| if near[k] { (set.area[k] * dec[k]).sqrt() } else { 0.0 }).collect();
        let mut fixed = vec![0f32; m]; for i in on.iter().filter(|i| !go.contains(i)) { for k in 0..m { fixed[k] += self.held[*i].k as f32 * items[*i].all[k]; } } let a: Vec<Vec<f32>> = go.iter().map(|i| &items[*i].all).chain(more.iter().map(|f| &f.all)).map(|f| f.iter().zip(&w).map(|(f, w)| f * w).collect()).collect(); let b: Vec<f32> = (0..m).map(|k| (painting[k] - fixed[k]).max(0.0) * w[k]).collect();
        let x = nnls(&a.iter().map(|p| a.iter().map(|q| dot(p, q) as f64).collect()).collect::<Vec<_>>(), &a.iter().map(|a| dot(a, &b) as f64).collect::<Vec<_>>()); let some = w.iter().any(|w| *w > 0.0); for (i, k) in go.iter().zip(&x) { if some { self.held[*i].k = k.max(0.02 * self.held[*i].k); } } Some((0..m).map(|k| near[k] && changed[k]).collect())
    }
    /// The paint that lights changed by hand were found for: on the surfaces they mainly light, wherever not much more is wanted than they give. No helpers for that.
    fn served(&self, set: &Set, items: &[Field], painting: &[f32], there: &[f32]) -> Vec<bool> {
        let m = set.len(); let mut out = vec![false; m]; for (o, f) in self.held.iter().zip(items) { let f = &f.direct; let p = peak(f); let mut tops = vec![0f32; self.world.s.faces.len()]; for k in 0..m { let t = &mut tops[set.face[k] as usize]; *t = t.max(f[k]); } for k in 0..m { out[k] |= tops[set.face[k] as usize] > 0.5 * p && f[k] > 0.02 * p && painting[k] - there[k] < 0.35 * o.k as f32 * p; } } out
    }

    // ---- the hand on a light ----
    fn take(&mut self, head: &Value, painting: Vec<f32>, decided: Vec<f32>) {
        let g = &head["grab"]; let n = painting.len(); let rules = if g["part"] == "turn" { std::mem::take(&mut self.world.stage.rules) } else { vec![] };      // they are for the new light; the ones that are there stay as they are
        let mut all = self.recall(&head["plan"], false); for (o, k) in all.iter_mut().zip(head["strengths"].as_array().into_iter().flatten()) { o.1.k = k.as_f64().unwrap_or(1.0); } if g["part"] == "turn" { self.world.stage.rules = rules; } let i = g["of"].as_u64().unwrap_or(0) as usize; self.hand = Hand::default(); if i >= all.len() { return; }
        let list = |v: &Value| -> Vec<usize> { v.as_array().map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect()).unwrap_or_default() }; let also: Vec<usize> = list(&g["also"]).into_iter().filter(|j| *j != i && *j < all.len()).collect(); let fresh = list(&g["fresh"]); let mut l = all[i].1.clone(); let mut rest: Vec<(usize, bool, One)> = all.iter().enumerate().filter(|(j, _)| *j != i && !also.contains(j)).map(|(j, (h, o))| (j, *h, o.clone())).collect(); let mut whole = None;
        if also.is_empty() && fresh.contains(&i) && l.l.kind == Kind::Spot { whole = self.gather(&mut l, &mut rest, &fresh, &(0..n).map(|k| (painting[k] - self.lum[k]).max(0.0) * decided[k]).collect::<Vec<_>>()); }
        rest.sort_by_key(|r| !r.1); let held = rest.iter().filter(|r| r.1).count(); let rest: Vec<One> = rest.into_iter().map(|r| r.2).collect(); let mut mine = vec![l]; mine.extend(also.iter().map(|j| all[*j].1.clone()));
        // the painting goes by all lights as if they were on, the picture leaves out those that are off
        let mut full = self.lamplight(&rest, false, true); for (f, d) in full.iter_mut().zip(&self.day) { *f += d; } let plain = rest.iter().all(|o| !off(&o.note) && kelvin(&o.note) == 3000.0); let others = if plain { full.clone() } else { let mut e = self.lamplight(&rest, false, false); for (e, d) in e.iter_mut().zip(&self.day) { *e += d; } e }; let full = lum(&full);
        let mut shapes = vec![]; for o in &mine { for l in [o.l.clone(), wider(&o.l)] { let k = o.k as f32; shapes.push(self.straight(&l, false).iter().map(|f| f * k).collect()); } } let gone = left(&shapes, &full); let mut direct = vec![0f32; n]; for o in &rest { let k = o.k as f32; for (d, f) in direct.iter_mut().zip(self.straight(&o.l, false)) { *d += k * f; } } let mut gone = self.ghost(gone, &painting, &direct); if let Some(w) = whole { for (g, w) in gone.iter_mut().zip(&w) { if *w { *g = 1.0; } } }
        self.hand = Hand { part: g["part"].as_str().unwrap_or("").into(), nth: g["nth"].as_u64().unwrap_or(0) as usize, was: To_(To::of(g["was"].as_str().unwrap_or(""))), from: point(&g["from"]), pool: point(&g["pool"]), mine, rest, held, others, full, wish: (painting, decided), gone, new: g["set"].clone() };
    }
    /// The edge of the paint that the lamp in the hand never quite reached goes with it too, or it would stay behind as a ghost of the old place: what touches its paint, up to half a metre away, and isn't lit by any other lamp either.
    fn ghost(&self, mut gone: Vec<f32>, painting: &[f32], others: &[f32]) -> Vec<f32> {
        let s = &self.world.s; for f in &s.faces { if f.count() < 9 { continue; } let mut on: Vec<bool> = f.range().map(|k| gone[k] > 0.5).collect(); if !on.contains(&true) { continue; } let free: Vec<bool> = f.range().map(|k| painting[k] > 0.0 && others[k] < 0.3 * painting[k]).collect(); let (nu, nv) = (f.nu, f.nv);
            for _ in 0..(0.5 / s.area[f.start].sqrt()).ceil() as usize { let was = on.clone(); for k in 0..on.len() { if was[k] || !free[k] { continue; } let (i, j) = (k % nu, k / nu); on[k] = i > 0 && was[k - 1] || i + 1 < nu && was[k + 1] || j > 0 && was[k - nu] || j + 1 < nv && was[k + nu]; } } for (k, on) in on.iter().enumerate() { if *on && free[k] { gone[f.start + k] = 1.0; } } } gone
    }
    /// A spot taken while Solve is still improving: one round patch may have several spots for a moment. The one in the hand then stands for all of them, as bright as they were together, and all the paint of the patch goes with it.
    fn gather(&mut self, l: &mut One, rest: &mut Vec<(usize, bool, One)>, fresh: &[usize], painting: &[f32]) -> Option<Vec<bool>> {
        let n = painting.len(); let f = self.straight(&l.l, false); let all: Vec<Vec<f32>> = rest.iter().map(|r| self.straight(&r.2.l, false)).collect(); let lack: Vec<f32> = (0..n).map(|k| (painting[k] - rest.iter().zip(&all).filter(|(r, _)| !fresh.contains(&r.0)).map(|(r, f)| r.2.k as f32 * f[k]).sum::<f32>()).max(0.0)).collect(); let round = blobs(&self.world, &lack).0; let s = &self.world.s; let brightest = |f: &[f32]| (0..n).max_by(|a, b| f[*a].total_cmp(&f[*b])).unwrap(); let at = brightest(&f);
        let whole = round.iter().enumerate().find_map(|(i, on)| { let some: Vec<usize> = (0..n).filter(|k| on[*k]).collect(); let mid = some.iter().map(|k| s.mid[*k]).sum::<Vec3>() / some.len() as f32; let far = some.iter().map(|k| s.mid[*k].distance(mid)).fold(0f32, f32::max); let up = s.normal[some[0]]; let w: Vec<bool> = (0..n).map(|k| s.mid[k].distance(mid) < 1.5 * far && s.normal[k].dot(up) > 0.9 && !round.iter().enumerate().any(|(j, m)| j != i && m[k])).collect(); w[at].then_some(w) })?;      // up to the faint edge of the strokes
        let light = |f: &[f32], q: f64| q * (0..n).filter(|k| whole[*k]).map(|k| (f[k] * s.area[k]) as f64).sum::<f64>(); let with: Vec<bool> = rest.iter().zip(&all).map(|(r, f)| fresh.contains(&r.0) && r.2.l.kind == Kind::Spot && whole[brightest(f)]).collect(); let own = light(&f, l.k); let more: f64 = rest.iter().zip(&all).zip(&with).filter(|(_, w)| **w).map(|((r, f), _)| light(f, r.2.k)).sum(); l.k *= (own + more) / own.max(1e-9); let mut w = with.iter(); rest.retain(|_| !w.next().unwrap()); Some(whole)
    }
    /// What has become of the lights in the hand: at once, or as fine as any answer. stays: the painting doesn't change.
    fn moved(&mut self, head: &Value, mine: Vec<One>, stage: &str, stays: bool, fits: bool, tell: Tell) {
        let best = stage == "final"; let n = self.world.s.count(); let mut all = mine.clone(); all.extend(self.hand.rest.iter().cloned()); let mut e = if best { self.picture(&all, true) } else { let mut e = self.lamplight(&mine, false, false); for (e, o) in e.iter_mut().zip(&self.hand.others) { *e += o; } self.tidy(&mut e); e };
        let mut pool = vec![0f32; n]; for o in &mine { let k = o.k as f32; for (p, f) in pool.iter_mut().zip(self.straight(&o.l, false)) { *p += k * f; } } let (w, d) = if stays { self.hand.wish.clone() } else { let mut total = lum(&self.lamplight(&mine, false, true)); for (t, f) in total.iter_mut().zip(&self.hand.full) { *t += f; } wish(&self.hand.wish.0, &self.hand.wish.1, &self.hand.gone, &total, &pool) };
        e.extend(w); e.extend(d); e.extend(pool); let mut h = json!({ "kind": "moved", "id": head["id"], "stage": stage, "fits": fits }).as_object().unwrap().clone(); h.extend(self.told(&all, mine.len() + self.hand.held)); tell(Value::Object(h), &e);
    }
    /// The light in the hand is gone, and with it the paint that only it had lit, or Solve would bring it straight back.
    fn remove(&mut self, head: &Value, tell: Tell) {
        let rest = self.hand.rest.clone(); let n = self.world.s.count(); let mut e = self.picture(&rest, true); let none = vec![0f32; n]; let (w, d) = wish(&self.hand.wish.0, &self.hand.wish.1, &self.hand.gone, &self.hand.full, &none); e.extend(w); e.extend(d); e.extend(none); let mut h = json!({ "kind": "moved", "id": head["id"], "stage": "final" }).as_object().unwrap().clone(); h.extend(self.told(&rest, self.hand.held)); tell(Value::Object(h), &e);
    }
    /// As bright on the whole as the other light was.
    fn as_bright(&mut self, l: &Light, k: f64, new: &Light) -> f64 { let a = self.straight(l, false); let b = self.straight(new, false); let s = &self.world.s; k * dot(&a, &s.area) as f64 / (dot(&b, &s.area) as f64).max(1e-9) }
    /// Switched off or on, given another colour, or another number of lamps. Then it stays like that, as if moved by hand.
    fn set(&mut self, head: &Value, tell: Tell) {
        let new = self.hand.new.clone(); let noted = |note: &Note| { let mut n = note.clone(); for k in ["kelvin", "off"] { if let Some(v) = new.get(k) { n.insert(k.into(), v.clone()); } } if kelvin(&n) == 3000.0 { n.remove("kelvin"); } if !off(&n) { n.remove("off"); } n }; let mut mine = self.hand.mine.clone(); if mine.is_empty() { return; } for o in &mut mine { o.note = noted(&o.note); } let mut stays = true;
        if let Some(by) = new.get("by").and_then(Value::as_array) { let b = |k: usize| by.get(k).and_then(Value::as_u64).unwrap_or(1).clamp(1, 8) as usize; let was = mine[0].clone(); let mut l = was.l.clone(); if l.kind == Kind::Grid { for i in 0..2 { l.t[3 + i] *= l.by[i] as f64 / b(i) as f64; } l.by = [b(0), b(1)]; } else if l.kind == Kind::Run { l.t[5] *= l.n as f64 / b(0) as f64; l.n = b(0); } let l = self.world.stage.free(&l); let k = self.as_bright(&was.l, was.k, &l); if let Some(f) = was.note.get("full").and_then(Value::as_f64) { mine[0].note.insert("full".into(), json!(f * k / was.k.max(1e-9))); } mine[0].l = l; mine[0].k = k; stays = false; }
        self.moved(head, mine, "final", stays, true, tell);
    }
    /// Another kind of light for the same paint: the rules that came along allow only that kind, and the best single light of it takes the place. The painting stays, so one can go back and forth. Without a light that does the job everything stays, and "fits" says so.
    fn turn(&mut self, head: &Value, tell: Tell) {
        let Some(o) = self.hand.mine.first().cloned() else { return }; let n = self.world.s.count(); let k = o.k as f32; let own: Vec<f32> = self.straight(&o.l, false).iter().map(|f| f * k).collect(); let part = |v: &[f32]| -> Vec<f32> { v.iter().zip(&self.hand.gone).map(|(v, g)| v * g.clamp(0.0, 1.0)).collect() }; let (mut e, mut d) = (part(&self.hand.wish.0), part(&self.hand.wish.1));
        if (0..n).map(|k| e[k] * d[k]).fold(0f32, f32::max) < 0.1 * peak(&own) { e = own; d = seen(&e); }      // hardly any paint of its own, as after dimming: what it lights is wanted
        let (set, fine, weight) = self.measure(&d, None); let stage = self.world.stage.clone(); let mut p = set.total(&e.iter().zip(&fine).map(|(e, w)| e * w).collect::<Vec<_>>()); for (p, w) in p.iter_mut().zip(&weight) { *p /= w.max(1e-12); }
        let mut far = 1.0; let mut won = None; {
            let w = &self.world; let mut r = Refiner::new(w, &stage, &set, &weight, &self.places); r.blank = set.total(&(0..n).map(|k| if d[k] < 0.05 && w.s.open[k] { w.s.area[k] } else { 0.0 }).collect::<Vec<_>>()); r.must = true; let (t, q) = r.solve(&p, &e, vec![], 1, 0.02);
            let items = r.items(t); if let Some(i) = (0..items.len()).max_by(|a, b| { let v = |i: usize| q[i] * (0..set.len()).map(|k| (items[i].f.all[k].min(p[k]) * weight[k]) as f64).sum::<f64>(); v(*a).total_cmp(&v(*b)) }) {
                let b: Vec<f32> = p.iter().zip(&r.sw).map(|(p, w)| p * w).collect(); let a = r.fit(&items[i..i + 1], &b); far = (a.e / (dot(&b, &b) as f64).max(1e-9)).sqrt(); let top = 0.3 * peak(&p); let there = |v: &dyn Fn(usize) -> f32| (0..set.len()).filter(|k| p[*k] > top).map(|k| (v(k) * set.area[k]) as f64).sum::<f64>().max(1e-9); let q = a.q[0]; let f = &items[i].f; let wanted = there(&|k| p[k]);
                far = far.max(1.0 - there(&|k| (f.direct[k] * q as f32).min(p[k])) / wanted / 1.5);      // what only bounces there doesn't do the job
                let q = q * (wanted / there(&|k| f.all[k] * q as f32)).clamp(1.0, 2.0); won = Some((items[i].l.clone(), q)); } }      // as bright where it was painted, though a pendant also lights what is around
        let Some((l, q)) = won.filter(|w| far <= POOR && w.1 > 0.0) else { return self.moved(head, vec![o], "final", true, false, tell) }; let mut note = o.note.clone(); for k in ["beam", "own"] { note.remove(k); } if let Some(f) = note.get("full").and_then(Value::as_f64) { note.insert("full".into(), json!(f * q / o.k.max(1e-9))); } self.moved(head, vec![One { l, k: q, note }], "final", true, true, tell);
    }
    /// The light under the hand, at once; and as fine as any final answer when the hand lifts.
    fn drag(&mut self, head: &Value, tell: Tell) {
        let h = &self.hand; if h.mine.is_empty() { return; } let stage = if head["end"].as_bool() == Some(true) { "final" } else { "live" }; let to = point(&head["to"]); let mut mine = h.mine.clone();
        if h.part == "dim" { for o in &mut mine { let full = o.note.get("full").and_then(Value::as_f64).unwrap_or(o.k); o.k = full * to[0].max(0.01); o.note.insert("full".into(), json!(full)); } }      // to: how far, 1 is as bright as it was before the dimmer was first used
        else { mine.truncate(1); mine[0].l = self.world.stage.dragged(&h.mine[0].l, &h.part, h.nth, h.from, to, h.was.0, To::of(head["on"].as_str().unwrap_or("")), h.pool); } self.moved(head, mine, stage, false, true, tell);
    }
}
