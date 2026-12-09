use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{Fullscreen, Icon, Window, WindowLevel};

use crate::host::{Assets, show_error};

#[cfg(windows)]
use {
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    windows_sys::Win32::{
        Foundation::HWND,
        Graphics::{Dwm::*, Gdi::*},
        UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    winit::platform::windows::WindowExtWindows,
};

const ANCHORS: [(i64, i64); 9] = [
    (0, 0),
    (1, 0),
    (2, 0),
    (0, 1),
    (2, 1),
    (0, 2),
    (1, 2),
    (2, 2),
    (1, 1),
];
pub const CLICK_HOTKEY: usize = 0xC201;
pub const QUIT_HOTKEY: usize = 0xC202;

#[derive(Default)]
pub struct Bridge {
    origin: usize,
    min: PhysicalSize<u32>,
    max: PhysicalSize<u32>,
    transparent: bool,
    click_requested: bool,
    clickthrough: bool,
    taskbar: bool,
}

fn anchor(size: PhysicalSize<u32>, origin: usize) -> (i64, i64) {
    let (horizontal, vertical) = ANCHORS[origin];
    (
        horizontal * i64::from(size.width) / 2,
        vertical * i64::from(size.height) / 2,
    )
}

fn dimension(value: &Value) -> Option<u32> {
    let number = value.as_f64()?;
    (number >= 1.0 && number <= i32::MAX as f64).then_some(number as u32)
}

fn position(value: &Value) -> Option<i32> {
    value.as_f64().map(|number| number as i32)
}

fn point(horizontal: i64, vertical: i64) -> PhysicalPosition<i32> {
    let clamp = |value: i64| value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    PhysicalPosition::new(clamp(horizontal), clamp(vertical))
}

#[cfg(windows)]
fn hwnd(window: &Window) -> HWND {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get() as HWND,
        _ => std::ptr::null_mut(),
    }
}

fn set_rect(
    window: &Window,
    location: PhysicalPosition<i32>,
    frame: PhysicalSize<u32>,
    resize: bool,
) {
    if location == window.outer_position().unwrap_or_default()
        && (!resize || frame == window.outer_size())
    {
        return;
    }
    #[cfg(windows)]
    unsafe {
        SetWindowPos(
            hwnd(window),
            std::ptr::null_mut(),
            location.x,
            location.y,
            frame.width.min(i32::MAX as u32) as i32,
            frame.height.min(i32::MAX as u32) as i32,
            SWP_NOZORDER | SWP_NOACTIVATE | if resize { 0 } else { SWP_NOSIZE },
        );
    }
    #[cfg(not(windows))]
    {
        if resize {
            let old = window.outer_size();
            let client = window.inner_size();
            let _ = window.request_inner_size(PhysicalSize::new(
                frame
                    .width
                    .saturating_sub(old.width.saturating_sub(client.width)),
                frame
                    .height
                    .saturating_sub(old.height.saturating_sub(client.height)),
            ));
        }
        window.set_outer_position(location);
    }
}

fn work_area(window: &Window) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    #[cfg(windows)]
    unsafe {
        let monitor = MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let rect = info.rcWork;
            return (
                PhysicalPosition::new(rect.left, rect.top),
                PhysicalSize::new(
                    (rect.right - rect.left) as u32,
                    (rect.bottom - rect.top) as u32,
                ),
            );
        }
    }
    window
        .current_monitor()
        .map(|monitor| (monitor.position(), monitor.size()))
        .unwrap_or_default()
}

fn desktop(window: &Window) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    #[cfg(windows)]
    unsafe {
        let size = PhysicalSize::new(
            GetSystemMetrics(SM_CXVIRTUALSCREEN) as u32,
            GetSystemMetrics(SM_CYVIRTUALSCREEN) as u32,
        );
        if size.width > 0 && size.height > 0 {
            return (
                PhysicalPosition::new(
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                ),
                size,
            );
        }
    }
    work_area(window)
}

