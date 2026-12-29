//! The signs on a Mac: Darwin notifications (`notify(3)`), whose names keep a number for as long as anybody has them open, as
//! the named events of Windows do. The names carry the user's id, and macOS lets nobody else use those.

use std::{
    ffi::{CString, c_char, c_int},
    sync::OnceLock,
    time::{Duration, Instant},
};

use super::memory;

unsafe extern "C" {
    fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
    fn notify_register_file_descriptor(name: *const c_char, fd: *mut c_int, flags: c_int, token: *mut c_int) -> u32;
    fn notify_set_state(token: c_int, state: u64) -> u32;
    fn notify_get_state(token: c_int, state: *mut u64) -> u32;
    fn notify_post(name: *const c_char) -> u32;
    fn notify_cancel(token: c_int) -> u32;
}

#[derive(Clone, Copy)]
enum Sign {
    MakeWay,
    LetGo,
    TakenOver,
}

/// What a name keeps. 0: nobody knows it.
const THERE: u64 = 1;
const SET: u64 = 2;
/// How often a sign is looked at by one who waits for it.
const STEP: Duration = Duration::from_millis(4);

fn name(sign: Sign, pid: u32) -> CString {
    let what = match sign {
        Sign::MakeWay => "make-way",
        Sign::LetGo => "let-go",
        Sign::TakenOver => "taken-over",
    };
    // SAFETY: it only answers.
    let user = unsafe { libc::getuid() };
    CString::new(format!("user.uid.{user}.io.github.piwqust.bolttext.{what}.{pid}")).expect("no zero in it")
}

/// A name that is open, until it is dropped.
struct Named(c_int, CString);

impl Drop for Named {
    fn drop(&mut self) {
        // SAFETY: a token of this process, given back once.
        unsafe { notify_cancel(self.0) };
    }
}

impl Named {
    fn new(sign: Sign, pid: u32) -> Option<Self> {
        let (name, mut token) = (name(sign, pid), 0);
        // SAFETY: a name that ends with a zero, and a place for the token.
        (unsafe { notify_register_check(name.as_ptr(), &mut token) } == 0).then_some(Named(token, name))
    }

    /// One of this process: others see by it that it knows how.
    fn own(sign: Sign) -> Option<Self> {
        let named = Self::new(sign, std::process::id())?;
        named.keep(THERE).then_some(named)
    }

    /// One of the BoltText `pid`; None when that one runs no more, or has no such sign.
    fn of(sign: Sign, pid: u32) -> Option<Self> {
        Self::new(sign, pid).filter(|n| runs(pid) && n.kept() != 0)
    }

    fn keep(&self, what: u64) -> bool {
        // SAFETY: a token that is open.
        unsafe { notify_set_state(self.0, what) == 0 && notify_post(self.1.as_ptr()) == 0 }
    }

    fn kept(&self) -> u64 {
        let mut what = 0;
        // SAFETY: a token that is open, and a place for the number.
        if unsafe { notify_get_state(self.0, &mut what) } == 0 { what } else { 0 }
    }
}

fn runs(pid: u32) -> bool {
    // SAFETY: signal 0 only asks.
    i32::try_from(pid).is_ok_and(|pid| pid > 0 && unsafe { libc::kill(pid, 0) } == 0)
}

fn wait(limit: Duration, is: impl Fn() -> bool) -> bool {
    let until = Instant::now() + limit;
    while !is() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(STEP);
    }
    true
}

struct Own {
    let_go: Named,
    taken_over: Named,
}

static OWN: OnceLock<Option<Own>> = OnceLock::new();

fn own() -> Option<&'static Own> {
    OWN.get_or_init(|| Some(Own { let_go: Named::own(Sign::LetGo)?, taken_over: Named::own(Sign::TakenOver)? }))
        .as_ref()
}

pub fn listen(make_way: impl FnOnce() + Send + 'static) -> bool {
    // The others first: whoever finds the sign to ask with finds them too.
    if own().is_none() {
        return false;
    }
    let Some(asked) = Named::own(Sign::MakeWay) else { return false };
    let (mut fd, mut token) = (0, 0);
    // SAFETY: a name that ends with a zero, and places for both answers. The descriptor stays open as long as the program runs.
    if unsafe { notify_register_file_descriptor(asked.1.as_ptr(), &mut fd, 0, &mut token) } != 0 {
        return false;
    }
    std::thread::Builder::new()
        .name("make-way".into())
        .spawn(move || {
            let mut told = [0_u8; 4];
            while asked.kept() != SET {
                // Sleeps until somebody posts the name. SAFETY: four bytes are asked for, and there is room for them.
                if unsafe { libc::read(fd, told.as_mut_ptr().cast(), 4) } <= 0 {
                    return;
                }
            }
            make_way();
        })
        .is_ok()
}

pub fn ask(pid: u32) -> bool {
    Named::of(Sign::MakeWay, pid).is_some_and(|n| n.keep(SET))
}

pub fn let_go() -> bool {
    own().is_some_and(|own| own.let_go.keep(SET))
}

pub fn has_let_go(pid: u32) -> bool {
    Named::of(Sign::LetGo, pid).is_some_and(|n| n.kept() == SET)
}

pub fn wait_left(pid: u32, limit: Duration) -> bool {
    let let_go = Named::of(Sign::LetGo, pid);
    wait(limit, || !runs(pid) || let_go.as_ref().is_some_and(|n| n.kept() == SET))
}

pub fn wait_taken_over(limit: Duration) -> bool {
    own().is_some_and(|own| wait(limit, || own.taken_over.kept() == SET))
}

pub fn taken_over(pid: u32) -> bool {
    Named::of(Sign::TakenOver, pid).is_some_and(|n| n.keep(SET))
}

pub fn wait_ended(pid: u32, limit: Duration) -> bool {
    wait(limit, || !runs(pid))
}

pub fn leave_picture(px: &[u8], w: usize, h: usize) -> bool {
    memory::put(px, w, h)
}

pub fn picture_of(pid: u32) -> Option<(Vec<u8>, usize, usize)> {
    memory::take(pid)
}

pub fn over() {
    memory::forget();
}
