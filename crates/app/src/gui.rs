//! The calculator window: wgpu draws the graph into the window itself, and a
//! WebView2 child covers the left side with the MathQuill expression panel.
//! This is the layout wry's own wgpu example uses on Windows.

use crate::daily;
use crate::docs;
use crate::engine::Engine;
use crate::files::{self, BoxView, Document, Space};
use crate::graphs;
use crate::headless;
use crate::interact::{Effect, Interaction};
use crate::interact3;
use crate::record;
use graph_core::controls::{self, Button};
use graph_core::three::Facing;
use graph_core::{build_scene_cached, LineCache, TextAtlas, View3, Viewport};
use graph_expr::Mode;
use graph_render::{new_instance, Area, Gpu, GraphRenderer, Renderer3, ShadingRenderer};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
#[cfg(windows)]
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Window, WindowId};
use wry::{Rect, WebView, WebViewBuilder};

mod daily_fetch;
mod documents;
mod draw;
mod graph_files;
#[cfg(target_os = "macos")]
mod macos;
mod messages;
mod qol;
mod tabs;
mod view;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "macos")]
use macos as platform;
use platform::{dialogs, documents_dir, open_file, pdf};

/// Set while the smoke test runs: errors are kept for its report instead of
/// opening a message box, which nobody would close on a test machine.
static SMOKE_ERRORS: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

fn show_error(message: &str) {
    if let Ok(mut kept) = SMOKE_ERRORS.lock() {
        if let Some(list) = kept.as_mut() {
            eprintln!("error: {message}");
            list.push(message.to_owned());
            return;
        }
    }
    platform::show_error(message);
}
#[cfg(windows)]
use windows as platform;

/// Default width of the expression panel in logical pixels, close to
/// Desmos's. Dragging the divider on its right edge changes it.
const PANEL_WIDTH: f64 = 380.0;
/// The narrowest the expression list can be dragged.
const PANEL_MIN_WIDTH: f64 = 250.0;
/// The graph always keeps at least this much of the window.
const GRAPH_MIN_WIDTH: f64 = 200.0;
/// The reference panel, which opens beside the expression list over the
/// left edge of the graph.
const REFERENCE_WIDTH: f64 = 400.0;
/// Zoom factor for one scroll-wheel notch.
const WHEEL_ZOOM: f64 = 1.2;
/// How near (in logical pixels) a geometry tool's click must be to a
/// point or object to use it.
const GEO_REACH_PX: f64 = 12.0;
/// Zoom factor for the zoom buttons and the + and - keys.
const BUTTON_ZOOM: f64 = 1.5;
/// How far a press may move, in logical pixels, and still be a click.
const CLICK_SLOP_PX: f64 = 4.0;
/// How long the view must rest before fractals are drawn smoothed.
const SMOOTH_AFTER: Duration = Duration::from_millis(150);
/// A 3D change this soon after the last one is part of a run of changes
/// (a slider dragged), so surfaces are drafted.
const DRAFT_WITHIN: Duration = Duration::from_millis(300);

/// How long the 3D camera takes to glide to a new view.
const GLIDE_TIME: Duration = Duration::from_millis(350);
/// How far an arrow key turns the 3D box, in radians (5 degrees).
const KEY_TURN: f64 = std::f64::consts::PI / 36.0;
/// Spin's speed at 1x, in radians per second.
const SPIN_SPEED: f64 = 0.35;
/// How often the wrench menu's range fields follow the moving box.
const BOUNDS_INTERVAL: Duration = Duration::from_millis(60);
/// How often frame timings are pushed to the panel.
const STATS_INTERVAL: Duration = Duration::from_millis(250);
/// How long after a change the session is autosaved.
const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Options {
    pub opaque_window: bool,
    /// Run for this long, then write a pass/fail report to the file and exit.
    pub smoke_test: Option<(Duration, PathBuf)>,
    /// A graph file to open instead of restoring the last session.
    pub open: Option<PathBuf>,
}

