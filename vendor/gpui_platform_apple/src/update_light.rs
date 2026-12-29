//! BoltText: the light of an update, drawn over a finished frame of a window, and a picture of a window for whoever asks. The
//! shader is `update_light.metal`; `bolttext_light` has what the program wants at each moment. The same stands in
//! `gpui_renderer_d3d11` for Windows and in `gpui_renderer_wgpu` for Linux.

use std::{cell::Cell, ptr, sync::Arc, thread::JoinHandle};

use anyhow::{Context as _, Result, ensure};
use block2::RcBlock;
use bolttext_light::{Pixels, Wanted};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlitCommandEncoder as _, MTLCommandBuffer, MTLCommandEncoder as _, MTLCompileOptions, MTLDevice, MTLLibrary as _,
    MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder as _,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResource, MTLSize, MTLStorageMode,
    MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage, MTLViewport,
};

const SHADER: &str = include_str!("update_light.metal");

type Device = ProtocolObject<dyn MTLDevice>;
type Texture = Retained<ProtocolObject<dyn MTLTexture>>;
type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;

/// Where the letters are, their rays, the light, and the glow of what is bright in it; and what each draws into.
const PASSES: [(&str, MTLPixelFormat); 4] = [
    ("update_light_ink_fragment", MTLPixelFormat::RG8Unorm),
    ("update_light_rays_fragment", MTLPixelFormat::RGBA16Float),
    ("update_light_fragment", MTLPixelFormat::RGBA16Float),
    ("update_light_glow_fragment", MTLPixelFormat::BGRA8Unorm),
];

fn pipelines(device: &Device) -> Result<[Pipeline; 4]> {
    let library = device
        .newLibraryWithSource_options_error(&NSString::from_str(SHADER), Some(&MTLCompileOptions::new()))
        .context("compiling the light")?;
    let function = |name: &str| library.newFunctionWithName(&NSString::from_str(name)).context("a function is missing");
    let vertex = function("update_light_vertex")?;
    let make = |(name, format): (&str, MTLPixelFormat)| {
        let about = MTLRenderPipelineDescriptor::new();
        about.setVertexFunction(Some(&vertex));
        about.setFragmentFunction(Some(&*function(name)?));
        // SAFETY: there is always a first one.
        unsafe { about.colorAttachments().objectAtIndexedSubscript(0) }.setPixelFormat(format);
        device.newRenderPipelineStateWithDescriptor_error(&about).with_context(|| format!("the pass {name}"))
    };
    let [ink, rays, light, glow] = PASSES;
    Ok([make(ink)?, make(rays)?, make(light)?, make(glow)?])
}

/// The passes are compiled on a thread as soon as the light is near: that takes longer than a frame may.
#[derive(Default)]
pub(crate) enum Maker {
    #[default]
    Rests,
    Works(JoinHandle<Result<[Pipeline; 4]>>),
}

impl Maker {
    pub(crate) fn look(&mut self, device: &Retained<Device>) {
        if matches!(self, Self::Rests) && bolttext_light::is_near() {
            let device = device.clone();
            let thread = std::thread::Builder::new().name("bolttext-light".into());
            if let Ok(thread) = thread.spawn(move || pipelines(&device)) {
                *self = Self::Works(thread);
            }
        }
    }

    fn take(&mut self, device: &Device) -> Result<[Pipeline; 4]> {
        match std::mem::take(self) {
            Self::Works(thread) => thread.join().unwrap_or_else(|_| pipelines(device)),
            Self::Rests => pipelines(device),
        }
    }
}

/// What the light of one window needs on the graphics card, while it lasts.
pub(crate) struct Light {
    passes: [Pipeline; 4],
    /// Bound where there is nothing to read.
    nothing: Texture,
    frames: Option<Frames>,
    /// The picture of the program, by where it lies in memory.
    before: Option<(Arc<Pixels>, Texture)>,
}

/// What is as large as the window, with all smaller sizes of it: these are what is blurred.
struct Frames {
    size: [usize; 2],
    /// The frame without the light.
    plain: Texture,
    inks: Texture,
    /// Half as large.
    rays: Texture,
    scene: Texture,
}

