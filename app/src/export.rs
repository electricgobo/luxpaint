//! Export. JPG and PNG: the room as one sees it, with the overlays that are on, but without bars, pointer and handles, in the window's full sharpness. glTF: see `gltf.rs`.
use eframe::egui;
use std::{path::{Path, PathBuf}, io::Write, sync::mpsc::{Receiver, channel}};
use crate::{App, disk, ease, files, gltf, system};

/// A picture on its way: first the bars go and the view comes to rest, then the window is copied, then the bars return.
pub struct Export { path: PathBuf, frames: u32, asked: Option<u32> }

pub fn png(to: impl Write, size: [usize; 2], pixels: &[u8]) -> Result<(), String> {
    let mut p = png::Encoder::new(to, size[0] as u32, size[1] as u32); p.set_color(png::ColorType::Rgb); p.set_depth(png::BitDepth::Eight); p.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut w = p.write_header().map_err(|e| e.to_string())?; w.write_image_data(pixels).map_err(|e| e.to_string())?; w.finish().map_err(|e| e.to_string())
}
/// PNG or JPG, as the name says. JPG in full quality: at 95 it rounds colour so coarsely that softly lit walls turn greenish and reddish in patches.
fn write(path: &Path, size: [usize; 2], pixels: &[u8]) -> Result<(), String> {
    let mut to = vec![];
    if path.extension().is_some_and(|e| e == "jpg") { image::codecs::jpeg::JpegEncoder::new_with_quality(&mut to, 100).encode(pixels, size[0] as u32, size[1] as u32, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?; } else { png(&mut to, size, pixels)?; }
    disk::write(path, &to)
}

/// Year, month and day of so many seconds after the start of 1970 (Howard Hinnant's method for the calendar).
fn calendar(seconds: i64) -> [i64; 3] {
    let z = seconds.div_euclid(86400) + 719_468; let era = z.div_euclid(146_097); let doe = z.rem_euclid(146_097); let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; let m = if mp < 10 { mp + 3 } else { mp - 9 }; [yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1]
}
/// `20261229_luxpaint_gallery` (Axel's format): the day, and what the painting is called, if it is called anything.
fn named([y, m, d]: [i64; 3], of: &str) -> String {
    let of: Vec<String> = of.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect(); format!("{y}{m:02}{d:02}_luxpaint{}{}", if of.is_empty() { "" } else { "_" }, of.join("-"))
}

impl App {
    /// What the save window suggests for an export: after the painting's file or the example it began with.
    fn export_name(&self) -> String {
        let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + system::ahead(); named(calendar(now), &self.file.as_ref().map(|f| files::bare(f, "lxp")).or(self.example.clone()).unwrap_or_default())
    }
    pub fn save_image(&mut self, kind: &str) {
        let name = self.export_name(); if let Some(path) = self.choose(Some(&name), kind) { self.export = Some(Export { path, frames: 0, asked: None }); }
    }
    pub fn save_room(&mut self, ctx: &egui::Context) {
        if self.lights.is_empty() && !self.daylit() { self.notice = Some("There is no light to export yet. Paint some first.".into()); return; }
        let name = self.export_name(); let Some(path) = self.choose(Some(&name), "glb") else { return };
        let (room, light, ctx, aspect) = (self.room.clone(), self.shining(), ctx.clone(), self.aspect()); let shot = gltf::Shot { exposure: ease(self.exposure, 0.0008, 0.05), white: crate::colour::balance(self.white), contrast: self.prefs.punch(), film: self.prefs.is(crate::prefs::On::Film), eye: self.cam.stand(), angle: 2.0 * self.cam.lens(aspect).atan(), aspect };
        let (tell, hear) = channel(); self.wrote = Some(hear); disk::later(move || { let _ = tell.send(gltf::write(&room, &light, &shot).and_then(|b| disk::write(&path, &b))); ctx.request_repaint(); });
    }
    /// After a frame without bars. moving: the view is still gliding or fading.
    pub fn expose(&mut self, ctx: &egui::Context, moving: bool) {
        if let Some(r) = self.wrote.as_ref().and_then(|r: &Receiver<Result<(), String>>| r.try_recv().ok()) { self.wrote = None; if let Err(e) = r { self.notice = Some(format!("Couldn't export: {e}")); } }
        let Some(x) = &mut self.export else { return }; x.frames += 1; ctx.request_repaint();
        match x.asked {
            None if x.frames > 2 && !moving || x.frames > 240 => {
                x.asked = Some(x.frames); let (path, ctx2) = (x.path.clone(), ctx.clone()); let (tell, hear) = channel(); self.wrote = Some(hear);
                ctx.request_screenshot(move |img| {
                    let (size, pixels) = ([img.width(), img.height()], img.pixels().iter().flat_map(|p| { let c = p.to_array(); [c[0], c[1], c[2]] }).collect::<Vec<u8>>());
                    disk::later(move || { let _ = tell.send(write(&path, size, &pixels)); ctx2.request_repaint(); });      // packing takes a moment; painting goes on
                });
            }
            Some(k) if x.frames > k + 2 => self.export = None, _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exports_are_named_after_the_day_and_the_painting() {
        assert_eq!([calendar(0), calendar(1_798_570_800), calendar(951_782_400)], [[1970, 1, 1], [2026, 12, 29], [2000, 2, 29]]); let d = [2026, 1, 9]; assert_eq!([named(d, "Gallery"), named(d, ""), named(d, "My  room, 2")], ["20260109_luxpaint_gallery", "20260109_luxpaint", "20260109_luxpaint_my-room-2"]);
    }
    #[test]
    fn a_picture_comes_back_as_it_was() {
        let path = std::env::temp_dir().join(format!("luxpaint-test-{}.png", std::process::id())); let pixels: Vec<u8> = (0..4 * 3 * 3).map(|k| (k * 7) as u8).collect(); super::write(&path, [4, 3], &pixels).unwrap();
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap())).read_info().unwrap(); let mut back = vec![0; r.output_buffer_size().unwrap()]; let i = r.next_frame(&mut back).unwrap(); let _ = std::fs::remove_file(&path);
        assert_eq!((i.width, i.height, &back[..i.buffer_size()]), (4, 3, &pixels[..])); let path = path.with_extension("jpg"); super::write(&path, [16, 16], &[90; 768]).unwrap(); let back = std::fs::read(&path).unwrap(); let _ = std::fs::remove_file(&path); assert_eq!(back[..3], [0xff, 0xd8, 0xff]);
        assert!(super::write(std::path::Path::new("/nowhere/at/all.png"), [4, 3], &pixels).is_err());
    }
}
