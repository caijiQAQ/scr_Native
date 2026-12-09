use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use crate::audio::Audio;

pub enum Assets {
    Dir(PathBuf),
    Pack(crate::pack::Pack),
}

impl Assets {
    pub fn file_path(&self, rel: &str) -> Option<PathBuf> {
        let Assets::Dir(dir) = self else { return None };
        let path = Path::new(rel);
        if path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return None;
        }
        let full = dir.join(path);
        full.is_file().then_some(full)
    }

    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        match self {
            Assets::Dir(_) => self
                .file_path(rel)
                .and_then(|path| std::fs::read(path).ok()),
            Assets::Pack(pack) => pack.read(rel),
        }
    }

    pub fn read_text(&self, rel: &str) -> Option<String> {
        let d = self.read(rel)?;
        Some(asset_text(d))
    }

    pub fn contains_local(&self, rel: &str) -> bool {
        match self {
            Assets::Dir(_) => self.file_path(rel).is_some(),
            Assets::Pack(pack) => pack.contains(rel),
        }
    }
}

pub fn asset_text(mut bytes: Vec<u8>) -> String {
    let bom_bytes = bytes
        .chunks_exact(3)
        .take_while(|chunk| *chunk == b"\xef\xbb\xbf")
        .count()
        * 3;
    if bom_bytes != 0 {
        bytes.drain(..bom_bytes);
    }
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

pub struct Host {
    pub assets: Assets,
    pub gl: glow::Context,
    pub drew: bool,
    pub loading: Loading,
    pub loading_presenter: Option<LoadingPresenter>,
    pub messages: Vec<String>,
    pub win_size: (u32, u32),
    pub screen: (u32, u32),
    pub mouse: (f64, f64),
    pub start: Instant,
    pub tw_timer_deadline: Option<Instant>,
    pub storage_dir: PathBuf,
    #[cfg(windows)]
    extension_downloads: crate::extension_download::Downloads,
    pub audio: Option<Audio>,
    #[cfg(feature = "gamepad")]
    pub gilrs: Option<gilrs::Gilrs>,
}

#[derive(Clone, Copy)]
pub enum Loading {
    Pending(Option<f64>),
    Ready,
    Finished,
}

pub type LoadingPresenter = Box<dyn Fn(&Host, f64)>;

impl Host {
    pub fn new(
        assets: Assets,
        gl: glow::Context,
        title: &str,
        win: (u32, u32),
        screen: (u32, u32),
    ) -> Self {
        let safe: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let storage_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("C2Native")
            .join(safe.trim());
        Host {
            assets,
            gl,
            drew: false,
            loading: Loading::Finished,
            loading_presenter: None,
            messages: Vec::new(),
            win_size: win,
            screen,
            mouse: (0.0, 0.0),
            start: Instant::now(),
            tw_timer_deadline: None,
            storage_dir,
            #[cfg(windows)]
            extension_downloads: crate::extension_download::Downloads::default(),
            audio: Audio::new(),
            #[cfg(feature = "gamepad")]
            gilrs: gilrs::Gilrs::new().ok(),
        }
    }

    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    #[cfg(feature = "gamepad")]
    pub fn poll_gamepads(&mut self) {
        if let Some(g) = self.gilrs.as_mut() {
            while g.next_event().is_some() {}
        }
    }
}

pub type HostRc = Rc<RefCell<Host>>;

pub fn host(scope: &mut v8::PinScope) -> HostRc {
    scope.get_slot::<HostRc>().unwrap().clone()
}

pub fn show_error(msg: &str) {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = OsStr::new(msg).encode_wide().chain(Some(0)).collect();
        let t: Vec<u16> = OsStr::new("C2 Native")
            .encode_wide()
            .chain(Some(0))
            .collect();
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(
                h: *mut core::ffi::c_void,
                text: *const u16,
                cap: *const u16,
                t: u32,
            ) -> i32;
        }
        unsafe {
            MessageBoxW(std::ptr::null_mut(), w.as_ptr(), t.as_ptr(), 0x10);
        }
    }
    let _ = msg;
}

