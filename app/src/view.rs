//! Draws the room with wgpu into its own image, which the window then shows behind the controls.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use bytemuck::{Pod, Zeroable};
use eframe::{egui, egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor}, wgpu};
use glam::{Mat4, Vec3, Vec4};
use crate::room::{Kind, Room};

/// Very dark grey around the room (#121212 on screen), so that black inside it means "no light".
const AROUND: wgpu::Color = wgpu::Color { r: 0.0024, g: 0.0024, b: 0.0024, a: 1.0 };
const SAMPLES: u32 = 4;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
pub struct Look { pub vp: Mat4, pub eye: Vec4, pub screen: [f32; 2], pub exposure: f32, pub answer: f32, pub miss: f32, pub line: f32, pub ink: f32, pub plain: f32, pub lux: f32, pub contours: f32, pub range: f32, pub rays: f32, pub people: [f32; 4], pub white: Mat4, pub ratio: [f32; 4] }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct GpuRect { corner: Vec4, u: Vec4, v: Vec4, n: Vec4, start: u32, nu: u32, nv: u32, kind: u32 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct GpuEdge { a: Vec4, b: Vec4, r1: u32, r2: u32, outline: u32, whole: u32 }

/// Blurred reflections need many rays. All in one picture stop everything for a moment, in a large window for a good part of a second (Axel, 31 December 2026: half gloss on the floor of the museum). So a picture is drawn with few,
/// and once everything rests the many come in this many parts, one with each new picture, unseen until all are there. It ends as soon as something moves. The same number as PARTS in view.wgsl.
const PARTS: u32 = 16;
/// Whether parts are still missing, so that the window asks for another picture.
pub static MORE: AtomicBool = AtomicBool::new(false);
/// How much smaller the picture is in which the blurred reflections of polished surfaces are worked out while something moves, for each point of the screen: 3 pixels where two make a point.
const COARSE: f32 = 1.5;
/// Exact enough for a surface and a distance in one number.
const KEEP: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
struct Fine { work: wgpu::TextureView, read: wgpu::BindGroup, sum: wgpu::TextureView, show: wgpu::BindGroup }

struct Target { /** what is where, and how much stands around it; as large as the screen in points */ near: [wgpu::TextureView; 3], near_depth: wgpu::TextureView, nook: [wgpu::BindGroup; 3], coarse: [wgpu::TextureView; 2], coarse_depth: wgpu::TextureView, glimpse: [wgpu::BindGroup; 2], fine: Option<Fine>, size: [u32; 2], multi: wgpu::TextureView, depth: wgpu::TextureView, image: wgpu::TextureView, show: wgpu::BindGroup, small: [wgpu::TextureView; 2], shrunk: wgpu::BindGroup, frost: wgpu::BindGroup }

pub struct View {
    look: wgpu::Buffer, light: wgpu::Buffer, scene: wgpu::BindGroup, scene_layout: wgpu::BindGroupLayout, show_layout: wgpu::BindGroupLayout,
    /** contact shadows: places, spheres, what stands around, smoothed, laid over the picture */ touch: [wgpu::RenderPipeline; 5], glimmer: wgpu::RenderPipeline, soften: [wgpu::RenderPipeline; 2], matt: wgpu::RenderPipeline, polish: wgpu::RenderPipeline, ball: wgpu::RenderPipeline, glass: wgpu::RenderPipeline, ink: wgpu::RenderPipeline, copy: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline, haze: wgpu::RenderPipeline, frost: wgpu::RenderPipeline, frost_layout: wgpu::BindGroupLayout, panes: wgpu::Buffer, many: u32, add: wgpu::RenderPipeline, /** the parts that are there, whether anything in this room needs them, whether they are on show */ part: u32, rough: bool, whole: bool, /** the room and the light that are drawn */ drawn: Option<(Arc<Room>, Arc<Vec<[u32; 4]>>)>,
    shown: AtomicBool, last: Vec<u8>, solid: u32, rects: u32, edges: u32, target: Option<Target>,
}

/// Every edge once, with the surfaces it belongs to: it shows when one of them faces the eye.
fn edges(room: &Room) -> Vec<GpuEdge> {
    let mut whole = 0; let mut list: Vec<GpuEdge> = vec![]; let mut known = std::collections::HashMap::new(); let key = |p: Vec3| ((p.x * 5000.0).round() as i32, (p.y * 5000.0).round() as i32, (p.z * 5000.0).round() as i32);
    for (i, r) in room.rects.iter().enumerate() {
        if r.kind == Kind::Bounds && r.v.y > 0.5 { whole = i as u32; }      // the box around a person: the shader looks inside it to draw only the outer line (Axel, 29 December 2026)
        if r.kind == Kind::Bounds { continue; }
        if matches!(r.kind, Kind::Ball | Kind::Mirror) {         // its outline: a circle that the shader turns towards the eye
            for k in 0..64 { list.push(GpuEdge { a: Vec4::splat(k as f32 / 64.0), b: Vec4::splat((k + 1) as f32 / 64.0), r1: i as u32, r2: i as u32, outline: 2, whole: 0 }); }
            continue;
        }
        let (a, b, c, d) = (r.corner, r.corner + r.u, r.corner + r.u + r.v, r.corner + r.v);
        for (p, q) in if r.tri { vec![(a, b), (b, d), (d, a)] } else { vec![(a, b), (b, c), (c, d), (d, a)] } {
            let (i1, i2) = (key(p), key(q)); let ends = (i1.min(i2), i1.max(i2));
            match known.get(&ends).map(|k: &usize| &mut list[*k]) {
                Some(e) => { e.r2 = i as u32; e.outline = r.tri as u32; }
                None => { known.insert(ends, list.len()); list.push(GpuEdge { a: p.extend(0.0), b: q.extend(0.0), r1: i as u32, r2: i as u32, outline: 0, whole: if r.tri { whole } else { 0 } }); }
            }
        }
    }
    list
}

fn buffer(device: &wgpu::Device, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

/// Everything the graphics chip needs to know about one room.
fn furnish(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, look: &wgpu::Buffer, room: &Room) -> (wgpu::Buffer, wgpu::BindGroup, u32, u32, u32, bool) {
    let mut soft = room.pos.len() as u32;                        // after the patches come six entries for each soft body, see Room::soft
    let mut corner = soft + 6 * room.rects.iter().filter(|r| r.kind == Kind::Bounds && r.v.z > 0.5).count() as u32;      // and three for each triangle of a model
    let rects: Vec<GpuRect> = room.rects.iter().map(|r| GpuRect {
        corner: r.corner.extend(r.reflectance.x), u: r.u.extend(r.reflectance.y), v: r.v.extend(if r.smooth() { 2.0 } else if r.tri { 1.0 } else { -r.gloss }), n: r.n.extend(r.reflectance.z),
        start: if r.kind == Kind::Bounds && r.v.z > 0.5 { soft += 6; soft - 6 } else { r.start as u32 }, nu: r.nu as u32, nv: if r.smooth() { corner += 3; corner - 3 } else { r.nv as u32 }, kind: match r.kind { Kind::Matt | Kind::Window => 0, Kind::Gloss => 1, Kind::Glass => 2, Kind::Ball => 3, Kind::Metal => 4, Kind::Mirror => 5, Kind::Bounds => 7 },
    }).collect();
    let edges = edges(room);
    let rect_buffer = buffer(device, size_of_val(&rects[..]), wgpu::BufferUsages::STORAGE); queue.write_buffer(&rect_buffer, 0, bytemuck::cast_slice(&rects));
    let edge_buffer = buffer(device, size_of_val(&edges[..]), wgpu::BufferUsages::STORAGE); queue.write_buffer(&edge_buffer, 0, bytemuck::cast_slice(&edges));
    let light = buffer(device, corner as usize * 16, wgpu::BufferUsages::STORAGE);
    fn bind(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> { wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() } }
    let scene = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &[bind(0, look), bind(1, &rect_buffer), bind(2, &edge_buffer), bind(3, &light)] });
    (light, scene, room.rects.iter().filter(|r| r.kind != Kind::Glass).count() as u32, rects.len() as u32, edges.len() as u32, room.rects.iter().any(|r| matches!(r.kind, Kind::Metal | Kind::Mirror | Kind::Gloss) && r.gloss < 0.97 || matches!(r.kind, Kind::Matt | Kind::Ball) && r.gloss > 0.0 && r.gloss < 0.97))
}

