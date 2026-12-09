#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
#[cfg(windows)]
mod extension_download;
mod gl_natives;
mod host;
mod keys;
#[cfg(windows)]
mod media;
mod pack;
mod window_bridge;

use std::cell::{Cell, RefCell};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use glutin::config::{Config, ConfigTemplateBuilder};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::HasWindowHandle;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use host::{Assets, Host, Loading};

const TW_SHIM: [(&str, &str); 4] = [
    ("webgl.js", include_str!("../js/webgl.js")),
    ("audio.js", include_str!("../js/audio.js")),
    ("video.js", include_str!("../js/video.js")),
    ("tw_shim.js", include_str!("../js/tw_shim.js")),
];
const TW_BOOT: &str = include_str!("../js/tw_boot.js");
const TW_FRAME_TRACE: &str = include_str!("../js/tw_frame_trace.js");

struct Running {
    window: Rc<Window>,
    surface: Rc<Surface<WindowSurface>>,
    gl_ctx: Rc<PossiblyCurrentContext>,
    game: Game,
    platform: v8::SharedRef<v8::Platform>,
    host: Rc<RefCell<Host>>,
    next_frame: Instant,
    last_present: Instant,
    period: Duration,
    minimized: bool,
    bridge: window_bridge::Bridge,
    window_state: serde_json::Value,
    closing: bool,
    trace_scr_frames: bool,
}

struct Game {
    context: v8::Global<v8::Context>,
    isolate: v8::OwnedIsolate,
}

struct App {
    assets: Option<Assets>,
    entry_html: Option<String>,
    title: String,
    size: (u32, u32),
    icon: Option<winit::window::Icon>,
    run: Option<Running>,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

fn load_project(path: &Path) -> std::io::Result<(Assets, String)> {
    let (assets, entry) = if path.is_dir() {
        (Assets::Dir(path.to_path_buf()), "index.html")
    } else if pack::is_html_path(path) {
        let root = path.parent().unwrap_or_else(|| Path::new("."));
        let entry = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid HTML file name")
            })?;
        (Assets::Dir(root.to_path_buf()), entry)
    } else {
        (Assets::Pack(pack::Pack::open(path)?), "index.html")
    };
    let html = pack::validate_entry(
        assets.contains_local("c2runtime.js"),
        assets.read_text(entry),
    )?;
    Ok((assets, html))
}

fn find_project() -> (Assets, String) {
    let exe = exe_dir();
    let path = if let Some(argument) = std::env::args_os().nth(1) {
        PathBuf::from(argument)
    } else {
        let packed = exe.join("game.dat");
        if packed.is_file() {
            packed
        } else {
            [exe.join("www"), exe, PathBuf::from("www")].into_iter()
                .find(|directory| directory.join("index.html").is_file())
                .unwrap_or_else(|| fatal("No game.dat or TurboWarp export found. Pass an exported folder or HTML file to scrnative.exe."))
        }
    };
    load_project(&path).unwrap_or_else(|error| fatal(&format!("{}: {error}", path.display())))
}

fn load_config() -> (PathBuf, serde_json::Value) {
    for dir in [exe_dir(), PathBuf::from(".")] {
        if let Ok(t) = std::fs::read_to_string(dir.join("package.json")) {
            if let Ok(v) = serde_json::from_str(t.trim_start_matches('\u{feff}')) {
                return (dir, v);
            }
        }
    }
    (exe_dir(), serde_json::Value::Null)
}

