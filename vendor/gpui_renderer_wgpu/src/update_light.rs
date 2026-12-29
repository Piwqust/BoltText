//! BoltText: the light of an update, drawn over a finished frame of a window, and a picture of a window for whoever asks. The
//! shader is `update_light.wgsl`; `bolttext_light` has what the program wants at each moment. The same stands in
//! `gpui_renderer_d3d11` for Windows and in `gpui_platform_apple` for a Mac.
//!
//! What is drawn on Linux is more than the window: round it is its shadow, and its corners are round. The light is only in the
//! window, and covers no more than that does.

use std::{
    sync::{Arc, mpsc::sync_channel},
    thread::JoinHandle,
    time::Duration,
};

use anyhow::{Context as _, Result, ensure};
use bolttext_light::{Moment, Pixels, Wanted};

const SHADER: &str = include_str!("update_light.wgsl");
const INKS: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
const BRIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The graphics card has drawn a frame by then.
const LONGEST: Duration = Duration::from_secs(2);

/// Whether this graphics card can draw the light. A processor that does its work could, but not in time.
pub(crate) fn is_up_to_it(adapter: &wgpu::Adapter) -> bool {
    let wanted = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let can = [INKS, BRIGHT].iter().all(|format| adapter.get_texture_format_features(*format).allowed_usages.contains(wanted));
    // For checks, on a desktop that is drawn into memory.
    let any = std::env::var_os("BOLTTEXT_ANY_CARD").is_some();
    can && (any || adapter.get_info().device_type != wgpu::DeviceType::Cpu)
}

