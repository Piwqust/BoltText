//! Windows itself.

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io::{self, Read, Write},
    mem,
    os::windows::{ffi::OsStrExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr,
    sync::{Arc, LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE,
            LPARAM,
        },
        Graphics::Dwm::{DWM_CLOAKED_APP, DWMWA_CLOAKED, DwmGetWindowAttribute},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        Storage::FileSystem::{GetDiskFreeSpaceExW, MoveFileExW},
        System::{
            Com::CoTaskMemFree,
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
            Threading::{
                CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, CreateMutexW, GetCurrentProcess, OpenProcess,
                OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
                QueryFullProcessImageNameW, TerminateProcess,
            },
        },
        UI::{
            Shell::{
                FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
                FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_RoamingAppData, FOLDERID_UserProgramFiles,
                KF_FLAG_DONT_VERIFY, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHFILEOPSTRUCTW,
                SHFileOperationW, SHGetKnownFolderPath, ShellExecuteW,
            },
            WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, HWND_BROADCAST, IsWindowVisible,
                SMTO_ABORTIFHUNG, SW_SHOWNORMAL, SendMessageTimeoutW, WM_SETTINGCHANGE,
            },
        },
    },
    core::{BOOL, GUID, w},
};

use super::{FileWrite, Fs, Paths, Proc, Procs, Shell, Shortcut, System, is_under};
use crate::reg::{Hkcu, Root};

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain(Some(0)).collect()
}

// ---- files

pub struct RealFs;

struct RealFile(std::fs::File);

impl Write for RealFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl FileWrite for RealFile {
    fn finish(self: Box<Self>) -> io::Result<()> {
        self.0.sync_all()
    }
}

fn done(result: BOOL) -> io::Result<()> {
    if result != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Free room on the disk of a folder, or of the nearest one above it that is there.
pub fn free_space(folder: &Path) -> io::Result<u64> {
    let there = folder.ancestors().find(|folder| folder.exists());
    let there = there.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let mut free = 0;
    done(unsafe { GetDiskFreeSpaceExW(wide(there).as_ptr(), &mut free, ptr::null_mut(), ptr::null_mut()) })?;
    Ok(free)
}

impl Fs for RealFs {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }
    fn create(&self, path: &Path) -> io::Result<Box<dyn FileWrite>> {
        Ok(Box::new(RealFile(std::fs::File::create(path)?)))
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn Read + Send>> {
        Ok(Box::new(io::BufReader::new(std::fs::File::open(path)?)))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        // `std` would replace what has the new name.
        done(unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 0) })
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir(path)
    }
    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir_all(path)
    }
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        let mut all: Vec<_> = std::fs::read_dir(folder)?.filter_map(|entry| Some(entry.ok()?.path())).collect();
        all.sort();
        Ok(all)
    }
    fn len(&self, path: &Path) -> io::Result<u64> {
        Ok(std::fs::metadata(path)?.len())
    }
    fn free_space(&self, folder: &Path) -> io::Result<u64> {
        free_space(folder)
    }
    fn recycle(&self, path: &Path) -> io::Result<()> {
        // A list of names, each with a zero at its end, and one more at the end of the list.
        let mut names = wide(path);
        names.push(0);
        unsafe {
            let mut order: SHFILEOPSTRUCTW = mem::zeroed();
            order.wFunc = FO_DELETE;
            order.pFrom = names.as_ptr();
            // Where there is no recycle bin Windows asks before it deletes.
            order.fFlags =
                (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI | FOF_SILENT) as u16;
            match SHFileOperationW(&mut order) {
                0 if order.fAnyOperationsAborted == 0 => Ok(()),
                0 => Err(io::Error::other("the recycle bin did not take it")),
                code => Err(io::Error::other(format!("the recycle bin did not take it ({code})"))),
            }
        }
    }
}

// ---- the shell

pub struct RealShell;

/// COM for this thread, as long as this lives.
struct Com(bool);