impl View {
    pub fn new(state: &egui_wgpu::RenderState, room: &Room) -> Self {
        let (device, queue) = (&state.device, &state.queue);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("view.wgsl").into()) });
        let look = buffer(device, size_of::<Look>(), wgpu::BufferUsages::UNIFORM);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let buf = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let storage = buf(wgpu::BufferBindingType::Storage { read_only: true });
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
            entry(0, buf(wgpu::BufferBindingType::Uniform)), entry(1, storage), entry(2, storage), entry(3, storage)] });
        let show_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
            entry(0, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false })] });
        let frost_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
            entry(0, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }), entry(1, storage)] });
        let (light, scene, solid, rects, edges, rough) = furnish(device, queue, &scene_layout, &look, room);

        let pipeline = |layouts: &[&wgpu::BindGroupLayout], vs, fs, blend, depth: Option<(bool, u32)>, format| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &layouts.iter().map(|l| Some(*l)).collect::<Vec<_>>(), immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs), layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: depth.map(|(write, _)| wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: depth.map_or(1, |d| d.1), ..Default::default() },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None, cache: None,
            })
        };
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING); let mixed = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusConstant, operation: wgpu::BlendOperation::Add };
        let times = |src_factor, dst_factor| wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add }; let times = Some(wgpu::BlendState { color: times(wgpu::BlendFactor::Dst, wgpu::BlendFactor::Zero), alpha: times(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One) }); let both = [&scene_layout, &show_layout];
        Self {
            touch: [pipeline(&both[..1], "bare", "where_flat", None, Some((true, 1)), KEEP), pipeline(&both[..1], "round", "where_ball", None, Some((true, 1)), KEEP), pipeline(&both, "full", "nook", None, None, KEEP), pipeline(&both, "full", "calm", None, None, KEEP), pipeline(&both, "full", "settle", times, None, COLOR)],
            matt: pipeline(&[&scene_layout], "surface", "paint", None, Some((true, SAMPLES)), COLOR),
            polish: pipeline(&[&scene_layout, &show_layout], "shiny", "polish", None, Some((true, SAMPLES)), COLOR), glimmer: pipeline(&[&scene_layout], "shiny", "glimmer", None, Some((true, 1)), KEEP), soften: ["soften_far", "soften_near"].map(|how| pipeline(&[&scene_layout, &show_layout], "shiny", how, None, Some((true, 1)), KEEP)),
            ball: pipeline(&[&scene_layout, &show_layout], "round", "ball", None, Some((true, SAMPLES)), COLOR),
            glass: pipeline(&[&scene_layout], "surface", "paint", over, Some((false, SAMPLES)), COLOR),
            ink: pipeline(&[&scene_layout], "wire", "ink", over, Some((false, SAMPLES)), COLOR),
            copy: pipeline(&[&show_layout], "full", "copy", None, None, state.target_format),
            shrink: pipeline(&[&show_layout], "full", "shrink", None, None, COLOR), haze: pipeline(&[&show_layout], "full", "haze", None, None, COLOR), frost: pipeline(&[&frost_layout], "sheet", "frost", over, None, state.target_format),
            panes: buffer(device, PANES as usize * size_of::<Pane>(), wgpu::BufferUsages::STORAGE), many: 0, frost_layout, add: pipeline(&[&show_layout], "full", "add", Some(wgpu::BlendState { color: mixed, alpha: mixed }), None, COLOR), part: 0, rough, whole: false, drawn: None,
            last: vec![], shown: AtomicBool::new(false), solid, rects, edges, look, light, scene, scene_layout, show_layout, target: None,
        }
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2], scale: f32) {
        if self.target.as_ref().is_some_and(|t| t.size == size) { return; }
        let make = |size: [u32; 2], format, samples, usage| device.create_texture(&wgpu::TextureDescriptor {
            label: None, size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: samples,
            dimension: wgpu::TextureDimension::D2, format, usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
        }).create_view(&Default::default());
        self.whole = false; self.last.clear(); let little = size.map(|s| (s as f32 / (COARSE * scale).max(1.0)).ceil() as u32); let coarse = [0, 1].map(|_| make(little, KEEP, 1, wgpu::TextureUsages::TEXTURE_BINDING)); let image = make(size, COLOR, 1, wgpu::TextureUsages::TEXTURE_BINDING); let points = size.map(|s| (s as f32 / scale.max(1.0)).ceil() as u32); let near = [0, 1, 2].map(|_| make(points, KEEP, 1, wgpu::TextureUsages::TEXTURE_BINDING));
        let small = [0, 1].map(|_| make(size.map(|s| s.div_ceil(16)), COLOR, 1, wgpu::TextureUsages::TEXTURE_BINDING));
        let of = |view| wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }; let read = |view| device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.show_layout, entries: &[of(view)] });
        let (show, shrunk) = (read(&image), read(&small[0])); let (nook, glimpse) = ([0, 1, 2].map(|k| read(&near[k])), [read(&coarse[0]), read(&coarse[1])]); let frost = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.frost_layout, entries: &[of(&small[1]), wgpu::BindGroupEntry { binding: 1, resource: self.panes.as_entire_binding() }] });
        self.target = Some(Target { nook, near, near_depth: make(points, DEPTH, 1, wgpu::TextureUsages::empty()), glimpse, coarse, coarse_depth: make(little, DEPTH, 1, wgpu::TextureUsages::empty()), fine: None, size, multi: make(size, COLOR, SAMPLES, wgpu::TextureUsages::empty()), depth: make(size, DEPTH, SAMPLES, wgpu::TextureUsages::empty()), image, show, small, shrunk, frost });
    }
}