#[derive(Debug)]
pub enum UserEvent {
    /// A JSON message posted by the panel with `window.ipc.postMessage`.
    Ipc(String),
    /// desmos.com's reply for a pasted link, fetched off the UI thread.
    Fetched {
        url: String,
        reply: Result<String, String>,
    },
    /// WebView2 finished writing a PDF of the document.
    PdfSaved {
        path: PathBuf,
        result: Result<(), String>,
        open: bool,
    },
    /// Work done off the UI thread (a solve), as script for the panel.
    Script(String),
    /// A message from the hidden panel that loads dailyintegral.com.
    DailyCaptured(String),
    /// Time is up for the daily page `seq` was loading.
    DailyTick { seq: u64 },
    /// Once a minute: time to see whether the site has a new day out.
    DailyClock,
}

/// How long one of the site's pages may take to load its problem.
const DAILY_PAGE_TIMEOUT: Duration = Duration::from_secs(25);
/// How long to wait for hints once the problem has come.
const DAILY_HINT_WAIT: Duration = Duration::from_secs(6);
/// How often the app looks at the clock for a new day of problems.
const DAILY_CLOCK: Duration = Duration::from_secs(60);
/// How long after midnight in Sydney the first automatic fetch waits, so
/// the site has put the new day up.
const DAILY_RELEASE_GRACE: i64 = 30;

pub fn run(options: Options) -> Result<(), String> {
    if options.smoke_test.is_some() {
        if let Ok(mut kept) = SMOKE_ERRORS.lock() {
            *kept = Some(Vec::new());
        }
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|e| format!("could not start the event loop: {e}"))?;
    let mut app = App {
        proxy: event_loop.create_proxy(),
        smoke_deadline: options
            .smoke_test
            .as_ref()
            .map(|(d, _)| Instant::now() + *d),
        options,
        state: None,
        result: Ok(()),
    };
    // Read now: an update renames this exe (or .app) while it runs.
    let exe = crate::update::install_path();
    // On a Mac, lets the next start run from where the app really is.
    std::thread::spawn(crate::update::settle_in);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    let restart = app.state.as_ref().is_some_and(|s| s.restart);
    // Close the window before the new build opens its own.
    let result = std::mem::replace(&mut app.result, Ok(()));
    drop(app);
    if restart {
        if let Some(exe) = exe {
            // A Mac app is started through Finder's `open`, as a click would.
            let mut command = if exe.extension().is_some_and(|e| e == "app") {
                let mut open = std::process::Command::new("/usr/bin/open");
                open.arg("-n").arg(&exe);
                open
            } else {
                std::process::Command::new(&exe)
            };
            command
                .spawn()
                .map_err(|e| format!("Couldn't start the new build: {e}"))?;
        }
    }
    result
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    options: Options,
    smoke_deadline: Option<Instant>,
    state: Option<Running>,
    result: Result<(), String>,
}