pub(crate) struct Pipelines {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Where the letters are, their rays, the light, and the glow of what is bright in it.
    passes: [wgpu::RenderPipeline; 4],
    /// Half as large: the frame, the letters, the light.
    smaller: [wgpu::RenderPipeline; 3],
    same: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let numbers = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let mut entries = vec![entry(0, numbers), entry(1, sampler), entry(7, numbers)];
        entries.extend((2..7).map(|binding| entry(binding, texture)));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("update_light"),
            entries: &entries,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("update_light"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let all = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("update_light"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |fragment: &str, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&all),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("update_light_vertex"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let smaller = [format, INKS, BRIGHT].map(|format| make("update_light_smaller_fragment", format));
        Self {
            passes: [
                make("update_light_ink_fragment", INKS),
                make("update_light_rays_fragment", BRIGHT),
                make("update_light_fragment", BRIGHT),
                make("update_light_glow_fragment", format),
            ],
            smaller,
            same: make("update_light_same_fragment", format),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("update_light"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            layout,
        }
    }
}

/// The passes are compiled on a thread as soon as the light is near: that takes longer than a frame may.
#[derive(Default)]
pub(crate) enum Maker {
    #[default]
    Rests,
    Works(wgpu::TextureFormat, JoinHandle<Pipelines>),
}

impl Maker {
    pub(crate) fn look(&mut self, device: &Arc<wgpu::Device>, format: wgpu::TextureFormat) {
        if matches!(self, Self::Rests) && bolttext_light::is_near() && bolttext_light::has_card() {
            let device = device.clone();
            let thread = std::thread::Builder::new().name("bolttext-light".into());
            if let Ok(thread) = thread.spawn(move || Pipelines::new(&device, format)) {
                *self = Self::Works(format, thread);
            }
        }
    }

    fn take(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) -> Pipelines {
        match std::mem::take(self) {
            Self::Works(of, thread) if of == format => thread.join().unwrap_or_else(|_| Pipelines::new(device, format)),
            _ => Pipelines::new(device, format),
        }
    }
}

/// What the light of one window needs on the graphics card, while it lasts.
pub(crate) struct Light {
    pipelines: Pipelines,
    format: wgpu::TextureFormat,
    moment: wgpu::Buffer,
    corner: wgpu::Buffer,
    /// Bound where there is nothing to read.
    nothing: wgpu::TextureView,
    frames: Option<Frames>,
    /// The picture of the program, by where it lies in memory.
    before: Option<(Arc<Pixels>, Sizes)>,
}

struct Frames {
    /// All that is drawn, and how much of it is the window.
    whole: [u32; 2],
    around: [u32; 4],
    all: Sizes,
    /// The window without the light.
    plain: Sizes,
    inks: Sizes,
    /// Half as large.
    rays: Sizes,
    scene: Sizes,
}

/// A texture with all smaller sizes of it: these are what is blurred.
struct Sizes {
    texture: wgpu::Texture,
    whole: wgpu::TextureView,
    each: Vec<wgpu::TextureView>,
}

impl Sizes {
    fn new(device: &wgpu::Device, [w, h]: [u32; 2], format: wgpu::TextureFormat, mips: bool) -> Self {
        let count = if mips { w.max(h).max(1).ilog2() + 1 } else { 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("update_light"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let each = |level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        Self { whole: texture.create_view(&Default::default()), each: (0..count).map(each).collect(), texture }
    }
}

/// What a pass reads, in the order of the shader: the frame, the picture before, the light, the letters, the rays.
type Reads<'a> = [Option<&'a wgpu::TextureView>; 5];

impl Light {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, maker: &mut Maker) -> Self {
        let numbers = |size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("update_light"),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // A new texture is black.
        let nothing = Sizes::new(device, [1, 1], wgpu::TextureFormat::Rgba8Unorm, false).whole;
        let pipelines = maker.take(device, format);
        let (moment, corner) = (numbers(size_of::<Moment>() as u64), numbers(16));
        Self { pipelines, format, moment, corner, nothing, frames: None, before: None }
    }

    pub(crate) fn is_for(&self, format: wgpu::TextureFormat) -> bool {
        self.format == format
    }

    /// Where the frame without the light is drawn. `around`: how much of it is only shadow.
    pub(crate) fn plain(&mut self, device: &wgpu::Device, whole: [u32; 2], around: [u32; 4]) -> &wgpu::TextureView {
        if self.frames.as_ref().is_none_or(|frames| (frames.whole, frames.around) != (whole, around)) {
            let size = within(whole, around);
            self.frames = Some(Frames {
                whole,
                around,
                all: Sizes::new(device, whole, self.format, false),
                plain: Sizes::new(device, size, self.format, true),
                inks: Sizes::new(device, size, INKS, true),
                rays: Sizes::new(device, size.map(|side| side.div_ceil(2)), BRIGHT, false),
                scene: Sizes::new(device, size, BRIGHT, true),
            });
        }
        &self.frames.as_ref().expect("made above").all.whole
    }

    fn pass(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        reads: Reads,
        into: &wgpu::TextureView,
        // Only here, and what is there already stays: left, top, width and height.
        spot: Option<[u32; 4]>,
    ) {
        let texture = |at: usize| wgpu::BindGroupEntry {
            binding: at as u32 + 2,
            resource: wgpu::BindingResource::TextureView(reads[at].unwrap_or(&self.nothing)),
        };
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: self.moment.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.sampler) },
            wgpu::BindGroupEntry { binding: 7, resource: self.corner.as_entire_binding() },
        ];
        entries.extend((0..5).map(texture));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("update_light"),
            layout: &self.pipelines.layout,
            entries: &entries,
        });
        let load = if spot.is_some() { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("update_light"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: into,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                depth_slice: None,
            })],
            ..Default::default()
        });
        if let Some([x, y, w, h]) = spot {
            pass.set_scissor_rect(x, y, w, h);
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn smaller(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, of: &Sizes, which: usize) {
        for pair in of.each.windows(2) {
            let reads = [Some(&pair[0]), None, None, None, None];
            self.pass(device, encoder, &self.pipelines.smaller[which], reads, &pair[1], None);
        }
    }

    /// Draws all of it into `target`, once the frame is in `plain`.
    pub(crate) fn draw(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        target: &wgpu::TextureView,
        wanted: &Wanted,
    ) -> Result<()> {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("update_light") });
        if let Some(picture) = &wanted.before
            && self.before.as_ref().is_none_or(|before| !Arc::ptr_eq(&before.0, picture))
        {
            ensure!(picture.is_whole(), "a picture of another size");
            let size = [picture.width, picture.height];
            // The letters pass has the format all graphics cards read.
            let kept = Sizes::new(device, size, self.format, true);
            let mut bytes = std::borrow::Cow::Borrowed(&picture.bytes);
            if self.format != wgpu::TextureFormat::Bgra8Unorm {
                bytes.to_mut().chunks_exact_mut(4).for_each(|dot| dot.swap(0, 2));
            }
            queue.write_texture(
                kept.texture.as_image_copy(),
                &bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: Some(size[1]) },
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
            self.smaller(device, &mut encoder, &kept, 0);
            self.before = Some((picture.clone(), kept));
        }
        let Frames { whole, around, all, plain, inks, rays, scene } = self.frames.as_ref().context("no frames")?;
        let before = self.before.as_ref().filter(|_| wanted.before.is_some()).map(|before| &before.1.whole);
        let size = within(*whole, *around);
        let moment = wanted.moment.over(size, before.is_some());
        queue.write_buffer(&self.moment, 0, moment.bytes());
        let corner = [around[0] as f32, around[1] as f32, 0.0, 0.0];
        queue.write_buffer(&self.corner, 0, bytemuck::cast_slice(&corner));

        let mut from = all.texture.as_image_copy();
        from.origin = wgpu::Origin3d { x: around[0], y: around[1], z: 0 };
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        encoder.copy_texture_to_texture(from, plain.texture.as_image_copy(), extent);
        self.smaller(device, &mut encoder, plain, 0);
        let [ink, ray, light, glow] = &self.pipelines.passes;
        let (page, inked) = (Some(&plain.whole), Some(&inks.whole));
        self.pass(device, &mut encoder, ink, [page, before, None, None, None], &inks.each[0], None);
        self.smaller(device, &mut encoder, inks, 1);
        self.pass(device, &mut encoder, ray, [None, None, None, inked, None], &rays.each[0], None);
        let reads = [page, before, None, inked, Some(&rays.whole)];
        self.pass(device, &mut encoder, light, reads, &scene.each[0], None);
        if moment.glow > 0.0 {
            self.smaller(device, &mut encoder, scene, 2);
        }
        self.pass(device, &mut encoder, &self.pipelines.same, [Some(&all.whole), None, None, None, None], target, None);
        let reads = [page, None, Some(&scene.whole), None, None];
        self.pass(device, &mut encoder, glow, reads, target, Some([around[0], around[1], size[0], size[1]]));
        queue.submit(std::iter::once(encoder.finish())).context("the light was not drawn")?;
        Ok(())
    }
}