/// One frame: how to look at the room, the room if it changed, and the light if it changed.
pub struct Frame { pub look: Look, pub room: Arc<Room>, pub light: Arc<Vec<[u32; 4]>>, /** nothing moves, so there is time for the finer reflections */ pub rest: bool }

/// Painted lux, how decided, and the answer's lux in red, green and blue, as the shader reads them.
pub fn pack(wish: f32, decided: f32, real: &[f32]) -> [u32; 4] {
    // two 16-bit floats in one number; next to nothing becomes nothing
    let half = |x: f32| { let b = x.clamp(0.0, 65000.0).to_bits(); if b < 0x38800000 { 0 } else { (b - 0x38000000 + 0x1000) >> 13 } };
    [half(wish) | half(decided) << 16, real[0].to_bits(), real[1].to_bits(), real[2].to_bits()]
}

/// A pass that fills a whole picture with one drawing.
fn flat<'a>(encoder: &'a mut wgpu::CommandEncoder, to: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None, depth_stencil_attachment: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })] })
}
impl View {
    /// The two further pictures that the finer reflections need; only made in rooms that have any.
    fn refine(&mut self, device: &wgpu::Device) {
        let t = self.target.as_mut().unwrap(); if t.fine.is_some() { return; }
        let make = || device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: t.size[0], height: t.size[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: COLOR, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[] }).create_view(&Default::default());
        let read = |view: &wgpu::TextureView| device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.show_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }] });
        let (work, sum) = (make(), make()); t.fine = Some(Fine { read: read(&work), show: read(&sum), work, sum });
    }
    /// The blurred reflections of polished surfaces, small and quick, see `glimmer` in view.wgsl.
    fn glimmer(&self, encoder: &mut wgpu::CommandEncoder) {
        let t = self.target.as_ref().unwrap(); for (how, from, to) in [(&self.glimmer, None, 0), (&self.soften[0], Some(0), 1), (&self.soften[1], Some(1), 0)] { let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.coarse[to], depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.coarse_depth, stencil_ops: None, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }) }),
        });
        pass.set_bind_group(0, &self.scene, &[]); if let Some(k) = from { pass.set_bind_group(1, &t.glimpse[k] as &wgpu::BindGroup, &[]); } pass.set_pipeline(how); pass.draw(0..6, 0..self.solid); }
    }
    /// How much stands close around each point, see `nook` in view.wgsl.
    fn nooks(&self, encoder: &mut wgpu::CommandEncoder) {
        let t = self.target.as_ref().unwrap();
        { let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.near[0], depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.near_depth, stencil_ops: None, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }) }),
        });
        pass.set_bind_group(0, &self.scene, &[]); for how in &self.touch[..2] { pass.set_pipeline(how); pass.draw(0..6, 0..self.solid); } }
        for k in 0..2 { let mut pass = flat(encoder, &t.near[k + 1], wgpu::LoadOp::Clear(wgpu::Color::WHITE)); pass.set_bind_group(0, &self.scene, &[]); pass.set_bind_group(1, &t.nook[k], &[]); pass.set_pipeline(&self.touch[2 + k]); pass.draw(0..3, 0..1); }
    }
    /// The room, into the picture on show or into the one where the parts come from.
    fn draw(&self, encoder: &mut wgpu::CommandEncoder, part: bool, touch: bool) {
        let t = self.target.as_ref().unwrap(); let to = if part { &t.fine.as_ref().unwrap().work } else { &t.image };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.multi, depth_slice: None, resolve_target: Some(to),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(AROUND), store: wgpu::StoreOp::Discard } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.depth, stencil_ops: None,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }) }),
        });
        pass.set_bind_group(0, &self.scene, &[]);
        pass.set_pipeline(&self.matt); pass.draw(0..6, 0..self.solid);
        pass.set_bind_group(1, &t.glimpse[0], &[]); pass.set_pipeline(&self.ball); pass.draw(0..6, 0..self.solid);
        pass.set_pipeline(&self.polish); pass.draw(0..6, 0..self.solid);
        if self.rects > self.solid { pass.set_pipeline(&self.glass); pass.draw(0..6, self.solid..self.rects); }
        pass.set_pipeline(&self.ink); pass.draw(0..6, 0..self.edges); drop(pass);
        if touch { let mut pass = flat(encoder, to, wgpu::LoadOp::Load); pass.set_bind_group(0, &self.scene, &[]); pass.set_bind_group(1, &t.nook[2], &[]); pass.set_pipeline(&self.touch[4]); pass.draw(0..3, 0..1); }
    }
    /// The small, blurred picture behind the frosted glass.
    fn haze(&self, encoder: &mut wgpu::CommandEncoder) {
        let t = self.target.as_ref().unwrap(); for (to, how, from) in [(&t.small[0], &self.shrink, &t.show), (&t.small[1], &self.haze, &t.shrunk)] { let mut pass = flat(encoder, to, wgpu::LoadOp::Clear(AROUND)); pass.set_pipeline(how); pass.set_bind_group(0, from, &[]); pass.draw(0..3, 0..1); }
    }
}

