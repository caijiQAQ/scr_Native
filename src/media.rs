use std::collections::HashMap;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{self, NonNull};

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::host::{
    TwSvgFonts, arg_f64, arg_i32, arg_str, arg_u32, array_buffer, host, set_fn, set_val, with_bytes,
};

#[repr(C)]
#[derive(Default)]
struct Text {
    advance: f32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    mask: *const u8,
    left: f32,
    right: f32,
    ascent: f32,
    descent: f32,
    font_ascent: f32,
    font_descent: f32,
}

#[repr(C)]
#[derive(Default)]
struct Video {
    time: f64,
    duration: f64,
    ready: u32,
    paused: u32,
    ended: u32,
    seeking: u32,
    error: u32,
    width: u32,
    height: u32,
    pixels: *const u8,
}

unsafe extern "C" {
    fn c2_text(
        family: *const u16,
        text: *const u16,
        length: u32,
        size: f32,
        weight: u32,
        italic: u32,
        x: f32,
        y: f32,
        align: u32,
        baseline: u32,
        max_width: f32,
        width: i32,
        height: i32,
        custom: *const std::ffi::c_void,
        stroke: f32,
        join: u32,
        miter: f32,
        scale_x: f32,
        scale_y: f32,
        tw: u32,
        output: *mut Text,
    );
    fn tw_font_create(bytes: *const u8, length: u32) -> *mut std::ffi::c_void;
    fn tw_font_close(font: NonNull<std::ffi::c_void>);
    fn c2_video_open(
        name: *const u16,
        path: *const u16,
        data: *const u8,
        length: u32,
        preload: u32,
    ) -> *mut std::ffi::c_void;
    fn c2_video_close(player: NonNull<std::ffi::c_void>);
    fn c2_video_set(player: NonNull<std::ffi::c_void>, command: u32, value: f64);
    fn c2_video_poll(player: NonNull<std::ffi::c_void>, output: *mut Video);
}

struct Player(NonNull<std::ffi::c_void>);

impl Drop for Player {
    fn drop(&mut self) {
        unsafe { c2_video_close(self.0) };
    }
}

#[derive(Default)]
struct Players {
    next_id: u32,
    items: HashMap<u32, Player>,
}

struct Font {
    native: NonNull<std::ffi::c_void>,
    svg: Vec<resvg::usvg::fontdb::ID>,
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe { tw_font_close(self.native) };
    }
}

#[derive(Default)]
struct Fonts {
    next_id: u32,
    items: HashMap<u32, Font>,
}

pub fn install_tw(scope: &mut v8::PinScope) {
    scope.set_slot(Fonts::default());
    let global = scope.get_current_context().global(scope);
    let key = v8::String::new(scope, "__n").unwrap();
    let native = global.get(scope, key.into()).unwrap().cast::<v8::Object>();
    set_fn(scope, native, "twText", tw_text);
    set_fn(scope, native, "twFontAdd", font_add);
    set_fn(scope, native, "twFontRemove", font_remove);
    install_video(scope, native);
    set_fn(scope, native, "videoOpenMemory", video_open_memory);
}

fn font_add(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut ret: v8::ReturnValue<v8::Value>,
) {
    let family = arg_str(scope, &args, 0);
    let font = with_bytes(&args, 1, |bytes| {
        if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 || family.is_empty() {
            return None;
        }
        let native = NonNull::new(unsafe { tw_font_create(bytes.as_ptr(), bytes.len() as u32) })?;
        let svg = scope
            .get_slot_mut::<TwSvgFonts>()
            .unwrap()
            .add(&family, bytes);
        Some(Font { native, svg })
    })
    .flatten();
    if let Some(font) = font {
        let fonts = scope.get_slot_mut::<Fonts>().unwrap();
        fonts.next_id = fonts.next_id.checked_add(1).unwrap();
        fonts.items.insert(fonts.next_id, font);
        ret.set_uint32(fonts.next_id);
    } else {
        ret.set_null();
    }
}

fn font_remove(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _: v8::ReturnValue<v8::Value>,
) {
    let id = arg_u32(scope, &args, 0);
    if let Some(font) = scope.get_slot_mut::<Fonts>().unwrap().items.remove(&id) {
        scope
            .get_slot_mut::<TwSvgFonts>()
            .unwrap()
            .remove(&font.svg);
    }
}

