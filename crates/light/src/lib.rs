//! What the program tells whoever draws its windows about the light of an update, and the picture of a window it gets back. The
//! three renderers in `vendor/` read it (`update_light` in each): Direct3D on Windows, Metal on a Mac, wgpu on Linux. The light
//! itself is a shader at the end of `shaders.hlsl`, `shaders.metal` and, for wgpu, `update_light.wgsl`: one text in three
//! languages, and a change in one of them belongs into all three.

use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, SyncSender, sync_channel},
};

/// A picture for the graphics card, or from it: rows from the top; blue, green, red and how much it covers for each dot.
#[derive(Clone, Default)]
pub struct Pixels {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Pixels {
    /// As many bytes as its size says.
    pub fn is_whole(&self) -> bool {
        self.width > 0 && self.bytes.len() == self.width as usize * self.height as usize * 4
    }
}

/// The same as `UpdateLight` in the shaders, in its order. Lengths are in heights of the window, counted from its corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Moment {
    /// The window in dots. The renderer fills it in.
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
    /// There is a picture of the button. The renderer has a word in it.
    pub word: f32,
    pub dot: f32,
    pub glow: f32,
    /// The colours of the light, from its front to its tail.
    pub colours: [[f32; 4]; 8],
}

const _: () = assert!(size_of::<Moment>().is_multiple_of(16));

impl Moment {
    /// The window is so large, and there is a picture of the one that goes, or none.
    pub fn over(self, [width, height]: [u32; 2], has_picture: bool) -> Self {
        Self { size: [width as f32, height as f32], word: if has_picture { self.word } else { 0.0 }, ..self }
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: numbers alone, without gaps between them.
        unsafe { std::slice::from_raw_parts(std::ptr::from_ref(self).cast(), size_of::<Self>()) }
    }
}

#[derive(Clone)]
pub struct Wanted {
    window: u64,
    pub moment: Moment,
    pub before: Option<Arc<Pixels>>,
    /// How much of what is drawn is only shadow round the window, in dots: left, top, right and bottom.
    pub around: [u32; 4],
}

static WANTED: Mutex<Option<Wanted>> = Mutex::new(None);
static ASKED: Mutex<Vec<(u64, SyncSender<Pixels>)>> = Mutex::new(Vec::new());
static CARD: AtomicBool = AtomicBool::new(false);
static NEAR: AtomicBool = AtomicBool::new(false);

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|error| error.into_inner())
}

/// Every frame of this window is drawn with the light from now on, as it is at this moment. `before`: the window with the button in
/// it, before the light came. If the window that goes `stands` over this one, that is what it looks like. Windows are known by
/// their HWND, on a Mac by their layer, on Linux by the number X11 has for them or the address of their surface.
pub fn set(window: u64, moment: Moment, before: Option<Arc<Pixels>>, around: [u32; 4]) {
    *lock(&WANTED) = Some(Wanted { window, moment, before, around });
}

/// The light of this window is over.
pub fn clear(window: u64) {
    lock(&WANTED).take_if(|wanted| wanted.window == window);
}

/// For the renderer: the light of this window.
pub fn wanted(window: u64) -> Option<Wanted> {
    lock(&WANTED).clone().filter(|wanted| wanted.window == window)
}

/// The next frame that this window draws, without the light. Nothing comes if it draws none.
pub fn next_frame(window: u64) -> Receiver<Pixels> {
    let (to, picture) = sync_channel(1);
    lock(&ASKED).push((window, to));
    picture
}

/// For the renderer: who has asked for the frame that is drawn now.
pub fn asked(window: u64) -> Option<impl FnOnce(Pixels) + Send + 'static> {
    let mine: Vec<_> = lock(&ASKED).extract_if(.., |(of, _)| *of == window).map(|(_, to)| to).collect();
    (!mine.is_empty()).then_some(move |picture: Pixels| {
        mine.into_iter().for_each(|to| drop(to.try_send(picture.clone())));
    })
}

/// The light may come in a moment: what takes time to make is made now, on a thread.
pub fn comes_soon() {
    NEAR.store(true, Ordering::Relaxed);
}

/// For the renderer.
pub fn is_near() -> bool {
    NEAR.load(Ordering::Relaxed)
}

/// For the renderer: whether a graphics card draws, and one that is up to it.
pub fn card_is_there(it_is: bool) {
    CARD.store(it_is, Ordering::Relaxed);
}

/// Whether the light can be a shader here. Without a graphics card the processor would have to draw it.
pub fn has_card() -> bool {
    CARD.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_has_what_is_its_own() {
        set(7, Moment { time: 1.0, ..Moment::default() }, None, [0; 4]);
        assert!(wanted(8).is_none() && wanted(7).is_some_and(|wanted| wanted.moment.time == 1.0));
        clear(8);
        assert!(wanted(7).is_some(), "the end of another one");
        clear(7);
        assert!(wanted(7).is_none());

        let frame = next_frame(7);
        assert!(asked(8).is_none());
        asked(7).expect("it was asked")(Pixels { bytes: vec![1, 2, 3, 4], width: 1, height: 1 });
        assert!(frame.try_recv().is_ok_and(|picture| picture.is_whole()) && asked(7).is_none(), "once");
    }

    #[test]
    fn a_moment_is_as_the_shaders_read_it() {
        let moment = Moment { word: 1.0, ..Moment::default() }.over([120, 100], false);
        assert_eq!((moment.size, moment.word, moment.bytes().len()), ([120.0, 100.0], 0.0, 240));
    }
}
