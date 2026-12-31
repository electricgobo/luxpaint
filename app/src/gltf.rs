//! The room as a 3D file (`.glb`, glTF 2) for the web, Blender and others, with the light baked in: one picture holds the light on every surface, already
//! as bright as on screen, and the materials are unlit, so it looks the same everywhere and needs no lamps. Reflections depend on the eye and can't be baked.
use glam::{Mat3, Mat4, Vec3};
use serde_json::{Value, json};
use crate::room::{Kind, Rect, Room, owner};

const FINE: usize = 4;                                              // texels along a patch: the app's smooth filter is baked in, viewers only blend straight
const WIDE: usize = 2048;
pub struct Shot { pub exposure: f32, pub white: Mat3, pub contrast: f32, pub film: bool, pub eye: Mat4, pub angle: f32, pub aspect: f32 }

/// The same cubic filter as `lit` in view.wgsl.
fn weights(f: f32) -> [f32; 4] { let g = 1.0 - f; [g * g * g, 3.0 * f * f * f - 6.0 * f * f + 4.0, 3.0 * g * g * g - 6.0 * g * g + 4.0, f * f * f].map(|w| w / 6.0) }
fn light_at(r: &Rect, light: &[f32], x: f32, y: f32) -> Vec3 {
    let (bx, by) = (x.floor(), y.floor()); let (wx, wy) = (weights(x - bx), weights(y - by)); let mut sum = Vec3::ZERO;
    for (j, wy) in wy.iter().enumerate() { for (i, wx) in wx.iter().enumerate() {
        let (i, j) = (bx as i64 + i as i64 - 1, (by as i64 + j as i64 - 1).clamp(0, r.nv as i64 - 1) as usize); let i = if matches!(r.kind, Kind::Ball | Kind::Mirror) { i.rem_euclid(r.nu as i64) } else { i.clamp(0, r.nu as i64 - 1) } as usize;
        sum += Vec3::from_slice(&light[3 * (r.start + j * r.nu + i)..]) * *wx * *wy;
    } }
    sum
}
/// As on screen: white balance, exposure, contrast and the display curve (`punch` and `copy` in view.wgsl).
fn screen(c: Vec3, shot: &Shot) -> Vec3 {
    let c = (shot.white * c.max(Vec3::ZERO)).max(Vec3::ZERO) * shot.exposure; let c = c * (c.dot(Vec3::new(0.2126, 0.7152, 0.0722)).max(1e-5) / 0.10).powf(shot.contrast);
    if shot.film { let v = c * 0.8335; let a = (v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14)).clamp(Vec3::ZERO, Vec3::ONE); return a.map(|a| if a <= 0.0031308 { 12.92 * a } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 }); }
    (Vec3::ONE - (c * -1.25).exp()).powf(1.0 / 2.2)
}

struct Mesh { name: String, glass: bool, at: Vec<Vec3>, uv: Vec<[f32; 2]>, index: Vec<u32> }