fn install_video(scope: &mut v8::PinScope, native: v8::Local<v8::Object>) {
    scope.set_slot(Players::default());
    set_fn(scope, native, "videoOpen", video_open);
    set_fn(scope, native, "videoClose", video_close);
    set_fn(scope, native, "videoSet", video_set);
    set_fn(scope, native, "videoPoll", video_poll);
}

fn tw_text(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut ret: v8::ReturnValue<v8::Value>,
) {
    canvas_text_impl(scope, args, &mut ret, true);
}

fn canvas_text_impl(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    ret: &mut v8::ReturnValue<v8::Value>,
    tw: bool,
) {
    let family: Vec<_> = arg_str(scope, &args, 0).encode_utf16().chain([0]).collect();
    let text: Vec<_> = arg_str(scope, &args, 1).encode_utf16().collect();
    let mut output = Text::default();
    let (custom, stroke, join, miter, scale_x, scale_y, offset_x, offset_y) = if tw {
        let id = arg_u32(scope, &args, 12);
        let custom = scope
            .get_slot::<Fonts>()
            .unwrap()
            .items
            .get(&id)
            .map_or(ptr::null(), |font| font.native.as_ptr().cast_const());
        (
            custom,
            arg_f64(scope, &args, 13).clamp(0.0, 4096.0) as f32,
            arg_u32(scope, &args, 14).min(2),
            arg_f64(scope, &args, 15).clamp(1.0, 100.0) as f32,
            arg_f64(scope, &args, 16) as f32,
            arg_f64(scope, &args, 17) as f32,
            arg_f64(scope, &args, 18) as f32,
            arg_f64(scope, &args, 19) as f32,
        )
    } else {
        (ptr::null(), 0.0, 0, 1.0, 1.0, 1.0, 0.0, 0.0)
    };
    unsafe {
        c2_text(
            family.as_ptr(),
            text.as_ptr(),
            text.len() as u32,
            arg_f64(scope, &args, 2) as f32,
            arg_u32(scope, &args, 3),
            arg_u32(scope, &args, 4),
            arg_f64(scope, &args, 5) as f32 + offset_x,
            arg_f64(scope, &args, 6) as f32 + offset_y,
            arg_u32(scope, &args, 7),
            arg_u32(scope, &args, 8),
            arg_f64(scope, &args, 9) as f32,
            arg_i32(scope, &args, 10),
            arg_i32(scope, &args, 11),
            custom,
            stroke,
            join,
            miter,
            scale_x,
            scale_y,
            u32::from(tw),
            &mut output,
        );
    }
    if output.mask.is_null() {
        if tw {
            let metrics = v8::Object::new(scope);
            for (name, value) in [
                ("width", output.advance),
                ("actualBoundingBoxLeft", output.left),
                ("actualBoundingBoxRight", output.right),
                ("actualBoundingBoxAscent", output.ascent),
                ("actualBoundingBoxDescent", output.descent),
                ("fontBoundingBoxAscent", output.font_ascent),
                ("fontBoundingBoxDescent", output.font_descent),
            ] {
                let value = v8::Number::new(scope, value.into());
                set_val(scope, metrics, name, value.into());
            }
            ret.set(metrics.into());
        } else {
            ret.set_double(output.advance.into());
        }
        return;
    }
    let length = output.width as usize * output.height as usize;
    let mask = unsafe { std::slice::from_raw_parts(output.mask, length) }.to_vec();
    let result = v8::Object::new(scope);
    for (name, value) in [
        ("x", output.x),
        ("y", output.y),
        ("width", output.width),
        ("height", output.height),
    ] {
        let value = v8::Integer::new(scope, value);
        set_val(scope, result, name, value.into());
    }
    let data = array_buffer(scope, mask);
    set_val(scope, result, "mask", data.into());
    ret.set(result.into());
}