struct Running {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: GraphRenderer,
    shader: ShadingRenderer,
    renderer3: Renderer3,
    webview: Option<WebView>,
    viewport: Viewport,
    /// The 3D box, used when the graph is 3D.
    view3: View3,
    cursor: Option<PhysicalPosition<f64>>,
    dragging: bool,
    /// A geometry tool is chosen in the panel, so clicks build objects.
    geo_tool: bool,
    panel_ready: bool,
    engine: Engine,
    /// Works out the document's live lines, apart from the graph.
    doc_engine: Engine,
    interact: Interaction,
    text: TextAtlas,
    /// Curve lines kept from earlier frames, so panning is cheap.
    lines: LineCache,
    /// Whether rows have arrived from the panel at least once.
    rows_received: bool,
    /// Rows came from the panel and the engine hasn't read them yet. Keys
    /// typed while the engine is busy pile up as messages; only the last
    /// one is worth analyzing, so the work waits until the queue is empty.
    rows_pending: bool,
    /// How long the engine took over the last rows, shown with the frame
    /// time in the panel's status line.
    update_time: Duration,
    /// Counts autosaves, so a slow write can't overwrite a newer one.
    autosave_seq: u64,
    frames: u64,
    last_stats: Instant,
    /// Presentation times while the smoke test plays a slider.
    play_frames: Vec<Instant>,
    smoke_test: bool,
    modifiers: ModifiersState,
    doc: Document,
    /// The rows as the panel last sent them: the graph to save.
    rows: serde_json::Value,
    autosave_due: Option<Instant>,
    /// A file named on the command line, opened once the panel is ready.
    open_on_start: Option<PathBuf>,
    proxy: EventLoopProxy<UserEvent>,
    /// The Document view is showing: the panel covers the whole window.
    doc_view: bool,
    /// The reference panel is open beside the expression list.
    reference_open: bool,
    /// The open document and the library folder, remembered across starts.
    docs: docs::State,
    /// A document's graph block open in the graph view, with the graph it
    /// took the place of.
    block_edit: Option<BlockEdit>,
    /// The graphs open in tabs besides the one showing.
    tabs: tabs::Tabs,
    /// The daily problems archive, as `daily.json` holds it.
    daily: serde_json::Value,
    /// The practice record, as `practice.json` holds it.
    practice: serde_json::Value,
    /// The hidden panel going through the site's pages, while fetching.
    daily_fetch: Option<DailyFetch>,
    /// Whether the archive's page has started (and the clock with it).
    daily_opened: bool,
    /// Automatic fetching: the site day being fetched, how many tries it
    /// has had, and when the next may start (seconds since 1970).
    daily_auto: (u64, u32, i64),
    /// Set to close the window and start the exe again (after an update).
    restart: bool,
    /// 3D: the press that becomes a click, a turn or a point's drag.
    press3: Option<Press3>,
    /// 3D: the point a click left showing, with its coordinates.
    trace3: Option<interact3::Trace>,
    /// The corner button under the mouse.
    hover_button: Option<Button>,
    /// 3D: the camera gliding to a view (a view button, Home, a zoom).
    glide: Option<Glide>,
    /// 3D: Spin's speed in radians per second, while it is on.
    spin: Option<f64>,
    /// When Spin last turned the box.
    spun_at: Instant,
    /// The wrench menu is open, so its range fields follow the box.
    settings_open: bool,
    /// The box's range as the menu last showed it, when, and when it is
    /// due to be shown again.
    bounds_shown: Option<[[f64; 2]; 3]>,
    bounds_at: Instant,
    bounds_due: Option<Instant>,
    /// The view the last frame drew (2D, then 3D): fractals draw quickly,
    /// one sample per pixel, while it changes from frame to frame.
    drawn_view: Option<graph_core::Viewport>,
    drawn_view3: Option<View3>,
    /// The simulations' status last sent to the panel, and when.
    sim_shown: (String, Option<Instant>),
    /// When to draw fractals smoothed again, once the view has stopped.
    smooth_due: Option<Instant>,
    /// The engine's generation last drawn in 3D, and when the 3D graph
    /// last changed, for drafting meshes.
    drawn_generation: u64,
    last_change3: Option<Instant>,
    /// A GIF or video export drawing its frames in the background.
    export: Option<record::Running>,
    /// The graph being recorded as it is used, and the buffer each frame
    /// is read back through.
    recording: Option<record::Recording>,
    capture: Option<(wgpu::Buffer, u32)>,
}

/// A press on a 3D graph, until it is released.
struct Press3 {
    at: PhysicalPosition<f64>,
    /// It moved far enough to be a turn (or a drag) rather than a click.
    moved: bool,
    /// The point made of sliders it picked up.
    drag: Option<interact3::Drag>,
}

/// The camera moving smoothly from one view to another.
struct Glide {
    from: View3,
    to: View3,
    start: Instant,
}

/// A fetch of the day's problems: a hidden panel loads each of the site's
/// pages in turn and reports what they load.
struct DailyFetch {
    webview: WebView,
    /// Which of `daily::PAGES` is loading.
    page: usize,
    /// Counts page loads, so a late timer for an earlier page is ignored.
    seq: u64,
    /// The page's problem and which of its two hints have come.
    puzzle: bool,
    hints: [bool; 2],
    /// Problems that came, and pages that never sent theirs.
    saved: usize,
    failed: Vec<String>,
    /// Started by the clock rather than the Fetch button.
    auto: bool,
}

