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

struct Target { size: [u32; 2], multi: wgpu::TextureView, depth: wgpu::TextureView, image: wgpu::TextureView, show: wgpu::BindGroup, small: [wgpu::TextureView; 2], shrunk: wgpu::BindGroup, frost: wgpu::BindGroup }

pub struct View {
    look: wgpu::Buffer, light: wgpu::Buffer, scene: wgpu::BindGroup, scene_layout: wgpu::BindGroupLayout, show_layout: wgpu::BindGroupLayout,
    matt: wgpu::RenderPipeline, polish: wgpu::RenderPipeline, ball: wgpu::RenderPipeline, glass: wgpu::RenderPipeline, ink: wgpu::RenderPipeline, copy: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline, haze: wgpu::RenderPipeline, frost: wgpu::RenderPipeline, frost_layout: wgpu::BindGroupLayout, panes: wgpu::Buffer, many: u32,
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
fn furnish(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, look: &wgpu::Buffer, room: &Room) -> (wgpu::Buffer, wgpu::BindGroup, u32, u32, u32) {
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
    (light, scene, room.rects.iter().filter(|r| r.kind != Kind::Glass).count() as u32, rects.len() as u32, edges.len() as u32)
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
        let (light, scene, solid, rects, edges) = furnish(device, queue, &scene_layout, &look, room);

        let pipeline = |layout: &wgpu::BindGroupLayout, vs, fs, blend, depth: Option<bool>, format| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(layout)], immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs), layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: depth.map(|write| wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: if depth.is_some() { SAMPLES } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None, cache: None,
            })
        };
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Self {
            matt: pipeline(&scene_layout, "surface", "paint", None, Some(true), COLOR),
            polish: pipeline(&scene_layout, "shiny", "polish", None, Some(true), COLOR),
            ball: pipeline(&scene_layout, "round", "ball", None, Some(true), COLOR),
            glass: pipeline(&scene_layout, "surface", "paint", over, Some(false), COLOR),
            ink: pipeline(&scene_layout, "wire", "ink", over, Some(false), COLOR),
            copy: pipeline(&show_layout, "full", "copy", None, None, state.target_format),
            shrink: pipeline(&show_layout, "full", "shrink", None, None, COLOR), haze: pipeline(&show_layout, "full", "haze", None, None, COLOR), frost: pipeline(&frost_layout, "sheet", "frost", over, None, state.target_format),
            panes: buffer(device, PANES as usize * size_of::<Pane>(), wgpu::BufferUsages::STORAGE), many: 0, frost_layout,
            last: vec![], shown: AtomicBool::new(false), solid, rects, edges, look, light, scene, scene_layout, show_layout, target: None,
        }
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.size == size) { return; }
        let make = |size: [u32; 2], format, samples, usage| device.create_texture(&wgpu::TextureDescriptor {
            label: None, size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: samples,
            dimension: wgpu::TextureDimension::D2, format, usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
        }).create_view(&Default::default());
        let image = make(size, COLOR, 1, wgpu::TextureUsages::TEXTURE_BINDING);
        let small = [0, 1].map(|_| make(size.map(|s| s.div_ceil(16)), COLOR, 1, wgpu::TextureUsages::TEXTURE_BINDING));
        let of = |view| wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }; let read = |view| device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.show_layout, entries: &[of(view)] });
        let (show, shrunk) = (read(&image), read(&small[0])); let frost = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.frost_layout, entries: &[of(&small[1]), wgpu::BindGroupEntry { binding: 1, resource: self.panes.as_entire_binding() }] });
        self.target = Some(Target { size, multi: make(size, COLOR, SAMPLES, wgpu::TextureUsages::empty()), depth: make(size, DEPTH, SAMPLES, wgpu::TextureUsages::empty()), image, show, small, shrunk, frost });
    }
}

/// One frame: how to look at the room, the room if it changed, and the light if it changed.
pub struct Frame { pub look: Look, pub room: Option<Arc<Room>>, pub light: Option<Arc<Vec<[u32; 4]>>> }

/// Painted lux, how decided, and the answer's lux in red, green and blue, as the shader reads them.
pub fn pack(wish: f32, decided: f32, real: &[f32]) -> [u32; 4] {
    // two 16-bit floats in one number; next to nothing becomes nothing
    let half = |x: f32| { let b = x.clamp(0.0, 65000.0).to_bits(); if b < 0x38800000 { 0 } else { (b - 0x38000000 + 0x1000) >> 13 } };
    [half(wish) | half(decided) << 16, real[0].to_bits(), real[1].to_bits(), real[2].to_bits()]
}

impl CallbackTrait for Frame {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, screen: &ScreenDescriptor, encoder: &mut wgpu::CommandEncoder, all: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let view: &mut View = all.get_mut().unwrap(); view.many = 0;
        let size = screen.size_in_pixels.map(|s| s.max(1)); view.resize(device, size);
        let look = Look { screen: size.map(|s| s as f32), line: 1.1 * screen.pixels_per_point, ..self.look };
        // nothing changed since the last picture, and that one really reached the window (a covered window drops it): show that again (a hover or a blinking dot shouldn't cost a new one)
        let shown = view.shown.swap(false, Relaxed); if self.room.is_none() && self.light.is_none() && shown && view.last == bytemuck::bytes_of(&look) { return vec![]; } view.last = bytemuck::bytes_of(&look).to_vec();
        queue.write_buffer(&view.look, 0, bytemuck::bytes_of(&look));
        if let Some(r) = &self.room { (view.light, view.scene, view.solid, view.rects, view.edges) = furnish(device, queue, &view.scene_layout, &view.look, r); }
        if let Some(l) = &self.light { queue.write_buffer(&view.light, 0, bytemuck::cast_slice(l)); }
        let t = view.target.as_ref().unwrap();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.multi, depth_slice: None, resolve_target: Some(&t.image),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(AROUND), store: wgpu::StoreOp::Discard } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.depth, stencil_ops: None,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }) }),
        });
        pass.set_bind_group(0, &view.scene, &[]);
        pass.set_pipeline(&view.matt); pass.draw(0..6, 0..view.solid);
        pass.set_pipeline(&view.ball); pass.draw(0..6, 0..view.solid);
        pass.set_pipeline(&view.polish); pass.draw(0..6, 0..view.solid);
        if view.rects > view.solid { pass.set_pipeline(&view.glass); pass.draw(0..6, view.solid..view.rects); }
        pass.set_pipeline(&view.ink); pass.draw(0..6, 0..view.edges); drop(pass);
        for (to, how, from) in [(&t.small[0], &view.shrink, &t.show), (&t.small[1], &view.haze, &t.shrunk)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None, depth_stencil_attachment: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(AROUND), store: wgpu::StoreOp::Store } })] });
            pass.set_pipeline(how); pass.set_bind_group(0, from, &[]); pass.draw(0..3, 0..1);
        }
        vec![]
    }
    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, all: &CallbackResources) {
        let view: &View = all.get().unwrap(); view.shown.store(true, Relaxed);
        pass.set_pipeline(&view.copy); pass.set_bind_group(0, &view.target.as_ref().unwrap().show, &[]); pass.draw(0..3, 0..1);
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