pub fn exec(scope: &mut v8::PinScope, src: &str, name: &str) {
    v8::tc_scope!(let tc, scope);
    let code = v8::String::new(tc, src).unwrap();
    let fname = v8::String::new(tc, name).unwrap();
    let origin = v8::ScriptOrigin::new(
        tc,
        fname.into(),
        0,
        0,
        false,
        0,
        None,
        false,
        false,
        false,
        None,
    );
    let ok = match v8::Script::compile(tc, code, Some(&origin)) {
        Some(s) => s.run(tc).is_some(),
        None => false,
    };
    if !ok {
        if let Some(ex) = tc.exception() {
            let msg = ex.to_rust_string_lossy(tc);
            let stack = tc
                .stack_trace()
                .map(|s| s.to_rust_string_lossy(tc))
                .unwrap_or_default();
            eprintln!("[js] {name}: {msg}\n{stack}");
        }
    }
}

pub fn arg_f64(scope: &mut v8::PinScope, a: &v8::FunctionCallbackArguments, i: i32) -> f64 {
    a.get(i).number_value(scope).unwrap_or(0.0)
}
pub fn arg_i32(scope: &mut v8::PinScope, a: &v8::FunctionCallbackArguments, i: i32) -> i32 {
    arg_f64(scope, a, i) as i64 as i32
}
pub fn arg_u32(scope: &mut v8::PinScope, a: &v8::FunctionCallbackArguments, i: i32) -> u32 {
    arg_f64(scope, a, i).max(0.0) as u32
}
pub fn arg_bool(scope: &mut v8::PinScope, a: &v8::FunctionCallbackArguments, i: i32) -> bool {
    a.get(i).boolean_value(scope)
}
pub fn arg_str(scope: &mut v8::PinScope, a: &v8::FunctionCallbackArguments, i: i32) -> String {
    a.get(i).to_rust_string_lossy(scope)
}

pub fn with_bytes<R>(
    a: &v8::FunctionCallbackArguments,
    i: i32,
    f: impl FnOnce(&[u8]) -> R,
) -> Option<R> {
    let v = a.get(i);
    if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) {
        let n = view.byte_length();
        if n == 0 {
            return Some(f(&[]));
        }
        let p = view.data() as *const u8;
        return Some(f(unsafe { std::slice::from_raw_parts(p, n) }));
    }
    if let Ok(ab) = v8::Local::<v8::ArrayBuffer>::try_from(v) {
        let n = ab.byte_length();
        return Some(match ab.data() {
            Some(p) if n > 0 => {
                f(unsafe { std::slice::from_raw_parts(p.as_ptr() as *const u8, n) })
            }
            _ => f(&[]),
        });
    }
    None
}

pub fn array_buffer<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    data: Vec<u8>,
) -> v8::Local<'s, v8::ArrayBuffer> {
    let bs = v8::ArrayBuffer::new_backing_store_from_vec(data).make_shared();
    v8::ArrayBuffer::with_backing_store(scope, &bs)
}

pub fn set_fn(
    scope: &mut v8::PinScope,
    obj: v8::Local<v8::Object>,
    name: &str,
    cb: impl v8::MapFnTo<v8::FunctionCallback>,
) {
    let f = v8::Function::new(scope, cb).unwrap();
    let k = v8::String::new(scope, name).unwrap();
    obj.set(scope, k.into(), f.into());
}

pub fn set_val(
    scope: &mut v8::PinScope,
    obj: v8::Local<v8::Object>,
    name: &str,
    v: v8::Local<v8::Value>,
) {
    let k = v8::String::new(scope, name).unwrap();
    obj.set(scope, k.into(), v);
}

thread_local! {
    static SVG_OPTIONS: RefCell<Option<resvg::usvg::Options<'static>>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub struct TwSvgFonts(Option<resvg::usvg::Options<'static>>);