/// The calculator's own graph, put aside while a graph block is edited.
struct BlockEdit {
    doc: Document,
    rows: serde_json::Value,
    viewport: Viewport,
    space: Space,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        match Running::start(event_loop, &self.options, self.proxy.clone()) {
            Ok(state) => self.state = Some(state),
            Err(e) => {
                show_error(&format!("The calculator could not start.\n\n{e}"));
                self.result = Err(e);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        let Some(state) = &mut self.state else { return };
        if !matches!(event, UserEvent::Ipc(_)) {
            state.flush_rows();
        }
        match event {
            UserEvent::Ipc(message) => {
                state.on_panel_message(&message);
                if state.restart {
                    state.save_window_place();
                    state.autosave();
                    event_loop.exit();
                }
            }
            UserEvent::Fetched { url, reply } => state.fetched(&url, reply),
            UserEvent::PdfSaved { path, result, open } => state.pdf_saved(path, result, open),
            UserEvent::Script(script) => state.run_script(&script),
            UserEvent::DailyCaptured(message) => state.daily_captured(&message),
            UserEvent::DailyTick { seq } => state.daily_tick(seq),
            UserEvent::DailyClock => state.daily_clock(),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = &mut self.state else { return };
        state.flush_rows();
        match event {
            WindowEvent::CloseRequested => {
                state.save_window_place();
                state.autosave();
                event_loop.exit();
            }
            WindowEvent::ModifiersChanged(m) => state.modifiers = m.state(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Character(c),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if command_key(state.modifiers) => {
                let shift = state.modifiers.shift_key();
                let alt = state.modifiers.alt_key();
                match c.to_lowercase().as_str() {
                    // The graph has the keyboard, so the panel never saw it.
                    "d" if alt => state.run_script("window.doc && window.doc.show(true)"),
                    // Copy graph as image, and version history.
                    "c" if alt => state.run_script("window.qol && window.qol.copyImage()"),
                    "v" if alt => state.run_script("window.qol && window.qol.openHistory()"),
                    _ if alt => {}
                    "s" if shift => state.file_command("saveAs"),
                    // Clip to box on or off, as in the panel.
                    "b" if shift => {
                        state.run_script("window.toggleClipToBox && window.toggleClipToBox()")
                    }
                    "s" => state.file_command("save"),
                    "o" => state.file_command("open"),
                    // Graph tabs, as in a browser.
                    "t" if !shift => state.new_tab(),
                    "w" if !shift => state.tab_message(&serde_json::json!({ "action": "close" })),
                    n if n.len() == 1 && ("1"..="9").contains(&n) => state
                        .tab_message(&serde_json::json!({ "action": "number", "n": n.parse::<u64>().unwrap_or(1) })),
                    // The command palette, in the panel.
                    "p" if shift => state.open_palette(),
                    // Search everything.
                    "f" if shift => state.run_script("window.qol && window.qol.openSearch()"),
                    "k" if !shift => state.open_palette(),
                    _ => {}
                }
            }
            // Ctrl+Tab and Ctrl+Shift+Tab go through the graph tabs.
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Tab),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if state.modifiers.control_key() => {
                let action = if state.modifiers.shift_key() {
                    "previous"
                } else {
                    "next"
                };
                state.tab_message(&serde_json::json!({ "action": action }));
            }
            // The graph has the keyboard after a click on it.
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if !command_key(state.modifiers) => state.graph_key(&logical_key),
            WindowEvent::Resized(size) => state.resize(size),
            WindowEvent::ScaleFactorChanged { .. } => state.resize(state.window.inner_size()),
            WindowEvent::RedrawRequested => state.render(),
            WindowEvent::CursorMoved { position, .. } => state.cursor_moved(position),
            WindowEvent::CursorLeft { .. } => {
                state.cursor = None;
                let effect = state.interact.left();
                state.apply(effect);
            }
            WindowEvent::MouseInput {
                state: pressed,
                button: MouseButton::Left,
                ..
            } => state.mouse_button(pressed == ElementState::Pressed),
            WindowEvent::MouseWheel { delta, .. } => {
                // With Shift held a Mac scrolls sideways instead.
                let factor = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        WHEEL_ZOOM.powf(if y == 0.0 { x } else { y } as f64)
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        (if p.y == 0.0 { p.x } else { p.y } / 300.0).exp()
                    }
                };
                state.zoom(factor);
            }
            WindowEvent::PinchGesture { delta, .. } => state.zoom(1.0 + delta),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(state) = &mut self.state {
            // Every queued key has arrived: analyze the last rows once.
            state.flush_rows();
            if let Some(due) = state.smooth_due {
                if Instant::now() >= due {
                    state.smooth_due = None;
                    state.window.request_redraw();
                } else if self.smoke_deadline.is_none() {
                    let wake = [state.bounds_due, state.autosave_due]
                        .into_iter()
                        .flatten()
                        .fold(due, Instant::min);
                    if Instant::now() < wake {
                        event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
                        return;
                    }
                }
            }
            if let Some(due) = state.bounds_due {
                if Instant::now() >= due {
                    state.show_bounds(true);
                } else if self.smoke_deadline.is_none() && state.autosave_due.is_none() {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(due));
                    return;
                }
            }
            if let Some(due) = state.autosave_due {
                if Instant::now() >= due {
                    state.autosave_in_background();
                } else if self.smoke_deadline.is_none() {
                    let wake = state.bounds_due.map_or(due, |b| b.min(due));
                    event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
                    return;
                }
            }
        }
        let Some(deadline) = self.smoke_deadline else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        if Instant::now() < deadline {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            return;
        }
        let (_, path) = self
            .options
            .smoke_test
            .as_ref()
            .expect("deadline implies smoke test");
        self.result = finish_smoke_test(self.state.as_ref(), path);
        event_loop.exit();
    }
}