impl Com {
    fn new() -> Self {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

mod com {
    use std::path::{Path, PathBuf};

    use windows::{
        Win32::{
            System::{
                Com::{
                    CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, IDispatch, IPersistFile,
                    IServiceProvider, STGM_READ,
                },
                Variant::VARIANT,
            },
            UI::Shell::{
                CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellLinkW, IShellWindows,
                SID_STopLevelBrowser, SLGP_RAWPATH, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellLink,
                ShellWindows,
            },
        },
        core::{BSTR, HSTRING, Interface as _, Result},
    };

    use super::Shortcut;

    pub fn write_shortcut(at: &Path, shortcut: &Shortcut) -> Result<()> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(shortcut.target.as_os_str()))?;
            link.SetWorkingDirectory(&HSTRING::from(shortcut.folder.as_os_str()))?;
            link.SetIconLocation(&HSTRING::from(shortcut.target.as_os_str()), 0)?;
            link.SetDescription(&HSTRING::from(shortcut.about.as_str()))?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_os_str()), true)
        }
    }

    pub fn read_shortcut(at: &Path) -> Result<Shortcut> {
        let text = |buffer: &[u16]| {
            let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
            String::from_utf16_lossy(&buffer[..end])
        };
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(at.as_os_str()), STGM_READ)?;
            let (mut target, mut folder, mut about) = ([0; 1024], [0; 1024], [0; 1024]);
            link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
            let _ = link.GetWorkingDirectory(&mut folder);
            let _ = link.GetDescription(&mut about);
            let [target, folder] = [&target, &folder].map(|path| PathBuf::from(text(path)));
            Ok(Shortcut { target, folder, about: text(&about) })
        }
    }

    /// Has the desktop of the person start a program. It does not get the rights this one has.
    pub fn launch_from_desktop(program: &Path, words: &str, show: i32) -> Result<()> {
        unsafe {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let mut window = 0;
            let (place, none) = (VARIANT::from(CSIDL_DESKTOP as i32), VARIANT::default());
            let desktop = windows.FindWindowSW(&place, &none, SWC_DESKTOP, &mut window, SWFO_NEEDDISPATCH)?;
            let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let view: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
            let shell: IShellDispatch2 = view.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
            let folder = program.parent().unwrap_or(program).to_string_lossy();
            shell.ShellExecute(
                &BSTR::from(program.to_string_lossy().as_ref()),
                &VARIANT::from(words),
                &VARIANT::from(folder.as_ref()),
                &VARIANT::from("open"),
                &VARIANT::from(show),
            )
        }
    }
}

/// Whether this installer was started as an administrator.
fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let (mut elevation, mut length) = (TOKEN_ELEVATION { TokenIsElevated: 0 }, 0);
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let done = GetTokenInformation(token, TokenElevation, (&raw mut elevation).cast(), size, &mut length);
        CloseHandle(token);
        done != 0 && elevation.TokenIsElevated != 0
    }
}

impl Shell for RealShell {
    fn write_shortcut(&self, at: &Path, shortcut: &Shortcut) -> io::Result<()> {
        if let Some(folder) = at.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let _com = Com::new();
        com::write_shortcut(at, shortcut).map_err(|error| io::Error::other(error.message()))
    }
    fn read_shortcut(&self, at: &Path) -> Option<Shortcut> {
        let _com = Com::new();
        com::read_shortcut(at).ok()
    }
    fn kinds_changed(&self) {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, ptr::null(), ptr::null()) };
    }
    fn environment_changed(&self) {
        // A program that does not answer is not waited for.
        let (what, wait) = (w!("Environment") as LPARAM, 200);
        unsafe {
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what, SMTO_ABORTIFHUNG, wait, ptr::null_mut())
        };
    }
    fn launch(&self, program: &Path, words: &str) -> io::Result<()> {
        let _com = Com::new();
        // A BoltText with the rights of an administrator takes no files from the Explorer, and other ones cannot reach it.
        if is_elevated() && com::launch_from_desktop(program, words, SW_SHOWNORMAL).is_ok() {
            return Ok(());
        }
        let folder = program.parent().unwrap_or(program);
        let (file, words, folder) = (wide(program), wide(words), wide(folder));
        let window = ptr::null_mut();
        let done = unsafe {
            ShellExecuteW(window, w!("open"), file.as_ptr(), words.as_ptr(), folder.as_ptr(), SW_SHOWNORMAL) as usize
        };
        // Up to 32 it is the number of a mistake.
        if done > 32 { Ok(()) } else { Err(io::Error::other(format!("Windows says {done}"))) }
    }
}