impl TwSvgFonts {
    fn options(&mut self) -> &mut resvg::usvg::Options<'static> {
        self.0.get_or_insert_with(|| {
            SVG_OPTIONS.with(|cache| resvg::usvg::Options {
                fontdb: cache
                    .borrow_mut()
                    .get_or_insert_with(system_svg_options)
                    .fontdb
                    .clone(),
                text_rendering: resvg::usvg::TextRendering::OptimizeSpeed,
                style_sheet: Some("text { text-rendering: optimizeSpeed !important; }".into()),
                ..Default::default()
            })
        })
    }

    pub fn add(&mut self, family: &str, bytes: &[u8]) -> Vec<resvg::usvg::fontdb::ID> {
        use resvg::usvg::fontdb::{Language, Source};
        let db = self.options().fontdb_mut();
        let ids = db.load_font_source(Source::Binary(std::sync::Arc::new(bytes.to_vec())));
        ids.into_iter()
            .filter_map(|id| {
                let mut face = db.face(id)?.clone();
                db.remove_face(id);
                face.families = vec![(family.to_string(), Language::English_UnitedStates)];
                Some(db.push_face_info(face))
            })
            .collect()
    }

    pub fn remove(&mut self, ids: &[resvg::usvg::fontdb::ID]) {
        if let Some(options) = &mut self.0 {
            let db = options.fontdb_mut();
            for id in ids {
                db.remove_face(*id);
            }
        }
    }
}

fn system_svg_options() -> resvg::usvg::Options<'static> {
    let mut options = resvg::usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    options
}

fn svg_tree(bytes: &[u8], fonts: Option<&mut TwSvgFonts>) -> Option<resvg::usvg::Tree> {
    let b = bytes
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(bytes)
        .trim_ascii_start();
    if b.first() != Some(&b'<') {
        return None;
    }
    if let Some(fonts) = fonts {
        return resvg::usvg::Tree::from_data(b, fonts.options()).ok();
    }
    SVG_OPTIONS.with(|c| {
        resvg::usvg::Tree::from_data(b, c.borrow_mut().get_or_insert_with(system_svg_options)).ok()
    })
}