fn texture(device: &Device, [w, h]: [usize; 2], format: MTLPixelFormat, storage: MTLStorageMode, mips: bool) -> Result<Texture> {
    let about = MTLTextureDescriptor::new();
    // SAFETY: a size that is no zero, and as many smaller ones as it has.
    unsafe {
        about.setWidth(w.max(1));
        about.setHeight(h.max(1));
        about.setMipmapLevelCount(if mips { w.max(h).max(1).ilog2() as usize + 1 } else { 1 });
    }
    about.setPixelFormat(format);
    about.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::RenderTarget);
    about.setStorageMode(storage);
    device.newTextureWithDescriptor(&about).context("no texture")
}

/// Only Apple's own graphics cards share a texture with the processor on a Mac.
fn near_the_processor(is_apple_gpu: bool) -> MTLStorageMode {
    if cfg!(target_os = "ios") || is_apple_gpu { MTLStorageMode::Shared } else { MTLStorageMode::Managed }
}

fn all_of([width, height]: [usize; 2]) -> MTLRegion {
    MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width, height, depth: 1 } }
}

fn smaller_sizes(buffer: &ProtocolObject<dyn MTLCommandBuffer>, of: &Texture) -> Result<()> {
    if of.mipmapLevelCount() > 1 {
        let blit = buffer.blitCommandEncoder().context("no encoder")?;
        blit.generateMipmapsForTexture(of);
        blit.endEncoding();
    }
    Ok(())
}

impl Light {
    pub(crate) fn new(device: &Device, maker: &mut Maker) -> Result<Self> {
        let nothing = texture(device, [1, 1], MTLPixelFormat::BGRA8Unorm, near_the_processor(device_is_apple(device)), false)?;
        let black = [0u8; 4];
        // SAFETY: four bytes for a single dot.
        unsafe {
            let from = ptr::NonNull::from(&black).cast();
            nothing.replaceRegion_mipmapLevel_withBytes_bytesPerRow(all_of([1, 1]), 0, from, 4);
        }
        Ok(Self { passes: maker.take(device)?, nothing, frames: None, before: None })
    }

    /// Where the frame without the light is drawn.
    pub(crate) fn plain(&mut self, device: &Device, size: [usize; 2]) -> Result<Texture> {
        if self.frames.as_ref().is_none_or(|frames| frames.size != size) {
            let make = |size, format, mips| texture(device, size, format, MTLStorageMode::Private, mips);
            self.frames = Some(Frames {
                size,
                plain: make(size, MTLPixelFormat::BGRA8Unorm, true)?,
                inks: make(size, MTLPixelFormat::RG8Unorm, true)?,
                rays: make(size.map(|side| side.div_ceil(2)), MTLPixelFormat::RGBA16Float, false)?,
                scene: make(size, MTLPixelFormat::RGBA16Float, true)?,
            });
        }
        Ok(self.frames.as_ref().context("no frames")?.plain.clone())
    }