// ---- one installer at a time

/// Somebody works on a folder, as long as this lives.
pub struct Turn(HANDLE);

// SAFETY: nothing is done with the handle but to close it, and any thread may do that.
unsafe impl Send for Turn {}

impl Drop for Turn {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Nothing: another installer is at work on this folder, also after so long.
pub fn take_turn(folder: &Path, wait: Duration) -> Option<Turn> {
    let sum = folder.to_string_lossy().to_lowercase();
    let sum =
        sum.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    let name = wide(format!("Local\\BoltText-setup-{sum:016x}"));
    let until = Instant::now() + wait;
    loop {
        let (handle, status) = unsafe { (CreateMutexW(ptr::null(), 0, name.as_ptr()), GetLastError()) };
        let turn = Turn(handle);
        // Refused: that of an administrator.
        let taken = status == if handle.is_null() { ERROR_ACCESS_DENIED } else { ERROR_ALREADY_EXISTS };
        if !taken {
            return Some(turn);
        }
        drop(turn);
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ---- programs that run

pub struct RealProcs;

/// Those `spawn` has started, for what they end with.
static CHILDREN: LazyLock<Mutex<HashMap<u32, Child>>> = LazyLock::new(Mutex::default);

fn children() -> MutexGuard<'static, HashMap<u32, Child>> {
    CHILDREN.lock().unwrap_or_else(|e| e.into_inner())
}

fn start(mut command: Command) -> io::Result<u32> {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // The one that takes away the last copy has to outlive this program. Some jobs let nobody out.
    let child = match command.creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Ok(child) => child,
        Err(_) => command.creation_flags(CREATE_NO_WINDOW).spawn()?,
    };
    let pid = child.id();
    children().insert(pid, child);
    Ok(pid)
}

fn path_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut path = vec![0u16; 32_768];
        let mut length = path.len() as u32;
        let done = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length);
        CloseHandle(process);
        (done != 0).then(|| String::from_utf16_lossy(&path[..length as usize]).into())
    }
}

/// Somebody looks for a window of a program.
struct Search {
    pid: u32,
    found: bool,
}

/// SAFETY: `search` is the address of a `Search` that lives until all windows were asked.
unsafe extern "system" fn look_at(window: HWND, search: LPARAM) -> BOOL {
    unsafe {
        let search = &mut *(search as *mut Search);
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == search.pid && IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null() {
            // A window can be there and still be covered by its own program. One that Windows has covered is on another
            // desktop, and that one is open.
            let (mut cloak, size) = (0u32, size_of::<u32>() as u32);
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloak).cast(), size);
            search.found |= cloak & DWM_CLOAKED_APP == 0;
        }
        i32::from(!search.found)
    }
}