impl Running {
    fn start(
        event_loop: &ActiveEventLoop,
        options: &Options,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, String> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut attributes = Window::default_attributes()
            .with_title("Graphing Calculator (prototype)")
            .with_inner_size(LogicalSize::new(1280.0, 800.0))
            .with_min_inner_size(LogicalSize::new(640.0, 400.0));
        // Back where it was last closed (not for the smoke test).
        if options.smoke_test.is_none() {
            attributes = qol::place_window(attributes);
        }
        #[cfg(windows)]
        if !options.opaque_window {
            // Same setup as wry's wgpu example, so the panel composites over
            // the swap chain correctly.
            attributes = attributes.with_transparent(true).with_clip_children(false);
        }
        // On a Mac the panel is a WKWebView laid over the graph's Metal
        // layer, which needs no transparency.
        #[cfg(target_os = "macos")]
        let _ = options.opaque_window;
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| e.to_string())?,
        );
        qol::keep_on_screen(&window);
        #[cfg(target_os = "macos")]
        macos::install_menu();

        let instance = new_instance();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let gpu = Gpu::new(&instance, Some(&surface))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .ok_or("the graphics adapter cannot draw to this window")?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let renderer = GraphRenderer::new(&gpu, config.format);
        let shader = ShadingRenderer::new(&gpu);
        let renderer3 = renderer.renderer_3d(&gpu);

        let docs = docs::read_state();
        let ipc_proxy = proxy.clone();
        let webview = WebViewBuilder::new()
            .with_bounds(panel_bounds(&window, false, false, docs.panel_width))
            // Served from a custom protocol rather than with_html: WebView2's
            // NavigateToString stops near 1.5 MB of page (an error box at
            // startup), and the inlined panel has grown past that.
            .with_custom_protocol(PANEL_SCHEME.into(), |_, _| panel_response())
            .with_url(PANEL_URL)
            .with_devtools(cfg!(debug_assertions))
            .with_ipc_handler(move |request| {
                let _ = ipc_proxy.send_event(UserEvent::Ipc(request.body().clone()));
            })
            .build_as_child(&window);
        let webview = match webview {
            Ok(webview) => Some(webview),
            Err(e) => {
                show_error(&panel_failed(&e.to_string()));
                None
            }
        };

        let mut state = Self {
            window,
            surface,
            config,
            gpu,
            renderer,
            shader,
            renderer3,
            webview,
            viewport: Viewport::new(1.0, 1.0),
            view3: View3::new(1.0, 1.0),
            cursor: None,
            dragging: false,
            geo_tool: false,
            panel_ready: false,
            engine: Engine::default(),
            doc_engine: Engine::default(),
            interact: Interaction::default(),
            text: TextAtlas::system(),
            lines: LineCache::default(),
            rows_received: false,
            rows_pending: false,
            update_time: Duration::ZERO,
            autosave_seq: 0,
            frames: 0,
            last_stats: Instant::now() - STATS_INTERVAL,
            play_frames: Vec::new(),
            smoke_test: options.smoke_test.is_some(),
            modifiers: ModifiersState::empty(),
            doc: Document::default(),
            rows: serde_json::Value::Array(Vec::new()),
            autosave_due: None,
            open_on_start: options.open.clone(),
            proxy,
            doc_view: false,
            reference_open: false,
            docs,
            block_edit: None,
            tabs: tabs::Tabs::default(),
            daily: daily::read(),
            practice: crate::practice::read(),
            daily_fetch: None,
            daily_opened: false,
            daily_auto: (0, 0, 0),
            restart: false,
            press3: None,
            trace3: None,
            hover_button: None,
            glide: None,
            spin: None,
            spun_at: Instant::now(),
            settings_open: false,
            bounds_shown: None,
            bounds_at: Instant::now(),
            bounds_due: None,
            drawn_view: None,
            drawn_view3: None,
            sim_shown: (String::new(), None),
            smooth_due: None,
            drawn_generation: 0,
            last_change3: None,
            export: None,
            recording: None,
            capture: None,
        };
        let area = state.graph_area();
        state.viewport = Viewport::new(area.width as f64, area.height as f64);
        state.view3 = View3::new(area.width as f64, area.height as f64);
        state.window.request_redraw();
        Ok(state)
    }
}

