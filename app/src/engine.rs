//! Talks to the light engine: in the browser our own (`light`) on a second thread, on the Mac still the separate Python process of the native app. Nothing here ever makes the painter wait.
use std::{path::PathBuf, sync::mpsc::Receiver};
#[cfg(not(target_arch = "wasm32"))]
use std::{io::{BufRead, BufReader, Read, Write}, process::{Command, Stdio}, sync::{Arc, Mutex, mpsc::{Sender, channel}}, thread};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { #[default] Spot, Wallwasher, Line, Pendant }
/// One lamp. of: its light in the plan (a row is one light with several lamps); beam: half angle in radians (spots); distance from the wall
/// (wallwashers); length (lines, and wallwashers that are one generic strip); fade: how far from its brightest place a wallwasher's light is half as strong, in metres; open: 0 shade to 1 globe (pendants); up: 0 from above, 1 standing on the floor and shining up, 2 on a wall and lighting the ceiling; held: moved by hand; ies: the real luminaire it is, by the name of its IES file, and level: how far it is turned up, 1 is all it can give;
/// by: how many lamps a row or grid has along and across; kelvin: its colour, 3000 without; dim: its dimmer, 1 without; lumens: of one lamp, as dimmed now; off: it keeps its place but gives no light.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Light { pub of: usize, pub kind: Kind, pub at: [f32; 3], pub aim: [f32; 3], pub strength: f32, pub held: bool, pub beam: f32, pub distance: f32, pub length: f32, #[serde(skip_serializing_if = "nothing")] pub fade: f32, pub open: f32, pub up: u8, #[serde(skip_serializing_if = "Option::is_none")] pub ies: Option<String>, #[serde(skip_serializing_if = "Option::is_none")] pub level: Option<f32>, #[serde(skip_serializing_if = "Option::is_none")] pub by: Option<[u8; 2]>, #[serde(skip_serializing_if = "Option::is_none")] pub kelvin: Option<u32>, #[serde(skip_serializing_if = "Option::is_none")] pub dim: Option<f32>, #[serde(skip_serializing_if = "Option::is_none")] pub lumens: Option<f32>, #[serde(skip_serializing_if = "std::ops::Not::not")] pub off: bool }
fn nothing(v: &f32) -> bool { *v == 0.0 }
impl Light {
    pub fn sane(&self) -> bool { self.at.iter().chain(&self.aim).chain([&self.strength, &self.beam, &self.distance, &self.length, &self.fade, &self.open, &self.level.unwrap_or(0.0)]).all(|v| v.is_finite()) }
    /// From files of before 29 December 2026: place, aim, strength, one number that depends on the kind, kind.
    pub fn from_numbers(v: [f32; 9]) -> Self {
        let mut l = Self { at: [v[0], v[1], v[2]], aim: [v[3], v[4], v[5]], strength: v[6], ..Self::default() };
        match v[8].round() as i32 { 1 => { l.kind = Kind::Wallwasher; l.distance = v[7]; } 2 => { l.kind = Kind::Line; l.length = v[7]; } 3 => { l.kind = Kind::Pendant; l.open = v[7]; } _ => l.beam = v[7] } l
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Head { kind: String, id: u64, stage: String, text: String, plan: String, lights: Vec<Light>, floats: usize, fits: Option<bool>, enough: bool, shelf: Vec<Shelf> }
/// A luminaire a single light can be changed to: its name, spot or wash, and its beam in degrees.
pub type Shelf = (String, String, f32);

pub enum News { Ready, Answer { id: u64, stage: String, lights: Vec<Light>, words: String, plan: String, map: Vec<f32>, enough: bool, shelf: Vec<Shelf> }, Moved { id: u64, stage: String, lights: Vec<Light>, words: String, plan: String, all: Vec<f32>, fits: bool }, Told { id: u64, lights: Vec<Light> }, Failed(String), Gone(String) }

fn news(h: Head, map: Vec<f32>) -> Option<News> {
    Some(match h.kind.as_str() {
        "ready" => News::Ready,
        "answer" => News::Answer { id: h.id, stage: h.stage, lights: h.lights, words: h.text, plan: h.plan, map, enough: h.enough, shelf: h.shelf },
        "told" => News::Told { id: h.id, lights: h.lights },
        "moved" => News::Moved { id: h.id, stage: h.stage, lights: h.lights, words: h.text, plan: h.plan, all: map, fits: h.fits.unwrap_or(true) },
        "failed" => News::Failed(h.text),
        _ => return None,
    })
}

/// One question: the message as text, then the numbers that follow it.
pub type Job = (String, Vec<f32>);
#[cfg(not(target_arch = "wasm32"))]
pub struct Engine { jobs: Sender<Job>, pub news: Receiver<News> }

#[cfg(not(target_arch = "wasm32"))]
impl Engine {
    pub fn start(room: String, wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, inbox) = channel::<Job>();
        let (tell, news) = channel();
        thread::spawn(move || {
            if let Err(e) = run(room, inbox, &tell, &wake) { let _ = tell.send(News::Gone(e.to_string())); }
            wake();
        });
        Self { jobs, news }
    }
    pub fn solve(&self, job: Job) { let _ = self.jobs.send(job); }
}

/// A Mac with less than 32 GB: there the engine gives freed memory back at once and stays below 3 GB. macOS otherwise keeps up to 7 GB of it in reserve, which makes Solve about a quarter quicker.
#[cfg(not(target_arch = "wasm32"))]
fn modest() -> bool {
    static SMALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SMALL.get_or_init(|| cfg!(target_os = "macos") && Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok().and_then(|o| String::from_utf8(o.stdout).ok()?.trim().parse::<u64>().ok()).is_some_and(|b| b < 32 << 30))
}

/// Where the engine, the examples and the rule reader lie: inside the app when it was packed for handing out (`pack.sh`), otherwise in the project folder.
pub fn home() -> PathBuf {
    if cfg!(target_arch = "wasm32") { return PathBuf::new(); }
    let packed = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("Resources"))).filter(|r| r.join("engine").is_dir());
    packed.unwrap_or_else(|| PathBuf::from(option_env!("LUXPAINT_PROJECT").unwrap_or(".")))
}

