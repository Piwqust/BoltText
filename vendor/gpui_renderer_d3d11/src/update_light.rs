//! BoltText: the light of an update, drawn over a finished frame of a window. The shader stands at the end of `shaders.hlsl`; the
//! program says what it looks like at each moment (`set`), and the renderer of that window draws it.

use std::{
    ffi::c_void,
    sync::{Arc, Mutex},
};

use anyhow::{Context as _, Result};
use windows::Win32::Graphics::{
    Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
    Direct3D11::*,
    Dxgi::Common::{
        DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
    },
};

/// A picture for the graphics card: rows from the top; blue, green, red and one more byte for each dot.
pub struct Pixels {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The same as `UpdateLight` in the shader, in its order. Lengths are in heights of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Moment {
    /// The window in dots. Filled in here.
    pub size: [f32; 2],
    pub time: f32,
    pub charge: f32,
    pub button: [f32; 2],
    pub half: [f32; 2],
    pub paper: [f32; 4],
    pub mark: [f32; 4],
    pub pen: [f32; 4],
    pub burst: f32,
    pub far: f32,
    pub full: f32,
    pub night: f32,
    pub stands: f32,
    /// Filled in here.
    pub word: f32,
    pub dot: f32,
    pub glow: f32,
}

#[derive(Clone)]
struct Wanted {
    window: isize,
    moment: Moment,
    before: Option<Arc<Pixels>>,
}

static WANTED: Mutex<Option<Wanted>> = Mutex::new(None);

/// Every frame of this window (its HWND) is drawn with the light from now on, as it is at this moment. `before`: the window with
/// the button in it, before the light came. If the window that goes `stands` over this one, that is what it looks like.
pub fn set(window: isize, moment: Moment, before: Option<Arc<Pixels>>) {
    if let Ok(mut wanted) = WANTED.lock() {
        *wanted = Some(Wanted { window, moment, before });
    }
}

/// The light of this window is over.
pub fn clear(window: isize) {
    if let Ok(mut wanted) = WANTED.lock()
        && wanted.as_ref().is_some_and(|wanted| wanted.window == window)
    {
        *wanted = None;
    }
}

/// What the light of one window needs on the graphics card, while it lasts.
pub(crate) struct Light {
    vertex: ID3D11VertexShader,
    /// Where the letters are, their rays, the light, and the glow of what is bright in it.
    passes: [ID3D11PixelShader; 4],
    params: ID3D11Buffer,
    states: (ID3D11BlendState, ID3D11DepthStencilState),
    frames: Option<Frames>,
    /// The picture of the program, by where it lies in memory.
    before: Option<(Arc<Pixels>, Kept)>,
}

/// What is as large as the window.
struct Frames {
    size: [u32; 2],
    /// The frame without the light.
    plain: Kept,
    inks: Kept,
    /// Half as large.
    rays: Kept,
    scene: Kept,
}

/// A picture on the graphics card with all its smaller ones: these are what is blurred.
struct Kept {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    into: ID3D11RenderTargetView,
}

impl Kept {
    fn new(device: &ID3D11Device, [width, height]: [u32; 2], format: DXGI_FORMAT) -> Result<Self> {
        let about = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 0,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let (mut texture, mut view, mut into) = (None, None, None);
        unsafe {
            device.CreateTexture2D(&about, None, Some(&mut texture))?;
            let texture = texture.as_ref().context("no texture")?;
            device.CreateShaderResourceView(texture, None, Some(&mut view))?;
            device.CreateRenderTargetView(texture, None, Some(&mut into))?;
        }
        Ok(Self {
            texture: texture.context("no texture")?,
            view: view.context("no view")?,
            into: into.context("no view")?,
        })
    }
}

impl Light {
    pub(crate) fn new(device: &ID3D11Device, (vertex, passes): Shaders) -> Result<Self> {
        let (mut vertex_shader, mut params) = (None, None);
        let (mut blend, mut depth) = (None, None);
        const { assert!(size_of::<Moment>().is_multiple_of(16)) };
        let buffer = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Moment>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        // It takes the place of what is there.
        let mut over = D3D11_BLEND_DESC::default();
        over.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
        unsafe {
            device.CreateVertexShader(vertex, None, Some(&mut vertex_shader))?;
            device.CreateBuffer(&buffer, None, Some(&mut params))?;
            device.CreateBlendState(&over, Some(&mut blend))?;
            device.CreateDepthStencilState(&D3D11_DEPTH_STENCIL_DESC::default(), Some(&mut depth))?;
        }
        let shader = |bytes: &[u8]| {
            let mut shader = None;
            unsafe { device.CreatePixelShader(bytes, None, Some(&mut shader))? };
            shader.context("no shader")
        };
        let [ink, rays, light, glow] = passes;
        Ok(Self {
            vertex: vertex_shader.context("no shader")?,
            passes: [shader(ink)?, shader(rays)?, shader(light)?, shader(glow)?],
            params: params.context("no buffer")?,
            states: (blend.context("no state")?, depth.context("no state")?),
            frames: None,
            before: None,
        })
    }