impl CallbackTrait for Frame {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, screen: &ScreenDescriptor, encoder: &mut wgpu::CommandEncoder, all: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let view: &mut View = all.get_mut().unwrap(); view.many = 0;
        let size = screen.size_in_pixels.map(|s| s.max(1)); view.resize(device, size, screen.pixels_per_point);
        let look = Look { screen: size.map(|s| s as f32), line: 1.1 * screen.pixels_per_point, ..self.look };
        // nothing changed since the last picture, and that one really reached the window (a covered window drops it): show that again (a hover or a blinking dot shouldn't cost a new one)
        let shown = view.shown.swap(false, Relaxed); // always handed over and compared here: a window library that lays a picture out twice throws the first one away, and with it went a new gloss (31 December 2026)
        let new = view.drawn.as_ref().is_none_or(|d| !Arc::ptr_eq(&d.0, &self.room)); let fresh = new || view.drawn.as_ref().is_none_or(|d| !Arc::ptr_eq(&d.1, &self.light)); let same = !fresh && shown && view.last == bytemuck::bytes_of(&look);
        if new { (view.light, view.scene, view.solid, view.rects, view.edges, view.rough) = furnish(device, queue, &view.scene_layout, &view.look, &self.room); }
        if fresh { queue.write_buffer(&view.light, 0, bytemuck::cast_slice(&self.light)); view.drawn = Some((self.room.clone(), self.light.clone())); }
        let real = look.answer * (1.0 - look.miss) * (1.0 - look.lux) * (1.0 - look.plain); let needs = view.rough && real > 0.0;
        let touch = real > 0.0 && look.white.w_axis.y > 0.0;
        if !same { view.last = bytemuck::bytes_of(&look).to_vec(); let mut quick = look; if needs { quick.ratio[3] = -1.0; view.glimmer(encoder); } queue.write_buffer(&view.look, 0, bytemuck::bytes_of(&quick)); if touch { view.nooks(encoder); } view.draw(encoder, false, touch); view.whole = false; view.part = 0; view.haze(encoder); }
        else if needs && self.rest && !view.whole {
            view.refine(device); let part = view.part + 1; let mut finer = look; finer.rays = 256.0; finer.ratio[3] = part as f32; queue.write_buffer(&view.look, 0, bytemuck::bytes_of(&finer)); view.draw(encoder, true, touch);
            let fine = view.target.as_ref().unwrap().fine.as_ref().unwrap(); let mut pass = flat(encoder, &fine.sum, if part == 1 { wgpu::LoadOp::Clear(AROUND) } else { wgpu::LoadOp::Load }); let k = 1.0 / part as f64;
            pass.set_blend_constant(wgpu::Color { r: k, g: k, b: k, a: k }); pass.set_pipeline(&view.add); pass.set_bind_group(0, &fine.read, &[]); pass.draw(0..3, 0..1); drop(pass);
            view.part = part; if part == PARTS { view.whole = true; view.part = 0; }
        } else if !self.rest { view.part = 0; }
        MORE.store(needs && !view.whole, Relaxed);
        vec![]
    }
    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, all: &CallbackResources) {
        let view: &View = all.get().unwrap(); view.shown.store(true, Relaxed);
        pass.set_pipeline(&view.copy); let t = view.target.as_ref().unwrap(); pass.set_bind_group(0, t.fine.as_ref().filter(|_| view.whole).map_or(&t.show, |f| &f.show), &[]); pass.draw(0..3, 0..1);
    }
}