#[cfg(not(target_arch = "wasm32"))]
fn run(room: String, inbox: Receiver<Job>, tell: &Sender<News>, wake: &impl Fn()) -> std::io::Result<()> {
    let root = home(); let own = root.join("python/bin/python3.13"); let packed = own.is_file();
    let python = if packed { own } else { root.join(if cfg!(windows) { ".venv/Scripts/python.exe" } else { ".venv/bin/python" }) };
    // a room with models can be too long for the environment: then it goes through a file, which the engine deletes
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let room = if room.len() > 50_000 { let p = std::env::temp_dir().join(format!("luxpaint_room_{}_{}.json", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))); std::fs::write(&p, room)?; format!("@{}", p.display()) } else { room };
    let mut child = Command::new(python).arg(root.join("engine/worker.py")).current_dir(&root).env("LUXPAINT_ROOM", room).envs(modest().then_some(("MallocLargeCache", "0")))
        .env_remove("PYTHONPATH").env_remove("PYTHONHOME").env("PYTHONNOUSERSITE", "1").envs(packed.then_some(("PYTHONDONTWRITEBYTECODE", "1")))      // nothing foreign gets in, and nothing is written into the packed app: that would break its signature
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut pipe = child.stdin.take().unwrap(); let mut out = BufReader::new(child.stdout.take().unwrap());
    let child = Arc::new(Mutex::new(child)); let same = child.clone();
    thread::spawn(move || { for (head, data) in inbox {           // ends when the app quits or the room changes
        if pipe.write_all(head.as_bytes()).and_then(|_| pipe.write_all(bytemuck::cast_slice(&data))).and_then(|_| pipe.flush()).is_err() { break; }
    } let _ = same.lock().unwrap().kill(); });
    let mut line = String::new();
    while { line.clear(); out.read_line(&mut line)? > 0 } {
        let h: Head = serde_json::from_str(&line)?;
        let mut map = vec![0f32; h.floats];
        out.read_exact(bytemuck::cast_slice_mut(&mut map))?;
        let Some(n) = news(h, map) else { continue }; let _ = tell.send(n);
        wake();
    }
    let _ = tell.send(News::Gone("the light engine stopped".into()));
    child.lock().unwrap().wait().map(|_| ())
}

