//! Puts quads on a texture.

use crate::canvas::{Quad, BACKDROP, LIGHT, RECT};
use crate::frame::Behind;
use crate::text::{Text, ATLAS};
use lyra_core::quick::QuickMap;
use std::ops::Range;
use std::sync::{Arc, OnceLock};
use wgpu::util::DeviceExt;

/// Side of the cover texture.
pub const COVER: u32 = 640;
const SOFT: u32 = 24;
/// Floats in what the shader knows about the whole picture.
const GLOBALS: usize = 16;
/// Fine enough that a dark, blurred picture has no steps in it.
const HAZE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    frame_layout: wgpu::BindGroupLayout,
    shared_layout: wgpu::BindGroupLayout,
    shared: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    atlas: wgpu::Texture,
    cover: Cover,
    /// The one before it, and how far the change from it has come, 0 to 1.
    before: Cover,
    pub fade: f32,
    /// A picture of the listener's own.
    picture: wgpu::TextureView,
    /// What is behind the stage, and the cover before it, with the blur worked out.
    haze: [wgpu::TextureView; 2],
    /// Which picture that is, how blurred it is, and the change of pictures it was made after.
    haze_of: Option<(u32, u32, u32)>,
    changes: u32,
    hazer: wgpu::RenderPipeline,
    pipelines: QuickMap<wgpu::TextureFormat, [Pipeline; PROGRAMS.len()]>,
}

/// The shader's programs. The first ones are for all that lyrics need, and there before anything
/// is drawn. The others come a little later.
const PROGRAMS: [&str; 7] = ["fs_letters", "fs_shapes", "fs_light", "fs_colours", "fs_hazy", "fs_picture", "fs_glass"];
const FIRST: usize = 3;
type Pipeline = Arc<OnceLock<wgpu::RenderPipeline>>;

/// The one that draws `q`. `hazy` is whether the picture behind everything is as in
/// [`Gpu::hazy`].
fn program(q: &Quad, hazy: bool) -> usize {
    if q.kind < RECT {
        0
    } else if q.kind == LIGHT {
        2
    } else if q.kind == BACKDROP {
        if q.a[2] == Behind::Colours as u8 as f32 { 3 } else if hazy { 4 } else { 5 }
    } else if q.is_glass() {
        6
    } else {
        1
    }
}

/// The album cover, sharp and blurred.
#[derive(Clone)]
struct Cover {
    sharp: wgpu::TextureView,
    soft: wgpu::TextureView,
}

/// Buffers for one thing drawn each frame: a window, or a preview.
#[derive(Default)]
pub struct Slot {
    uniform: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    quads: Option<(wgpu::Buffer, usize)>,
    /// Which of them are drawn at once, and by which program.
    runs: Vec<(usize, Range<u32>)>,
}