fn decode_image(
    bytes: &[u8],
    fonts: Option<&mut TwSvgFonts>,
    scale: Option<(f64, f64)>,
) -> Option<(u32, u32, Vec<u8>)> {
    if let Some(tree) = svg_tree(bytes, fonts) {
        let size = tree.size().to_int_size();
        let (w, h, transform) = if let Some((scale_x, scale_y)) = scale {
            let width = (f64::from(size.width()) * scale_x).ceil();
            let height = (f64::from(size.height()) * scale_y).ceil();
            if !(1.0..=4096.0).contains(&width) || !(1.0..=4096.0).contains(&height) {
                return None;
            }
            (
                width as u32,
                height as u32,
                resvg::tiny_skia::Transform::from_scale(scale_x as f32, scale_y as f32),
            )
        } else {
            (
                size.width(),
                size.height(),
                resvg::tiny_skia::Transform::identity(),
            )
        };
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        let mut px = pixmap.data().to_vec();
        // resvg yields premultiplied alpha; return straight alpha so the GL upload
        // path premultiplies SVG and raster images identically.
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a == 0 {
                p[0] = 0;
                p[1] = 0;
                p[2] = 0;
            } else if a != 255 {
                p[0] = ((p[0] as u32 * 255 + a / 2) / a).min(255) as u8;
                p[1] = ((p[1] as u32 * 255 + a / 2) / a).min(255) as u8;
                p[2] = ((p[2] as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
        return Some((w, h, px));
    }
    if scale.is_some() {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

pub fn image_size_with_fonts(bytes: &[u8], fonts: Option<&mut TwSvgFonts>) -> Option<(u32, u32)> {
    if let Some(tree) = svg_tree(bytes, fonts) {
        let s = tree.size().to_int_size();
        return Some((s.width(), s.height()));
    }
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

pub fn load_image(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    decode_image(bytes, None, None)
}

pub fn install(scope: &mut v8::PinScope) {
    let n = v8::Object::new(scope);

    set_fn(
        scope,
        n,
        "now",
        |s: &mut v8::PinScope,
         _a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            rv.set_double(host(s).borrow().now());
        },
    );
    set_fn(
        scope,
        n,
        "twTimerDeadline",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            let deadline_ms = a.get(0).is_number().then(|| arg_f64(s, &a, 0));
            let host = host(s);
            let mut state = host.borrow_mut();
            state.tw_timer_deadline = deadline_ms
                .and_then(|ms| std::time::Duration::try_from_secs_f64(ms / 1000.0).ok())
                .and_then(|offset| state.start.checked_add(offset));
        },
    );
    set_fn(
        scope,
        n,
        "log",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            println!("{}", arg_str(s, &a, 0));
        },
    );
    set_fn(
        scope,
        n,
        "error",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            eprintln!("[error] {}", arg_str(s, &a, 0));
        },
    );
    set_fn(
        scope,
        n,
        "readFile",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let rel = arg_str(s, &a, 0);
            let d = host(s).borrow().assets.read(&rel);
            match d {
                Some(d) => {
                    let ab = array_buffer(s, d);
                    rv.set(ab.into());
                }
                None => rv.set_null(),
            }
        },
    );
    set_fn(
        scope,
        n,
        "readText",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let rel = arg_str(s, &a, 0);
            let t = host(s).borrow().assets.read_text(&rel);
            match t {
                Some(t) => {
                    let st = v8::String::new(s, &t).unwrap();
                    rv.set(st.into());
                }
                None => rv.set_null(),
            }
        },
    );
    #[cfg(windows)]
    {
        set_fn(
            scope,
            n,
            "startExtensionDownload",
            |scope: &mut v8::PinScope,
             args: v8::FunctionCallbackArguments,
             mut result: v8::ReturnValue<v8::Value>| {
                let url = arg_str(scope, &args, 0);
                match host(scope).borrow_mut().extension_downloads.start(&url) {
                    Ok(id) => result.set_uint32(id),
                    Err(error) => {
                        eprintln!("[extension download] {url}: {error}");
                        result.set_null();
                    }
                }
            },
        );
        set_fn(
            scope,
            n,
            "pollExtensionDownload",
            |scope: &mut v8::PinScope,
             args: v8::FunctionCallbackArguments,
             mut result: v8::ReturnValue<v8::Value>| {
                let id = arg_u32(scope, &args, 0);
                let download = host(scope).borrow_mut().extension_downloads.poll(id);
                match download {
                    None => result.set_undefined(),
                    Some(Ok(source)) => result.set(v8::String::new(scope, &source).unwrap().into()),
                    Some(Err(error)) => {
                        eprintln!("[extension download] {error}");
                        result.set_null();
                    }
                }
            },
        );
    }
    set_fn(
        scope,
        n,
        "utf8",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let t =
                with_bytes(&a, 0, |b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
            let st = v8::String::new(s, &t).unwrap();
            rv.set(st.into());
        },
    );
    set_fn(
        scope,
        n,
        "decodeImage",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let scale = (a.length() >= 3).then(|| (arg_f64(s, &a, 1), arg_f64(s, &a, 2)));
            let fonts = s.get_slot_mut::<TwSvgFonts>();
            match with_bytes(&a, 0, |bytes| decode_image(bytes, fonts, scale)).flatten() {
                Some((w, h, px)) => {
                    let o = v8::Object::new(s);
                    let wv = v8::Integer::new(s, w as i32);
                    let hv = v8::Integer::new(s, h as i32);
                    set_val(s, o, "width", wv.into());
                    set_val(s, o, "height", hv.into());
                    let ab = array_buffer(s, px);
                    set_val(s, o, "data", ab.into());
                    rv.set(o.into());
                }
                None => rv.set_null(),
            }
        },
    );
    set_fn(
        scope,
        n,
        "imageInfo",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let rel = arg_str(s, &a, 0);
            let d = host(s).borrow().assets.read(&rel);
            match d.and_then(|d| image_size_with_fonts(&d, s.get_slot_mut::<TwSvgFonts>())) {
                Some((w, h)) => {
                    let wv = v8::Integer::new(s, w as i32);
                    let hv = v8::Integer::new(s, h as i32);
                    let arr = v8::Array::new_with_elements(s, &[wv.into(), hv.into()]);
                    rv.set(arr.into());
                }
                None => rv.set_null(),
            }
        },
    );
    set_fn(
        scope,
        n,
        "windowSize",
        |s: &mut v8::PinScope,
         _a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let h = host(s);
            let (w, hh, sw, sh) = {
                let h = h.borrow();
                (h.win_size.0, h.win_size.1, h.screen.0, h.screen.1)
            };
            let vals: Vec<v8::Local<v8::Value>> = [w, hh, sw, sh]
                .iter()
                .map(|x| v8::Integer::new(s, *x as i32).into())
                .collect();
            let arr = v8::Array::new_with_elements(s, &vals);
            rv.set(arr.into());
        },
    );
    set_fn(
        scope,
        n,
        "canvasResize",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            let [w, h, x, y] = [0, 1, 2, 3].map(|i| arg_i32(s, &a, i));
            if a.length() >= 6 {
                let [dw, dh] = [4, 5].map(|i| arg_i32(s, &a, i));
                crate::gl_natives::place_tw_canvas(s, (w, h), [x, y, dw, dh]);
            } else {
                crate::gl_natives::place_canvas(s, w, h, x, y);
            }
        },
    );
    set_fn(
        scope,
        n,
        "storageLoad",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         mut rv: v8::ReturnValue<v8::Value>| {
            let name = arg_str(s, &a, 0);
            if name.is_empty() {
                rv.set_null();
                return;
            }
            let p = host(s).borrow().storage_dir.join(format!("{name}.json"));
            match std::fs::read_to_string(p) {
                Ok(t) => {
                    let st = v8::String::new(s, &t).unwrap();
                    rv.set(st.into());
                }
                Err(_) => rv.set_null(),
            }
        },
    );
    set_fn(
        scope,
        n,
        "storageSave",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            let name = arg_str(s, &a, 0);
            if name.is_empty() {
                return;
            }
            let data = arg_str(s, &a, 1);
            let dir = host(s).borrow().storage_dir.clone();
            let _ = std::fs::create_dir_all(&dir);
            let tmp = dir.join(format!("{name}.json.tmp"));
            if std::fs::write(&tmp, data).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join(format!("{name}.json")));
            }
        },
    );
    set_fn(
        scope,
        n,
        "hostMessage",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            let m = arg_str(s, &a, 0);
            host(s).borrow_mut().messages.push(m);
        },
    );
    set_fn(
        scope,
        n,
        "startupError",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            crate::fatal(&arg_str(s, &a, 0));
        },
    );
    set_fn(
        scope,
        n,
        "loadingProgress",
        |scope: &mut v8::PinScope,
         args: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            let host_ref = host(scope);
            let mut state = host_ref.borrow_mut();
            if let Loading::Pending(progress) = &mut state.loading {
                if args.get(0).is_null() {
                    state.loading = Loading::Ready;
                    state.loading_presenter = None;
                } else if args.get(0).is_number() {
                    let value = arg_f64(scope, &args, 0);
                    if !value.is_finite() {
                        return;
                    }
                    let value = value.clamp(0.0, 1.0);
                    if *progress == Some(value) {
                        return;
                    }
                    *progress = Some(value);
                    if args.get(1).is_true() {
                        if let Some(present) = &state.loading_presenter {
                            present(&state, value);
                        }
                    }
                }
            }
        },
    );
    set_fn(scope, n, "gamepads", gamepads);
    set_fn(
        scope,
        n,
        "evalScript",
        |s: &mut v8::PinScope,
         a: v8::FunctionCallbackArguments,
         _rv: v8::ReturnValue<v8::Value>| {
            let src = arg_str(s, &a, 0);
            let name = arg_str(s, &a, 1);
            exec(s, &src, &name);
        },
    );

    let gl = v8::Object::new(scope);
    crate::gl_natives::install(scope, gl);
    set_val(scope, n, "gl", gl.into());

    if host(scope).borrow().audio.is_some() {
        let au = v8::Object::new(scope);
        crate::audio::install(scope, au);
        set_val(scope, n, "audio", au.into());
    } else {
        let nul = v8::null(scope);
        set_val(scope, n, "audio", nul.into());
    }

    let global = scope.get_current_context().global(scope);
    set_val(scope, global, "__n", n.into());
}

