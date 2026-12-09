use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU32;

use glow::{HasContext, PixelPackData, PixelUnpackData};

use crate::host::{
    arg_bool, arg_f64, arg_i32, arg_str, arg_u32, array_buffer, host, load_image, set_fn, set_val,
    with_bytes,
};

#[derive(Clone)]
struct VAttrib {
    enabled: bool,
    size: i32,
    type_: u32,
    normalized: bool,
    stride: i32,
    buffer: u32,
    pointer: i32,
    current: [f32; 4],
}

impl Default for VAttrib {
    fn default() -> Self {
        VAttrib {
            enabled: false,
            size: 4,
            type_: glow::FLOAT,
            normalized: false,
            stride: 0,
            buffer: 0,
            pointer: 0,
            current: [0.0, 0.0, 0.0, 1.0],
        }
    }
}

#[derive(Clone, Copy)]
struct TwCanvas {
    framebuffer: glow::NativeFramebuffer,
    color: glow::NativeRenderbuffer,
    depth_stencil: glow::NativeRenderbuffer,
    size: (i32, i32),
    screen: [i32; 4],
}

thread_local! {
    static FB: Cell<u32> = const { Cell::new(0) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static DISCARD_BACKBUFFER: Cell<Option<f32>> = const { Cell::new(None) };
    static BACKBUFFER_NEEDS_CLEAR: Cell<bool> = const { Cell::new(false) };
    static CANVAS: Cell<(i32, i32, i32, i32)> = const { Cell::new((0, 0, 0, 0)) };
    static TW_CANVAS: Cell<Option<TwCanvas>> = const { Cell::new(None) };
    static VIEWPORT: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    static SCISSOR: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    static CLEAR_COLOR: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
    static COLOR_MASK: Cell<[bool; 4]> = const { Cell::new([true; 4]) };
    static SHADER_TYPES: RefCell<HashMap<u32, u32>> = RefCell::new(HashMap::new());
    static SHADER_SOURCES: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
    static ATTACHED: RefCell<HashMap<u32, Vec<u32>>> = RefCell::new(HashMap::new());
    static ARRAY_BUFFER: Cell<u32> = const { Cell::new(0) };
    static VATTRIB: RefCell<HashMap<u32, VAttrib>> = RefCell::new(HashMap::new());
}

type Args<'a> = v8::FunctionCallbackArguments<'a>;
type Rv<'a> = v8::ReturnValue<'a, v8::Value>;

pub fn init_state(gl: &glow::Context) {
    FB.set(0);
    DIRTY.set(false);
    DISCARD_BACKBUFFER.set(None);
    BACKBUFFER_NEEDS_CLEAR.set(false);
    CANVAS.set((0, 0, 0, 0));
    TW_CANVAS.set(None);
    VIEWPORT.set([0; 4]);
    SCISSOR.set([0; 4]);
    CLEAR_COLOR.set([0.0; 4]);
    COLOR_MASK.set([true; 4]);
    SHADER_TYPES.with(|state| state.borrow_mut().clear());
    SHADER_SOURCES.with(|state| state.borrow_mut().clear());
    ATTACHED.with(|state| state.borrow_mut().clear());
    ARRAY_BUFFER.set(0);
    VATTRIB.with(|state| state.borrow_mut().clear());
    unsafe {
        gl.enable(0x8861);
        gl.enable(0x8642);
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
    }
}

fn nz(id: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(id)
}
fn buf(id: u32) -> Option<glow::NativeBuffer> {
    nz(id).map(glow::NativeBuffer)
}
fn tex(id: u32) -> Option<glow::NativeTexture> {
    nz(id).map(glow::NativeTexture)
}
fn fbo(id: u32) -> Option<glow::NativeFramebuffer> {
    nz(id).map(glow::NativeFramebuffer)
}
fn rbo(id: u32) -> Option<glow::NativeRenderbuffer> {
    nz(id).map(glow::NativeRenderbuffer)
}
fn prog(id: u32) -> Option<glow::NativeProgram> {
    nz(id).map(glow::NativeProgram)
}
fn shader(id: u32) -> Option<glow::NativeShader> {
    nz(id).map(glow::NativeShader)
}
fn loc(id: i32) -> Option<glow::NativeUniformLocation> {
    if id < 0 {
        None
    } else {
        Some(glow::NativeUniformLocation(id as u32))
    }
}

pub fn place_canvas(s: &mut v8::PinScope, w: i32, h: i32, x: i32, y: i32) {
    CANVAS.with(|c| c.set((w, h, x, y)));
    apply_rects(s);
}

impl TwCanvas {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let framebuffer = gl.create_framebuffer()?;
            let mut buffers = Vec::with_capacity(2);
            for _ in 0..2 {
                match gl.create_renderbuffer() {
                    Ok(buffer) => buffers.push(buffer),
                    Err(error) => {
                        for buffer in buffers {
                            gl.delete_renderbuffer(buffer);
                        }
                        gl.delete_framebuffer(framebuffer);
                        return Err(error);
                    }
                }
            }
            Ok(Self {
                framebuffer,
                color: buffers[0],
                depth_stencil: buffers[1],
                size: (0, 0),
                screen: [0; 4],
            })
        }
    }

    fn resize(&mut self, gl: &glow::Context, size: (i32, i32)) -> bool {
        let (width, height) = size;
        let complete = unsafe {
            let previous = rbo(gl.get_parameter_i32(glow::RENDERBUFFER_BINDING) as u32);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.color));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, width.max(1), height.max(1));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(self.color),
            );
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.depth_stencil));
            gl.renderbuffer_storage(
                glow::RENDERBUFFER,
                glow::DEPTH24_STENCIL8,
                width.max(1),
                height.max(1),
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_STENCIL_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(self.depth_stencil),
            );
            gl.bind_renderbuffer(glow::RENDERBUFFER, previous);
            gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE
        };
        self.size = size;
        complete
    }
}

fn framebuffer_for(id: u32) -> Option<glow::NativeFramebuffer> {
    if id == 0 {
        TW_CANVAS.with(|slot| slot.get().map(|canvas| canvas.framebuffer))
    } else {
        fbo(id)
    }
}

pub fn place_tw_canvas(scope: &mut v8::PinScope, size: (i32, i32), screen: [i32; 4]) {
    CANVAS.with(|slot| slot.set((size.0, size.1, screen[0], screen[1])));
    {
        let host_ref = host(scope);
        let state = host_ref.borrow();
        let gl = &state.gl;
        TW_CANVAS.with(|slot| {
            let mut canvas = match slot.get().map(Ok).unwrap_or_else(|| TwCanvas::new(gl)) {
                Ok(canvas) => canvas,
                Err(error) => {
                    eprintln!("[gl] TurboWarp drawing buffer: {error}");
                    return;
                }
            };
            if canvas.size != size && !canvas.resize(gl, size) {
                eprintln!("[gl] Incomplete TurboWarp drawing buffer: {size:?}");
                unsafe {
                    gl.delete_framebuffer(canvas.framebuffer);
                    gl.delete_renderbuffer(canvas.color);
                    gl.delete_renderbuffer(canvas.depth_stencil);
                }
                slot.set(None);
            } else {
                canvas.screen = screen;
                slot.set(Some(canvas));
            }
            unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer_for(FB.get())) };
        });
    }
    apply_rects(scope);
    if TW_CANVAS.with(|slot| slot.get().is_some()) {
        DIRTY.set(true);
    }
}

