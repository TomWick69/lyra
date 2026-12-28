//! Puts quads on a texture.

use crate::canvas::Quad;
use crate::text::{Text, ATLAS};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

/// Side of the cover texture.
pub const COVER: u32 = 640;
const SOFT: u32 = 24;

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
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

/// Buffers for one thing drawn each frame: a window, or a preview.
#[derive(Default)]
pub struct Slot {
    uniform: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    quads: Option<(wgpu::Buffer, usize)>,
    count: u32,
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
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let grey = [90u8, 90, 90, 255].repeat(4);
        let shared = shared_group(&device, &queue, &shared_layout, &sampler, &atlas, &grey, 2);
        Gpu { device, queue, shader, layout, frame_layout, shared_layout, shared, sampler, atlas, pipelines: HashMap::new() }
    }

    /// `pixels`: RGBA, `side` pixels square.
    pub fn set_cover(&mut self, pixels: &[u8], side: u32) {
        self.shared =
            shared_group(&self.device, &self.queue, &self.shared_layout, &self.sampler, &self.atlas, pixels, side);
    }

    /// Sends new letters to the GPU. Call before drawing.
    pub fn upload(&self, text: &mut Text) {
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
        const ATTRS: [wgpu::VertexAttribute; 10] = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
            5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4
        ];
        let p = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lyra"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Quad>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRS,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert(format, p);
    }

    pub fn prepare(&self, slot: &mut Slot, size: (f32, f32), time: f32, quads: &[Quad]) {
        let globals = [size.0, size.1, time, ATLAS as f32];
        let (buf, _) = slot.uniform.get_or_insert_with(|| {
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.frame_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
            });
            (buf, group)
        });
        self.queue.write_buffer(buf, 0, bytemuck::cast_slice(&globals));
        slot.count = quads.len() as u32;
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
        if slot.count == 0 {
            return;
        }
        pass.set_pipeline(p);
        pass.set_bind_group(0, group, &[]);
        pass.set_bind_group(1, &self.shared, &[]);
        pass.set_vertex_buffer(0, buf.slice(..));
        pass.draw(0..4, 0..slot.count);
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

fn shared_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    atlas: &wgpu::Texture,
    pixels: &[u8],
    side: u32,
) -> wgpu::BindGroup {
    // Mips are made here: the cover is drawn anywhere from 40 to 2000 pixels wide.
    let mut data = pixels[..(side * side * 4) as usize].to_vec();
    let mut level = data.clone();
    let (mut s, mut levels) = (side, 1);
    let mut soft = None;
    while s > 1 {
        if soft.is_none() && s <= SOFT * 2 {
            soft = Some((blur(&level, s as usize), s));
        }
        level = halve(&level, s as usize);
        s /= 2;
        data.extend(&level);
        levels += 1;
    }
    let (soft, soft_side) = soft.unwrap_or((level, s));
    let make = |data: &[u8], side: u32, levels: u32| {
        device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("cover"),
                    size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                    mip_level_count: levels,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::MipMajor,
                data,
            )
            .create_view(&Default::default())
    };
    let sharp = make(&data, side, levels);
    let soft = make(&soft, soft_side, 1);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&atlas.create_view(&Default::default())),
            },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&sharp) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&soft) },
        ],
    })
}

fn halve(px: &[u8], side: usize) -> Vec<u8> {
    let n = side / 2;
    let mut out = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            for c in 0..4 {
                let at = |dx: usize, dy: usize| px[((y * 2 + dy) * side + x * 2 + dx) * 4 + c] as u32;
                out.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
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
    // Both margins are one flat colour from top to bottom, and the same one.
    let first = img.get_pixel(4, 4).0;
    let flat = |x: u32, y: u32| {
        let p = img.get_pixel(x, y).0;
        (p[3] < 8 && first[3] < 8) || p.iter().zip(first).all(|(a, b)| a.abs_diff(b) < 10)
    };
    let margins = (0..300).step_by(6).all(|y| [4, 16, 28, 272, 284, 296].into_iter().all(|x| flat(x, y)));
    // And there is a picture between them.
    let art = (20..220).step_by(8).any(|y| !flat(150, y) || !flat(90, y) || !flat(210, y));
    (margins && art).then_some((34, 1, 233))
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
    fn spotify_cards_are_cropped_to_the_cover() {
        let art = |x: u32, y: u32| [200, (x % 200) as u8, (y % 200) as u8, 255];
        for back in [[0, 0, 0, 0], [24, 24, 24, 255]] {
            let card = png(|x, y| if (34..267).contains(&x) && (1..234).contains(&y) { art(x, y) } else { back });
            let px = decode_cover(&card).unwrap();
            assert!(px.chunks_exact(4).all(|p| p[0] > 190 && p[3] == 255));
        }
        // A real cover that fills the picture is left alone, and so is a flat one.
        assert!(branded(&image::load_from_memory(&png(art)).unwrap().to_rgba8()).is_none());
        assert!(branded(&image::RgbaImage::from_pixel(300, 300, image::Rgba([9, 9, 9, 255]))).is_none());
    }
}
