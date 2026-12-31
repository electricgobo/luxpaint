//! Luxpaint's own light engine. `space`: the room as patches and as solid things; `lamps`: how lamps shine; `bounce`: light from wall to wall;
//! `light`: the kinds of light and their rules; `refine`: the search for lamps; `grab`: lights moved by hand; `engine`: questions and answers,
//! in the language described at the top of engine/worker.py. Written from published methods; nothing here comes from another program's source.
#[path = "../../app/src/colour.rs"] #[allow(dead_code)] pub mod colour;
#[path = "../../app/src/model.rs"] #[allow(dead_code)] pub mod model;
#[path = "../../app/src/room.rs"] #[allow(dead_code)] pub mod room;
/// The engine never opens files: models come with the description of the room.
pub mod disk {
    pub fn size(_: &std::path::Path) -> u64 { 0 }
    pub fn read(_: &std::path::Path) -> std::io::Result<Vec<u8>> { Err(std::io::ErrorKind::Unsupported.into()) }
}
pub mod space;
pub mod lamps;
pub mod bounce;
pub mod light;
pub mod set;
pub mod solver;
pub mod refine;
pub mod grab;
pub mod engine;
