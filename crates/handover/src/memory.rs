//! The picture of a window in a piece of memory that two programs share, on a Mac and on Linux. It is named by the process that
//! gives it, only its user can open it, and nothing of it reaches the disk.

use std::ffi::{CString, c_int};

use super::SIDE;

fn name(process: u32) -> CString {
    CString::new(format!("/bolttext-picture-{process}")).expect("no zero in it")
}

/// Before the dots: that it is a picture, how wide it is and how high.
const HEAD: usize = 12;
const MARK: u32 = 0x4654_4c42;

/// Shared memory as this program sees it.
pub struct Mapped(pub *mut libc::c_void, usize);

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: what `mmap` gave, once.
        unsafe { libc::munmap(self.0, self.1) };
    }
}

impl Mapped {
    pub fn of(file: c_int, size: usize, how: c_int) -> Option<Self> {
        // SAFETY: a new piece wherever there is room, and the answer is looked at.
        let at = unsafe { libc::mmap(std::ptr::null_mut(), size, how, libc::MAP_SHARED, file, 0) };
        (at != libc::MAP_FAILED).then_some(Self(at, size))
    }
}

pub fn put(px: &[u8], w: usize, h: usize) -> bool {
    let name = name(std::process::id());
    let head = [MARK, w as u32, h as u32].map(u32::to_le_bytes);
    let size = HEAD + px.len();
    // SAFETY: names that end with a zero; the piece is as large as what is copied into it, and nobody else knows it yet.
    unsafe {
        libc::shm_unlink(name.as_ptr());
        let file = libc::shm_open(name.as_ptr(), libc::O_CREAT | libc::O_EXCL | libc::O_RDWR, 0o600);
        if file < 0 {
            return false;
        }
        let long = libc::ftruncate(file, size as libc::off_t) == 0;
        let to = long.then(|| Mapped::of(file, size, libc::PROT_READ | libc::PROT_WRITE)).flatten();
        libc::close(file);
        let Some(to) = to else {
            forget();
            return false;
        };
        std::ptr::copy_nonoverlapping(px.as_ptr(), to.0.cast::<u8>().add(HEAD), px.len());
        std::ptr::copy_nonoverlapping(head.as_flattened().as_ptr(), to.0.cast(), HEAD);
    }
    true
}

/// The picture nobody came for goes. The system would keep it.
pub fn forget() {
    // SAFETY: a name that ends with a zero.
    unsafe { libc::shm_unlink(name(std::process::id()).as_ptr()) };
}

pub fn take(process: u32) -> Option<(Vec<u8>, usize, usize)> {
    // SAFETY: the piece is read no further than the system says it is long, and copied before it is given back.
    let all = unsafe {
        let file = libc::shm_open(name(process).as_ptr(), libc::O_RDONLY, 0);
        if file < 0 {
            return None;
        }
        let mut about: libc::stat = std::mem::zeroed();
        let size = if libc::fstat(file, &mut about) == 0 { about.st_size as usize } else { 0 };
        let from = (size > 0).then(|| Mapped::of(file, size, libc::PROT_READ)).flatten();
        libc::close(file);
        let from = from?;
        std::slice::from_raw_parts(from.0.cast::<u8>(), size).to_vec()
    };
    let number = |n: usize| Some(u32::from_le_bytes(all.get(n * 4..n * 4 + 4)?.try_into().ok()?));
    let (w, h) = (number(1)? as usize, number(2)? as usize);
    if number(0)? != MARK || w > SIDE || h > SIDE {
        return None;
    }
    // The system gives whole pages: more than was written.
    Some((all.get(HEAD..HEAD + w * h * 4)?.to_vec(), w, h))
}