impl Gpu {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Gpu {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lyra"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let shared_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                texture(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(2),
                texture(3),
                texture(4),
                texture(5),
                texture(6),
                texture(7),
                texture(8),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&frame_layout), Some(&shared_layout)],
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let atlas = make_atlas(&device, ATLAS);
        let cover = make_cover(&device, &queue, &[90u8, 90, 90, 255].repeat(4), 2);
        let (before, picture) = (cover.clone(), cover.sharp.clone());
        let haze = [cover.sharp.clone(), cover.sharp.clone()];
        let views = [&cover.sharp, &cover.soft, &before.sharp, &before.soft, &picture, &haze[0], &haze[1]];
        let shared = shared_group(&device, &shared_layout, &sampler, &atlas, views);
        let hazer = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("haze"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_haze"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_haze"),
                compilation_options: Default::default(),
                targets: &[Some(HAZE.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Gpu {
            device,
            queue,
            shader,
            layout,
            frame_layout,
            shared_layout,
            shared,
            sampler,
            atlas,
            cover,
            before,
            fade: 1.0,
            picture,
            haze,
            haze_of: None,
            changes: 0,
            hazer,
            pipelines: QuickMap::default(),
        }
    }

    /// `pixels`: RGBA, `side` pixels square. The cover until now is kept, for `fade`.
    pub fn set_cover(&mut self, pixels: &[u8], side: u32) {
        let new = make_cover(&self.device, &self.queue, pixels, side);
        self.before = std::mem::replace(&mut self.cover, new);
        self.changes += 1;
        self.share();
    }

    /// Any picture, for the stage.
    pub fn set_picture(&mut self, p: &Picture) {
        self.picture = make_picture(&self.device, &self.queue, &p.pixels, p.width, p.height);
        self.changes += 1;
        self.share();
    }

    fn share(&mut self) {
        let (now, old) = (&self.cover, &self.before);
        let views = [&now.sharp, &now.soft, &old.sharp, &old.soft, &self.picture, &self.haze[0], &self.haze[1]];
        self.shared = shared_group(&self.device, &self.shared_layout, &self.sampler, &self.atlas, views);
    }

    /// Works out the blur of what is behind the stage, unless it is done: once for all frames,
    /// instead of for every pixel in each. Says whether that is all there is to see of it, or
    /// whether it is so little blurred that there is more: the shader's `filling` asks the same.
    fn hazy(&mut self, kind: u32, blur: f32) -> bool {
        let want = Some((kind, blur.to_bits(), self.changes));
        if self.haze_of != want {
            self.haze_of = want;
            self.haze = if kind == Behind::Picture as u32 {
                let one = self.blurred(&self.picture, blur);
                [one.clone(), one]
            } else {
                [&self.cover, &self.before].map(|c| self.blurred(&c.sharp, blur))
            };
            self.share();
        }
        let from = if kind == Behind::Picture as u32 { &self.picture } else { &self.cover.sharp }.texture();
        let size = from.width().max(from.height()) as f32;
        size <= 160.0 * (blur * (size.log2() - 3.6)).floor().exp2()
    }

    fn blurred(&self, picture: &wgpu::TextureView, blur: f32) -> wgpu::TextureView {
        let from = picture.texture();
        let (w, h) = (from.width() as f32, from.height() as f32);
        let k = (COVER as f32 / w.max(h)).min(1.0);
        let size = wgpu::Extent3d { width: (w * k).ceil() as u32, height: (h * k).ceil() as u32, depth_or_array_layers: 1 };
        let view = self
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("haze"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HAZE,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let (buf, frame) = self.uniform();
        self.queue.write_buffer(&buf, 0, bytemuck::cast_slice(&[size.width as f32, size.height as f32, blur, 0.0]));
        // Only the one it is made from is looked at; the others have to be something.
        let shared = shared_group(&self.device, &self.shared_layout, &self.sampler, &self.atlas, [picture; 7]);
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.hazer);
            pass.set_bind_group(0, &frame, &[]);
            pass.set_bind_group(1, &shared, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
        view
    }

    fn uniform(&self) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: GLOBALS as u64 * 4,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.frame_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
        });
        (buf, group)
    }

    /// Sends new letters to the GPU. Call before drawing.
    pub fn upload(&mut self, text: &mut Text) {
        if self.atlas.width() != text.side {
            self.atlas = make_atlas(&self.device, text.side);
            self.share();
        }
        for u in text.uploads.drain(..) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: u.x, y: u.y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(&u.data),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(u.w * 2), rows_per_image: Some(u.h) },
                wgpu::Extent3d { width: u.w, height: u.h, depth_or_array_layers: 1 },
            );
        }
    }

    pub fn pipeline(&mut self, format: wgpu::TextureFormat) {
        if self.pipelines.contains_key(&format) {
            return;
        }
        let made: [Pipeline; PROGRAMS.len()] = Default::default();
        let build = |i: usize| {
            let (device, layout, shader, made) = (self.device.clone(), self.layout.clone(), self.shader.clone(), made[i].clone());
            move || _ = made.set(make_pipeline(&device, &layout, &shader, PROGRAMS[i], format))
        };
        // Windows builds each of them every time, which takes it a while: side by side.
        (1..FIRST).for_each(|i| _ = std::thread::spawn(build(i)));
        build(0)();
        made[..FIRST].iter().for_each(|p| _ = p.wait());
        (FIRST..PROGRAMS.len()).for_each(|i| _ = std::thread::spawn(build(i)));
        self.pipelines.insert(format, made);
    }

    /// Waits until everything can be drawn. Without this, what is behind the stage and things of
    /// glass are left out until they can.
    pub fn wait(&self) {
        self.pipelines.values().flatten().for_each(|p| _ = p.wait());
    }

    pub fn prepare(&mut self, slot: &mut Slot, size: (f32, f32), quads: &[Quad]) {
        // What fills the screen comes first, if there is anything.
        let back = quads.iter().take(3).find(|q| q.kind == BACKDROP);
        let hazy = back.filter(|q| q.a[2] > 0.5 && q.a[1] > 0.2).is_some_and(|q| self.hazy(q.a[2] as u32, q.a[1]));
        let mut globals = [0.0; GLOBALS];
        globals[..4].copy_from_slice(&[size.0, size.1, self.fade, self.atlas.width() as f32]);
        // Glass has to know what is behind it.
        globals[4..].copy_from_slice(&match back {
            Some(q) => [q.a[0], q.a[1], q.a[2], q.color[0], q.b[0], q.b[1], q.b[2], 0.0, q.color2[0], q.color2[1], q.color2[2], 0.0],
            None => [0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        });
        let (buf, _) = slot.uniform.get_or_insert_with(|| self.uniform());
        self.queue.write_buffer(buf, 0, bytemuck::cast_slice(&globals));
        slot.runs.clear();
        let mut from = 0;
        for run in quads.chunk_by(|a, b| program(a, hazy) == program(b, hazy)) {
            let to = from + run.len() as u32;
            slot.runs.push((program(&run[0], hazy), from..to));
            from = to;
        }
        if quads.is_empty() {
            return;
        }
        if slot.quads.as_ref().is_none_or(|q| q.1 < quads.len()) {
            let room = quads.len().next_power_of_two().max(256);
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (room * std::mem::size_of::<Quad>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            slot.quads = Some((buf, room));
        }
        self.queue.write_buffer(&slot.quads.as_ref().unwrap().0, 0, bytemuck::cast_slice(quads));
    }

    /// The pipeline for `format` must have been made with [`Gpu::pipeline`].
    pub fn draw(&self, slot: &Slot, format: wgpu::TextureFormat, pass: &mut wgpu::RenderPass<'_>) {
        let (Some((_, group)), Some((buf, _)), Some(p)) = (&slot.uniform, &slot.quads, self.pipelines.get(&format)) else {
            return;
        };
        if slot.runs.is_empty() {
            return;
        }
        pass.set_bind_group(0, group, &[]);
        pass.set_bind_group(1, &self.shared, &[]);
        for (program, run) in &slot.runs {
            let Some(p) = p[*program].get() else { continue };
            pass.set_pipeline(p);
            // Not every device can start in the middle of a buffer by itself.
            pass.set_vertex_buffer(0, buf.slice(run.start as u64 * std::mem::size_of::<Quad>() as u64..));
            pass.draw(0..4, 0..run.end - run.start);
        }
    }

    /// Clears `view` and draws `slot` on it.
    pub fn render(&mut self, view: &wgpu::TextureView, format: wgpu::TextureFormat, slot: &Slot, clear: wgpu::Color) {
        self.pipeline(format);
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            self.draw(slot, format, &mut pass);
        }
        self.queue.submit([enc.finish()]);
    }
}

