//! Reads one address. This is the only place of BoltText that goes online, and all it says there is the name and the version of
//! the program.
//!
//! The system does it: WinHTTP on Windows, with the proxies and the certificates the person has there, and `curl` or `wget`
//! elsewhere. So no second list of certificates grows old in a text editor.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// There is an answer, and it is that there is nothing.
    NotThere,
    Offline(String),
    /// Whoever takes the bytes wants no more.
    Stopped,
}

fn offline(why: impl std::fmt::Display) -> Trouble {
    Trouble::Offline(why.to_string())
}

/// Gives the bytes of `url` to `take` as they come, until that says no. Only `https`, but for a server on this computer.
pub fn get(url: &str, take: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Trouble> {
    let local = url.starts_with("http://127.0.0.1:");
    if !local && !url.starts_with("https://") {
        return Err(offline("only https"));
    }
    system::get(url, local, take)
}

fn agent() -> String {
    format!("BoltText/{}", crate::VERSION)
}

#[cfg(windows)]
mod system {
    use std::{io::Error, ptr};

    use windows_sys::Win32::Networking::WinHttp::{
        URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts,
    };

    use super::{Trouble, agent, offline};

    /// A handle that is closed with it.
    struct Handle(*mut core::ffi::c_void);

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    fn some(handle: *mut core::ffi::c_void) -> Result<Handle, Trouble> {
        if handle.is_null() { Err(last()) } else { Ok(Handle(handle)) }
    }

    /// The words of Windows for its own mistakes do not stand among the usual ones.
    fn last() -> Trouble {
        let error = Error::last_os_error();
        offline(match error.raw_os_error() {
            Some(12002) => "no answer in time".into(),
            Some(12007) => "the name of the server is not known here".into(),
            Some(12029) => "no connection".into(),
            Some(12030) => "the connection broke off".into(),
            Some(12175) => "the connection is not secure".into(),
            Some(code @ 12000..=12999) => format!("WinHTTP {code}"),
            _ => error.to_string(),
        })
    }

    fn done(worked: i32) -> Result<(), Trouble> {
        if worked == 0 { Err(last()) } else { Ok(()) }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub fn get(url: &str, local: bool, take: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Trouble> {
        const SECONDS: [i32; 4] = [15, 15, 30, 45];
        let whole = wide(url);
        let access = if local { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY };
        // SAFETY: every text ends with a zero and lives as long as the call; every buffer is as long as it is said to be.
        unsafe {
            let mut parts = URL_COMPONENTS {
                dwStructSize: size_of::<URL_COMPONENTS>() as u32,
                dwHostNameLength: u32::MAX,
                dwUrlPathLength: u32::MAX,
                dwExtraInfoLength: u32::MAX,
                ..Default::default()
            };
            done(WinHttpCrackUrl(whole.as_ptr(), 0, 0, &mut parts))?;
            let host = std::slice::from_raw_parts(parts.lpszHostName, parts.dwHostNameLength as usize);
            let host: Vec<u16> = host.iter().copied().chain(Some(0)).collect();
            let long = (parts.dwUrlPathLength + parts.dwExtraInfoLength) as usize;
            let path = std::slice::from_raw_parts(parts.lpszUrlPath, long);
            let path: Vec<u16> = path.iter().copied().chain(Some(0)).collect();

            let session = some(WinHttpOpen(wide(&agent()).as_ptr(), access, ptr::null(), ptr::null(), 0))?;
            let [find, connect, send, receive] = SECONDS.map(|seconds| seconds * 1000);
            done(WinHttpSetTimeouts(session.0, find, connect, send, receive))?;
            let server = some(WinHttpConnect(session.0, host.as_ptr(), parts.nPort, 0))?;
            let secure = if local { 0 } else { WINHTTP_FLAG_SECURE };
            let get = wide("GET");
            // It follows to other addresses, but never from a secure one to one that is not.
            let asked = WinHttpOpenRequest(
                server.0,
                get.as_ptr(),
                path.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                secure,
            );
            let asked = some(asked)?;
            done(WinHttpSendRequest(asked.0, ptr::null(), 0, ptr::null(), 0, 0, 0))?;
            done(WinHttpReceiveResponse(asked.0, ptr::null_mut()))?;
            let (mut status, mut size) = (0u32, 4u32);
            let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
            let into = (&raw mut status).cast();
            done(WinHttpQueryHeaders(asked.0, what, ptr::null(), into, &mut size, ptr::null_mut()))?;
            match status {
                200 => {}
                404 | 410 => return Err(Trouble::NotThere),
                _ => return Err(offline(format!("the server answered {status}"))),
            }
            let mut bytes = vec![0u8; 1 << 16];
            loop {
                let mut read = 0;
                done(WinHttpReadData(asked.0, bytes.as_mut_ptr().cast(), bytes.len() as u32, &mut read))?;
                if read == 0 {
                    return Ok(());
                }
                if !take(&bytes[..read as usize]) {
                    return Err(Trouble::Stopped);
                }
            }
        }
    }
}

#[cfg(unix)]
mod system {
    use std::{
        io::{ErrorKind, Read as _},
        process::{Command, Stdio},
    };

    use super::{Trouble, agent, offline};

    fn curl(url: &str, local: bool) -> Command {
        let mut command = Command::new(if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" });
        let only = if local { "=http" } else { "=https" };
        command.args(["--silent", "--show-error", "--fail", "--location", "--proto", only, "--proto-redir", only]);
        command.args(["--connect-timeout", "15", "--speed-limit", "1", "--speed-time", "45"]);
        command.args(["--user-agent", &agent(), "--output", "-", "--", url]);
        command
    }

    fn wget(url: &str, local: bool) -> Command {
        let mut command = Command::new("wget");
        command.args(["--no-verbose", "--output-document=-", "--timeout=45", "--tries=1"]);
        if !local {
            command.arg("--https-only");
        }
        command.args([&format!("--user-agent={}", agent()), "--", url]);
        command
    }

    pub fn get(url: &str, local: bool, take: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Trouble> {
        let start = |mut command: Command| {
            // What came with an AppImage is for the program in it alone.
            command.env_remove("LD_LIBRARY_PATH").env("LC_ALL", "C");
            command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
        };
        let started = match start(curl(url, local)) {
            Err(error) if error.kind() == ErrorKind::NotFound => start(wget(url, local)),
            other => other,
        };
        let mut child = started.map_err(|error| match error.kind() {
            ErrorKind::NotFound => offline("neither curl nor wget is installed"),
            _ => offline(error),
        })?;
        let (mut out, mut words) = (child.stdout.take().expect("a pipe"), child.stderr.take().expect("a pipe"));
        // A few words at the most, so they wait in the pipe until the end.
        let mut bytes = vec![0u8; 1 << 16];
        loop {
            match out.read(&mut bytes) {
                Ok(0) => break,
                Ok(read) if take(&bytes[..read]) => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                ended => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ended.map_or_else(offline, |_| Trouble::Stopped));
                }
            }
        }
        let mut said = String::new();
        let _ = words.read_to_string(&mut said);
        match child.wait() {
            Ok(end) if end.success() => Ok(()),
            _ if said.contains("404") || said.contains("410") => Err(Trouble::NotThere),
            Ok(end) if said.trim().is_empty() => Err(offline(end)),
            Ok(_) => Err(offline(said.trim())),
            Err(error) => Err(offline(error)),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        collections::HashMap,
        io::{BufRead as _, BufReader, Write as _},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    use super::*;

    pub type Pages = Arc<Mutex<HashMap<String, Vec<u8>>>>;

    /// A server on this computer: its address, and what it has. `-> /x` leads on to another page. The words of each request
    /// are kept under "asked".
    pub fn serve() -> (String, Pages) {
        let pages = Pages::default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let has = pages.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut words = String::new();
                let mut lines = BufReader::new(stream.try_clone().unwrap());
                while lines.read_line(&mut words).is_ok_and(|n| n > 2) {}
                let path = words.split(' ').nth(1).unwrap_or("/").to_string();
                let mut has = has.lock().unwrap();
                has.entry("asked".into()).or_default().extend_from_slice(words.as_bytes());
                let (head, body) = match has.get(&path) {
                    Some(to) if to.starts_with(b"-> ") => {
                        (format!("302 Found\r\nLocation: {}", String::from_utf8_lossy(&to[3..])), Vec::new())
                    }
                    Some(body) => ("200 OK".into(), body.clone()),
                    None => ("404 Not Found".into(), b"nothing".to_vec()),
                };
                drop(has);
                let head = format!("HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
            }
        });
        (address, pages)
    }

    #[test]
    fn an_address_is_read() {
        let (at, pages) = serve();
        let large: Vec<u8> = (0..300_000u32).map(|n| (n % 253) as u8).collect();
        pages.lock().unwrap().extend([("/a?b=1".into(), large.clone()), ("/on".into(), b"-> /a?b=1".to_vec())]);
        for page in ["/a?b=1", "/on"] {
            let mut got = Vec::new();
            let done = get(&format!("{at}{page}"), &mut |bytes| {
                got.extend_from_slice(bytes);
                true
            });
            assert_eq!(done, Ok(()));
            assert!(got == large, "{page}: {} bytes", got.len());
        }
        let asked = String::from_utf8(pages.lock().unwrap()["asked"].clone()).unwrap();
        assert!(asked.contains(&format!("User-Agent: BoltText/{}\r\n", crate::VERSION)), "{asked}");
        for told in ["Cookie", "Referer", "Accept-Language", "From:"] {
            assert!(!asked.contains(told), "{asked}");
        }
        let mut parts = 0;
        let stopped = get(&format!("{at}/a?b=1"), &mut |_| {
            parts += 1;
            false
        });
        assert_eq!((stopped, parts), (Err(Trouble::Stopped), 1));
        assert_eq!(get(&format!("{at}/none"), &mut |_| true), Err(Trouble::NotThere));
    }

    #[test]
    fn what_is_not_secure_is_not_asked() {
        for url in ["http://github.com/", "ftp://127.0.0.1/", "http://127.0.0.1.example.com:80/", "file:///etc/passwd"]
        {
            assert!(matches!(get(url, &mut |_| true), Err(Trouble::Offline(_))), "{url}");
        }
        // Nobody listens there.
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(matches!(get(&format!("http://{free}/"), &mut |_| true), Err(Trouble::Offline(_))));
    }
}