/// How large the window is in all that is drawn.
fn within([w, h]: [u32; 2], [left, top, right, bottom]: [u32; 4]) -> [u32; 2] {
    [w.saturating_sub(left + right).max(1), h.saturating_sub(top + bottom).max(1)]
}

/// Somewhere to draw a frame for a picture.
pub(crate) fn for_a_picture(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> wgpu::Texture {
    Sizes::new(device, size, format, false).texture
}

/// What `texture` holds, once the graphics card has drawn it.
pub(crate) fn read(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Result<Pixels> {
    let (width, height) = (texture.width(), texture.height());
    let row = width * 4;
    let wide = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("update_light"),
        size: u64::from(wide) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("update_light") });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(wide), rows_per_image: Some(height) },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    let submission = queue.submit(std::iter::once(encoder.finish())).context("the copy did not start")?;
    let (tell, done) = sync_channel(1);
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| drop(tell.send(result)));
    device
        .poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(LONGEST) })
        .context("waiting for the copy")?;
    done.recv_timeout(LONGEST).context("the copy did not come")?.context("the copy cannot be read")?;
    let mapped = buffer.slice(..).get_mapped_range()?;
    let mut bytes = Vec::with_capacity(row as usize * height as usize);
    for line in mapped.chunks_exact(wide as usize).take(height as usize) {
        bytes.extend_from_slice(&line[..row as usize]);
    }
    drop(mapped);
    buffer.unmap();
    if matches!(texture.format(), wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb) {
        bytes.chunks_exact_mut(4).for_each(|dot| dot.swap(0, 2));
    }
    Ok(Pixels { bytes, width, height })
}