fn load_icon(assets: &Assets, dir: &Path, rel: &str) -> Option<winit::window::Icon> {
    let bytes = std::fs::read(dir.join(rel)).ok().or_else(|| {
        let r = rel.replace('\\', "/");
        assets.read(r.strip_prefix("www/").unwrap_or(&r))
    })?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn turbowarp_size(html: &str) -> (u32, u32) {
    let lower = html.to_ascii_lowercase();
    let field = |key: &str| -> Option<u32> {
        let i = lower.find(key)? + key.len();
        let rest = html[i..].trim_start().strip_prefix('=')?.trim_start();
        let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        num.parse().ok()
    };
    let w = field("scaffolding.width").unwrap_or(480);
    let h = field("scaffolding.height").unwrap_or(360);
    (w.max(1), h.max(1))
}

fn page_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let a = lower.find("<title>")? + 7;
    let b = a + lower[a..].find("</title>")?;
    let t = html[a..b].trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn center_window(window: &Window, w: f64, h: f64) {
    if let Some(m) = window.current_monitor() {
        let ms = m.size();
        let mp = m.position();
        let sf = window.scale_factor();
        let outer = window.outer_size();
        let inner = window.inner_size();
        let ow = w * sf + (outer.width as f64 - inner.width as f64);
        let oh = h * sf + (outer.height as f64 - inner.height as f64);
        let x = mp.x as f64 + (ms.width as f64 - ow) / 2.0;
        let y = mp.y as f64 + (ms.height as f64 - oh) / 2.0;
        window.set_outer_position(PhysicalPosition::new(
            x.max(mp.x as f64) as i32,
            y.max(mp.y as f64) as i32,
        ));
    }
}

fn fatal(msg: &str) -> ! {
    eprintln!("{msg}");
    host::show_error(msg);
    std::process::exit(1);
}

fn create_gl(
    window: &Window,
    config: &Config,
    surface: &Surface<WindowSurface>,
) -> Result<PossiblyCurrentContext, glutin::error::Error> {
    let raw = window.window_handle().ok().map(|handle| handle.as_raw());
    let attributes = ContextAttributesBuilder::new()
        .with_context_api(ContextApi::OpenGl(Some(Version::new(2, 1))))
        .build(raw);
    let context = unsafe { config.display().create_context(config, &attributes)? };
    let context = context.make_current(surface)?;
    let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::new(1).unwrap()));
    Ok(context)
}

fn load_gl(config: &Config) -> glow::Context {
    let display = config.display();
    let gl = unsafe {
        glow::Context::from_loader_function_cstr(|name| display.get_proc_address(name).cast())
    };
    gl_natives::init_state(&gl);
    gl
}

#[cfg(windows)]
fn cloak_loading_window(window: &Window, cloak: bool) {
    use raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let enabled = i32::from(cloak);
    unsafe {
        let _ = DwmSetWindowAttribute(
            handle.hwnd.get() as _,
            DWMWA_CLOAK as _,
            (&enabled as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }
}

impl App {
    fn start(&mut self, el: &ActiveEventLoop) {
        let title = self.title.clone();
        let mut attrs = Window::default_attributes()
            .with_title(&title)
            .with_inner_size(LogicalSize::new(self.size.0, self.size.1))
            .with_resizable(true)
            .with_visible(false);
        #[cfg(windows)]
        {
            use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
            let icon = self
                .icon
                .clone()
                .or_else(|| winit::window::Icon::from_resource(1, None).ok());
            attrs = attrs.with_window_icon(icon.clone()).with_taskbar_icon(icon);
        }
        #[cfg(not(windows))]
        {
            attrs = attrs.with_window_icon(self.icon.clone());
        }
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_depth_size(0)
            .with_stencil_size(8);
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attrs))
            .build(el, template, |mut cfgs| cfgs.next().unwrap())
            .unwrap_or_else(|e| fatal(&format!("OpenGL を初期化できませんでした: {e}")));
        let window = Rc::new(window.unwrap());
        center_window(&window, self.size.0 as f64, self.size.1 as f64);
        let display = config.display();
        let surf_attrs = window.build_surface_attributes(Default::default()).unwrap();
        let surface =
            Rc::new(unsafe { display.create_window_surface(&config, &surf_attrs) }.unwrap());
        let gl_ctx = Rc::new(
            create_gl(&window, &config, &surface).unwrap_or_else(|error| {
                fatal(&format!("OpenGL コンテキストを作れませんでした: {error}"))
            }),
        );
        let gl = load_gl(&config);

        let inner = window.inner_size();
        #[cfg(windows)]
        cloak_loading_window(&window, true);
        gl_natives::draw_loading(
            &gl,
            (inner.width, inner.height),
            window.scale_factor(),
            None,
            0.0,
        );
        window.set_visible(true);
        let _ = surface.swap_buffers(&gl_ctx);
        #[cfg(windows)]
        cloak_loading_window(&window, false);
        let screen = window
            .current_monitor()
            .map(|m| m.size())
            .unwrap_or(PhysicalSize::new(1920, 1080));
        let assets = self.assets.take().unwrap();
        let mut host = Host::new(
            assets,
            gl,
            &title,
            (inner.width, inner.height),
            (screen.width, screen.height),
        );
        host.loading = Loading::Pending(None);
        host.loading_presenter = Some({
            let (window, surface, gl_ctx) = (window.clone(), surface.clone(), gl_ctx.clone());
            let last_present = Cell::new(None::<Instant>);
            Box::new(move |host, progress| {
                let now = Instant::now();
                if last_present
                    .get()
                    .is_some_and(|last| now - last < Duration::from_millis(80))
                    || window.is_minimized() == Some(true)
                    || window.is_visible() == Some(false)
                {
                    return;
                }
                gl_natives::draw_loading(
                    &host.gl,
                    host.win_size,
                    window.scale_factor(),
                    Some(progress),
                    0.0,
                );
                let _ = surface.swap_buffers(&gl_ctx);
                last_present.set(Some(now));
            })
        });
        let host = Rc::new(RefCell::new(host));

        if let Ok(size) = std::env::var("C2_SCR_V8_SEMI_SPACE_MIB") {
            if let Ok(size) = size.parse::<u32>() {
                if (1..=64).contains(&size) {
                    v8::V8::set_flags_from_string(&format!("--max-semi-space-size={size}"));
                }
            }
        }
        if std::env::var_os("C2_SCR_GC_TRACE").is_some() {
            v8::V8::set_flags_from_string("--trace-gc-nvp");
        }
        let platform = v8::new_default_platform(0, false).make_shared();
        v8::V8::initialize_platform(platform.clone());
        v8::V8::initialize();
        let bridge = window_bridge::Bridge::default();
        let window_state = bridge.state(&window);
        let game = Game::start(
            &host,
            self.entry_html.take().as_deref().unwrap(),
            &window_state,
        );
        self.run = Some(Running {
            window,
            surface,
            gl_ctx,
            game,
            platform,
            host,
            next_frame: Instant::now(),
            last_present: Instant::now(),
            period: Duration::ZERO,
            minimized: false,
            bridge,
            window_state,
            closing: false,
            trace_scr_frames: std::env::var_os("C2_SCR_FRAME_TRACE").is_some(),
        });
        if let Some(runtime) = self.run.as_mut() {
            runtime.update_period();
        }
    }
}