#[cfg(target_arch = "wasm32")]
pub use browser::Engine;
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use js_sys::{Array, Float32Array, Function};
    use std::{cell::RefCell, sync::mpsc::{Sender, channel}};
    use wasm_bindgen::prelude::*;

    /// The engine itself, as web/engine.js holds it on its own thread.
    #[wasm_bindgen]
    pub struct Mind(light::engine::Engine);
    #[wasm_bindgen]
    impl Mind {
        #[wasm_bindgen(constructor)]
        pub fn new(room: &str) -> Result<Mind, JsError> { Ok(Mind(light::engine::Engine::new(&serde_json::from_str(room)?))) }
        /// The same engine for a room that has changed. If only things were moved, it keeps what they have nothing to do with.
        pub fn follow(self, room: &str) -> Result<Mind, JsError> { Ok(Mind(light::engine::Engine::after(&serde_json::from_str(room)?, Some(self.0)))) }
        pub fn idle(&mut self) -> bool { self.0.idle() }
        /// say: gets every answer, as text and numbers.
        pub fn ask(&mut self, head: &str, data: &[f32], say: &Function) -> Result<(), JsError> { let h = serde_json::from_str(head)?; self.0.ask(&h, data, &mut |h, d| { let _ = say.call2(&JsValue::NULL, &h.to_string().into(), &Float32Array::from(d)); }); Ok(()) }
    }

    /// The one thread of the engine, which of the rooms it had is the present one, and who waits for its answers.
    struct Desk { worker: web_sys::Worker, run: u32, tell: Sender<News>, wake: Box<dyn Fn()> }
    thread_local! { static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) }; }
    pub struct Engine { pub news: Receiver<News>, run: u32 }
    fn tell(run: Option<u32>, n: News) { DESK.with_borrow(|d| if let Some(d) = d && run.is_none_or(|r| r == d.run) { let _ = d.tell.send(n); (d.wake)(); }) }
    fn begin() -> Result<web_sys::Worker, JsValue> {
        let o = web_sys::WorkerOptions::new(); o.set_type(web_sys::WorkerType::Module); let w = web_sys::Worker::new_with_options("./engine.js", &o)?;
        // the page has fetched and prepared the program already; its other thread takes the same, instead of doing all that again
        let code = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"luxpaintCode".into()).ok()).unwrap_or(JsValue::UNDEFINED); w.post_message(&code)?;
        let hear = Closure::<dyn Fn(web_sys::MessageEvent)>::new(|e: web_sys::MessageEvent| {
            let a = Array::from(&e.data()); let run = a.get(0).as_f64().unwrap_or(0.0) as u32; let Ok(h) = serde_json::from_str::<Head>(&a.get(1).as_string().unwrap_or_default()) else { return };
            if let Some(n) = news(h, Float32Array::from(a.get(2)).to_vec()) { tell(Some(run), n); }
        });
        w.set_onmessage(Some(hear.as_ref().unchecked_ref())); hear.forget();
        let lost = Closure::<dyn Fn(JsValue)>::new(|_| tell(None, News::Gone("the light engine stopped".into()))); w.set_onerror(Some(lost.as_ref().unchecked_ref())); lost.forget(); Ok(w)
    }
    impl Engine {
        pub fn start(room: String, wake: impl Fn() + 'static) -> Self {
            let (tell, news) = channel(); let run = DESK.with_borrow_mut(|d| {
                let run = d.as_ref().map_or(1, |d| d.run + 1); let worker = match d.take() { Some(d) => Ok(d.worker), None => begin() };
                match worker { Ok(worker) => { let _ = worker.post_message(&Array::of2(&run.into(), &room.into())); *d = Some(Desk { worker, run, tell, wake: Box::new(wake) }); } Err(_) => { let _ = tell.send(News::Gone("the light engine couldn\u{2019}t start".into())); } } run });
            Self { news, run }
        }
        pub fn solve(&self, job: Job) { DESK.with_borrow(|d| if let Some(d) = d { let n = Float32Array::from(&job.1[..]); let _ = d.worker.post_message_with_transfer(&Array::of3(&self.run.into(), &job.0.into(), &n), &Array::of1(&n.buffer())); }) }
    }
}