/// Draws quads the way the shader's `entry` does.
fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    const ATTRS: [wgpu::VertexAttribute; 10] = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
        5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4
    ];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Quad>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &ATTRS,
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn make_atlas(device: &wgpu::Device, side: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn make_cover(device: &wgpu::Device, queue: &wgpu::Queue, pixels: &[u8], side: u32) -> Cover {
    let mut small = (pixels[..(side * side * 4) as usize].to_vec(), side);
    while small.1 > SOFT * 2 {
        small = (halve(&small.0, small.1 as usize, small.1 as usize), small.1 / 2);
    }
    let soft = blur(&small.0, small.1 as usize);
    Cover {
        sharp: make_picture(device, queue, pixels, side, side),
        soft: make_texture(device, queue, &soft, small.1, small.1, 1),
    }
}

/// With every smaller size of it, as pictures are drawn anywhere from 40 pixels wide to 2000.
fn make_picture(device: &wgpu::Device, queue: &wgpu::Queue, pixels: &[u8], width: u32, height: u32) -> wgpu::TextureView {
    let mut data = pixels[..(width * height * 4) as usize].to_vec();
    let (mut w, mut h, mut start, mut levels) = (width as usize, height as usize, 0, 1);
    while w.max(h) > 1 {
        let next = halve(&data[start..], w, h);
        start = data.len();
        data.extend(next);
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
        levels += 1;
    }
    make_texture(device, queue, &data, width, height, levels)
}

fn make_texture(device: &wgpu::Device, queue: &wgpu::Queue, data: &[u8], width: u32, height: u32, levels: u32) -> wgpu::TextureView {
    let shape = wgpu::TextureDescriptor {
        label: Some("picture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    };
    device.create_texture_with_data(queue, &shape, wgpu::util::TextureDataOrder::MipMajor, data).create_view(&Default::default())
}

/// The pictures come in the order the shader has them, from binding 2.
fn shared_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    atlas: &wgpu::Texture,
    pictures: [&wgpu::TextureView; 7],
) -> wgpu::BindGroup {
    let atlas = atlas.create_view(&Default::default());
    let mut entries = vec![
        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&atlas) },
        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
    ];
    for (view, binding) in pictures.into_iter().zip(2..) {
        entries.push(wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) });
    }
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