#[cfg(feature = "gamepad")]
fn gamepads(
    s: &mut v8::PinScope,
    _a: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    use gilrs::{Axis, Button};
    let h = host(s);
    let pads: Vec<(usize, String, Vec<(bool, f32)>, Vec<f32>)> = {
        let hb = h.borrow();
        let Some(g) = hb.gilrs.as_ref() else {
            let arr = v8::Array::new(s, 0);
            rv.set(arr.into());
            return;
        };
        g.gamepads()
            .map(|(id, gp)| {
                let order = [
                    Button::South,
                    Button::East,
                    Button::West,
                    Button::North,
                    Button::LeftTrigger,
                    Button::RightTrigger,
                    Button::LeftTrigger2,
                    Button::RightTrigger2,
                    Button::Select,
                    Button::Start,
                    Button::LeftThumb,
                    Button::RightThumb,
                    Button::DPadUp,
                    Button::DPadDown,
                    Button::DPadLeft,
                    Button::DPadRight,
                    Button::Mode,
                ];
                let buttons = order
                    .iter()
                    .map(|b| {
                        let v = gp.button_data(*b).map(|d| d.value()).unwrap_or(0.0);
                        (gp.is_pressed(*b), v)
                    })
                    .collect();
                let axes = [
                    Axis::LeftStickX,
                    Axis::LeftStickY,
                    Axis::RightStickX,
                    Axis::RightStickY,
                ]
                .iter()
                .enumerate()
                .map(|(i, ax)| {
                    let v = gp.value(*ax);
                    if i % 2 == 1 { -v } else { v }
                })
                .collect();
                (usize::from(id), gp.name().to_string(), buttons, axes)
            })
            .collect()
    };
    let mut list: Vec<v8::Local<v8::Value>> = Vec::new();
    let now = h.borrow().now();
    for (idx, name, buttons, axes) in pads {
        let o = v8::Object::new(s);
        let iv = v8::Integer::new(s, idx as i32);
        set_val(s, o, "index", iv.into());
        let nv = v8::String::new(s, &format!("{name} (STANDARD GAMEPAD)")).unwrap();
        set_val(s, o, "id", nv.into());
        let cv = v8::Boolean::new(s, true);
        set_val(s, o, "connected", cv.into());
        let mv = v8::String::new(s, "standard").unwrap();
        set_val(s, o, "mapping", mv.into());
        let tv = v8::Number::new(s, now);
        set_val(s, o, "timestamp", tv.into());
        let bl: Vec<v8::Local<v8::Value>> = buttons
            .iter()
            .map(|(p, v)| {
                let b = v8::Object::new(s);
                let pv = v8::Boolean::new(s, *p);
                set_val(s, b, "pressed", pv.into());
                let vv = v8::Number::new(s, *v as f64);
                set_val(s, b, "value", vv.into());
                b.into()
            })
            .collect();
        let ba = v8::Array::new_with_elements(s, &bl);
        set_val(s, o, "buttons", ba.into());
        let al: Vec<v8::Local<v8::Value>> = axes
            .iter()
            .map(|v| v8::Number::new(s, *v as f64).into())
            .collect();
        let aa = v8::Array::new_with_elements(s, &al);
        set_val(s, o, "axes", aa.into());
        list.push(o.into());
    }
    let arr = v8::Array::new_with_elements(s, &list);
    rv.set(arr.into());
}

#[cfg(not(feature = "gamepad"))]
fn gamepads(
    s: &mut v8::PinScope,
    _a: v8::FunctionCallbackArguments,
    mut rv: v8::ReturnValue<v8::Value>,
) {
    let arr = v8::Array::new(s, 0);
    rv.set(arr.into());
}