fn to_window(s: &mut v8::PinScope, x: i32, y: i32) -> (i32, i32) {
    if FB.get() != 0 || TW_CANVAS.with(|slot| slot.get().is_some()) {
        return (x, y);
    }
    let (_, ch, ox, oy) = CANVAS.with(|c| c.get());
    let wh = host(s).borrow().win_size.1 as i32;
    (x + ox, y + wh - oy - ch)
}

fn apply_rects(s: &mut v8::PinScope) {
    let v = VIEWPORT.with(|c| c.get());
    let sc = SCISSOR.with(|c| c.get());
    let (vx, vy) = to_window(s, v[0], v[1]);
    let (sx, sy) = to_window(s, sc[0], sc[1]);
    let h = host(s);
    let hb = h.borrow();
    unsafe {
        hb.gl.viewport(vx, vy, v[2], v[3]);
        hb.gl.scissor(sx, sy, sc[2], sc[3]);
    }
}

fn present_tw_canvas(scope: &mut v8::PinScope, canvas: TwCanvas) {
    let host_ref = host(scope);
    let state = host_ref.borrow();
    let gl = &state.gl;
    let [x, top, width, height] = canvas.screen;
    let bottom = state.win_size.1 as i32 - top - height;
    let (src_width, src_height) = canvas.size;
    unsafe {
        let scissor_on = gl.is_enabled(glow::SCISSOR_TEST);
        if scissor_on {
            gl.disable(glow::SCISSOR_TEST);
        }
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
        let [red, green, blue, alpha] = CLEAR_COLOR.get();
        let [mask_red, mask_green, mask_blue, mask_alpha] = COLOR_MASK.get();
        gl.color_mask(true, true, true, true);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        if src_width > 0 && src_height > 0 && width > 0 && height > 0 {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(canvas.framebuffer));
            gl.blit_framebuffer(
                0,
                0,
                src_width,
                src_height,
                x,
                bottom,
                x + width,
                bottom + height,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
        }
        gl.clear_color(red, green, blue, alpha);
        gl.color_mask(mask_red, mask_green, mask_blue, mask_alpha);
        if scissor_on {
            gl.enable(glow::SCISSOR_TEST);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer_for(FB.get()));
    }
}