/// The scheme and address the panel page is served from (on Windows,
/// WebView2 shows it as http://graphcalc.localhost/).
const PANEL_SCHEME: &str = "graphcalc";
const PANEL_URL: &str = "graphcalc://localhost/";

/// The panel page, answered for every request to [`PANEL_SCHEME`]: it is one
/// page with everything inlined, so there is nothing else to serve.
fn panel_response() -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    static PAGE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let page = PAGE.get_or_init(|| crate::ui::panel_html().into_bytes());
    wry::http::Response::builder()
        .header(wry::http::header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(std::borrow::Cow::Borrowed(page.as_slice()))
        .expect("a fixed header is valid")
}

/// The panel's place in the window: the left strip beside the graph (wider,
/// over the graph's left edge, while the reference is open), or all of it in
/// the Document view.
fn panel_bounds(
    window: &Window,
    doc_view: bool,
    reference_open: bool,
    panel_width: Option<f64>,
) -> Rect {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let list = list_width(window, panel_width);
    let width = if doc_view {
        size.width
    } else if reference_open {
        (list + REFERENCE_WIDTH).min(size.width)
    } else {
        list
    };
    Rect {
        position: wry::dpi::LogicalPosition::new(0.0, 0.0).into(),
        size: wry::dpi::LogicalSize::new(width, size.height).into(),
    }
}

/// The expression list's width in logical pixels: the dragged width (or the
/// default), no narrower than the minimum, leaving the graph its minimum.
fn list_width(window: &Window, panel_width: Option<f64>) -> f64 {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    clamp_list_width(panel_width.unwrap_or(PANEL_WIDTH), size.width)
}

/// The shortcut key: Ctrl on Windows, ⌘ on a Mac, as in Desmos.
fn command_key(modifiers: ModifiersState) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.super_key() || modifiers.control_key()
    } else {
        modifiers.control_key()
    }
}

/// What to say when the panel's web view could not start.
fn panel_failed(error: &str) -> String {
    if cfg!(target_os = "macos") {
        format!(
            "The expression panel could not start ({error}).\n\n\
             It uses the system's WebKit, which needs macOS 11 or later.\n\n\
             The graph will still open without the panel."
        )
    } else {
        format!(
            "The expression panel needs Microsoft Edge WebView2, which could not start ({error}).\n\n\
             It comes with Windows 11 and up-to-date Windows 10. You can install it from\n\
             https://developer.microsoft.com/microsoft-edge/webview2/\n\n\
             The graph will still open without the panel."
        )
    }
}

fn clamp_list_width(width: f64, window_width: f64) -> f64 {
    let max = (window_width - GRAPH_MIN_WIDTH).max(PANEL_MIN_WIDTH);
    width.round().clamp(PANEL_MIN_WIDTH, max)
}

