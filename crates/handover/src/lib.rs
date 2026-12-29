//! One BoltText gives its place to the next one without a hole on the screen.
//!
//! The one that leaves writes down everything, lets go of its folder and of its pipe, and then only its window is left, a still
//! picture. Whoever changes the files of the program does it now (a program that runs can be renamed on Windows) and starts the
//! next BoltText with `--after <process>`. That one opens its window right behind the picture and says when it is there; then
//! the old one goes. The two never write into one folder at once: it is let go of before the next one is started.
//!
//! Three signs of the one that leaves, each with the number of its process in the name:
//!
//! - `make-way` is given by whoever is about to change its files: the installer;
//! - `let-go` it gives itself, as soon as it has nothing left but its window. From then on it counts as closed;
//! - `taken-over` is given by the next one, whose window is there.
//!
//! One that is older than this has none of them, and is waited for until it has ended.
//!
//! The one that leaves can also leave a picture of its window in shared memory, which goes with it.
#![cfg(windows)]

use std::{ptr, sync::OnceLock, time::Duration};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS,
        MapViewOfFile, OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile, VirtualQuery,
    },
    System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE, SetEvent,
        WaitForMultipleObjects, WaitForSingleObject,
    },
};

#[derive(Clone, Copy)]
enum Sign {
    MakeWay,
    LetGo,
    TakenOver,
}

fn name(sign: Sign, process: u32) -> Vec<u16> {
    let what = match sign {
        Sign::MakeWay => "make-way",
        Sign::LetGo => "let-go",
        Sign::TakenOver => "taken-over",
    };
    format!("Local\\BoltText-{what}-{process}").encode_utf16().chain(Some(0)).collect()
}

/// A handle that is closed with it.
struct Handle(HANDLE);

// SAFETY: the handle of an event or of a process is good in every thread of the program.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn some(handle: HANDLE) -> Option<Handle> {
    (!handle.is_null()).then_some(Handle(handle))
}

fn milliseconds(wait: Duration) -> u32 {
    // The number after the longest wait means for ever.
    wait.as_millis().min(u128::from(INFINITE - 1)) as u32
}

/// The signs of this program that others wait for. They are there from `listen` on.
struct Own {
    let_go: Handle,
    taken_over: Handle,
}

static OWN: OnceLock<Option<Own>> = OnceLock::new();

fn make(sign: Sign) -> Option<Handle> {
    some(unsafe { CreateEventW(ptr::null(), 1, 0, name(sign, std::process::id()).as_ptr()) })
}

fn own() -> Option<&'static Own> {
    OWN.get_or_init(|| Some(Own { let_go: make(Sign::LetGo)?, taken_over: make(Sign::TakenOver)? })).as_ref()
}

fn open(sign: Sign, process: u32, access: u32) -> Option<Handle> {
    some(unsafe { OpenEventW(access, 0, name(sign, process).as_ptr()) })
}

fn give(sign: Sign, process: u32) -> bool {
    open(sign, process, EVENT_MODIFY_STATE).is_some_and(|event| unsafe { SetEvent(event.0) } != 0)
}

/// This BoltText can leave its window standing from now on. `make_way` is called once, on a thread of its own, when somebody
/// asks it to. False: Windows gave no signs, and it leaves as programs do.
pub fn listen(make_way: impl FnOnce() + Send + 'static) -> bool {
    // The others first: whoever finds the one to ask with finds them too.
    if own().is_none() {
        return false;
    }
    let Some(asked) = make(Sign::MakeWay) else { return false };
    let wait = move || {
        let asked = asked;
        if unsafe { WaitForSingleObject(asked.0, INFINITE) } == WAIT_OBJECT_0 {
            make_way();
        }
    };
    std::thread::Builder::new().name("make-way".into()).spawn(wait).is_ok()
}

/// Asks the BoltText with this process to make way. False: it does not know how.
pub fn ask(process: u32) -> bool {
    give(Sign::MakeWay, process)
}