pub fn draw_loading(
    gl: &glow::Context,
    size: (u32, u32),
    scale: f64,
    progress: Option<f64>,
    elapsed: f64,
) {
    if size.0 == 0 || size.1 == 0 {
        return;
    }
    let (width, height) = (size.0 as i32, size.1 as i32);
    let bar_width =
        ((width as f64 * 0.40).round() as i32).clamp(1, ((300.0 * scale).round() as i32).max(1));
    let bar_height = ((4.0 * scale).round() as i32).clamp(1, height.max(1));
    let left = (width - bar_width) / 2;
    let bottom = (height - bar_height) / 2;
    let (offset, fill) = match progress {
        Some(value) => (0, (value * bar_width as f64).round() as i32),
        None => {
            let segment = (bar_width / 4).max(1);
            let phase = (elapsed / 1.6).fract();
            let travel = 1.0 - (2.0 * phase - 1.0).abs();
            (
                ((bar_width - segment) as f64 * travel).round() as i32,
                segment,
            )
        }
    };
    let [red, green, blue, alpha] = CLEAR_COLOR.get();
    let [mask_red, mask_green, mask_blue, mask_alpha] = COLOR_MASK.get();
    unsafe {
        let was_scissored = gl.is_enabled(glow::SCISSOR_TEST);
        let mut scissor = [0; 4];
        gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.color_mask(true, true, true, true);
        gl.disable(glow::SCISSOR_TEST);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(left, bottom, bar_width, bar_height);
        gl.clear_color(0.20, 0.20, 0.20, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.scissor(left + offset, bottom, fill, bar_height);
        gl.clear_color(0.90, 0.90, 0.90, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
        if !was_scissored {
            gl.disable(glow::SCISSOR_TEST);
        }
        gl.clear_color(red, green, blue, alpha);
        gl.color_mask(mask_red, mask_green, mask_blue, mask_alpha);
        gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer_for(FB.get()));
    }
}

fn clear_margins(s: &mut v8::PinScope) {
    let (cw, ch, ox, oy) = CANVAS.with(|c| c.get());
    let h = host(s);
    let hb = h.borrow();
    let (ww, wh) = (hb.win_size.0 as i32, hb.win_size.1 as i32);
    let by = wh - oy - ch;
    let rects = [
        (0, 0, ox, wh),
        (ox + cw, 0, ww - ox - cw, wh),
        (ox, 0, cw, by),
        (ox, wh - oy, cw, oy),
    ];
    if rects.iter().all(|r| r.2 <= 0 || r.3 <= 0) {
        return;
    }
    let gl = &hb.gl;
    let fb = FB.with(|f| f.get());
    let cc = CLEAR_COLOR.with(|c| c.get());
    let cm = COLOR_MASK.with(|c| c.get());
    let sc = SCISSOR.with(|c| c.get());
    unsafe {
        let scissor_on = gl.is_enabled(glow::SCISSOR_TEST);
        if fb != 0 {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        gl.enable(glow::SCISSOR_TEST);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.color_mask(true, true, true, true);
        for (x, y, w, rh) in rects {
            if w > 0 && rh > 0 {
                gl.scissor(x, y, w, rh);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
        }
        gl.clear_color(cc[0], cc[1], cc[2], cc[3]);
        gl.color_mask(cm[0], cm[1], cm[2], cm[3]);
        if !scissor_on {
            gl.disable(glow::SCISSOR_TEST);
        }
        if fb != 0 {
            gl.bind_framebuffer(glow::FRAMEBUFFER, fbo(fb));
            gl.scissor(sc[0], sc[1], sc[2], sc[3]);
        } else {
            gl.scissor(sc[0] + ox, sc[1] + by, sc[2], sc[3]);
        }
    }
}

pub fn after_swap() {
    BACKBUFFER_NEEDS_CLEAR.set(DISCARD_BACKBUFFER.get().is_some());
}

fn init_backbuffer(s: &mut v8::PinScope) {
    if FB.get() != 0 || !BACKBUFFER_NEEDS_CLEAR.replace(false) {
        return;
    }
    let Some(alpha) = DISCARD_BACKBUFFER.get() else {
        return;
    };
    let owner = host(s);
    let state = owner.borrow();
    let gl = &state.gl;
    let color = CLEAR_COLOR.get();
    let mask = COLOR_MASK.get();
    unsafe {
        let scissor = gl.is_enabled(glow::SCISSOR_TEST);
        if scissor {
            gl.disable(glow::SCISSOR_TEST);
        }
        gl.color_mask(true, true, true, true);
        gl.clear_color(0.0, 0.0, 0.0, alpha);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.clear_color(color[0], color[1], color[2], color[3]);
        gl.color_mask(mask[0], mask[1], mask[2], mask[3]);
        if scissor {
            gl.enable(glow::SCISSOR_TEST);
        }
    }
}

fn mark_draw(s: &mut v8::PinScope) {
    if FB.with(|f| f.get()) == 0 {
        init_backbuffer(s);
        DIRTY.with(|d| d.set(true));
    }
}

fn floats(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn ints(b: &[u8]) -> Vec<i32> {
    b.chunks_exact(4)
        .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn f32_array<'s>(s: &mut v8::PinScope<'s, '_>, v: Vec<f32>) -> v8::Local<'s, v8::Value> {
    let len = v.len();
    let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    let ab = array_buffer(s, bytes);
    match v8::Float32Array::new(s, ab, 0, len) {
        Some(a) => a.into(),
        None => v8::null(s).into(),
    }
}

fn i32_array<'s>(s: &mut v8::PinScope<'s, '_>, v: Vec<i32>) -> v8::Local<'s, v8::Value> {
    let len = v.len();
    let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    let ab = array_buffer(s, bytes);
    match v8::Int32Array::new(s, ab, 0, len) {
        Some(a) => a.into(),
        None => v8::null(s).into(),
    }
}

fn translate_shader(src: &str) -> String {
    let mut out = String::from("#version 120\n#define lowp\n#define mediump\n#define highp\n");
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with("precision ") || t.starts_with("#version") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn prepare(px: &mut [u8], w: usize, h: usize, premul: bool, flip: bool) {
    if premul {
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a != 255 {
                p[0] = ((p[0] as u32 * a + 127) / 255) as u8;
                p[1] = ((p[1] as u32 * a + 127) / 255) as u8;
                p[2] = ((p[2] as u32 * a + 127) / 255) as u8;
            }
        }
    }
    if flip && h > 1 {
        let row = w * 4;
        for y in 0..h / 2 {
            let (top, bot) = px.split_at_mut((h - 1 - y) * row);
            top[y * row..y * row + row].swap_with_slice(&mut bot[..row]);
        }
    }
}

macro_rules! gl {
    ($s:expr) => {
        &host($s).borrow().gl
    };
}

pub fn install(scope: &mut v8::PinScope, o: v8::Local<v8::Object>) {
    set_fn(
        scope,
        o,
        "configureDrawingBuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let preserve = arg_bool(s, &a, 0);
            let alpha = arg_bool(s, &a, 1);
            DISCARD_BACKBUFFER.set((!preserve).then_some(if alpha { 0.0 } else { 1.0 }));
            after_swap();
        },
    );
    // Objects
    set_fn(
        scope,
        o,
        "createBuffer",
        |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
            let id = unsafe { gl!(s).create_buffer() }
                .map(|b| b.0.get())
                .unwrap_or(0);
            rv.set_uint32(id);
        },
    );
    set_fn(
        scope,
        o,
        "createTexture",
        |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
            let id = unsafe { gl!(s).create_texture() }
                .map(|b| b.0.get())
                .unwrap_or(0);
            rv.set_uint32(id);
        },
    );
    set_fn(
        scope,
        o,
        "createFramebuffer",
        |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
            let id = unsafe { gl!(s).create_framebuffer() }
                .map(|b| b.0.get())
                .unwrap_or(0);
            rv.set_uint32(id);
        },
    );
    set_fn(
        scope,
        o,
        "createRenderbuffer",
        |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
            let id = unsafe { gl!(s).create_renderbuffer() }
                .map(|b| b.0.get())
                .unwrap_or(0);
            rv.set_uint32(id);
        },
    );
    set_fn(
        scope,
        o,
        "createProgram",
        |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
            let id = unsafe { gl!(s).create_program() }
                .map(|b| b.0.get())
                .unwrap_or(0);
            rv.set_uint32(id);
        },
    );
    set_fn(
        scope,
        o,
        "createShader",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let t = arg_u32(s, &a, 0);
            let id = unsafe { gl!(s).create_shader(t) }
                .map(|b| b.0.get())
                .unwrap_or(0);
            SHADER_TYPES.with(|m| m.borrow_mut().insert(id, t));
            rv.set_uint32(id);
        },
    );
    set_fn(
        scope,
        o,
        "deleteBuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            if let Some(x) = buf(arg_u32(s, &a, 0)) {
                unsafe { gl!(s).delete_buffer(x) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "deleteTexture",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            if let Some(x) = tex(arg_u32(s, &a, 0)) {
                unsafe { gl!(s).delete_texture(x) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "deleteFramebuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let id = arg_u32(s, &a, 0);
            if let Some(framebuffer) = fbo(id) {
                unsafe { gl!(s).delete_framebuffer(framebuffer) }
                if FB.get() == id && TW_CANVAS.with(|slot| slot.get().is_some()) {
                    FB.set(0);
                    unsafe { gl!(s).bind_framebuffer(glow::FRAMEBUFFER, framebuffer_for(0)) };
                    apply_rects(s);
                }
            }
        },
    );
    set_fn(
        scope,
        o,
        "deleteRenderbuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            if let Some(x) = rbo(arg_u32(s, &a, 0)) {
                unsafe { gl!(s).delete_renderbuffer(x) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "deleteProgram",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            if let Some(x) = prog(arg_u32(s, &a, 0)) {
                unsafe { gl!(s).delete_program(x) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "deleteShader",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let id = arg_u32(s, &a, 0);
            SHADER_TYPES.with(|m| m.borrow_mut().remove(&id));
            SHADER_SOURCES.with(|m| m.borrow_mut().remove(&id));
            ATTACHED.with(|m| {
                for v in m.borrow_mut().values_mut() {
                    v.retain(|&x| x != id);
                }
            });
            if let Some(x) = shader(id) {
                unsafe { gl!(s).delete_shader(x) }
            }
        },
    );

    // Binding
    set_fn(
        scope,
        o,
        "bindBuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, id) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            if t == glow::ARRAY_BUFFER {
                ARRAY_BUFFER.with(|c| c.set(id));
            }
            unsafe { gl!(s).bind_buffer(t, buf(id)) }
        },
    );
    set_fn(
        scope,
        o,
        "bindTexture",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, id) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            unsafe { gl!(s).bind_texture(t, tex(id)) }
        },
    );
    set_fn(
        scope,
        o,
        "bindFramebuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, id) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            let changed = FB.with(|f| f.replace(id)) != id;
            unsafe { gl!(s).bind_framebuffer(t, framebuffer_for(id)) }
            if changed {
                apply_rects(s);
            }
        },
    );
    set_fn(
        scope,
        o,
        "bindRenderbuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, id) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            unsafe { gl!(s).bind_renderbuffer(t, rbo(id)) }
        },
    );
    set_fn(
        scope,
        o,
        "activeTexture",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let u = arg_u32(s, &a, 0);
            unsafe { gl!(s).active_texture(u) }
        },
    );

    // Buffers
    set_fn(
        scope,
        o,
        "bufferData",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, usage) = (arg_u32(s, &a, 0), arg_u32(s, &a, 2));
            let h = host(s);
            let hb = h.borrow();
            with_bytes(&a, 1, |b| unsafe {
                hb.gl.buffer_data_u8_slice(t, b, usage)
            });
        },
    );
    set_fn(
        scope,
        o,
        "bufferDataSize",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, n, usage) = (arg_u32(s, &a, 0), arg_i32(s, &a, 1), arg_u32(s, &a, 2));
            unsafe { gl!(s).buffer_data_size(t, n, usage) }
        },
    );
    set_fn(
        scope,
        o,
        "bufferSubData",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, off) = (arg_u32(s, &a, 0), arg_i32(s, &a, 1));
            let h = host(s);
            let hb = h.borrow();
            with_bytes(&a, 2, |b| unsafe {
                hb.gl.buffer_sub_data_u8_slice(t, off, b)
            });
        },
    );

    // Textures
    set_fn(
        scope,
        o,
        "texParameteri",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, p, v) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1), arg_i32(s, &a, 2));
            unsafe { gl!(s).tex_parameter_i32(t, p, v) }
        },
    );
    set_fn(
        scope,
        o,
        "generateMipmap",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let t = arg_u32(s, &a, 0);
            unsafe { gl!(s).generate_mipmap(t) }
        },
    );
    set_fn(
        scope,
        o,
        "texImage2D",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let target = arg_u32(s, &a, 0);
            let level = arg_i32(s, &a, 1);
            let ifmt = arg_i32(s, &a, 2);
            let w = arg_i32(s, &a, 3);
            let h = arg_i32(s, &a, 4);
            let fmt = arg_u32(s, &a, 5);
            let ty = arg_u32(s, &a, 6);
            let premul = arg_bool(s, &a, 8);
            let flip = arg_bool(s, &a, 9);
            let mut data = with_bytes(&a, 7, |b| b.to_vec());
            if let Some(d) = data.as_mut() {
                if fmt == glow::RGBA && ty == glow::UNSIGNED_BYTE && d.len() >= (w * h * 4) as usize
                {
                    prepare(d, w as usize, h as usize, premul, flip);
                }
            }
            unsafe {
                gl!(s).tex_image_2d(
                    target,
                    level,
                    ifmt,
                    w,
                    h,
                    0,
                    fmt,
                    ty,
                    PixelUnpackData::Slice(data.as_deref()),
                )
            }
        },
    );
    set_fn(
        scope,
        o,
        "texImage2DFile",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let target = arg_u32(s, &a, 0);
            let level = arg_i32(s, &a, 1);
            let ifmt = arg_i32(s, &a, 2);
            let rel = arg_str(s, &a, 3);
            let premul = arg_bool(s, &a, 4);
            let flip = arg_bool(s, &a, 5);
            let h = host(s);
            let bytes = h.borrow().assets.read(&rel);
            let Some((w, hh, mut px)) = bytes.and_then(|d| load_image(&d)) else {
                return;
            };
            let hb = h.borrow();
            prepare(&mut px, w as usize, hh as usize, premul, flip);
            unsafe {
                hb.gl.tex_image_2d(
                    target,
                    level,
                    ifmt,
                    w as i32,
                    hh as i32,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    PixelUnpackData::Slice(Some(&px)),
                )
            }
        },
    );
    set_fn(
        scope,
        o,
        "texSubImage2D",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let target = arg_u32(s, &a, 0);
            let level = arg_i32(s, &a, 1);
            let x = arg_i32(s, &a, 2);
            let y = arg_i32(s, &a, 3);
            let w = arg_i32(s, &a, 4);
            let h = arg_i32(s, &a, 5);
            let fmt = arg_u32(s, &a, 6);
            let ty = arg_u32(s, &a, 7);
            let premul = arg_bool(s, &a, 9);
            let flip = arg_bool(s, &a, 10);
            let Some(mut d) = with_bytes(&a, 8, |b| b.to_vec()) else {
                return;
            };
            if fmt == glow::RGBA && ty == glow::UNSIGNED_BYTE && d.len() >= (w * h * 4) as usize {
                prepare(&mut d, w as usize, h as usize, premul, flip);
            }
            unsafe {
                gl!(s).tex_sub_image_2d(
                    target,
                    level,
                    x,
                    y,
                    w,
                    h,
                    fmt,
                    ty,
                    PixelUnpackData::Slice(Some(&d)),
                )
            }
        },
    );
    set_fn(
        scope,
        o,
        "copyTexImage2D",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            init_backbuffer(s);
            let v: Vec<i32> = (0..8).map(|i| arg_i32(s, &a, i)).collect();
            let (x, y) = to_window(s, v[3], v[4]);
            unsafe {
                gl!(s).copy_tex_image_2d(v[0] as u32, v[1], v[2] as u32, x, y, v[5], v[6], v[7])
            }
        },
    );
    set_fn(
        scope,
        o,
        "copyTexSubImage2D",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            init_backbuffer(s);
            let v: Vec<i32> = (0..8).map(|i| arg_i32(s, &a, i)).collect();
            let (x, y) = to_window(s, v[4], v[5]);
            unsafe { gl!(s).copy_tex_sub_image_2d(v[0] as u32, v[1], v[2], v[3], x, y, v[6], v[7]) }
        },
    );

    // Framebuffers
    set_fn(
        scope,
        o,
        "framebufferTexture2D",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, att, tt, id, l) = (
                arg_u32(s, &a, 0),
                arg_u32(s, &a, 1),
                arg_u32(s, &a, 2),
                arg_u32(s, &a, 3),
                arg_i32(s, &a, 4),
            );
            unsafe { gl!(s).framebuffer_texture_2d(t, att, tt, tex(id), l) }
        },
    );
    set_fn(
        scope,
        o,
        "framebufferRenderbuffer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, att, rt, id) = (
                arg_u32(s, &a, 0),
                arg_u32(s, &a, 1),
                arg_u32(s, &a, 2),
                arg_u32(s, &a, 3),
            );
            unsafe { gl!(s).framebuffer_renderbuffer(t, att, rt, rbo(id)) }
        },
    );
    set_fn(
        scope,
        o,
        "renderbufferStorage",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, mut f, w, h) = (
                arg_u32(s, &a, 0),
                arg_u32(s, &a, 1),
                arg_i32(s, &a, 2),
                arg_i32(s, &a, 3),
            );
            if f == glow::DEPTH_STENCIL {
                f = glow::DEPTH24_STENCIL8;
            }
            unsafe { gl!(s).renderbuffer_storage(t, f, w, h) }
        },
    );
    set_fn(
        scope,
        o,
        "checkFramebufferStatus",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let t = arg_u32(s, &a, 0);
            rv.set_uint32(unsafe { gl!(s).check_framebuffer_status(t) });
        },
    );

    // Shaders
    set_fn(
        scope,
        o,
        "shaderSource",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let id = arg_u32(s, &a, 0);
            let original = arg_str(s, &a, 1);
            SHADER_SOURCES.with(|m| m.borrow_mut().insert(id, original.clone()));
            let src = translate_shader(&original);
            if let Some(sh) = shader(id) {
                unsafe { gl!(s).shader_source(sh, &src) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "compileShader",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            if let Some(sh) = shader(arg_u32(s, &a, 0)) {
                unsafe { gl!(s).compile_shader(sh) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "getShaderParameter",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (id, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            let Some(sh) = shader(id) else {
                return rv.set_int32(0);
            };
            let g = host(s);
            let gb = g.borrow();
            let v = unsafe {
                match p {
                    glow::COMPILE_STATUS => gb.gl.get_shader_compile_status(sh) as i32,
                    glow::SHADER_TYPE => {
                        SHADER_TYPES.with(|m| m.borrow().get(&id).copied().unwrap_or(0)) as i32
                    }
                    _ => 0,
                }
            };
            rv.set_int32(v);
        },
    );
    set_fn(
        scope,
        o,
        "getShaderInfoLog",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let log = shader(arg_u32(s, &a, 0))
                .map(|sh| unsafe { gl!(s).get_shader_info_log(sh) })
                .unwrap_or_default();
            let st = v8::String::new(s, &log).unwrap();
            rv.set(st.into());
        },
    );
    set_fn(
        scope,
        o,
        "attachShader",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (pid, sid) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            if let (Some(p), Some(sh)) = (prog(pid), shader(sid)) {
                ATTACHED.with(|m| {
                    let mut b = m.borrow_mut();
                    let v = b.entry(pid).or_default();
                    if !v.contains(&sid) {
                        v.push(sid);
                    }
                });
                unsafe { gl!(s).attach_shader(p, sh) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "detachShader",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (pid, sid) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            if let (Some(p), Some(sh)) = (prog(pid), shader(sid)) {
                ATTACHED.with(|m| {
                    if let Some(v) = m.borrow_mut().get_mut(&pid) {
                        v.retain(|&x| x != sid);
                    }
                });
                unsafe { gl!(s).detach_shader(p, sh) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "linkProgram",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            if let Some(p) = prog(arg_u32(s, &a, 0)) {
                unsafe { gl!(s).link_program(p) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "getProgramParameter",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (id, q) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            let Some(p) = prog(id) else {
                return rv.set_int32(0);
            };
            let g = host(s);
            let gb = g.borrow();
            let v = unsafe {
                match q {
                    glow::LINK_STATUS => gb.gl.get_program_link_status(p) as i32,
                    glow::ACTIVE_UNIFORMS => gb.gl.get_active_uniforms(p) as i32,
                    glow::ACTIVE_ATTRIBUTES => gb.gl.get_active_attributes(p) as i32,
                    glow::DELETE_STATUS => 0,
                    glow::VALIDATE_STATUS => 1,
                    _ => gb.gl.get_program_parameter_i32(p, q),
                }
            };
            rv.set_int32(v);
        },
    );
    set_fn(
        scope,
        o,
        "getProgramInfoLog",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let log = prog(arg_u32(s, &a, 0))
                .map(|p| unsafe { gl!(s).get_program_info_log(p) })
                .unwrap_or_default();
            let st = v8::String::new(s, &log).unwrap();
            rv.set(st.into());
        },
    );
    set_fn(
        scope,
        o,
        "useProgram",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let p = prog(arg_u32(s, &a, 0));
            unsafe { gl!(s).use_program(p) }
        },
    );
    set_fn(
        scope,
        o,
        "getAttribLocation",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (id, name) = (arg_u32(s, &a, 0), arg_str(s, &a, 1));
            let v = prog(id)
                .and_then(|p| unsafe { gl!(s).get_attrib_location(p, &name) })
                .map(|x| x as i32)
                .unwrap_or(-1);
            rv.set_int32(v);
        },
    );
    set_fn(
        scope,
        o,
        "bindAttribLocation",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (id, i, name) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1), arg_str(s, &a, 2));
            if let Some(p) = prog(id) {
                unsafe { gl!(s).bind_attrib_location(p, i, &name) }
            }
        },
    );
    set_fn(
        scope,
        o,
        "getUniformLocation",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (id, name) = (arg_u32(s, &a, 0), arg_str(s, &a, 1));
            let v = prog(id)
                .and_then(|p| unsafe { gl!(s).get_uniform_location(p, &name) })
                .map(|l| l.0 as i32)
                .unwrap_or(-1);
            rv.set_int32(v);
        },
    );

    // Uniforms
    set_fn(
        scope,
        o,
        "uniform1f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (l, x) = (arg_i32(s, &a, 0), arg_f64(s, &a, 1) as f32);
            unsafe { gl!(s).uniform_1_f32(loc(l).as_ref(), x) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform2f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (l, x, y) = (
                arg_i32(s, &a, 0),
                arg_f64(s, &a, 1) as f32,
                arg_f64(s, &a, 2) as f32,
            );
            unsafe { gl!(s).uniform_2_f32(loc(l).as_ref(), x, y) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform3f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v: Vec<f32> = (1..4).map(|i| arg_f64(s, &a, i) as f32).collect();
            unsafe { gl!(s).uniform_3_f32(loc(l).as_ref(), v[0], v[1], v[2]) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform4f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v: Vec<f32> = (1..5).map(|i| arg_f64(s, &a, i) as f32).collect();
            unsafe { gl!(s).uniform_4_f32(loc(l).as_ref(), v[0], v[1], v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform1i",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (l, x) = (arg_i32(s, &a, 0), arg_i32(s, &a, 1));
            unsafe { gl!(s).uniform_1_i32(loc(l).as_ref(), x) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform1fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v = with_bytes(&a, 1, floats).unwrap_or_default();
            unsafe { gl!(s).uniform_1_f32_slice(loc(l).as_ref(), &v) }
        },
    );
    set_fn(
        scope,
        o,
        "uniformMatrix4fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (l, tr) = (arg_i32(s, &a, 0), arg_bool(s, &a, 1));
            let v = with_bytes(&a, 2, floats).unwrap_or_default();
            unsafe { gl!(s).uniform_matrix_4_f32_slice(loc(l).as_ref(), tr, &v) }
        },
    );

    // Attributes and drawing
    set_fn(
        scope,
        o,
        "vertexAttribPointer",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (i, sz, t, norm, stride, off) = (
                arg_u32(s, &a, 0),
                arg_i32(s, &a, 1),
                arg_u32(s, &a, 2),
                arg_bool(s, &a, 3),
                arg_i32(s, &a, 4),
                arg_i32(s, &a, 5),
            );
            let bound = ARRAY_BUFFER.with(|c| c.get());
            VATTRIB.with(|m| {
                let mut b = m.borrow_mut();
                let e = b.entry(i).or_default();
                e.size = sz;
                e.type_ = t;
                e.normalized = norm;
                e.stride = stride;
                e.buffer = bound;
                e.pointer = off;
            });
            unsafe { gl!(s).vertex_attrib_pointer_f32(i, sz, t, norm, stride, off) }
        },
    );
    set_fn(
        scope,
        o,
        "enableVertexAttribArray",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            VATTRIB.with(|m| m.borrow_mut().entry(i).or_default().enabled = true);
            unsafe { gl!(s).enable_vertex_attrib_array(i) }
        },
    );
    set_fn(
        scope,
        o,
        "disableVertexAttribArray",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            VATTRIB.with(|m| m.borrow_mut().entry(i).or_default().enabled = false);
            unsafe { gl!(s).disable_vertex_attrib_array(i) }
        },
    );
    set_fn(
        scope,
        o,
        "drawElements",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (m, c, t, off) = (
                arg_u32(s, &a, 0),
                arg_i32(s, &a, 1),
                arg_u32(s, &a, 2),
                arg_i32(s, &a, 3),
            );
            mark_draw(s);
            unsafe { gl!(s).draw_elements(m, c, t, off) }
        },
    );
    set_fn(
        scope,
        o,
        "drawArrays",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (m, f, c) = (arg_u32(s, &a, 0), arg_i32(s, &a, 1), arg_i32(s, &a, 2));
            mark_draw(s);
            unsafe { gl!(s).draw_arrays(m, f, c) }
        },
    );
    set_fn(
        scope,
        o,
        "clear",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let m = arg_u32(s, &a, 0);
            mark_draw(s);
            unsafe { gl!(s).clear(m) }
        },
    );

    // State
    set_fn(
        scope,
        o,
        "viewport",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v: Vec<i32> = (0..4).map(|i| arg_i32(s, &a, i)).collect();
            VIEWPORT.with(|c| c.set([v[0], v[1], v[2], v[3]]));
            let (x, y) = to_window(s, v[0], v[1]);
            unsafe { gl!(s).viewport(x, y, v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "scissor",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v: Vec<i32> = (0..4).map(|i| arg_i32(s, &a, i)).collect();
            SCISSOR.with(|c| c.set([v[0], v[1], v[2], v[3]]));
            let (x, y) = to_window(s, v[0], v[1]);
            unsafe { gl!(s).scissor(x, y, v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "enable",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let c = arg_u32(s, &a, 0);
            unsafe { gl!(s).enable(c) }
        },
    );
    set_fn(
        scope,
        o,
        "disable",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let c = arg_u32(s, &a, 0);
            unsafe { gl!(s).disable(c) }
        },
    );
    set_fn(
        scope,
        o,
        "isEnabled",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let c = arg_u32(s, &a, 0);
            rv.set_bool(unsafe { gl!(s).is_enabled(c) });
        },
    );
    set_fn(
        scope,
        o,
        "blendFunc",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (x, y) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            unsafe { gl!(s).blend_func(x, y) }
        },
    );
    set_fn(
        scope,
        o,
        "blendFuncSeparate",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v: Vec<u32> = (0..4).map(|i| arg_u32(s, &a, i)).collect();
            unsafe { gl!(s).blend_func_separate(v[0], v[1], v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "blendEquation",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let m = arg_u32(s, &a, 0);
            unsafe { gl!(s).blend_equation(m) }
        },
    );
    set_fn(
        scope,
        o,
        "blendColor",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v: Vec<f32> = (0..4).map(|i| arg_f64(s, &a, i) as f32).collect();
            unsafe { gl!(s).blend_color(v[0], v[1], v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "clearColor",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v: Vec<f32> = (0..4).map(|i| arg_f64(s, &a, i) as f32).collect();
            CLEAR_COLOR.with(|c| c.set([v[0], v[1], v[2], v[3]]));
            unsafe { gl!(s).clear_color(v[0], v[1], v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "colorMask",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v: Vec<bool> = (0..4).map(|i| arg_bool(s, &a, i)).collect();
            COLOR_MASK.with(|c| c.set([v[0], v[1], v[2], v[3]]));
            unsafe { gl!(s).color_mask(v[0], v[1], v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "depthMask",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let f = arg_bool(s, &a, 0);
            unsafe { gl!(s).depth_mask(f) }
        },
    );
    set_fn(
        scope,
        o,
        "depthFunc",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let f = arg_u32(s, &a, 0);
            unsafe { gl!(s).depth_func(f) }
        },
    );
    set_fn(
        scope,
        o,
        "clearDepth",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let d = arg_f64(s, &a, 0);
            unsafe { gl!(s).clear_depth(d) }
        },
    );
    set_fn(
        scope,
        o,
        "cullFace",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let m = arg_u32(s, &a, 0);
            unsafe { gl!(s).cull_face(m) }
        },
    );
    set_fn(
        scope,
        o,
        "frontFace",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let m = arg_u32(s, &a, 0);
            unsafe { gl!(s).front_face(m) }
        },
    );
    set_fn(
        scope,
        o,
        "pixelStorei",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (p, v) = (arg_u32(s, &a, 0), arg_i32(s, &a, 1));
            unsafe { gl!(s).pixel_store_i32(p, v) }
        },
    );
    set_fn(
        scope,
        o,
        "readPixels",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            init_backbuffer(s);
            let v: Vec<i32> = (0..4).map(|i| arg_i32(s, &a, i)).collect();
            let n = (v[2].max(0) * v[3].max(0) * 4) as usize;
            let mut out = vec![0u8; n];
            let (x, y) = to_window(s, v[0], v[1]);
            unsafe {
                gl!(s).read_pixels(
                    x,
                    y,
                    v[2],
                    v[3],
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    PixelPackData::Slice(Some(&mut out)),
                )
            }
            if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(a.get(4)) {
                let len = view.byte_length().min(n);
                if len > 0 {
                    let p = view.data() as *mut u8;
                    unsafe { std::ptr::copy_nonoverlapping(out.as_ptr(), p, len) };
                }
            }
        },
    );
    set_fn(
        scope,
        o,
        "getString",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let p = arg_u32(s, &a, 0);
            let t = unsafe { gl!(s).get_parameter_string(p) };
            let st = v8::String::new(s, &t).unwrap();
            rv.set(st.into());
        },
    );
    set_fn(
        scope,
        o,
        "getInteger",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let p = arg_u32(s, &a, 0);
            if p == glow::FRAMEBUFFER_BINDING && TW_CANVAS.with(|slot| slot.get().is_some()) {
                rv.set_int32(FB.get() as i32);
            } else {
                rv.set_int32(unsafe { gl!(s).get_parameter_i32(p) });
            }
        },
    );
    set_fn(
        scope,
        o,
        "getError",
        |s: &mut v8::PinScope, _a: Args, mut rv: Rv| {
            rv.set_uint32(unsafe { gl!(s).get_error() });
        },
    );
    // --- additive state / stencil / uniform / query methods (TurboWarp / twgl) ---
    set_fn(
        scope,
        o,
        "depthRange",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (n, f) = (arg_f64(s, &a, 0), arg_f64(s, &a, 1));
            unsafe { gl!(s).depth_range(n, f) }
        },
    );
    set_fn(
        scope,
        o,
        "lineWidth",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let w = arg_f64(s, &a, 0) as f32;
            unsafe { gl!(s).line_width(w) }
        },
    );
    set_fn(
        scope,
        o,
        "hint",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (t, m) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            unsafe { gl!(s).hint(t, m) }
        },
    );
    set_fn(
        scope,
        o,
        "sampleCoverage",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (v, inv) = (arg_f64(s, &a, 0) as f32, arg_bool(s, &a, 1));
            unsafe { gl!(s).sample_coverage(v, inv) }
        },
    );
    set_fn(
        scope,
        o,
        "polygonOffset",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (f, u) = (arg_f64(s, &a, 0) as f32, arg_f64(s, &a, 1) as f32);
            unsafe { gl!(s).polygon_offset(f, u) }
        },
    );
    set_fn(
        scope,
        o,
        "blendEquationSeparate",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (rgb, al) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            unsafe { gl!(s).blend_equation_separate(rgb, al) }
        },
    );
    set_fn(
        scope,
        o,
        "flush",
        |s: &mut v8::PinScope, _a: Args, _rv: Rv| unsafe { gl!(s).flush() },
    );
    set_fn(
        scope,
        o,
        "finish",
        |s: &mut v8::PinScope, _a: Args, _rv: Rv| unsafe { gl!(s).finish() },
    );
    set_fn(
        scope,
        o,
        "stencilFunc",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (f, r, m) = (arg_u32(s, &a, 0), arg_i32(s, &a, 1), arg_u32(s, &a, 2));
            unsafe { gl!(s).stencil_func(f, r, m) }
        },
    );
    set_fn(
        scope,
        o,
        "stencilOp",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (f, z, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1), arg_u32(s, &a, 2));
            unsafe { gl!(s).stencil_op(f, z, p) }
        },
    );
    set_fn(
        scope,
        o,
        "stencilMask",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let m = arg_u32(s, &a, 0);
            unsafe { gl!(s).stencil_mask(m) }
        },
    );
    set_fn(
        scope,
        o,
        "clearStencil",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let v = arg_i32(s, &a, 0);
            unsafe { gl!(s).clear_stencil(v) }
        },
    );
    set_fn(
        scope,
        o,
        "stencilFuncSeparate",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (face, f, r, m) = (
                arg_u32(s, &a, 0),
                arg_u32(s, &a, 1),
                arg_i32(s, &a, 2),
                arg_u32(s, &a, 3),
            );
            unsafe { gl!(s).stencil_func_separate(face, f, r, m) }
        },
    );
    set_fn(
        scope,
        o,
        "stencilOpSeparate",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (face, f, z, p) = (
                arg_u32(s, &a, 0),
                arg_u32(s, &a, 1),
                arg_u32(s, &a, 2),
                arg_u32(s, &a, 3),
            );
            unsafe { gl!(s).stencil_op_separate(face, f, z, p) }
        },
    );
    set_fn(
        scope,
        o,
        "stencilMaskSeparate",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (face, m) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            unsafe { gl!(s).stencil_mask_separate(face, m) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform1iv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v = with_bytes(&a, 1, ints).unwrap_or_default();
            unsafe { gl!(s).uniform_1_i32_slice(loc(l).as_ref(), &v) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform2iv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v = with_bytes(&a, 1, ints).unwrap_or_default();
            unsafe { gl!(s).uniform_2_i32_slice(loc(l).as_ref(), &v) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform3iv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v = with_bytes(&a, 1, ints).unwrap_or_default();
            unsafe { gl!(s).uniform_3_i32_slice(loc(l).as_ref(), &v) }
        },
    );
    set_fn(
        scope,
        o,
        "uniform4iv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let l = arg_i32(s, &a, 0);
            let v = with_bytes(&a, 1, ints).unwrap_or_default();
            unsafe { gl!(s).uniform_4_i32_slice(loc(l).as_ref(), &v) }
        },
    );
    set_fn(
        scope,
        o,
        "uniformMatrix2fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (l, tr) = (arg_i32(s, &a, 0), arg_bool(s, &a, 1));
            let v = with_bytes(&a, 2, floats).unwrap_or_default();
            unsafe { gl!(s).uniform_matrix_2_f32_slice(loc(l).as_ref(), tr, &v) }
        },
    );
    set_fn(
        scope,
        o,
        "uniformMatrix3fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (l, tr) = (arg_i32(s, &a, 0), arg_bool(s, &a, 1));
            let v = with_bytes(&a, 2, floats).unwrap_or_default();
            unsafe { gl!(s).uniform_matrix_3_f32_slice(loc(l).as_ref(), tr, &v) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib1f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (i, x) = (arg_u32(s, &a, 0), arg_f64(s, &a, 1) as f32);
            VATTRIB.with(|m| m.borrow_mut().entry(i).or_default().current[0] = x);
            unsafe { gl!(s).vertex_attrib_1_f32(i, x) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib2f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let (i, x, y) = (
                arg_u32(s, &a, 0),
                arg_f64(s, &a, 1) as f32,
                arg_f64(s, &a, 2) as f32,
            );
            VATTRIB.with(|m| {
                let mut b = m.borrow_mut();
                let e = &mut b.entry(i).or_default().current;
                e[0] = x;
                e[1] = y;
            });
            unsafe { gl!(s).vertex_attrib_2_f32(i, x, y) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib3f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let v: Vec<f32> = (1..4).map(|j| arg_f64(s, &a, j) as f32).collect();
            VATTRIB.with(|m| {
                let mut b = m.borrow_mut();
                let e = &mut b.entry(i).or_default().current;
                e[..3].copy_from_slice(&v);
            });
            unsafe { gl!(s).vertex_attrib_3_f32(i, v[0], v[1], v[2]) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib4f",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let v: Vec<f32> = (1..5).map(|j| arg_f64(s, &a, j) as f32).collect();
            VATTRIB.with(|m| {
                m.borrow_mut()
                    .entry(i)
                    .or_default()
                    .current
                    .copy_from_slice(&v)
            });
            unsafe { gl!(s).vertex_attrib_4_f32(i, v[0], v[1], v[2], v[3]) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib1fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let v = with_bytes(&a, 1, floats).unwrap_or_default();
            if let Some(&x) = v.first() {
                VATTRIB.with(|m| m.borrow_mut().entry(i).or_default().current[0] = x);
            }
            unsafe { gl!(s).vertex_attrib_1_f32_slice(i, &v) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib2fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let v = with_bytes(&a, 1, floats).unwrap_or_default();
            VATTRIB.with(|m| {
                let mut b = m.borrow_mut();
                let e = &mut b.entry(i).or_default().current;
                for (k, x) in v.iter().take(2).enumerate() {
                    e[k] = *x;
                }
            });
            unsafe { gl!(s).vertex_attrib_2_f32_slice(i, &v) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib3fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let v = with_bytes(&a, 1, floats).unwrap_or_default();
            VATTRIB.with(|m| {
                let mut b = m.borrow_mut();
                let e = &mut b.entry(i).or_default().current;
                for (k, x) in v.iter().take(3).enumerate() {
                    e[k] = *x;
                }
            });
            unsafe { gl!(s).vertex_attrib_3_f32_slice(i, &v) }
        },
    );
    set_fn(
        scope,
        o,
        "vertexAttrib4fv",
        |s: &mut v8::PinScope, a: Args, _rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let v = with_bytes(&a, 1, floats).unwrap_or_default();
            VATTRIB.with(|m| {
                let mut b = m.borrow_mut();
                let e = &mut b.entry(i).or_default().current;
                for (k, x) in v.iter().take(4).enumerate() {
                    e[k] = *x;
                }
            });
            unsafe { gl!(s).vertex_attrib_4_f32_slice(i, &v) }
        },
    );
    set_fn(
        scope,
        o,
        "getBufferParameter",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (t, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            rv.set_int32(unsafe { gl!(s).get_buffer_parameter_i32(t, p) });
        },
    );
    set_fn(
        scope,
        o,
        "getTexParameter",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (t, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            rv.set_int32(unsafe { gl!(s).get_tex_parameter_i32(t, p) });
        },
    );
    set_fn(
        scope,
        o,
        "getFramebufferAttachmentParameter",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (t, att, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1), arg_u32(s, &a, 2));
            rv.set_int32(unsafe { gl!(s).get_framebuffer_attachment_parameter_i32(t, att, p) });
        },
    );
    set_fn(
        scope,
        o,
        "getRenderbufferParameter",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (t, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            rv.set_int32(unsafe { gl!(s).get_renderbuffer_parameter_i32(t, p) });
        },
    );
    set_fn(
        scope,
        o,
        "isBuffer",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            rv.set_bool(
                buf(id)
                    .map(|b| unsafe { gl!(s).is_buffer(b) })
                    .unwrap_or(false),
            );
        },
    );
    set_fn(
        scope,
        o,
        "isTexture",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            rv.set_bool(
                tex(id)
                    .map(|b| unsafe { gl!(s).is_texture(b) })
                    .unwrap_or(false),
            );
        },
    );
    set_fn(
        scope,
        o,
        "isFramebuffer",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            rv.set_bool(
                fbo(id)
                    .map(|b| unsafe { gl!(s).is_framebuffer(b) })
                    .unwrap_or(false),
            );
        },
    );
    set_fn(
        scope,
        o,
        "isRenderbuffer",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            rv.set_bool(
                rbo(id)
                    .map(|b| unsafe { gl!(s).is_renderbuffer(b) })
                    .unwrap_or(false),
            );
        },
    );
    set_fn(
        scope,
        o,
        "isProgram",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            rv.set_bool(
                prog(id)
                    .map(|b| unsafe { gl!(s).is_program(b) })
                    .unwrap_or(false),
            );
        },
    );
    set_fn(
        scope,
        o,
        "isShader",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            rv.set_bool(
                shader(id)
                    .map(|b| unsafe { gl!(s).is_shader(b) })
                    .unwrap_or(false),
            );
        },
    );
    set_fn(
        scope,
        o,
        "getActiveAttrib",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (pid, i) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            let Some(p) = prog(pid) else {
                return rv.set_null();
            };
            match unsafe { gl!(s).get_active_attribute(p, i) } {
                Some(ai) => {
                    let o = v8::Object::new(s);
                    let nm = v8::String::new(s, &ai.name).unwrap();
                    set_val(s, o, "name", nm.into());
                    let sz = v8::Integer::new(s, ai.size);
                    set_val(s, o, "size", sz.into());
                    let ty = v8::Integer::new(s, ai.atype as i32);
                    set_val(s, o, "type", ty.into());
                    rv.set(o.into());
                }
                None => rv.set_null(),
            }
        },
    );
    set_fn(
        scope,
        o,
        "getActiveUniform",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (pid, i) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            let Some(p) = prog(pid) else {
                return rv.set_null();
            };
            match unsafe { gl!(s).get_active_uniform(p, i) } {
                Some(au) => {
                    let o = v8::Object::new(s);
                    let nm = v8::String::new(s, &au.name).unwrap();
                    set_val(s, o, "name", nm.into());
                    let sz = v8::Integer::new(s, au.size);
                    set_val(s, o, "size", sz.into());
                    let ty = v8::Integer::new(s, au.utype as i32);
                    set_val(s, o, "type", ty.into());
                    rv.set(o.into());
                }
                None => rv.set_null(),
            }
        },
    );
    set_fn(
        scope,
        o,
        "getShaderSource",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let id = arg_u32(s, &a, 0);
            let src = SHADER_SOURCES
                .with(|m| m.borrow().get(&id).cloned())
                .unwrap_or_default();
            let st = v8::String::new(s, &src).unwrap();
            rv.set(st.into());
        },
    );
    set_fn(
        scope,
        o,
        "getAttachedShaders",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let pid = arg_u32(s, &a, 0);
            let ids = ATTACHED
                .with(|m| m.borrow().get(&pid).cloned())
                .unwrap_or_default();
            let vals: Vec<v8::Local<v8::Value>> = ids
                .iter()
                .map(|&id| v8::Integer::new(s, id as i32).into())
                .collect();
            let arr = v8::Array::new_with_elements(s, &vals);
            rv.set(arr.into());
        },
    );
    set_fn(
        scope,
        o,
        "getVertexAttrib",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (i, p) = (arg_u32(s, &a, 0), arg_u32(s, &a, 1));
            let va = VATTRIB
                .with(|m| m.borrow().get(&i).cloned())
                .unwrap_or_default();
            match p {
                0x8622 => rv.set_bool(va.enabled),
                0x8623 => rv.set_int32(va.size),
                0x8624 => rv.set_int32(va.stride),
                0x8625 => rv.set_int32(va.type_ as i32),
                0x886a => rv.set_bool(va.normalized),
                0x889f => rv.set_uint32(va.buffer),
                0x8626 => rv.set(f32_array(s, va.current.to_vec())),
                _ => rv.set_int32(0),
            }
        },
    );
    set_fn(
        scope,
        o,
        "getVertexAttribOffset",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let i = arg_u32(s, &a, 0);
            let va = VATTRIB
                .with(|m| m.borrow().get(&i).cloned())
                .unwrap_or_default();
            rv.set_int32(va.pointer);
        },
    );
    set_fn(
        scope,
        o,
        "getUniform",
        |s: &mut v8::PinScope, a: Args, mut rv: Rv| {
            let (pid, lid) = (arg_u32(s, &a, 0), arg_i32(s, &a, 1));
            let (Some(p), Some(l)) = (prog(pid), loc(lid)) else {
                return rv.set_int32(0);
            };
            let g = host(s);
            let gb = g.borrow();
            let count = unsafe { gb.gl.get_active_uniforms(p) };
            let mut utype = 0u32;
            let mut asize = 1i32;
            for i in 0..count {
                if let Some(au) = unsafe { gb.gl.get_active_uniform(p, i) } {
                    if let Some(ul) = unsafe { gb.gl.get_uniform_location(p, &au.name) } {
                        if ul.0 == l.0 {
                            utype = au.utype;
                            asize = au.size;
                            break;
                        }
                    }
                }
            }
            let comps: usize = match utype {
                0x8b50 | 0x8b53 | 0x8b57 => 2,
                0x8b51 | 0x8b54 | 0x8b58 => 3,
                0x8b52 | 0x8b55 | 0x8b59 => 4,
                0x8b5a => 4,
                0x8b5b => 9,
                0x8b5c => 16,
                _ => 1,
            };
            let n = comps * asize.max(1) as usize;
            let is_int = matches!(
                utype,
                0x1404
                    | 0x8b56
                    | 0x8b5e
                    | 0x8b60
                    | 0x8b53
                    | 0x8b54
                    | 0x8b55
                    | 0x8b57
                    | 0x8b58
                    | 0x8b59
            );
            if is_int {
                let mut v = vec![0i32; n];
                unsafe { gb.gl.get_uniform_i32(p, &l, &mut v) };
                if n == 1 {
                    rv.set_int32(v[0]);
                } else {
                    rv.set(i32_array(s, v));
                }
            } else {
                let mut v = vec![0f32; n];
                unsafe { gb.gl.get_uniform_f32(p, &l, &mut v) };
                if n == 1 {
                    rv.set_double(v[0] as f64);
                } else {
                    rv.set(f32_array(s, v));
                }
            }
        },
    );
    set_fn(
        scope,
        o,
        "frameEnd",
        |s: &mut v8::PinScope, _a: Args, _rv: Rv| {
            if DIRTY.with(|d| d.replace(false)) {
                if let Some(canvas) = TW_CANVAS.with(Cell::get) {
                    present_tw_canvas(s, canvas);
                } else {
                    clear_margins(s);
                }
                host(s).borrow_mut().drew = true;
            }
        },
    );
}