/// Whether the window's own picture of its graph area shows curves, and
/// what was seen; the picture is saved as smoke-graph.png beside the report.
#[cfg(windows)]
fn graph_shown(s: &Running, report: &std::path::Path) -> (bool, String) {
    let Some((w, h, pixels)) = platform::capture_window(&s.window) else {
        return (false, "could not capture the window".to_owned());
    };
    let area = s.graph_area();
    let png = report.with_file_name("smoke-graph.png");
    let _ = crate::headless::write_png(&png.to_string_lossy(), w, h, &pixels);
    // Inside the graph, away from its edges and the corner buttons.
    let (x0, x1) = (area.x + 10, (area.x + area.width).min(w).saturating_sub(10));
    let (y0, y1) = (
        area.y + 50,
        (area.y + area.height).min(h).saturating_sub(10),
    );
    let (mut colored, mut white, mut all) = (0usize, 0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = &pixels[(y as usize * w as usize + x as usize) * 4..][..3];
            let (hi, lo) = (*p.iter().max().unwrap(), *p.iter().min().unwrap());
            colored += usize::from(hi - lo >= 80);
            white += usize::from(lo >= 245);
            all += 1;
        }
    }
    (
        colored >= 40 && white * 2 > all,
        format!("{colored} coloured and {white} white of {all} pixels in the graph"),
    )
}

#[cfg(not(windows))]
fn graph_shown(_: &Running, _: &std::path::Path) -> (bool, String) {
    (true, "not checked on this platform".to_owned())
}

fn finish_smoke_test(state: Option<&Running>, path: &std::path::Path) -> Result<(), String> {
    let (ok, report) = match state {
        None => (false, "window did not start".to_owned()),
        Some(s) => {
            // Frame rate over the second half of the run, while the demo
            // slider plays.
            let tail = &s.play_frames[s.play_frames.len() / 2..];
            let fps = match (tail.first(), tail.last()) {
                (Some(a), Some(b)) if b > a => (tail.len() - 1) as f64 / (*b - *a).as_secs_f64(),
                _ => 0.0,
            };
            // What the window really shows where the graph is: a white
            // graph (once seen on a real PC with every check above
            // passing) has no coloured pixels there.
            let shown = graph_shown(s, path);
            (
                s.panel_ready && s.frames > 0 && s.engine.drawn() > 0 && shown.0,
                format!(
                    "adapter: {}\nframes rendered: {}\npanel ready: {}\nrows from panel: {:?}\n\
                     curves drawn: {}\nframes per second while a slider plays: {fps:.1}\n\
                     graph as shown: {}\n",
                    s.gpu.describe(),
                    s.frames,
                    s.panel_ready,
                    s.engine.latex,
                    s.engine.drawn(),
                    shown.1,
                ),
            )
        }
    };
    let errors = SMOKE_ERRORS
        .lock()
        .ok()
        .and_then(|k| k.clone())
        .unwrap_or_default();
    let ok = ok && errors.is_empty();
    let report = if errors.is_empty() {
        report
    } else {
        format!("{report}errors shown:\n{}\n", errors.join("\n---\n"))
    };
    let report = format!(
        "{}\n{report}",
        if ok {
            "SMOKE TEST PASSED"
        } else {
            "SMOKE TEST FAILED"
        }
    );
    std::fs::write(path, &report).map_err(|e| format!("{}: {e}", path.display()))?;
    if ok {
        Ok(())
    } else {
        Err(report)
    }
}

/// Asks desmos.com for a saved graph. With `Accept: application/json` it
/// answers with the graph's state instead of the calculator page.
fn fetch_desmos(url: &str) -> Result<String, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout(Duration::from_secs(20))
        .build();
    let reply = agent
        .get(url)
        .set("Accept", "application/json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "desmos.com has no graph at that link.".to_string(),
            e => e.to_string(),
        })?;
    reply.into_string().map_err(|e| e.to_string())
}

/// Now, as seconds since 1970, for the archive's "last fetched".
fn now_stamp() -> String {
    now_secs().to_string()
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Whether a window of this pixel format can be recorded, and whether its
/// pixels come blue first (and need swapping to RGBA).
fn capture_format(format: wgpu::TextureFormat) -> Option<bool> {
    use wgpu::TextureFormat as F;
    match format {
        F::Bgra8Unorm | F::Bgra8UnormSrgb => Some(true),
        F::Rgba8Unorm | F::Rgba8UnormSrgb => Some(false),
        _ => None,
    }
}