impl Game {
    fn start(host: &Rc<RefCell<Host>>, html: &str, window_state: &serde_json::Value) -> Game {
        let mut isolate = v8::Isolate::new(v8::CreateParams::default());
        isolate.set_slot(host.clone());
        let context = {
            v8::scope!(let hs, &mut isolate);
            let ctx = v8::Context::new(hs, Default::default());
            let scope = &mut v8::ContextScope::new(hs, ctx);
            host::install(scope);
            scope.set_slot(host::TwSvgFonts::default());
            #[cfg(windows)]
            media::install_tw(scope);
            host::exec(
                scope,
                &format!("globalThis.__twWindowState = {window_state};"),
                "initial SCR window state",
            );
            let global = ctx.global(scope);
            let html = v8::String::new(scope, html)
                .unwrap_or_else(|| fatal("The SCR entry HTML is too large."));
            host::set_val(scope, global, "__twEntryHtml", html.into());
            for (name, src) in TW_SHIM {
                host::exec(scope, src, name);
            }
            host::exec(scope, TW_BOOT, "tw_boot.js");
            if std::env::var_os("C2_SCR_FRAME_TRACE").is_some() {
                host::exec(scope, TW_FRAME_TRACE, "tw_frame_trace.js");
            }
            v8::Global::new(scope, ctx)
        };
        Game { context, isolate }
    }
}

impl Running {
    fn call(&mut self, code: &str) {
        let game = &mut self.game;
        v8::scope!(let hs, &mut game.isolate);
        let ctx = v8::Local::new(hs, &game.context);
        let scope = &mut v8::ContextScope::new(hs, ctx);
        host::exec(scope, code, "host");
    }

    fn frame(&mut self) {
        if self.should_close() {
            return;
        }
        let started = self.trace_scr_frames.then(Instant::now);
        let t = self.host.borrow().now();
        #[cfg(feature = "gamepad")]
        self.host.borrow_mut().poll_gamepads();
        self.call(&format!("__tw.frame({t})"));
        if self.should_close() {
            return;
        }
        self.finish_frame(true, started);
    }

    fn tw_timers(&mut self) {
        let started = self.trace_scr_frames.then(Instant::now);
        #[cfg(feature = "gamepad")]
        self.host.borrow_mut().poll_gamepads();
        self.call("__tw.timers()");
        if !self.should_close() {
            self.finish_frame(false, started);
        }
    }