impl Bridge {
    pub fn state(&self, window: &Window) -> Value {
        let location = window.outer_position().unwrap_or_default();
        let frame = window.outer_size();
        let size = window.inner_size();
        let (desktop_location, desktop_size) = desktop(window);
        let (_, work_size) = work_area(window);
        let screen_size = window
            .current_monitor()
            .map(|monitor| monitor.size())
            .unwrap_or(desktop_size);
        let overlap = |start: i32, length: u32, border: i32, span: u32| {
            start <= border
                || i64::from(start) + i64::from(length) >= i64::from(border) + i64::from(span)
        };
        json!({
            "rect": 1, "x": location.x, "y": location.y, "width": size.width, "height": size.height,
            "frameWidth": frame.width, "frameHeight": frame.height, "title": window.title(),
            "fullscreen": window.fullscreen().is_some(), "maximized": window.is_maximized(),
            "minimized": window.is_minimized().unwrap_or(false), "visible": window.is_visible().unwrap_or(true),
            "focused": window.has_focus(), "resizable": window.is_resizable(), "devtools": false,
            "transparent": self.transparent, "clickthrough": self.clickthrough, "transparentTaskbar": self.taskbar,
            "maxWidth": self.max.width, "maxHeight": self.max.height,
            "desktopWidth": desktop_size.width, "desktopHeight": desktop_size.height,
            "screenWidth": screen_size.width, "screenHeight": screen_size.height,
            "workWidth": work_size.width, "workHeight": work_size.height,
            "desktopOverlap": overlap(location.x, frame.width, desktop_location.x, desktop_size.width)
                || overlap(location.y, frame.height, desktop_location.y, desktop_size.height),
        })
    }

    fn set_geometry(&mut self, window: &Window, message: &Value, action: &str) {
        let new_origin = match message["origin"].as_i64() {
            Some(index) => {
                if (0..9).contains(&index) {
                    index as usize
                } else {
                    0
                }
            }
            None => self.origin,
        };
        let old_origin = std::mem::replace(&mut self.origin, new_origin);
        if window.is_maximized()
            || window.is_minimized() == Some(true)
            || window.fullscreen().is_some()
        {
            return;
        }
        let current = window.inner_size();
        let outer = window.outer_size();
        let trim = PhysicalSize::new(
            outer.width.saturating_sub(current.width),
            outer.height.saturating_sub(current.height),
        );
        let location = window.outer_position().unwrap_or_default();
        let (width, height) = if action == "resizeBy" {
            let add = |value: u32, delta: &Value| {
                delta
                    .as_f64()
                    .and_then(|delta| dimension(&json!(f64::from(value) + delta)))
            };
            (
                add(current.width, &message["dw"]),
                add(current.height, &message["dh"]),
            )
        } else {
            let to_client = |value: &Value, trim: u32| {
                dimension(value).map(|size| {
                    if action == "resize-outer" {
                        size.saturating_sub(trim).max(1)
                    } else {
                        size
                    }
                })
            };
            (
                to_client(&message["width"], trim.width),
                to_client(&message["height"], trim.height),
            )
        };
        let resize = width.is_some() || height.is_some();
        let frame = if resize {
            let clamp = |value: u32, min: u32, max: u32| {
                value
                    .max(min.max(1))
                    .min(if max == 0 { u32::MAX } else { max.max(min) })
            };
            PhysicalSize::new(
                clamp(
                    width.unwrap_or(current.width),
                    self.min.width,
                    self.max.width,
                )
                .saturating_add(trim.width),
                clamp(
                    height.unwrap_or(current.height),
                    self.min.height,
                    self.max.height,
                )
                .saturating_add(trim.height),
            )
        } else {
            outer
        };
        let destination = if action == "resizeAndCenter" {
            if width.is_none() || height.is_none() {
                return;
            }
            let (area, size) = work_area(window);
            point(
                i64::from(area.x) + (i64::from(size.width) - i64::from(frame.width)) / 2,
                i64::from(area.y) + (i64::from(size.height) - i64::from(frame.height)) / 2,
            )
        } else {
            let (before_x, before_y) = anchor(
                outer,
                if action == "set-window-origin" {
                    old_origin
                } else {
                    new_origin
                },
            );
            let (after_x, after_y) = anchor(frame, new_origin);
            let axis = |old: i32, before: i64, after: i64, absolute: &Value, delta: &Value| {
                if action == "moveBy" {
                    i64::from(old) + i64::from(position(delta).unwrap_or(0))
                } else {
                    position(absolute)
                        .map(i64::from)
                        .unwrap_or(i64::from(old) + before)
                        - after
                }
            };
            point(
                axis(location.x, before_x, after_x, &message["x"], &message["dx"]),
                axis(location.y, before_y, after_y, &message["y"], &message["dy"]),
            )
        };
        set_rect(window, destination, frame, resize);
    }