    /// Draws it over `target`, which holds the finished frame.
    fn draw(
        &mut self,
        (device, context): (&ID3D11Device, &ID3D11DeviceContext),
        (target, target_view): (&ID3D11Texture2D, &ID3D11RenderTargetView),
        sampler: &Option<ID3D11SamplerState>,
        wanted: &Wanted,
    ) -> Result<()> {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { target.GetDesc(&mut about) };
        let size = [about.Width, about.Height];
        if self.frames.as_ref().is_none_or(|frames| frames.size != size) {
            let half = size.map(|side| side.div_ceil(2));
            self.frames = Some(Frames {
                size,
                plain: Kept::new(device, size, DXGI_FORMAT_B8G8R8A8_UNORM)?,
                inks: Kept::new(device, size, DXGI_FORMAT_R8G8_UNORM)?,
                rays: Kept::new(device, half, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
                scene: Kept::new(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?,
            });
        }
        if let Some(picture) = &wanted.before
            && self.before.as_ref().is_none_or(|before| !Arc::ptr_eq(&before.0, picture))
        {
            let row = picture.width * 4;
            anyhow::ensure!(picture.bytes.len() == row as usize * picture.height as usize, "a picture of another size");
            let kept = Kept::new(device, [picture.width, picture.height], DXGI_FORMAT_B8G8R8A8_UNORM)?;
            unsafe {
                context.UpdateSubresource(&kept.texture, 0, None, picture.bytes.as_ptr().cast::<c_void>(), row, 0);
                context.GenerateMips(&kept.view);
            }
            self.before = Some((picture.clone(), kept));
        }
        let Frames { plain, inks, rays, scene, .. } = self.frames.as_ref().context("no frames")?;
        let before = self.before.as_ref().filter(|_| wanted.before.is_some()).map(|before| before.1.view.clone());
        let moment = Moment {
            size: size.map(|side| side as f32),
            word: f32::from(before.is_some() as u8) * wanted.moment.word,
            ..wanted.moment
        };
        // What a pass reads stands from the fourth place on, in the order of the shader.
        let pass = |shader: &ID3D11PixelShader, reads: [Option<&Kept>; 4], into: &ID3D11RenderTargetView, part: f32| {
            let [plain, scene, inks, rays] = reads.map(|kept| kept.map(|kept| kept.view.clone()));
            let old = plain.as_ref().and(before.clone());
            let viewport = D3D11_VIEWPORT {
                Width: (size[0] as f32 * part).ceil(),
                Height: (size[1] as f32 * part).ceil(),
                MaxDepth: 1.0,
                ..Default::default()
            };
            unsafe {
                context.OMSetRenderTargets(Some(&[Some(into.clone())]), None);
                context.RSSetViewports(Some(&[viewport]));
                context.PSSetShader(shader, None);
                context.PSSetShaderResources(4, Some(&[plain, old, scene, inks, rays]));
                context.Draw(3, 0);
                // The next pass, or the next frame, writes into one of them.
                context.PSSetShaderResources(4, Some(&[None, None, None, None, None]));
            }
        };
        let [ink, ray, light, glow] = &self.passes;
        unsafe {
            context.CopySubresourceRegion(&plain.texture, 0, 0, 0, 0, target, 0, None);
            context.GenerateMips(&plain.view);
            context.UpdateSubresource(&self.params, 0, None, (&raw const moment).cast(), 0, 0);
            context.OMSetBlendState(&self.states.0, None, u32::MAX);
            context.OMSetDepthStencilState(&self.states.1, 0);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetConstantBuffers(2, Some(&[Some(self.params.clone())]));
            context.PSSetSamplers(0, Some(std::slice::from_ref(sampler)));
            pass(ink, [Some(plain), None, None, None], &inks.into, 1.0);
            context.OMSetRenderTargets(None, None);
            context.GenerateMips(&inks.view);
            pass(ray, [None, None, Some(inks), None], &rays.into, 0.5);
            pass(light, [Some(plain), None, Some(inks), Some(rays)], &scene.into, 1.0);
            if moment.glow > 0.0 {
                context.OMSetRenderTargets(None, None);
                context.GenerateMips(&scene.view);
            }
            pass(glow, [None, Some(scene), None, None], target_view, 1.0);
        }
        Ok(())
    }
}

/// The vertex shader, and one for each pass.
pub(crate) type Shaders = (&'static [u8], [&'static [u8]; 4]);

/// Draws the light of this window, if it has one. `light` is made when it is wanted and goes when it is not.
pub(crate) fn draw(
    light: &mut Option<Light>,
    window: isize,
    devices: (&ID3D11Device, &ID3D11DeviceContext),
    target: (&ID3D11Texture2D, &ID3D11RenderTargetView),
    sampler: &Option<ID3D11SamplerState>,
    shaders: impl FnOnce() -> Result<Shaders>,
) -> Result<()> {
    let wanted = WANTED.lock().ok().and_then(|wanted| wanted.clone()).filter(|wanted| wanted.window == window);
    let Some(wanted) = wanted else {
        *light = None;
        return Ok(());
    };
    if light.is_none() {
        *light = Some(Light::new(devices.0, shaders()?)?);
    }
    light.as_mut().context("no light")?.draw(devices, target, sampler, &wanted)
}