    /// Draws all of it into `target`, once the frame is in `plain`.
    pub(crate) fn draw(
        &mut self,
        device: &Device,
        buffer: &ProtocolObject<dyn MTLCommandBuffer>,
        target: &ProtocolObject<dyn MTLTexture>,
        wanted: &Wanted,
    ) -> Result<()> {
        if let Some(picture) = &wanted.before
            && self.before.as_ref().is_none_or(|before| !Arc::ptr_eq(&before.0, picture))
        {
            ensure!(picture.is_whole(), "a picture of another size");
            let size = [picture.width as usize, picture.height as usize];
            let storage = near_the_processor(device_is_apple(device));
            let kept = texture(device, size, MTLPixelFormat::BGRA8Unorm, storage, true)?;
            // SAFETY: as many bytes as the size says, see `is_whole`.
            unsafe {
                let from = ptr::NonNull::from(picture.bytes.as_slice()).cast();
                kept.replaceRegion_mipmapLevel_withBytes_bytesPerRow(all_of(size), 0, from, size[0] * 4);
            }
            smaller_sizes(buffer, &kept)?;
            self.before = Some((picture.clone(), kept));
        }
        let Frames { size, plain, inks, rays, scene } = self.frames.as_ref().context("no frames")?;
        let before = self.before.as_ref().filter(|_| wanted.before.is_some()).map(|before| &before.1);
        let moment = wanted.moment.over(size.map(|side| side as u32), before.is_some());
        // What a pass reads, in the order of the shader.
        let pass = |shader: &Pipeline, reads: [Option<&Texture>; 5], into: &ProtocolObject<dyn MTLTexture>| -> Result<()> {
            let about = MTLRenderPassDescriptor::new();
            // SAFETY: there is always a first one.
            let colour = unsafe { about.colorAttachments().objectAtIndexedSubscript(0) };
            colour.setTexture(Some(into));
            colour.setLoadAction(MTLLoadAction::DontCare);
            colour.setStoreAction(MTLStoreAction::Store);
            let encoder = buffer.renderCommandEncoderWithDescriptor(&about).context("no encoder")?;
            encoder.setViewport(MTLViewport {
                originX: 0.0,
                originY: 0.0,
                width: into.width() as f64,
                height: into.height() as f64,
                znear: 0.0,
                zfar: 1.0,
            });
            encoder.setRenderPipelineState(shader);
            // SAFETY: Metal copies the bytes, which are laid out as in the shader, and a triangle has three corners.
            unsafe {
                let bytes = moment.bytes();
                encoder.setFragmentBytes_length_atIndex(ptr::NonNull::from(bytes).cast(), bytes.len(), 0);
                for (place, texture) in reads.into_iter().enumerate() {
                    encoder.setFragmentTexture_atIndex(Some(texture.unwrap_or(&self.nothing)), place);
                }
                encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
            }
            encoder.endEncoding();
            Ok(())
        };
        let [ink, ray, light, glow] = &self.passes;
        smaller_sizes(buffer, plain)?;
        pass(ink, [Some(plain), before, None, None, None], inks)?;
        smaller_sizes(buffer, inks)?;
        pass(ray, [None, None, None, Some(inks), None], rays)?;
        pass(light, [Some(plain), before, None, Some(inks), Some(rays)], scene)?;
        if moment.glow > 0.0 {
            smaller_sizes(buffer, scene)?;
        }
        pass(glow, [None, None, Some(scene), None, None], target)
    }
}

fn device_is_apple(device: &Device) -> bool {
    device.supportsFamily(objc2_metal::MTLGPUFamily::Apple1)
}

/// A texture the processor can read when the frame is in it.
pub(crate) fn for_a_picture(device: &Device, size: [usize; 2]) -> Result<Texture> {
    texture(device, size, MTLPixelFormat::BGRA8Unorm, near_the_processor(device_is_apple(device)), false)
}

/// Gives `answer` what is in `texture`, once `buffer` has drawn it.
pub(crate) fn read(
    buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    texture: Texture,
    answer: impl FnOnce(Pixels) + Send + 'static,
) -> Result<()> {
    if texture.storageMode() == MTLStorageMode::Managed {
        let blit = buffer.blitCommandEncoder().context("no encoder")?;
        blit.synchronizeResource(ProtocolObject::from_ref(&*texture));
        blit.endEncoding();
    }
    let answer = Cell::new(Some((texture, answer)));
    let done = RcBlock::new(move |_: ptr::NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
        let Some((texture, answer)) = answer.take() else { return };
        let size = [texture.width(), texture.height()];
        let mut bytes = vec![0u8; size[0] * size[1] * 4];
        // SAFETY: as many bytes as the texture has, and nobody draws into it any more.
        unsafe {
            let to = ptr::NonNull::from(bytes.as_mut_slice()).cast();
            texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(to, size[0] * 4, all_of(size), 0);
        }
        // A window has no holes, whatever is written there.
        bytes.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
        answer(Pixels { bytes, width: size[0] as u32, height: size[1] as u32 });
    });
    // SAFETY: Metal keeps the block and calls it once, when the buffer is done; what it holds is its own.
    unsafe { buffer.addCompletedHandler(RcBlock::as_ptr(&done)) };
    Ok(())
}