/// Half as wide and half as high, but never less than a pixel.
fn halve(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let (dx, dy) = (4 * (w > 1) as usize, w * 4 * (h > 1) as usize);
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let i = (y * 2 * w + x * 2) * 4;
            for c in i..i + 4 {
                out.push(((px[c] as u32 + px[c + dx] as u32 + px[c + dy] as u32 + px[c + dx + dy] as u32 + 2) / 4) as u8);
            }
        }
    }
    out
}

fn blur(px: &[u8], side: usize) -> Vec<u8> {
    let mut a: Vec<f32> = px.iter().map(|v| *v as f32).collect();
    let r = (side / 6).max(1) as isize;
    for pass in 0..4 {
        let mut b = a.clone();
        for y in 0..side as isize {
            for x in 0..side as isize {
                for c in 0..4 {
                    let mut s = 0.0;
                    for d in -r..=r {
                        let (sx, sy) = if pass % 2 == 0 { (x + d, y) } else { (x, y + d) };
                        let clamp = |v: isize| v.clamp(0, side as isize - 1) as usize;
                        s += a[(clamp(sy) * side + clamp(sx)) * 4 + c];
                    }
                    b[(y as usize * side + x as usize) * 4 + c] = s / (2 * r + 1) as f32;
                }
            }
        }
        a = b;
    }
    a.into_iter().map(|v| v.round() as u8).collect()
}

/// Decodes a cover and crops it square, [`COVER`] pixels a side.
pub fn decode_cover(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let img = match branded(&img.to_rgba8()) {
        Some((x, y, side)) => img.crop_imm(x, y, side, side),
        None => {
            let side = w.min(h);
            img.crop_imm((w - side) / 2, (h - side) / 2, side, side)
        }
    };
    Some(img.resize_exact(COVER, COVER, image::imageops::FilterType::Triangle).to_rgba8().into_raw())
}