const PANES: u32 = 64;
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Pane { at: [f32; 4], how: [f32; 4] }
/// A piece of frosted glass over the room. round: corner radius in points, more: how much lighter, clear: how much of the room shows, a: how visible it is.
pub struct Frost { pub rect: egui::Rect, pub round: f32, pub more: f32, pub clear: f32, pub a: f32, pub place: AtomicU32 }
impl CallbackTrait for Frost {
    fn prepare(&self, _: &wgpu::Device, queue: &wgpu::Queue, screen: &ScreenDescriptor, _: &mut wgpu::CommandEncoder, all: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let view: &mut View = all.get_mut().unwrap(); let k = screen.pixels_per_point; let r = self.rect; let n = view.many.min(PANES - 1); view.many = n + 1; self.place.store(n, Relaxed);
        queue.write_buffer(&view.panes, n as u64 * size_of::<Pane>() as u64, bytemuck::bytes_of(&Pane { at: [r.left() * k, r.top() * k, r.right() * k, r.bottom() * k], how: [self.round * k, self.more, self.clear, self.a] })); vec![]
    }
    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, all: &CallbackResources) {
        let view: &View = all.get().unwrap(); let n = self.place.load(Relaxed); pass.set_pipeline(&view.frost); pass.set_bind_group(0, &view.target.as_ref().unwrap().frost, &[]); pass.draw(0..3, n..n + 1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_is_sound() {
        // a slip in it shows only in the browser, as a black window (31 December 2026)
        let all = eframe::wgpu::naga::front::wgsl::parse_str(include_str!("view.wgsl")).map_err(|e| e.emit_to_string(include_str!("view.wgsl"))).unwrap();
        for name in ["polish", "glimmer", "soften_far", "soften_near", "paint", "ball", "add", "where_flat", "where_ball", "nook", "calm", "settle"] { assert!(all.entry_points.iter().any(|e| e.name == name), "{name}"); }
    }
}