impl Procs for RealProcs {
    fn running_in(&self, folder: &Path) -> Vec<Proc> {
        let mut pids = Vec::new();
        unsafe {
            let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if all == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let mut entry: PROCESSENTRY32W = mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(all, &mut entry);
            while more != 0 {
                pids.push(entry.th32ProcessID);
                more = Process32NextW(all, &mut entry);
            }
            CloseHandle(all);
        }
        let others = pids.into_iter().filter(|pid| *pid != 0 && *pid != std::process::id());
        let all = others.filter_map(|pid| path_of(pid).map(|exe| Proc { pid, exe }));
        all.filter(|process| is_under(&process.exe, folder)).collect()
    }
    fn has_window(&self, pid: u32) -> bool {
        let mut search = Search { pid, found: false };
        unsafe { EnumWindows(Some(look_at), &raw mut search as LPARAM) };
        search.found
    }
    fn make_way(&self, pid: u32) -> bool {
        bolttext_handover::ask(pid)
    }
    fn has_let_go(&self, pid: u32) -> bool {
        bolttext_handover::has_let_go(pid)
    }
    fn wait_left(&self, pid: u32, wait: Duration) -> bool {
        bolttext_handover::wait_left(pid, wait)
    }
    fn wait_ended(&self, pid: u32, wait: Duration) -> bool {
        bolttext_handover::wait_ended(pid, wait)
    }
    fn ask_to_quit(&self, app: &Path) -> io::Result<()> {
        // It only tells the one that runs, and has nothing to wait for.
        self.run(app, &["--quit".into()], Duration::from_secs(10)).map(drop)
    }
    fn end(&self, pid: u32) -> io::Result<()> {
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if process.is_null() {
                return Err(io::Error::last_os_error());
            }
            let ended = done(TerminateProcess(process, 1));
            CloseHandle(process);
            ended
        }
    }
    fn run(&self, program: &Path, words: &[OsString], wait: Duration) -> io::Result<i32> {
        let pid = self.spawn(program, words)?;
        let ended = self.wait_ended(pid, wait);
        if !ended {
            self.end(pid)?;
            self.wait_ended(pid, Duration::from_secs(5));
        }
        let code = self.exit_code(pid);
        children().remove(&pid);
        if ended { Ok(code.map_or(1, |code| code as i32)) } else { Err(io::ErrorKind::TimedOut.into()) }
    }
    fn spawn(&self, program: &Path, words: &[OsString]) -> io::Result<u32> {
        let mut command = Command::new(program);
        command.args(words);
        if let Some(folder) = program.parent() {
            command.current_dir(folder);
        }
        start(command)
    }
    fn spawn_raw(&self, program: &Path, line: &str) -> io::Result<u32> {
        let mut command = Command::new(program);
        command.raw_arg(line);
        // Not in a folder that the line deletes.
        if let Some(folder) = program.parent() {
            command.current_dir(folder);
        }
        start(command)
    }
    fn exit_code(&self, pid: u32) -> Option<u32> {
        let status = children().get_mut(&pid)?.try_wait().ok()??;
        Some(status.code().unwrap_or(1) as u32)
    }
    fn own_pid(&self) -> u32 {
        std::process::id()
    }
    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

// ---- folders

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    unsafe {
        let mut path = ptr::null_mut();
        let status = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, ptr::null_mut(), &mut path);
        let found = (status == 0).then(|| {
            let length = (0..).take_while(|at| *path.add(*at) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(path, length)))
        });
        CoTaskMemFree(path.cast());
        found.ok_or_else(|| io::Error::other(format!("Windows names no folder ({status:x})")))
    }
}

fn system_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32")
}

/// The programs of Windows that are asked for something.
pub fn cmd() -> PathBuf {
    system_folder().join("cmd.exe")
}

pub fn powershell() -> PathBuf {
    system_folder().join("WindowsPowerShell\\v1.0\\powershell.exe")
}