/// This program has nothing left but its window.
pub fn let_go() -> bool {
    own().is_some_and(|own| unsafe { SetEvent(own.let_go.0) } != 0)
}

/// That program runs, and has nothing left but its window.
pub fn has_let_go(process: u32) -> bool {
    open(Sign::LetGo, process, PROCESS_SYNCHRONIZE)
        .is_some_and(|event| unsafe { WaitForSingleObject(event.0, 0) } == WAIT_OBJECT_0)
}

/// Waits until that program has ended or has let go. False: neither, after so long.
pub fn wait_left(process: u32, wait: Duration) -> bool {
    let Some(program) = some(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, process) }) else {
        // It has ended, or was never there.
        return true;
    };
    let let_go = open(Sign::LetGo, process, PROCESS_SYNCHRONIZE);
    let all: Vec<HANDLE> = [Some(program.0), let_go.as_ref().map(|event| event.0)].into_iter().flatten().collect();
    let end = unsafe { WaitForMultipleObjects(all.len() as u32, all.as_ptr(), 0, milliseconds(wait)) };
    (WAIT_OBJECT_0..WAIT_OBJECT_0 + all.len() as u32).contains(&end)
}

/// Waits until that program has ended and its window is gone. False: it is still there after so long.
pub fn wait_ended(process: u32, wait: Duration) -> bool {
    match some(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, process) }) {
        Some(program) => unsafe { WaitForSingleObject(program.0, milliseconds(wait)) == WAIT_OBJECT_0 },
        None => true,
    }
}

/// Waits until the next BoltText says that its window is there. False: nobody came.
pub fn wait_taken_over(wait: Duration) -> bool {
    own().is_some_and(|own| unsafe { WaitForSingleObject(own.taken_over.0, milliseconds(wait)) } == WAIT_OBJECT_0)
}

/// The window of this BoltText is there: the one it comes after may go.
pub fn taken_over(process: u32) -> bool {
    give(Sign::TakenOver, process)
}

/// Before the dots of a picture: that it is one, how wide it is and how high.
const HEAD: usize = 12;
const MARK: u32 = 0x4654_4c42;
/// No window is wider or higher.
const SIDE: usize = 1 << 14;

fn picture_name(process: u32) -> Vec<u16> {
    format!("Local\\BoltText-picture-{process}").encode_utf16().chain(Some(0)).collect()
}

/// A piece of shared memory as this program sees it.
struct View(MEMORY_MAPPED_VIEW_ADDRESS);

impl View {
    fn of(memory: &Handle, access: u32) -> Option<Self> {
        let view = unsafe { MapViewOfFile(memory.0, access, 0, 0, 0) };
        (!view.Value.is_null()).then_some(Self(view))
    }

    /// How long it is: whole pages, so a little more than was asked for.
    fn len(&self) -> usize {
        let mut about = MEMORY_BASIC_INFORMATION::default();
        let known = unsafe { VirtualQuery(self.0.Value, &mut about, size_of::<MEMORY_BASIC_INFORMATION>()) };
        if known == 0 { 0 } else { about.RegionSize }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        unsafe { UnmapViewOfFile(self.0) };
    }
}

/// Leaves a picture of this program's window for the next one, four bytes to a dot. It is there until this program ends.
pub fn leave_picture(px: &[u8], w: usize, h: usize) -> bool {
    static KEPT: OnceLock<Option<Handle>> = OnceLock::new();
    if w == 0 || h == 0 || w > SIDE || h > SIDE || px.len() != w * h * 4 {
        return false;
    }
    let make = || {
        let long = (HEAD + px.len()) as u64;
        let name = picture_name(std::process::id());
        let (high, low) = ((long >> 32) as u32, long as u32);
        let memory = some(unsafe {
            CreateFileMappingW(INVALID_HANDLE_VALUE, ptr::null(), PAGE_READWRITE, high, low, name.as_ptr())
        })?;
        let view = View::of(&memory, FILE_MAP_WRITE)?;
        let head = [MARK, w as u32, h as u32].map(u32::to_le_bytes);
        // SAFETY: the memory was made as long as both together, and nobody else writes into it.
        unsafe {
            let to = view.0.Value.cast::<u8>();
            ptr::copy_nonoverlapping(px.as_ptr(), to.add(HEAD), px.len());
            ptr::copy_nonoverlapping(head.as_flattened().as_ptr(), to, HEAD);
        }
        drop(view);
        Some(memory)
    };
    KEPT.get_or_init(make).is_some()
}