/// Spotify gives Windows a card with the cover inset at the top and its logo below.
/// Finds the cover on such a card: left, top, side.
fn branded(img: &image::RgbaImage) -> Option<(u32, u32, u32)> {
    if img.dimensions() != (300, 300) {
        return None;
    }
    let same = |a: (u32, u32), b: (u32, u32)| {
        let (a, b) = (img.get_pixel(a.0, a.1).0, img.get_pixel(b.0, b.1).0);
        (a[3] < 8 && b[3] < 8) || a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 10)
    };
    // Both margins are one flat colour from top to bottom, or one that changes on the way down.
    let margins = |of: fn(u32) -> u32| (0..300).step_by(6).all(|y| [4, 16, 28, 272, 284, 296].iter().all(|&x| same((x, y), (4, of(y)))));
    let (flat, shaded) = (margins(|_| 4), margins(|y| y));
    if !flat && !shaded {
        return None;
    }
    // The picture ends where theirs do, and what is behind it goes right through beneath it.
    let edge = (5..230).step_by(5).filter(|&y| !same((30, y), (37, y)) || !same((263, y), (270, y))).count() > 15;
    let through = [237, 240].iter().all(|&y| (4..300).step_by(8).all(|x| same((x, y), (4, y))));
    // Without a logo it is a cover with a plain background, and all of it.
    let logo = (242..298).any(|y| (60..240).step_by(2).any(|x| !same((x, y), (4, y))));
    let art = (20..220).step_by(8).any(|y| [90, 150, 210].iter().any(|&x| !same((x, y), (4, y))));
    (art && logo && if flat { edge || through } else { edge && through }).then_some((34, 1, 233))
}

/// A picture as RGBA.
pub struct Picture {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// Decodes a picture, and makes it no larger than a screen needs.
    pub fn read(bytes: &[u8]) -> Option<Picture> {
        let img = image::load_from_memory(bytes).ok()?;
        let img = if img.width().max(img.height()) > 2048 { img.resize(2048, 2048, image::imageops::FilterType::Triangle) } else { img };
        let img = img.to_rgba8();
        let (width, height) = img.dimensions();
        (width > 0 && height > 0).then(|| Picture { pixels: img.into_raw(), width, height })
    }
}

/// Any picture as RGBA, with its width and height.
pub fn decode(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(300, 300, |x, y| image::Rgba(f(x, y)));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn halving_any_shape() {
        let flat = |w: usize, h: usize| vec![7u8; w * h * 4];
        for (w, h, n) in [(4, 4, 4), (5, 3, 2), (1, 6, 3), (9, 1, 4), (1, 1, 1)] {
            assert_eq!(halve(&flat(w, h), w, h), vec![7u8; n * 4], "{w} by {h}");
        }
        assert_eq!(halve(&[0, 0, 0, 0, 200, 100, 60, 255], 2, 1), [100, 50, 30, 128]);
    }

    #[test]
    fn spotify_cards_are_cropped_to_the_cover() {
        let art = |x: u32, y: u32| [200, (x % 200) as u8, (y % 200) as u8, 255];
        let card = |back: fn(u32) -> [u8; 4], logo: bool| {
            png(move |x, y| match (x, y) {
                (34..267, 1..234) => art(x, y),
                (110..190, 250..284) if logo => [30, 215, 96, 255],
                _ => back(y),
            })
        };
        for back in [|_| [0, 0, 0, 0], |_| [24, 24, 24, 255], |y| [(y / 3) as u8, 20, 60, 255]] {
            let px = decode_cover(&card(back, true)).unwrap();
            assert!(px.chunks_exact(4).all(|p| p[0] > 190 && p[3] == 255));
        }
        let read = |b: &[u8]| branded(&image::load_from_memory(b).unwrap().to_rgba8());
        // A cover with a plain background is no card, whatever is in the middle of it.
        assert!(read(&card(|_| [9, 9, 9, 255], false)).is_none());
        assert!(read(&png(|x, y| if (90..210).contains(&x) && (90..210).contains(&y) { art(x, y) } else { [9, 9, 9, 255] })).is_none());
        // A real cover that fills the picture is left alone, and so is a flat one.
        assert!(read(&png(art)).is_none());
        assert!(branded(&image::RgbaImage::from_pixel(300, 300, image::Rgba([9, 9, 9, 255]))).is_none());
    }
}