pub fn system() -> io::Result<System> {
    Ok(System {
        fs: Arc::new(RealFs),
        root: Root::new(None, Arc::new(Hkcu)),
        shell: Arc::new(RealShell),
        procs: Arc::new(RealProcs),
        paths: Paths {
            install: known_folder(&FOLDERID_UserProgramFiles)?.join("BoltText"),
            start_menu: known_folder(&FOLDERID_Programs)?,
            desktop: known_folder(&FOLDERID_Desktop)?,
            data: known_folder(&FOLDERID_RoamingAppData)?.join("BoltText"),
            temp: std::env::temp_dir(),
            setup: std::env::current_exe()?,
            cmd: cmd(),
            powershell: powershell(),
        },
        ignored: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use super::*;

    /// A program of Windows under the name of ours, that runs for some seconds and has no window.
    fn stand_in(folder: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let program = folder.join(name);
        std::fs::copy(system_folder().join("PING.EXE"), &program).unwrap();
        program
    }

    fn for_seconds(seconds: u32) -> [OsString; 3] {
        ["-n".into(), (seconds + 1).to_string().into(), "127.0.0.1".into()]
    }

    #[test]
    fn a_shortcut_leads_where_it_should() {
        let folder = tempfile::tempdir().unwrap();
        let at = folder.path().join("Меню\\BoltText.lnk");
        let program = folder.path().join("BoltText.exe");
        std::fs::write(&program, "MZ").unwrap();
        let shortcut = Shortcut {
            target: program.clone(),
            folder: folder.path().into(),
            about: "Открывает любой текстовый файл".into(),
        };
        RealShell.write_shortcut(&at, &shortcut).unwrap();
        let back = RealShell.read_shortcut(&at).unwrap();
        // Windows may write out a short name of the folder.
        let full = |path: &Path| std::fs::canonicalize(path).unwrap();
        assert_eq!((full(&back.target), back.about), (full(&program), shortcut.about));
        assert_eq!(RealShell.read_shortcut(&program), None);
    }

    #[test]
    fn a_new_name_never_replaces_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let [a, b] = ["a", "b"].map(|name| folder.path().join(name));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        assert!(RealFs.rename(&a, &b).is_err());
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        std::fs::remove_file(&b).unwrap();
        RealFs.rename(&a, &b).unwrap();
        assert!(free_space(&folder.path().join("not\\there")).unwrap() > 0);
    }

    #[test]
    fn a_program_in_the_folder_is_seen_and_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let program = stand_in(&folder.path().join("app"), "BoltText.exe");
        let pid = RealProcs.spawn(&program, &for_seconds(2)).unwrap();
        let seen = RealProcs.running_in(&folder.path().join("app"));
        assert_eq!(seen.iter().map(|process| process.pid).collect::<Vec<_>>(), [pid], "{seen:?}");
        assert!(RealProcs.running_in(&folder.path().join("ap")).is_empty());
        assert!(!RealProcs.has_window(pid) && !RealProcs.make_way(pid) && !RealProcs.has_let_go(pid));
        // It runs, and can be renamed all the same.
        let old = folder.path().join("app\\BoltText.exe.old-1");
        RealFs.rename(&program, &old).unwrap();
        assert!(RealFs.remove_file(&old).is_err());
        assert!(!RealProcs.wait_left(pid, Duration::from_millis(50)));
        assert!(RealProcs.wait_left(pid, Duration::from_secs(30)));
        assert!(RealProcs.running_in(folder.path()).is_empty());
        assert_eq!(RealProcs.exit_code(pid), Some(0));
        RealFs.remove_file(&old).unwrap();
    }

    #[test]
    fn a_program_that_does_not_come_back_is_ended() {
        let folder = tempfile::tempdir().unwrap();
        let program = stand_in(folder.path(), "BoltText.exe");
        let ended = RealProcs.run(&program, &for_seconds(60), Duration::from_millis(300));
        assert_eq!(ended.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(RealProcs.running_in(folder.path()).is_empty());
        std::fs::remove_file(&program).expect("nobody holds it");
        assert_eq!(RealProcs.run(&cmd(), &["/c".into(), "exit 3".into()], Duration::from_secs(20)).unwrap(), 3);
    }

    #[test]
    fn one_works_on_a_folder_at_a_time() {
        let folder = PathBuf::from(format!("C:\\nowhere\\{}", std::process::id()));
        let turn = take_turn(&folder, Duration::ZERO).unwrap();
        assert!(take_turn(&folder, Duration::ZERO).is_none());
        assert!(take_turn(&folder.join("other"), Duration::ZERO).is_some());
        drop(turn);
        assert!(take_turn(&folder, Duration::ZERO).is_some());
    }

    /// By hand: it starts a hidden `cmd` through the desktop, so it needs one.
    #[test]
    #[ignore = "needs a desktop with the Explorer"]
    fn the_desktop_starts_a_program_with_its_words() {
        let folder = tempfile::tempdir().unwrap();
        let said = folder.path().join("said.txt");
        let _com = Com::new();
        com::launch_from_desktop(&cmd(), &format!("/c echo --after 12 > \"{}\"", said.display()), SW_HIDE).unwrap();
        let there = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            std::fs::read_to_string(&said).is_ok_and(|text| text.trim() == "--after 12")
        });
        assert!(there);
    }
}