/// The picture which that program has left, with how wide and how high it is.
pub fn picture_of(process: u32) -> Option<(Vec<u8>, usize, usize)> {
    let memory = some(unsafe { OpenFileMappingW(FILE_MAP_READ, 0, picture_name(process).as_ptr()) })?;
    let view = View::of(&memory, FILE_MAP_READ)?;
    // SAFETY: as much is there as `len` says, and it is only read. Somebody who writes meanwhile spoils a picture, no more.
    let seen = unsafe { std::slice::from_raw_parts(view.0.Value.cast::<u8>(), view.len()) };
    let number = |n: usize| Some(u32::from_le_bytes(seen.get(n * 4..n * 4 + 4)?.try_into().ok()?));
    let (w, h) = (number(1)? as usize, number(2)? as usize);
    if number(0)? != MARK || w > SIDE || h > SIDE {
        return None;
    }
    Some((seen.get(HEAD..HEAD + w * h * 4)?.to_vec(), w, h))
}

#[cfg(test)]
mod tests {
    use std::{process::Command, sync::mpsc};

    use super::*;

    /// One test: the signs belong to the program, and this one has them once.
    #[test]
    fn one_makes_way_for_the_next() {
        let own = std::process::id();
        let long = Duration::from_secs(10);
        assert!(!ask(own), "nobody listens yet");
        assert!(!has_let_go(own) && !taken_over(own));

        let (tell, hear) = mpsc::channel();
        assert!(listen(move || tell.send(()).unwrap()));
        assert!(hear.recv_timeout(Duration::from_millis(50)).is_err(), "not before it is asked");
        assert!(ask(own));
        hear.recv_timeout(long).expect("it was asked");

        assert!(!has_let_go(own), "to be asked is not to be done");
        assert!(!wait_left(own, Duration::from_millis(50)), "it runs and has let go of nothing");
        assert!(let_go());
        assert!(has_let_go(own) && wait_left(own, Duration::ZERO));
        assert!(!wait_ended(own, Duration::from_millis(50)), "its window still stands");

        assert!(!wait_taken_over(Duration::from_millis(50)), "nobody has come");
        assert!(taken_over(own) && wait_taken_over(Duration::ZERO));
    }

    #[test]
    fn a_picture_is_left_for_the_next_one() {
        let own = std::process::id();
        assert_eq!(picture_of(own), None, "nobody has left one");
        let px: Vec<u8> = (0..30 * 20 * 4).map(|n| (n % 251) as u8).collect();
        assert!(!leave_picture(&px, 31, 20) && !leave_picture(&[], 0, 0));
        assert!(leave_picture(&px, 30, 20));
        assert_eq!(picture_of(own), Some((px, 30, 20)));
        assert_eq!(picture_of(0), None);
    }

    /// One that knows nothing of this, an older BoltText, is waited for until it has ended.
    #[test]
    fn one_that_does_not_know_how_is_waited_for() {
        let mut other = Command::new("ping")
            .args(["-n", "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("ping comes with Windows");
        let process = other.id();
        assert!(!ask(process) && !has_let_go(process));
        assert!(!wait_left(process, Duration::from_millis(50)));
        assert!(wait_left(process, Duration::from_secs(30)) && wait_ended(process, Duration::ZERO));
        other.wait().unwrap();
        assert!(wait_left(process, Duration::ZERO), "gone");
    }
}