    fn finish_frame(&mut self, display_frame: bool, started: Option<Instant>) {
        let after_js = started.map(|_| Instant::now());
        let mut task_count = 0;
        let mut longest_task = Duration::ZERO;
        let isolate = &self.game.isolate;
        if started.is_some() {
            let mut task_start = Instant::now();
            while v8::Platform::pump_message_loop(&self.platform, isolate, false) {
                let task_end = Instant::now();
                task_count += 1;
                longest_task = longest_task.max(task_end.duration_since(task_start));
                task_start = task_end;
            }
        } else {
            while v8::Platform::pump_message_loop(&self.platform, isolate, false) {}
        }
        let after_tasks = started.map(|_| Instant::now());
        self.handle_messages();
        let visible = !self.minimized
            && self.window.is_minimized() != Some(true)
            && self.window.is_visible() != Some(false);
        let drew = {
            let mut host = self.host.borrow_mut();
            let game_drew = std::mem::take(&mut host.drew);
            match host.loading {
                Loading::Pending(progress) if display_frame && visible => {
                    gl_natives::draw_loading(
                        &host.gl,
                        host.win_size,
                        self.window.scale_factor(),
                        progress,
                        host.start.elapsed().as_secs_f64(),
                    );
                    true
                }
                Loading::Ready if game_drew && visible => {
                    host.loading = Loading::Finished;
                    true
                }
                Loading::Finished => game_drew && visible,
                _ => false,
            }
        };
        let before_swap = started.map(|_| Instant::now());
        let gap = before_swap.map(|at| at.duration_since(self.last_present));
        if drew {
            if self.surface.swap_buffers(&self.gl_ctx).is_ok() {
                gl_natives::after_swap();
            }
            self.last_present = Instant::now();
            self.next_frame = self.last_present;
        } else if display_frame {
            let since = self.last_present.elapsed().as_secs_f64();
            let p = self.period.as_secs_f64();
            self.next_frame =
                self.last_present + Duration::from_secs_f64(((since / p).floor() + 1.0) * p);
        }
        if let (Some(start), Some(js), Some(tasks), Some(swap), Some(gap)) =
            (started, after_js, after_tasks, before_swap, gap)
        {
            let ms = |duration: Duration| duration.as_secs_f64() * 1e3;
            if (drew && ms(gap) >= 24.0) || ms(start.elapsed()) >= 12.0 {
                eprintln!(
                    "[scr-frame] t={:.3} raf={} drew={} gap={:.3} js={:.3} v8={:.3} host={:.3} swap={:.3} tasks={} task_max={:.3}",
                    self.host.borrow().now(),
                    display_frame,
                    drew,
                    ms(gap),
                    ms(js - start),
                    ms(tasks - js),
                    ms(swap - tasks),
                    ms(swap.elapsed()),
                    task_count,
                    ms(longest_task)
                );
            }
        }
    }

    fn update_period(&mut self) {
        let mhz = self
            .window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .unwrap_or(60_000)
            .max(1000);
        self.period = Duration::from_secs_f64(1000.0 / mhz as f64);
    }

    fn handle_messages(&mut self) {
        let msgs = std::mem::take(&mut self.host.borrow_mut().messages);
        let sync = !msgs.is_empty();
        for m in msgs {
            let v: serde_json::Value = match serde_json::from_str(&m) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if !self
                .bridge
                .handle(&self.window, &self.host.borrow().assets, &v)
            {
                self.closing = true;
                break;
            }
            if v["type"] == "set-fullscreen" {
                if let Some(id) = v["requestId"].as_u64() {
                    self.call(&format!(
                        "__tw.fullscreenResult({id},{})",
                        self.window.fullscreen().is_some()
                    ));
                }
            }
        }
        if sync && !self.closing {
            self.sync_window_state();
        }
    }

    fn should_close(&self) -> bool {
        self.closing
    }

    fn sync_window_state(&mut self) {
        let state = self.bridge.state(&self.window);
        if state != self.window_state {
            self.call(&format!("__tw.windowState({state})"));
            self.window_state = state;
        }
    }
}

