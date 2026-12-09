use std::collections::HashMap;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Networking::WinHttp::*;

const DOMAIN: &str = "extensions.turbowarp.org";
const PREFIX: &str = "https://extensions.turbowarp.org/";
const MAX_ACTIVE: usize = 8;
const MAX_BYTES: usize = 4 * 1024 * 1024;
const BODY_DEADLINE: Duration = Duration::from_secs(25);

type Download = Result<String, String>;

#[derive(Default)]
pub struct Downloads {
    next_id: u32,
    active: HashMap<u32, Receiver<Download>>,
}

impl Downloads {
    pub fn start(&mut self, url: &str) -> Result<u32, String> {
        let path = extension_path(url).ok_or("expected a TurboWarp gallery HTTPS script URL")?;
        if self.active.len() >= MAX_ACTIVE {
            return Err("too many active extension downloads".into());
        }
        let (sender, receiver) = mpsc::channel();
        let path = path.to_owned();
        std::thread::Builder::new()
            .name("scr-extension-download".into())
            .spawn(move || {
                let result =
                    download(&path).map_err(|error| format!("https://{DOMAIN}{path}: {error}"));
                let _ = sender.send(result);
            })
            .map_err(|error| error.to_string())?;
        loop {
            self.next_id = self.next_id.wrapping_add(1);
            if self.next_id != 0 && !self.active.contains_key(&self.next_id) {
                self.active.insert(self.next_id, receiver);
                return Ok(self.next_id);
            }
        }
    }

    pub fn poll(&mut self, id: u32) -> Option<Download> {
        let Some(receiver) = self.active.get(&id) else {
            return Some(Err("unknown extension download".into()));
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("extension download worker disconnected".into()),
        };
        self.active.remove(&id);
        Some(result)
    }
}

fn extension_path(url: &str) -> Option<&str> {
    let path = url.strip_prefix(PREFIX)?;
    (path.len() <= 1024
        && path.ends_with(".js")
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        }))
    .then_some(&url[PREFIX.len() - 1..])
}

struct Handle(*mut c_void);

impl Handle {
    fn check(raw: *mut c_void, operation: &str) -> Result<Self, String> {
        if raw.is_null() {
            Err(win_error(operation))
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn win_error(operation: &str) -> String {
    format!("{operation}: {}", io::Error::last_os_error())
}

fn check(result: i32, operation: &str) -> Result<(), String> {
    if result == 0 {
        Err(win_error(operation))
    } else {
        Ok(())
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn download(path: &str) -> Download {
    let started = Instant::now();
    let agent = wide("SCR Native TurboWarp Extension Loader");
    let server = wide(DOMAIN);
    let method = wide("GET");
    let resource = wide(path);
    unsafe {
        let session = Handle::check(
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            "WinHttpOpen",
        )?;
        check(
            WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 10000),
            "WinHttpSetTimeouts",
        )?;
        let connection = Handle::check(
            WinHttpConnect(session.0, server.as_ptr(), 443, 0),
            "WinHttpConnect",
        )?;
        let request = Handle::check(
            WinHttpOpenRequest(
                connection.0,
                method.as_ptr(),
                resource.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ),
            "WinHttpOpenRequest",
        )?;
        let disabled =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        check(
            WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disabled).cast(),
                size_of::<u32>() as u32,
            ),
            "WinHttpSetOption",
        )?;
        check(
            WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0),
            "WinHttpSendRequest",
        )?;
        check(
            WinHttpReceiveResponse(request.0, null_mut()),
            "WinHttpReceiveResponse",
        )?;
        let mut status = 0u32;
        let mut status_size = size_of::<u32>() as u32;
        check(
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut status_size,
                null_mut(),
            ),
            "WinHttpQueryHeaders",
        )?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let mut source = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            if started.elapsed() > BODY_DEADLINE {
                return Err("extension download timed out".into());
            }
            let mut read = 0;
            check(
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read,
                ),
                "WinHttpReadData",
            )?;
            if read == 0 {
                break;
            }
            if source.len() + read as usize > MAX_BYTES {
                return Err("extension script exceeds 4 MiB".into());
            }
            source.extend_from_slice(&chunk[..read as usize]);
        }
        if source.is_empty() {
            return Err("empty extension script".into());
        }
        String::from_utf8(source).map_err(|_| "extension script is not UTF-8".into())
    }
}

#[cfg(test)]
mod tests {
    use super::extension_path;

    #[test]
    fn restricts_downloads_to_gallery_scripts() {
        assert_eq!(
            extension_path("https://extensions.turbowarp.org/Skyhigh173/json.js"),
            Some("/Skyhigh173/json.js")
        );
        for invalid in [
            "http://extensions.turbowarp.org/Skyhigh173/json.js",
            "https://extensions.turbowarp.org.evil.example/json.js",
            "https://extensions.turbowarp.org@evil.example/json.js",
            "https://extensions.turbowarp.org//evil.example/json.js",
            "https://extensions.turbowarp.org/Skyhigh173/../json.js",
            "https://extensions.turbowarp.org/%2e%2e/json.js",
            "https://extensions.turbowarp.org/Skyhigh173/json.html",
        ] {
            assert_eq!(extension_path(invalid), None, "{invalid}");
        }
    }
}
