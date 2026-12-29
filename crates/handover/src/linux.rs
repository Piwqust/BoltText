//! The signs on Linux: a page of memory that the one that leaves shares, `/dev/shm/bolttext-<process>`, which only its user can
//! open. Each sign is a bit of one number, and who waits for one sleeps on that number (a futex). There are more of them than
//! elsewhere: on Wayland no program can put its window over that of another one, so the next one has to know what the desktop
//! calls it.

use std::{
    ffi::CString,
    sync::{
        OnceLock,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use super::memory::{self, Mapped};

const MAKE_WAY: u32 = 1;
const LET_GO: u32 = 1 << 1;
const TAKEN_OVER: u32 = 1 << 2;
/// What the desktop calls the window stands in the page.
const NAMED: u32 = 1 << 3;
/// The window is off the screen.
const HIDDEN: u32 = 1 << 4;
/// The next one's window has its place and needs the name no more.
const PLACED: u32 = 1 << 5;

const LONGEST_NAME: usize = 512;

#[repr(C)]
struct Page {
    /// When the process began, as the kernel counts it: its number may be another program's by now.
    began: AtomicU64,
    signs: AtomicU32,
    long: AtomicU32,
    name: [AtomicU32; LONGEST_NAME / 4],
}

fn file(pid: u32) -> CString {
    CString::new(format!("/bolttext-{pid}")).expect("no zero in it")
}

/// The 22nd word of what the kernel says of a process; the second is its name in brackets, with whatever is in it. One that
/// has ended and was not asked for its exit code yet runs no more.
fn began(pid: u32) -> Option<u64> {
    let said = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut words = said.rsplit(')').next()?.split_ascii_whitespace();
    if matches!(words.next()?, "Z" | "X") {
        return None;
    }
    words.nth(18)?.parse().ok()
}

/// The page of a process, as long as it is open here.
struct Signs(Mapped);
// SAFETY: a piece of memory both threads and processes may use: all in it is atomic.
unsafe impl Send for Signs {}
unsafe impl Sync for Signs {}

impl Signs {
    fn page(&self) -> &Page {
        // SAFETY: mapped as long as `self` lives, as big as a page of ours, and of numbers alone.
        unsafe { &*self.0.0.cast() }
    }

    /// This process's own: others see by it that it knows how.
    fn own() -> Option<Self> {
        let pid = std::process::id();
        clear_up();
        // SAFETY: names that end with a zero; the file is made anew and as big as what is mapped of it.
        let signs = unsafe {
            libc::shm_unlink(file(pid).as_ptr());
            let fd = libc::shm_open(file(pid).as_ptr(), libc::O_CREAT | libc::O_EXCL | libc::O_RDWR, 0o600);
            if fd < 0 {
                return None;
            }
            let there = libc::ftruncate(fd, size_of::<Page>() as libc::off_t) == 0;
            let page = there.then(|| Mapped::of(fd, size_of::<Page>(), libc::PROT_READ | libc::PROT_WRITE)).flatten();
            libc::close(fd);
            Signs(page?)
        };
        signs.page().began.store(began(pid)?, Ordering::SeqCst);
        Some(signs)
    }

    /// Those of the BoltText `pid`; None when that one runs no more, or has none.
    fn of(pid: u32) -> Option<Self> {
        let began = began(pid)?;
        // SAFETY: a file that is shorter than a page of ours is not mapped.
        let signs = unsafe {
            let fd = libc::shm_open(file(pid).as_ptr(), libc::O_RDWR, 0);
            if fd < 0 {
                return None;
            }
            let mut of: libc::stat = std::mem::zeroed();
            let whole = libc::fstat(fd, &mut of) == 0 && of.st_size as usize >= size_of::<Page>();
            let page = whole.then(|| Mapped::of(fd, size_of::<Page>(), libc::PROT_READ | libc::PROT_WRITE)).flatten();
            libc::close(fd);
            Signs(page?)
        };
        (signs.page().began.load(Ordering::SeqCst) == began).then_some(signs)
    }

    fn has(&self, any: u32) -> bool {
        self.page().signs.load(Ordering::SeqCst) & any != 0
    }

    fn set(&self, sign: u32) -> bool {
        let signs = &self.page().signs;
        signs.fetch_or(sign, Ordering::SeqCst);
        // SAFETY: wakes whoever sleeps on this number, in any process.
        unsafe { libc::syscall(libc::SYS_futex, signs.as_ptr(), libc::FUTEX_WAKE, i32::MAX) };
        true
    }

    /// Sleeps until one of these signs is there. False: `limit` is over, or `goes_on` says that nobody will set them.
    fn wait(&self, any: u32, limit: Option<Duration>, goes_on: impl Fn() -> bool) -> bool {
        /// Whoever sets the signs may end without a word.
        const LOOK: Duration = Duration::from_millis(50);
        let until = limit.map(|l| Instant::now() + l);
        let signs = &self.page().signs;
        loop {
            let now = signs.load(Ordering::SeqCst);
            if now & any != 0 {
                return true;
            }
            let left = until.map_or(Duration::from_secs(3600), |u| u.saturating_duration_since(Instant::now()));
            if left.is_zero() || !goes_on() {
                return false;
            }
            let nap = if limit.is_some() { left.min(LOOK) } else { left };
            let nap = libc::timespec { tv_sec: nap.as_secs() as _, tv_nsec: nap.subsec_nanos() as _ };
            // SAFETY: sleeps while the number is what it was, for as long as `nap` says.
            unsafe { libc::syscall(libc::SYS_futex, signs.as_ptr(), libc::FUTEX_WAIT, now, &nap) };
        }
    }

    fn say(&self, name: &str) -> bool {
        let page = self.page();
        if name.is_empty() || name.len() > LONGEST_NAME {
            return false;
        }
        for (to, from) in page.name.iter().zip(name.as_bytes().chunks(4)) {
            let mut four = [0; 4];
            four[..from.len()].copy_from_slice(from);
            to.store(u32::from_ne_bytes(four), Ordering::SeqCst);
        }
        page.long.store(name.len() as u32, Ordering::SeqCst);
        true
    }

    fn said(&self) -> Option<String> {
        let page = self.page();
        let long = (page.long.load(Ordering::SeqCst) as usize).min(LONGEST_NAME);
        let mut all: Vec<u8> = page.name.iter().flat_map(|v| v.load(Ordering::SeqCst).to_ne_bytes()).collect();
        all.truncate(long);
        String::from_utf8(all).ok().filter(|s| !s.is_empty())
    }
}

/// What programs of ours that ended without a word have left.
fn clear_up() {
    let left = std::fs::read_dir("/dev/shm").into_iter().flatten().flatten();
    for name in left.filter_map(|e| e.file_name().into_string().ok()) {
        let of = name.strip_prefix("bolttext-").map(|n| n.strip_prefix("picture-").unwrap_or(n));
        if of.and_then(|n| n.parse().ok()).is_some_and(|pid| began(pid).is_none()) {
            let _ = std::fs::remove_file(format!("/dev/shm/{name}"));
        }
    }
}

static OWN: OnceLock<Option<Signs>> = OnceLock::new();

fn own() -> Option<&'static Signs> {
    OWN.get_or_init(Signs::own).as_ref()
}

pub fn listen(make_way: impl FnOnce() + Send + 'static) -> bool {
    let Some(own) = own() else { return false };
    std::thread::Builder::new()
        .name("make-way".into())
        .spawn(move || {
            if own.wait(MAKE_WAY, None, || true) {
                make_way();
            }
        })
        .is_ok()
}

pub fn ask(pid: u32) -> bool {
    Signs::of(pid).is_some_and(|s| s.set(MAKE_WAY))
}

pub fn let_go() -> bool {
    own().is_some_and(|own| own.set(LET_GO))
}

pub fn has_let_go(pid: u32) -> bool {
    Signs::of(pid).is_some_and(|s| s.has(LET_GO))
}

pub fn wait_left(pid: u32, limit: Duration) -> bool {
    let runs = || began(pid).is_some();
    match Signs::of(pid) {
        Some(s) => s.wait(LET_GO, Some(limit), runs) || !runs(),
        None => {
            // One that knows nothing of this is waited for until it has ended.
            let until = Instant::now() + limit;
            while runs() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            !runs()
        }
    }
}

pub fn wait_taken_over(limit: Duration) -> bool {
    own().is_some_and(|own| own.wait(TAKEN_OVER, Some(limit), || true))
}

pub fn taken_over(pid: u32) -> bool {
    Signs::of(pid).is_some_and(|s| s.set(TAKEN_OVER))
}

pub fn wait_ended(pid: u32, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    while began(pid).is_some() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

pub fn leave_picture(px: &[u8], w: usize, h: usize) -> bool {
    memory::put(px, w, h)
}

pub fn picture_of(pid: u32) -> Option<(Vec<u8>, usize, usize)> {
    began(pid)?;
    memory::take(pid)
}

pub fn is_called(name: &str, done: impl FnOnce() + Send + 'static) {
    /// As long as the window may stand.
    const LONGEST: Duration = Duration::from_secs(60);
    let Some(own) = own().filter(|own| own.say(name)) else { return done() };
    own.set(NAMED);
    let wait = move || {
        own.wait(PLACED | TAKEN_OVER, Some(LONGEST), || true);
        done();
    };
    // Without a thread the name is taken back when the window goes.
    let _ = std::thread::Builder::new().name("named".into()).spawn(wait);
}

pub fn name_of(pid: u32) -> Option<String> {
    Signs::of(pid).filter(|signs| signs.has(NAMED))?.said()
}

pub fn placed(pid: u32) {
    if let Some(of) = Signs::of(pid) {
        of.set(PLACED);
    }
}

pub fn hidden() {
    if let Some(own) = own() {
        own.set(HIDDEN);
    }
}

pub fn wait_hidden(pid: u32, limit: Duration) -> bool {
    Signs::of(pid).is_none_or(|s| s.wait(HIDDEN, Some(limit), || began(pid).is_some()) || began(pid).is_none())
}

pub fn over() {
    memory::forget();
    // SAFETY: a name that ends with a zero.
    unsafe { libc::shm_unlink(file(std::process::id()).as_ptr()) };
}