fn video_open(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut ret: v8::ReturnValue<v8::Value>,
) {
    let asset = arg_str(scope, &args, 0);
    let preload = arg_u32(scope, &args, 1).clamp(2, 4);
    let host = host(scope);
    let host = host.borrow();
    let (path, data) = if let Some(path) = host.assets.file_path(&asset) {
        (
            Some(
                path.as_os_str()
                    .encode_wide()
                    .chain([0])
                    .collect::<Vec<_>>(),
            ),
            Vec::new(),
        )
    } else if let Some(data) = host.assets.read(&asset) {
        if data.is_empty() || data.len() > u32::MAX as usize {
            return;
        }
        (None, data)
    } else {
        return;
    };
    let name: Vec<_> = asset.encode_utf16().chain([0]).collect();
    let player = unsafe {
        c2_video_open(
            name.as_ptr(),
            path.as_ref().map_or(ptr::null(), |path| path.as_ptr()),
            data.as_ptr(),
            data.len() as u32,
            preload,
        )
    };
    register_player(scope, player, &mut ret);
}

fn video_open_memory(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut ret: v8::ReturnValue<v8::Value>,
) {
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    let preload = arg_u32(scope, &args, 1).clamp(2, 4);
    let name: Vec<_> = "memory.mp4".encode_utf16().chain([0]).collect();
    let open = |data: &[u8]| {
        if data.is_empty() || data.len() > MAX_BYTES {
            return ptr::null_mut();
        }
        unsafe {
            c2_video_open(
                name.as_ptr(),
                ptr::null(),
                data.as_ptr(),
                data.len() as u32,
                preload,
            )
        }
    };
    let player = if let Ok(encoded) = v8::Local::<v8::String>::try_from(args.get(0)) {
        if encoded.length() > MAX_BYTES.div_ceil(3) * 4 {
            return;
        }
        let encoded = encoded.to_rust_string_lossy(scope);
        let Ok(data) = STANDARD.decode(encoded) else {
            return;
        };
        open(&data)
    } else {
        with_bytes(&args, 0, open).unwrap_or(ptr::null_mut())
    };
    register_player(scope, player, &mut ret);
}

fn register_player(
    scope: &mut v8::PinScope,
    player: *mut std::ffi::c_void,
    ret: &mut v8::ReturnValue<v8::Value>,
) {
    if let Some(player) = NonNull::new(player) {
        let players = scope.get_slot_mut::<Players>().unwrap();
        players.next_id += 1;
        let id = players.next_id;
        players.items.insert(id, Player(player));
        ret.set_uint32(id);
    }
}

fn video_close(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _ret: v8::ReturnValue<v8::Value>,
) {
    let id = arg_u32(scope, &args, 0);
    scope.get_slot_mut::<Players>().unwrap().items.remove(&id);
}

fn video_set(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    _ret: v8::ReturnValue<v8::Value>,
) {
    let id = arg_u32(scope, &args, 0);
    let command = arg_u32(scope, &args, 1);
    let value = arg_f64(scope, &args, 2);
    if !value.is_finite() {
        return;
    }
    if let Some(player) = scope.get_slot::<Players>().unwrap().items.get(&id) {
        unsafe { c2_video_set(player.0, command, value) };
    }
}

fn video_poll(
    scope: &mut v8::PinScope,
    args: v8::FunctionCallbackArguments,
    mut ret: v8::ReturnValue<v8::Value>,
) {
    let id = arg_u32(scope, &args, 0);
    let Some(player) = scope.get_slot::<Players>().unwrap().items.get(&id) else {
        return;
    };
    let mut output = Video::default();
    unsafe { c2_video_poll(player.0, &mut output) };
    let data = if output.pixels.is_null() {
        None
    } else {
        let length = output.width as usize * output.height as usize * 4;
        Some(unsafe { std::slice::from_raw_parts(output.pixels, length) }.to_vec())
    };
    let result = v8::Object::new(scope);
    for (name, value) in [("time", output.time), ("duration", output.duration)] {
        let value = v8::Number::new(scope, value);
        set_val(scope, result, name, value.into());
    }
    for (name, value) in [
        ("ready", output.ready),
        ("error", output.error),
        ("width", output.width),
        ("height", output.height),
    ] {
        let value = v8::Integer::new_from_unsigned(scope, value);
        set_val(scope, result, name, value.into());
    }
    for (name, value) in [
        ("paused", output.paused),
        ("ended", output.ended),
        ("seeking", output.seeking),
    ] {
        let value = v8::Boolean::new(scope, value != 0);
        set_val(scope, result, name, value.into());
    }
    if let Some(data) = data {
        let buffer = array_buffer(scope, data);
        set_val(scope, result, "data", buffer.into());
    }
    ret.set(result.into());
}