/// light: lux in red, green and blue for every patch.
pub fn write(room: &Room, light: &[f32], shot: &Shot) -> Result<Vec<u8>, String> {
    // every surface gets its place in the picture, with one texel around it, the tallest first
    let texels = |r: &Rect| if r.tri { (1, 1) } else { (r.nu * FINE, r.nv * FINE) }; let lit: Vec<usize> = (0..room.rects.len()).filter(|k| room.rects[*k].lit()).collect();
    let mut order = lit.clone(); order.sort_by_key(|k| std::cmp::Reverse(texels(&room.rects[*k]).1)); let (mut x, mut y, mut row) = (0, 0, 0); let mut place = vec![(0, 0); room.rects.len()];
    let wide = lit.iter().map(|k| texels(&room.rects[*k]).0 + 2).max().unwrap_or(1).max(WIDE);
    for k in order { let (w, h) = texels(&room.rects[k]); if x + w + 2 > wide { x = 0; y += row; row = 0; } place[k] = (x + 1, y + 1); x += w + 2; row = row.max(h + 2); }
    let high = y + row; let mut pixels = vec![0u8; 3 * wide * high];
    for &k in &lit {
        let r = &room.rects[k]; let (w, h) = texels(r); let (x0, y0) = place[k]; let f = if r.tri { 1.0 } else { FINE as f32 };
        for j in 0..h + 2 { for i in 0..w + 2 {
            let c = screen(light_at(r, light, (i as f32 - 0.5) / f - 0.5, (j as f32 - 0.5) / f - 0.5) * r.reflectance, shot); let (px, py) = (x0 + i - 1, y0 + j - 1);
            let grain = (52.982_918 * (px as f32 * 0.067_110_56 + py as f32 * 0.005_837_15).fract()).fract();                                       // hides the steps in dark gradients, as on screen
            for (n, v) in c.to_array().into_iter().enumerate() { pixels[3 * (py * wide + px) + n] = (v * 255.0 + grain) as u8; }
        } }
    }
    let mut picture = vec![]; crate::export::png(&mut picture, [wide, high], &pixels)?;

    // one object for each wall and each thing
    let mut meshes: Vec<Mesh> = vec![];
    for (k, r) in room.rects.iter().enumerate().filter(|(_, r)| r.lit() || r.kind == Kind::Glass) {
        let name = match (owner(&r.name), k) { (Some(id), _) if r.kind == Kind::Window => format!("Window {id}"), (Some(id), _) => { let s = r.name.split('_').next().unwrap_or("").trim_end_matches(|c: char| c.is_ascii_digit()); format!("{}{} {id}", s[..1].to_uppercase(), &s[1..]) }
            (_, 0) => "Floor".into(), (_, 1) => "Ceiling".into(), _ => format!("Wall {}", r.name) };
        let glass = r.kind == Kind::Glass; let m = match meshes.iter().position(|m| m.name == name) { Some(i) => &mut meshes[i], None => { meshes.push(Mesh { name, glass, at: vec![], uv: vec![], index: vec![] }); meshes.last_mut().unwrap() } };
        let first = m.at.len() as u32; let ((w, h), (x0, y0)) = (texels(r), place[k]); let on = |u: f32, v: f32| [(x0 as f32 + u * w as f32) / wide as f32, (y0 as f32 + v * h as f32) / high as f32];
        if matches!(r.kind, Kind::Ball | Kind::Mirror) {
            let (nu, nv) = (64u32, 32u32);
            for j in 0..=nv { for i in 0..=nu { let (u, v) = (i as f32 / nu as f32, j as f32 / nv as f32); let ((s, c), (up, flat)) = ((u * std::f32::consts::TAU).sin_cos(), ((v - 0.5) * std::f32::consts::PI).sin_cos()); m.at.push(r.corner + Vec3::new(flat * c, flat * s, up) * r.u.length()); m.uv.push(on(u, v)); } }
            for j in 0..nv { for i in 0..nu { let a = first + j * (nu + 1) + i; let b = a + nu + 1; if j > 0 { m.index.extend([a, a + 1, b + 1]); } if j + 1 < nv { m.index.extend([a, b + 1, b]); } } }
        } else if r.tri { m.at.extend([r.corner, r.corner + r.u, r.corner + r.v]); m.uv.extend([on(0.5, 0.5); 3]); m.index.extend([first, first + 1, first + 2]); }
        else { m.at.extend([r.corner, r.corner + r.u, r.corner + r.u + r.v, r.corner + r.v]); m.uv.extend([on(0.0, 0.0), on(1.0, 0.0), on(1.0, 1.0), on(0.0, 1.0)]); m.index.extend([0, 1, 2, 0, 2, 3].map(|i| first + i)); }
    }

    let (mut data, mut views, mut accessors): (Vec<u8>, Vec<Value>, Vec<Value>) = (vec![], vec![], vec![]);
    let mut put = |bytes: &[u8], target: Option<u32>| { let mut v = json!({ "buffer": 0, "byteOffset": data.len(), "byteLength": bytes.len() }); if let Some(t) = target { v["target"] = t.into(); } data.extend_from_slice(bytes); data.resize(data.len().next_multiple_of(4), 0); views.push(v); views.len() - 1 };
    let image = put(&picture, None);
    // node 0 turns our upright z into glTF's upright y, node 1 is the eye
    let (mut nodes, mut bodies) = (vec![json!({ "name": "Luxpaint", "rotation": [-std::f32::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2], "children": (1..meshes.len() + 2).collect::<Vec<_>>() }), json!({ "name": "View", "camera": 0, "matrix": shot.eye.to_cols_array() })], vec![]);
    for m in &meshes {
        let (low, high) = m.at.iter().fold((m.at[0], m.at[0]), |(a, b), p| (a.min(*p), b.max(*p))); let at: Vec<[f32; 3]> = m.at.iter().map(|p| p.to_array()).collect(); let n = accessors.len();
        accessors.push(json!({ "bufferView": put(bytemuck::cast_slice(&at), Some(34962)), "componentType": 5126, "count": at.len(), "type": "VEC3", "min": low.to_array(), "max": high.to_array() }));
        accessors.push(json!({ "bufferView": put(bytemuck::cast_slice(&m.uv), Some(34962)), "componentType": 5126, "count": m.uv.len(), "type": "VEC2" }));
        accessors.push(json!({ "bufferView": put(bytemuck::cast_slice(&m.index), Some(34963)), "componentType": 5125, "count": m.index.len(), "type": "SCALAR" }));
        nodes.push(json!({ "name": m.name, "mesh": bodies.len() })); bodies.push(json!({ "name": m.name, "primitives": [{ "attributes": { "POSITION": n, "TEXCOORD_0": n + 1 }, "indices": n + 2, "material": m.glass as u32 }] }));
    }
    let mut asset = json!({ "version": "2.0", "generator": "Luxpaint" }); if room.rects.iter().any(|r| r.tri && !r.smooth()) { asset["copyright"] = "People: Lo\u{ef}c Norgeot, CC BY 4.0, changed".into(); }      // the licence asks for the name wherever they go
    let head = json!({ "asset": asset, "extensionsUsed": ["KHR_materials_unlit"], "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": nodes, "meshes": bodies,
        "cameras": [{ "type": "perspective", "perspective": { "yfov": shot.angle, "aspectRatio": shot.aspect, "znear": 0.05, "zfar": 80.0 } }],
        "materials": [{ "name": "Light", "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "metallicFactor": 0.0, "roughnessFactor": 1.0 }, "extensions": { "KHR_materials_unlit": {} } },
            { "name": "Glass", "alphaMode": "BLEND", "doubleSided": true, "pbrMetallicRoughness": { "baseColorFactor": [1.0, 1.0, 1.0, 0.05], "metallicFactor": 0.0, "roughnessFactor": 1.0 }, "extensions": { "KHR_materials_unlit": {} } }],
        "textures": [{ "source": 0, "sampler": 0 }], "samplers": [{ "magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071 }], "images": [{ "bufferView": image, "mimeType": "image/png" }],
        "accessors": accessors, "bufferViews": views, "buffers": [{ "byteLength": data.len() }] });
    let mut text = head.to_string().into_bytes(); text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = vec![]; for v in [0x4654_6c67, 2, (28 + text.len() + data.len()) as u32, text.len() as u32, 0x4e4f_534a] { out.extend(u32::to_le_bytes(v)); }
    out.extend(text); for v in [data.len() as u32, 0x004e_4942] { out.extend(u32::to_le_bytes(v)); } out.extend(data); Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::Spec;
    #[test]
    fn even_light_gives_an_even_room_and_the_parts_fit() {
        let room = Room::build(&Spec::default()); let shot = Shot { exposure: 0.005, white: Mat3::IDENTITY, contrast: 0.4, film: false, eye: Mat4::IDENTITY, angle: 1.0, aspect: 1.5 }; let light = vec![100.0; 3 * room.pos.len()]; let file = write(&room, &light, &shot).unwrap();
        let word = |k: usize| u32::from_le_bytes(file[k..k + 4].try_into().unwrap()) as usize; assert_eq!((&file[..4], word(8)), (&b"glTF"[..], file.len())); let n = word(12); let head: Value = serde_json::from_slice(&file[20..20 + n]).unwrap(); let data = &file[28 + n..]; assert_eq!(word(20 + n), data.len());
        let part = |k: usize| { let v = &head["bufferViews"][k]; let a = v["byteOffset"].as_u64().unwrap() as usize; &data[a..a + v["byteLength"].as_u64().unwrap() as usize] };
        let mut r = png::Decoder::new(std::io::Cursor::new(part(0))).read_info().unwrap(); let (w, h) = (r.info().width as usize, r.info().height as usize); let mut pixels = vec![0; 3 * w * h]; r.next_frame(&mut pixels).unwrap();
        let names: Vec<&str> = head["nodes"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect(); assert!(["Floor", "Ceiling", "Wall north"].iter().all(|n| names.contains(n)) && names.iter().any(|n| n.starts_with("Person ")) && names.iter().any(|n| n.starts_with("Ball ")), "{names:?}");
        for m in head["meshes"].as_array().unwrap() {
            let p = &m["primitives"][0]; let get = |k: &Value| { let a = &head["accessors"][k.as_u64().unwrap() as usize]; (part(a["bufferView"].as_u64().unwrap() as usize), a["count"].as_u64().unwrap() as usize) };
            let ((at, n), (uv, _), (index, _)) = (get(&p["attributes"]["POSITION"]), get(&p["attributes"]["TEXCOORD_0"]), get(&p["indices"])); let floats = |b: &[u8]| b.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>(); let (at, uv) = (floats(at), floats(uv));
            let index: Vec<usize> = index.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap()) as usize).collect(); assert!(index.iter().all(|i| *i < n) && at.len() == 3 * n && uv.iter().all(|v| (0.0..=1.0).contains(v)));
            if m["name"] != "Floor" { continue; }
            let c: Vec<u8> = index.iter().map(|i| { let (x, y) = ((uv[2 * i] * w as f32) as usize, (uv[2 * i + 1] * h as f32) as usize); pixels[3 * (y.min(h - 1) * w + x.min(w - 1))] }).collect(); let want = (screen(room.rects[0].reflectance * 100.0, &shot).x * 255.0) as u8; assert!(c.iter().all(|v| v.abs_diff(want) <= 1), "{c:?} {want}");
        }
    }
}