    fn set_clickthrough(&mut self, window: &Window) {
        let enabled = self.transparent && self.click_requested;
        if enabled == self.clickthrough {
            return;
        }
        if window.set_cursor_hittest(!enabled).is_ok() {
            self.clickthrough = enabled;
            #[cfg(windows)]
            if enabled {
                unsafe {
                    SetLayeredWindowAttributes(hwnd(window), 0, 255, LWA_ALPHA);
                }
            }
        }
    }

    pub fn toggle_clickthrough(&mut self, window: &Window) {
        self.click_requested = !self.click_requested;
        self.set_clickthrough(window);
    }

    fn set_transparent(&mut self, window: &Window, enabled: bool) {
        if self.transparent == enabled {
            return;
        }
        let client = window.inner_size();
        if enabled {
            window.set_fullscreen(None);
            window.set_maximized(false);
        }
        window.set_decorations(!enabled);
        window.set_window_level(if enabled {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        });
        window.set_transparent(enabled);
        #[cfg(windows)]
        unsafe {
            let handle = hwnd(window);
            let region = if enabled {
                CreateRectRgn(-1, -1, 0, 0)
            } else {
                std::ptr::null_mut()
            };
            let blur = DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE | if enabled { DWM_BB_BLURREGION } else { 0 },
                fEnable: enabled.into(),
                hRgnBlur: region,
                fTransitionOnMaximized: 0,
            };
            DwmEnableBlurBehindWindow(handle, &blur);
            if !region.is_null() {
                DeleteObject(region);
            }
            window.set_skip_taskbar(enabled && !self.taskbar);
            if enabled {
                let toggle = RegisterHotKey(
                    handle,
                    CLICK_HOTKEY as i32,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    u32::from(b'T'),
                );
                let quit = RegisterHotKey(
                    handle,
                    QUIT_HOTKEY as i32,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    u32::from(b'Q'),
                );
                if toggle == 0 && quit == 0 {
                    self.click_requested = false;
                    eprintln!("[window] Could not register click-through recovery shortcuts");
                }
            } else {
                UnregisterHotKey(handle, CLICK_HOTKEY as i32);
                UnregisterHotKey(handle, QUIT_HOTKEY as i32);
            }
        }
        self.transparent = enabled;
        self.set_clickthrough(window);
        if client.width > 0 && client.height > 0 {
            let _ = window.request_inner_size(client);
        }
    }

    pub fn handle(&mut self, window: &Window, assets: &Assets, message: &Value) -> bool {
        let action = message["type"].as_str().unwrap_or_default();
        match action {
            "setWindowTitle" => window.set_title(message["title"].as_str().unwrap_or_default()),
            "window-rect" | "set-window-origin" | "resize" | "resize-outer" | "reposition"
            | "resizeBy" | "moveBy" | "resizeAndCenter" => {
                self.set_geometry(window, message, action)
            }
            "set-fullscreen" | "toggle-fullscreen" | "esc" => {
                let enabled = if action == "toggle-fullscreen" {
                    window.fullscreen().is_none()
                } else {
                    action != "esc" && message["fullscreen"].as_bool().unwrap_or(false)
                };
                if !enabled || !self.transparent {
                    window.set_fullscreen(enabled.then_some(Fullscreen::Borderless(None)));
                }
            }
            "maximize" if !self.transparent && window.fullscreen().is_none() => {
                window.set_maximized(true)
            }
            "minimize" => window.set_minimized(true),
            "restore" => {
                window.set_minimized(false);
                window.set_maximized(false);
            }
            "hide" => window.set_visible(false),
            "show" => {
                window.set_visible(true);
                window.focus_window();
            }
            "focus" => window.focus_window(),
            "set-resizable" => window.set_resizable(message["enabled"].as_bool().unwrap_or(true)),
            "set-min-size" | "set-max-size" => {
                let limit = PhysicalSize::new(
                    dimension(&message["width"]).unwrap_or(0),
                    dimension(&message["height"]).unwrap_or(0),
                );
                if action == "set-min-size" {
                    self.min = limit;
                } else {
                    self.max = limit;
                }
                window.set_min_inner_size(Some(self.min));
                let max_value = |max: u32, min: u32| {
                    if max == 0 {
                        i32::MAX as u32
                    } else {
                        max.max(min)
                    }
                };
                window.set_max_inner_size((self.max.width != 0 || self.max.height != 0).then(
                    || {
                        PhysicalSize::new(
                            max_value(self.max.width, self.min.width),
                            max_value(self.max.height, self.min.height),
                        )
                    },
                ));
            }
            "set-transparent-mode" => {
                self.set_transparent(window, message["enabled"].as_bool().unwrap_or(false))
            }
            "set-clickthrough" => {
                self.click_requested = message["enabled"].as_bool().unwrap_or(true);
                self.set_clickthrough(window);
            }
            "toggle-clickthrough" => self.toggle_clickthrough(window),
            "set-transparent-taskbar" => {
                self.taskbar = message["show"].as_bool().unwrap_or(true);
                #[cfg(windows)]
                window.set_skip_taskbar(self.transparent && !self.taskbar);
            }
            "set-window-icon" | "set-window-icon-data" => {
                let bytes = if action == "set-window-icon" {
                    message["path"].as_str().and_then(|path| assets.read(path))
                } else {
                    message["data"].as_str().and_then(decode_base64)
                };
                if let Some(icon) = bytes.and_then(|bytes| icon(&bytes)) {
                    window.set_window_icon(Some(icon.clone()));
                    #[cfg(windows)]
                    window.set_taskbar_icon(Some(icon));
                }
            }
            "download-base64" => {
                if let Some(bytes) = message["data"].as_str().and_then(decode_base64) {
                    save_dialog(
                        window,
                        message["filename"].as_str().unwrap_or("download.bin"),
                        &bytes,
                    );
                }
            }
            "close" => return false,
            _ => {}
        }
        true
    }
}

