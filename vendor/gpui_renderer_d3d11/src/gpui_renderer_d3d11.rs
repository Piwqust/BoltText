#![cfg(target_os = "windows")]

mod directx_atlas;
mod directx_devices;
mod directx_renderer;
mod update_light;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result};
use gpui_util::ResultExt;
use windows::Win32::Foundation::HWND;

use directx_devices::{DirectXDevices, try_to_recover_from_device_lost};
pub use directx_renderer::D3D11Renderer;

/// Text rendering preferences used by the D3D11 glyph shaders.
#[derive(Clone, Copy)]
pub struct FontRenderingParams {
    pub gamma_ratios: [f32; 4],
    pub grayscale_enhanced_contrast: f32,
    pub subpixel_enhanced_contrast: f32,
    pub is_bgr: bool,
}

/// Shared D3D11 devices for windows in one graphics session.
#[derive(Clone)]
pub struct D3D11Session {
    devices: DirectXDevices,
    disable_direct_composition: bool,
    invalidate_devices: Arc<AtomicBool>,
    takes_over: bool,
}

impl D3D11Session {
    /// Creates the device set shared by the windows of a platform instance.
    pub fn new(disable_direct_composition: bool) -> Result<Self> {
        // BoltText: the first frames do not wait for the graphics driver, see `take_over`. (Without
        // DirectComposition a window has only one swap chain: the change could be seen.)
        let prepared = PREPARED.lock().ok().and_then(|mut thread| thread.take());
        let stand_in = (!disable_direct_composition)
            .then(|| match prepared.map(JoinHandle::join) {
                Some(Ok(devices)) => devices,
                _ => DirectXDevices::stand_in(),
            })
            .and_then(ResultExt::log_err);
        let devices = match stand_in {
            Some(devices) => devices,
            None => DirectXDevices::new().context("Creating DirectX devices")?,
        };
        Ok(Self {
            devices,
            disable_direct_composition,
            invalidate_devices: Arc::new(AtomicBool::new(false)),
            takes_over: false,
        })
    }

    /// Whether windows need a DirectComposition presentation target.
    pub fn uses_direct_composition(&self) -> bool {
        !self.disable_direct_composition
    }

    /// Creates the renderer for a window with the platform's font preferences.
    pub fn create_renderer(
        &self,
        hwnd: HWND,
        font_params: FontRenderingParams,
    ) -> Result<D3D11Renderer> {
        D3D11Renderer::new(
            hwnd,
            &self.devices,
            self.disable_direct_composition,
            font_params,
            self.invalidate_devices.clone(),
        )
        .context("Creating DirectX renderer")
    }

    /// Rebuilds one window's resources using the recovered session's devices.
    pub fn recover_renderer(&self, renderer: &mut D3D11Renderer) -> Result<()> {
        renderer.handle_device_lost(&self.devices)
    }

    /// BoltText: whether the graphics card has just come to replace the stand-in. Nothing is lost:
    /// every window goes over with its next frame, see `take_over`.
    pub fn takes_over(&self) -> bool {
        self.takes_over
    }

    /// BoltText: lets the graphics card draw a window which the stand-in has drawn so far. True: all
    /// of the window must be drawn anew. One that cannot go over stays with the stand-in.
    pub fn take_over(&self, renderer: &mut D3D11Renderer) -> bool {
        if self.devices.is_stand_in || !renderer.draws_with_stand_in() {
            return false;
        }
        let done = renderer.take_over(&self.devices);
        if done.is_err() {
            renderer.keep_stand_in();
        }
        done.log_err().is_some()
    }

    /// True for snapshots of the same session, including after device replacement.
    pub fn same_session(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.invalidate_devices, &other.invalidate_devices)
    }

    /// Returns a check for the frame thread. On device loss the callback receives
    /// the replacement session snapshot to install before drawing again.
    pub fn device_monitor(
        &self,
        on_recovered: impl Fn(&D3D11Session) + Send + 'static,
    ) -> impl FnMut() -> Result<()> + Send + 'static {
        let mut graphics = self.clone();
        // BoltText: the graphics card, once it was asked for: when the first frame is on the screen,
        // so that loading the driver does not hold it up on a computer with few cores.
        let mut hardware: Option<Receiver<DirectXDevices>> = None;
        let mut waits_for_frame = self.devices.is_stand_in;
        if !waits_for_frame {
            CARD.store(self.devices.is_hardware(), Ordering::Release);
            bolttext_light::card_is_there(self.devices.is_hardware());
            SETTLED.store(true, Ordering::Release);
        }
        move || {
            if waits_for_frame && FRAME_SHOWN.load(Ordering::Acquire) {
                waits_for_frame = false;
                hardware = Some(load_hardware());
            }
            match hardware.as_ref().map(Receiver::try_recv) {
                Some(Ok(devices)) => {
                    hardware = None;
                    graphics.devices = devices;
                    graphics.takes_over = true;
                    on_recovered(&graphics);
                    graphics.takes_over = false;
                    return Ok(());
                }
                // There is no graphics card: the stand-in stays.
                Some(Err(TryRecvError::Disconnected)) => {
                    hardware = None;
                    SETTLED.store(true, Ordering::Release);
                }
                Some(Err(TryRecvError::Empty)) | None => {}
            }

            let device_lost = unsafe { graphics.devices.device.GetDeviceRemovedReason() };
            if let Err(error) = device_lost {
                log::error!("DirectX device lost detected: {error:?}");
            } else if !graphics.invalidate_devices.swap(false, Ordering::Acquire) {
                return Ok(());
            }

            // Recreating the device too soon after loss can leave windows blank.
            std::thread::sleep(Duration::from_millis(350));
            graphics.devices = try_to_recover_from_device_lost(|| {
                DirectXDevices::new()
                    .context("Failed to recreate new DirectX devices after device lost")
            })?;
            log::info!("DirectX devices successfully recreated.");
            // BoltText: these are the graphics card's already.
            (hardware, waits_for_frame) = (None, false);

            on_recovered(&graphics);
            Ok(())
        }
    }
}

/// BoltText: the stand-in that is being made for the first session.
static PREPARED: Mutex<Option<JoinHandle<Result<DirectXDevices>>>> = Mutex::new(None);

/// BoltText: begins to make the stand-in on a thread, for a session that is wanted soon. What there is to do before that, the
/// fonts above all, takes as long, so that nobody waits for it.
pub fn prepare() {
    if let Ok(mut thread) = PREPARED.lock() {
        *thread = Some(std::thread::spawn(DirectXDevices::stand_in));
    }
}

/// BoltText: whether what draws now goes on drawing: the graphics card has put its first frame on the screen, or there is none
/// and the stand-in stays.
pub fn has_settled() -> bool {
    SETTLED.load(Ordering::Acquire)
}

/// BoltText: whether a graphics card draws and not the processor.
pub fn has_card() -> bool {
    CARD.load(Ordering::Acquire)
}

pub(crate) static CARD: AtomicBool = AtomicBool::new(false);
pub(crate) static SETTLED: AtomicBool = AtomicBool::new(false);

/// BoltText: whether a window has drawn its first frame.
pub(crate) static FRAME_SHOWN: AtomicBool = AtomicBool::new(false);

/// BoltText: loads the graphics driver on a thread. It hangs up without devices if there is no graphics
/// card.
fn load_hardware() -> Receiver<DirectXDevices> {
    let (tell, hear) = mpsc::channel();
    std::thread::spawn(move || {
        if let Some(devices) = DirectXDevices::new().log_err()
            && devices.is_hardware()
        {
            tell.send(devices).ok();
        }
    });
    hear
}