impl ApplicationHandler for App {
    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        let Some(runtime) = self.run.as_ref().filter(|runtime| runtime.trace_scr_frames) else {
            return;
        };
        let (start, deadline) = match cause {
            StartCause::ResumeTimeReached {
                start,
                requested_resume,
            } => (start, requested_resume),
            StartCause::WaitCancelled {
                start,
                requested_resume: Some(deadline),
            } => (start, deadline),
            _ => return,
        };
        let now = Instant::now();
        let late = now.saturating_duration_since(deadline);
        if late >= Duration::from_millis(4) {
            eprintln!(
                "[scr-sched] t={:.3} phase=wake late={:.3} requested_wait={:.3}",
                runtime.host.borrow().now(),
                late.as_secs_f64() * 1e3,
                deadline.saturating_duration_since(start).as_secs_f64() * 1e3
            );
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.run.is_none() {
            self.start(el);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        let Some(r) = self.run.as_mut() else { return };
        if id != r.window.id() {
            return;
        }
        if r.should_close() {
            el.exit();
            return;
        }
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                r.minimized = s.width == 0 || s.height == 0;
                if !r.minimized {
                    r.surface.resize(
                        &r.gl_ctx,
                        NonZeroU32::new(s.width).unwrap(),
                        NonZeroU32::new(s.height).unwrap(),
                    );
                    let (w, h) = (s.width, s.height);
                    r.host.borrow_mut().win_size = (w, h);
                    r.sync_window_state();
                    r.call(&format!("__tw.resize({w},{h})"));
                } else {
                    r.sync_window_state();
                }
            }
            WindowEvent::Focused(f) => {
                r.sync_window_state();
                r.call(&format!("__tw.focus({f})"));
            }
            WindowEvent::Moved(_) => {
                r.update_period();
                r.sync_window_state();
            }
            WindowEvent::ScaleFactorChanged { .. } => r.sync_window_state(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some((code, key)) = keys::map(&event.physical_key) {
                    let down = event.state == ElementState::Pressed;
                    r.call(&format!(
                        "__tw.key({down},{code},{},{})",
                        serde_json::to_string(key).unwrap(),
                        event.repeat
                    ));
                    if down && !event.repeat && code == 27 && r.window.fullscreen().is_some() {
                        r.call("__tw.post({type:'esc'})");
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x, position.y);
                r.host.borrow_mut().mouse = (x, y);
                r.call(&format!("__tw.mouse('mousemove',{x},{y},0)"));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    _ => return,
                };
                let (x, y) = r.host.borrow().mouse;
                let t = if state == ElementState::Pressed {
                    "mousedown"
                } else {
                    "mouseup"
                };
                r.call(&format!("__tw.mouse('{t}',{x},{y},{b})"));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y as f64 * 100.0,
                    MouseScrollDelta::PixelDelta(p) => -p.y,
                };
                r.call(&format!("__tw.wheel({dy})"));
            }
            WindowEvent::RedrawRequested => r.frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(r) = self.run.as_mut() {
            #[cfg(windows)]
            match WINDOW_HOTKEY.with(|pending| pending.replace(0)) {
                window_bridge::CLICK_HOTKEY => {
                    r.bridge.toggle_clickthrough(&r.window);
                    r.sync_window_state();
                }
                window_bridge::QUIT_HOTKEY => r.closing = true,
                _ => {}
            }
            if r.should_close() {
                el.exit();
                return;
            }
            let now = Instant::now();
            let tw_timer_deadline = r.host.borrow().tw_timer_deadline;
            if now < r.next_frame && tw_timer_deadline.is_some_and(|deadline| deadline <= now) {
                r.tw_timers();
                if r.should_close() {
                    el.exit();
                    return;
                }
            }
            if Instant::now() >= r.next_frame {
                r.frame();
                if r.should_close() {
                    el.exit();
                    return;
                }
            }
            let wake_at = r
                .host
                .borrow()
                .tw_timer_deadline
                .map_or(r.next_frame, |deadline| deadline.min(r.next_frame));
            el.set_control_flow(if wake_at <= Instant::now() {
                ControlFlow::Poll
            } else {
                ControlFlow::WaitUntil(wake_at)
            });
        }
    }
}

#[cfg(windows)]
thread_local! { static WINDOW_HOTKEY: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn main() {
    let (assets, entry_html) = find_project();
    let (cfg_dir, cfg) = load_config();
    let settings = &cfg["WindowSettings"];
    let dimension = |key: &str| {
        settings[key]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
    };
    let title = settings["Title"]
        .as_str()
        .map(str::to_string)
        .or_else(|| page_title(&entry_html))
        .unwrap_or_else(|| "Game".into());
    let size = match (dimension("GameWidth"), dimension("GameHeight")) {
        (Some(width), Some(height)) if width > 0 && height > 0 => (width, height),
        _ => turbowarp_size(&entry_html),
    };
    let icon = cfg["icon"]
        .as_str()
        .and_then(|relative| load_icon(&assets, &cfg_dir, relative));
    let mut event_loop = EventLoop::builder();
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_HOTKEY};
        use winit::platform::windows::EventLoopBuilderExtWindows;
        event_loop.with_msg_hook(|message| {
            let message = unsafe { &*message.cast::<MSG>() };
            if message.message == WM_HOTKEY
                && matches!(
                    message.wParam,
                    window_bridge::CLICK_HOTKEY | window_bridge::QUIT_HOTKEY
                )
            {
                WINDOW_HOTKEY.with(|pending| pending.set(message.wParam));
                true
            } else {
                false
            }
        });
    }
    let el = event_loop
        .build()
        .unwrap_or_else(|e| fatal(&format!("{e}")));
    let mut app = App {
        assets: Some(assets),
        entry_html: Some(entry_html),
        title,
        size,
        icon,
        run: None,
    };
    let _ = el.run_app(&mut app);
}