fn icon(bytes: &[u8]) -> Option<Icon> {
    let decoded = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = decoded.dimensions();
    Icon::from_rgba(decoded.into_raw(), width, height).ok()
}

fn decode_base64(data: &str) -> Option<Vec<u8>> {
    let payload = if data.starts_with("data:") {
        data.split_once(',')?.1
    } else {
        data
    };
    STANDARD.decode(payload).ok()
}

fn save_dialog(_window: &Window, _filename: &str, _bytes: &[u8]) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let basename = _filename
            .rsplit(['/', '\\', ':'])
            .next()
            .filter(|part| !part.is_empty())
            .unwrap_or("download.bin");
        let mut path = [0u16; 32768];
        for (slot, unit) in path[..260]
            .iter_mut()
            .zip(basename.encode_utf16().take_while(|unit| *unit != 0))
        {
            *slot = unit;
        }
        let filter: Vec<_> = "All files (*.*)\0*.*\0\0".encode_utf16().collect();
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd(_window),
            lpstrFilter: filter.as_ptr(),
            lpstrFile: path.as_mut_ptr(),
            nMaxFile: path.len() as u32,
            Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
            return;
        }
        let end = path
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(path.len());
        let path = std::ffi::OsString::from_wide(&path[..end]);
        if let Err(error) = std::fs::write(path, _bytes) {
            show_error(&format!("Unable to save the file: {error}"));
        }
    }
}
