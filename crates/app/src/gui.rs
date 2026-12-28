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

#[cfg(target_os = "macos")]
mod macos;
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
                    _ if alt => {}
                    "s" if shift => state.file_command("saveAs"),
                    // Clip to box on or off, as in the panel.
                    "b" if shift => {
                        state.run_script("window.toggleClipToBox && window.toggleClipToBox()")
                    }
                    "s" => state.file_command("save"),
                    "o" => state.file_command("open"),
                    // The command palette, in the panel.
                    "p" if shift => state.open_palette(),
                    "k" if !shift => state.open_palette(),
                    _ => {}
                }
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

    /// The graph fills everything right of the panel.
    fn graph_area(&self) -> Area {
        let width = self.config.width;
        let panel = if self.webview.is_some() {
            ((self.list_width() * self.window.scale_factor()).round() as u32)
                .min(width.saturating_sub(1))
        } else {
            0
        };
        Area {
            x: panel,
            y: 0,
            width: width - panel,
            height: self.config.height,
        }
    }

    /// The expression list's width in logical pixels, as dragged, kept
    /// inside what the window can fit.
    fn list_width(&self) -> f64 {
        list_width(&self.window, self.docs.panel_width)
    }

    /// Puts the panel where the view, the reference and the list width say,
    /// and tells the list its width (which a small window may have clamped).
    fn place_panel(&self) {
        if let Some(webview) = &self.webview {
            let _ = webview.set_bounds(panel_bounds(
                &self.window,
                self.doc_view,
                self.reference_open,
                self.docs.panel_width,
            ));
        }
        if self.panel_ready {
            let size = self
                .window
                .inner_size()
                .to_logical::<f64>(self.window.scale_factor());
            let max = (size.width - GRAPH_MIN_WIDTH).max(PANEL_MIN_WIDTH);
            self.run_script(&format!(
                "window.panel.setListWidth({}, {})",
                self.list_width(),
                max
            ));
        }
    }

    fn cursor_in_graph(&self) -> Option<(f64, f64)> {
        let c = self.cursor?;
        let area = self.graph_area();
        let x = c.x - area.x as f64;
        (x >= 0.0).then_some((x, c.y))
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return; // Minimised.
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.gpu.device, &self.config);
        self.place_panel();
        let area = self.graph_area();
        self.viewport.resize(area.width as f64, area.height as f64);
        self.view3.resize(area.width as f64, area.height as f64);
        self.window.request_redraw();
    }

    fn three_d(&self) -> bool {
        self.engine.mode == Mode::ThreeD
    }

    /// The graph's mode and 3D view, for saving.
    fn space(&self) -> Space {
        Space {
            three_d: self.three_d(),
            geometry: self.engine.geometry,
            physics: self.engine.physics,
            view: Some(BoxView::of(&self.view3)),
            settings: self.engine.grid.clone(),
        }
    }

    /// Switches between a flat graph and a 3D one. The rows stay as they
    /// are and are read again for the new mode.
    fn set_mode(&mut self, three_d: bool) {
        self.set_mode_named(if three_d { "3d" } else { "2d" });
    }

    /// Switches to "2d", "3d" or "geometry" (a flat graph with geometry's
    /// tools, as desmos.com/geometry).
    fn set_mode_named(&mut self, mode: &str) {
        let three_d = mode == "3d";
        let geometry = mode == "geometry";
        let physics = mode == "physics";
        self.engine.mode = if three_d { Mode::ThreeD } else { Mode::Flat };
        self.engine.geometry = geometry;
        self.engine.physics = physics;
        if !geometry && !physics {
            self.geo_tool = false;
        }
        self.doc.mode_changed(three_d);
        self.doc.geometry_changed(geometry);
        self.doc.physics_changed(physics);
        self.update_title();
        self.run_script(&format!("window.engine.mode('{mode}')"));
        if self.rows_received {
            let results = self.engine.update(&self.rows);
            self.show_analysis(results);
        }
        self.window.request_redraw();
    }

    /// Takes the mode and 3D view of a graph being opened.
    fn apply_space(&mut self, space: Space) {
        let area = self.graph_area();
        self.view3 = View3::new(area.width as f64, area.height as f64);
        if let Some(view) = space.view {
            view.apply(&mut self.view3);
        }
        self.glide = None;
        self.trace3 = None;
        self.show_settings(space.settings);
        self.set_mode_named(if space.three_d {
            "3d"
        } else if space.geometry {
            "geometry"
        } else if space.physics {
            "physics"
        } else {
            "2d"
        });
    }

    /// Takes the wrench menu's settings and shows them in the panel. The
    /// rows are read again by whoever changes the mode or rows next, or
    /// here when degree mode changed.
    fn show_settings(&mut self, settings: graph_core::GridSettings) {
        // Degrees change every value, and the axis steps are read with the
        // rows.
        let reread = settings.degrees != self.engine.grid.degrees
            || settings.axes != self.engine.grid.axes
            || settings.random_seed != self.engine.grid.random_seed;
        self.doc.settings_changed(&settings);
        let json = files::settings_json(&settings);
        // Clip to box decides how far the 3D view reaches, for clicks and
        // drags as much as for drawing.
        self.view3.set_clip(settings.clip_box);
        if let Some(g) = &mut self.glide {
            g.from.set_clip(settings.clip_box);
            g.to.set_clip(settings.clip_box);
        }
        self.engine.grid = settings;
        self.sync_axes();
        self.run_script(&format!("window.engine.settings({json})"));
        if reread && self.rows_received {
            let results = self.engine.update(&self.rows);
            self.show_analysis(results);
        }
        self.window.request_redraw();
    }

    fn cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        let previous = self.cursor;
        self.cursor = Some(position);
        let Some((x, y)) = self.cursor_in_graph() else {
            return;
        };
        let scale = self.window.scale_factor();
        if !self.dragging {
            let over = self.button_at([x, y]);
            if over != self.hover_button {
                self.hover_button = over;
                self.window.request_redraw();
            }
        }
        if self.three_d() {
            if !self.dragging || self.press3.is_none() {
                // A pointer over what a press would act on.
                let pointer = self.hover_button.is_some()
                    || interact3::grab(&self.engine, &self.view3, [x, y], scale).is_some();
                self.window.set_cursor(if pointer {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
                return;
            }
            let Some(previous) = previous else { return };
            let Some(press) = &mut self.press3 else {
                return;
            };
            let slop = CLICK_SLOP_PX * scale;
            if !press.moved {
                if (position.x - press.at.x).hypot(position.y - press.at.y) < slop {
                    return;
                }
                press.moved = true;
            }
            // A point made of sliders follows the mouse: across, or up and
            // down with Shift held.
            if let Some(drag) = &press.drag {
                let vertical = self.modifiers.shift_key();
                if let Some(to) = interact3::drag_to(&self.view3, drag, [x, y], vertical) {
                    let set = interact3::slider_values(drag, to);
                    self.apply(Effect::SetSliders(set));
                }
                return;
            }
            // Dragging turns the box; with Shift held it slides.
            let (dx, dy) = (position.x - previous.x, position.y - previous.y);
            self.glide = None;
            if self.engine.grid.lock_viewport {
                return;
            }
            if self.modifiers.shift_key() {
                self.view3.pan_px(dx, dy);
            } else {
                self.view3.turn_px(dx, dy);
            }
            self.window.request_redraw();
            return;
        }
        let effect = self.interact.moved(&self.engine, &self.viewport, [x, y]);
        let pointer = self.hover_button.is_some()
            || self
                .interact
                .over_something(&self.engine, &self.viewport, [x, y]);
        self.window.set_cursor(if pointer {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        });
        if effect == Effect::Pan && !self.engine.grid.lock_viewport {
            if let (true, Some(previous)) = (self.dragging, previous) {
                self.viewport
                    .pan_px(position.x - previous.x, position.y - previous.y);
                self.window.request_redraw();
            }
            return;
        }
        self.apply(effect);
    }

    fn mouse_button(&mut self, pressed: bool) {
        if !pressed {
            self.dragging = false;
            self.interact.release();
            // A press that didn't move is a click on whatever is there.
            if let Some(press) = self.press3.take() {
                if !press.moved && press.drag.is_none() && self.three_d() {
                    self.click_3d(press.at);
                }
            }
            return;
        }
        let Some((x, y)) = self.cursor_in_graph() else {
            return;
        };
        // Take keyboard focus back from the panel, as clicking the graph
        // does in Desmos.
        if let Some(webview) = &self.webview {
            let _ = webview.focus_parent();
        }
        if let Some(button) = self.button_at([x, y]) {
            self.press_button(button);
            return;
        }
        if self.three_d() {
            let scale = self.window.scale_factor();
            let drag = interact3::grab(&self.engine, &self.view3, [x, y], scale);
            if let Some(d) = &drag {
                self.trace3 = None;
                self.apply(Effect::Select(d.row));
            }
            self.press3 = self.cursor.map(|at| Press3 {
                at,
                moved: false,
                drag,
            });
            self.dragging = true;
            return;
        }
        self.interact.scale = self.window.scale_factor();
        // A geometry tool builds objects from clicks instead.
        if self.geo_tool && (self.engine.geometry || self.engine.physics) {
            let reach = GEO_REACH_PX * self.window.scale_factor();
            let hit = self.engine.geometry_hit(&self.viewport, [x, y], reach);
            // Round to about a pixel, as dragged points are.
            let [ux, uy] = self.viewport.local_units(hit.at[0], hit.at[1]);
            let round = |v: f64, units: f64| {
                let k = 10f64.powi((-units.log10()).ceil().clamp(0.0, 12.0) as i32);
                (v * k).round() / k
            };
            let reply = serde_json::json!({
                "x": round(hit.at[0], ux),
                "y": round(hit.at[1], uy),
                "point": hit.point,
                "object": hit.object,
                "t": hit.t.map(|t| (t * 1e4).round() / 1e4),
            });
            self.run_script(&format!("window.engine.geoClick({reply})"));
            return;
        }
        let effect = self.interact.press(&self.engine, &self.viewport, [x, y]);
        self.dragging = true;
        self.apply(effect);
    }

    /// Carries out what a mouse event asked for.
    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::None | Effect::Pan => return,
            Effect::Redraw => {}
            Effect::Select(row) => {
                if self.engine.selected != Some(row) {
                    self.engine.selected = Some(row);
                    self.interact.selection_changed();
                }
                self.run_script(&format!("window.engine.select({row})"));
            }
            Effect::Deselect => {
                self.engine.selected = None;
                self.interact.selection_changed();
                self.run_script("window.engine.select(null)");
            }
            Effect::SetSliders(values) => {
                let pairs: Vec<String> = values
                    .iter()
                    .map(|(row, v)| format!("[{row},{v}]"))
                    .collect();
                self.run_script(&format!("window.engine.setSliders([{}])", pairs.join(",")));
            }
            Effect::MovePoint(row, [x, y]) => {
                self.run_script(&format!("window.engine.movePoint({row},{x},{y})"));
            }
            Effect::Glide(row, t) => {
                self.run_script(&format!("window.engine.glide({row},{t})"));
            }
            Effect::SetSeeds(row, latex) => {
                let latex = serde_json::Value::String(latex).to_string();
                self.run_script(&format!("window.engine.setSeeds({row},{latex})"));
            }
        }
        self.window.request_redraw();
    }

    fn zoom(&mut self, factor: f64) {
        // Desmos's "Lock viewport" setting.
        if self.engine.grid.lock_viewport {
            return;
        }
        if self.three_d() {
            // About the box's centre, not toward the mouse. Shift zooms z
            // alone, Alt x and y alone. A 3D fractal is the exception: the
            // box closes in on its surface under the mouse, so the view
            // moves toward it rather than cutting through it.
            let one_axis = self.modifiers.shift_key() || self.modifiers.alt_key();
            let (at, factor) = if one_axis {
                ([0.0; 3], factor)
            } else {
                let area = self.graph_area();
                let px = self
                    .cursor_in_graph()
                    .unwrap_or((area.width as f64 / 2.0, area.height as f64 / 2.0));
                self.engine
                    .zoom_3d_target(&self.view3, [px.0, px.1], factor)
            };
            let factors = if self.modifiers.shift_key() {
                [1.0, 1.0, factor]
            } else if self.modifiers.alt_key() {
                [factor, factor, 1.0]
            } else {
                [factor; 3]
            };
            self.glide = None;
            self.view3.zoom_about(at, factors);
            self.window.request_redraw();
            return;
        }
        let area = self.graph_area();
        // Zoom around the cursor, or the centre when it is over the panel.
        let (x, y) = self
            .cursor_in_graph()
            .unwrap_or((area.width as f64 / 2.0, area.height as f64 / 2.0));
        self.viewport.zoom_at(x, y, factor);
        self.window.request_redraw();
    }

    /// The corner button at graph-area pixel `at`.
    fn button_at(&self, at: [f64; 2]) -> Option<Button> {
        let area = self.graph_area();
        let home = if self.three_d() {
            !self.view3.is_home()
        } else {
            !self.is_home_2d()
        };
        let scale = self.window.scale_factor() as f32;
        controls::button_at(area.width as f32, scale, home, at)
    }

    /// The flat graph's starting view at this size: -10 to 10 across.
    fn home_2d(&self) -> Viewport {
        let mut home = Viewport::new(self.viewport.width_px, self.viewport.height_px);
        home.y_scale = self.viewport.y_scale;
        home.set_log(self.viewport.log);
        home
    }

    fn is_home_2d(&self) -> bool {
        let home = self.home_2d();
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()));
        near(self.viewport.center[0], home.center[0])
            && near(self.viewport.center[1], home.center[1])
            && near(self.viewport.units_per_px, home.units_per_px)
    }

    /// Zoom in, zoom out or Home, from a corner button or a key.
    fn press_button(&mut self, button: Button) {
        if self.three_d() {
            let to = match button {
                Button::ZoomIn | Button::ZoomOut => {
                    let factor = if button == Button::ZoomIn {
                        BUTTON_ZOOM
                    } else {
                        1.0 / BUTTON_ZOOM
                    };
                    let mut to = self.glide.as_ref().map_or(self.view3, |g| g.to);
                    // Toward a 3D fractal's surface in the middle of the view.
                    let middle = [to.width_px / 2.0, to.height_px / 2.0];
                    let (at, factor) = self.engine.zoom_3d_target(&to, middle, factor);
                    to.zoom_about(at, [factor; 3]);
                    to
                }
                Button::Home => self.view3.home(),
            };
            self.glide_to(to);
            return;
        }
        let area = self.graph_area();
        let (cx, cy) = (area.width as f64 / 2.0, area.height as f64 / 2.0);
        match button {
            Button::ZoomIn => self.viewport.zoom_at(cx, cy, BUTTON_ZOOM),
            Button::ZoomOut => self.viewport.zoom_at(cx, cy, 1.0 / BUTTON_ZOOM),
            Button::Home => {
                self.engine.anchor = None;
                self.viewport = self.home_2d();
            }
        }
        self.window.request_redraw();
    }

    /// Moves the 3D camera smoothly to `to`.
    fn glide_to(&mut self, mut to: View3) {
        to.resize(self.view3.width_px, self.view3.height_px);
        to.reach = self.view3.reach;
        self.glide = Some(Glide {
            from: self.view3,
            to,
            start: Instant::now(),
        });
        self.window.request_redraw();
    }

    /// Turns the box for Spin and moves it along a glide. Says whether it
    /// is still moving, so another frame is wanted.
    fn move_camera(&mut self) -> bool {
        let now = Instant::now();
        let mut moving = false;
        if let Some(speed) = self.spin {
            // Long pauses (the window hidden) don't jump the box round.
            let dt = now.duration_since(self.spun_at).as_secs_f64().min(0.1);
            let turn = speed * dt;
            self.view3.turn(turn, 0.0);
            if let Some(g) = &mut self.glide {
                g.from.turn(turn, 0.0);
                g.to.turn(turn, 0.0);
            }
            moving = true;
        }
        self.spun_at = now;
        if let Some(g) = &self.glide {
            let t = now.duration_since(g.start).as_secs_f64() / GLIDE_TIME.as_secs_f64();
            // Eased in and out.
            let eased = if t >= 1.0 {
                1.0
            } else {
                t * t * (3.0 - 2.0 * t)
            };
            let (w, h) = (self.view3.width_px, self.view3.height_px);
            self.view3 = g.from.toward_view(&g.to, eased);
            self.view3.resize(w, h);
            if t >= 1.0 {
                self.glide = None;
            } else {
                moving = true;
            }
        }
        moving
    }

    /// A click on a 3D graph: select what it landed on and show its
    /// coordinates, or clear the selection on empty space.
    fn click_3d(&mut self, at: PhysicalPosition<f64>) {
        let area = self.graph_area();
        let px = [at.x - area.x as f64, at.y];
        let scale = self.window.scale_factor();
        match interact3::pick(&self.engine, &self.view3, px, scale) {
            Some(hit) => {
                self.trace3 = Some(interact3::Trace {
                    hit,
                    generation: self.engine.generation,
                });
                self.apply(Effect::Select(hit.row));
            }
            None => {
                self.trace3 = None;
                if self.engine.selected.is_some() {
                    self.apply(Effect::Deselect);
                }
            }
        }
        self.window.request_redraw();
    }

    /// A key pressed while the graph has the keyboard: + and - zoom, and
    /// in 3D the arrows turn the box and Esc clears the trace.
    fn graph_key(&mut self, key: &Key) {
        match key {
            Key::Character(c) if c == "+" || c == "=" => self.press_button(Button::ZoomIn),
            Key::Character(c) if c == "-" || c == "_" => self.press_button(Button::ZoomOut),
            Key::Named(named) if self.three_d() => {
                let (yaw, pitch) = match named {
                    NamedKey::ArrowLeft => (KEY_TURN, 0.0),
                    NamedKey::ArrowRight => (-KEY_TURN, 0.0),
                    NamedKey::ArrowUp => (0.0, KEY_TURN),
                    NamedKey::ArrowDown => (0.0, -KEY_TURN),
                    NamedKey::Escape => {
                        self.trace3 = None;
                        self.window.request_redraw();
                        return;
                    }
                    _ => return,
                };
                self.glide = None;
                self.view3.turn(yaw, pitch);
                self.window.request_redraw();
            }
            _ => {}
        }
    }

    /// Shows the box's range in the wrench menu's fields while it is open:
    /// at once when `now`, or else no more often than `BOUNDS_INTERVAL`.
    fn show_bounds(&mut self, now: bool) {
        if !self.settings_open || !self.panel_ready {
            self.bounds_due = None;
            return;
        }
        let bounds = self.bounds_now();
        if !now && self.bounds_shown == Some(bounds) {
            return;
        }
        let due = self.bounds_at + BOUNDS_INTERVAL;
        if !now && Instant::now() < due {
            self.bounds_due = Some(due);
            return;
        }
        self.bounds_due = None;
        self.bounds_shown = Some(bounds);
        self.bounds_at = Instant::now();
        let json = serde_json::json!({
            "xmin": bounds[0][0], "xmax": bounds[0][1],
            "ymin": bounds[1][0], "ymax": bounds[1][1],
            "zmin": bounds[2][0], "zmax": bounds[2][1],
        });
        self.run_script(&format!("window.engine.bounds3({json})"));
    }

    /// What the view shows along each axis: the 3D box's range, or the
    /// flat graph's edges (z left at 0 to 0).
    fn bounds_now(&self) -> [[f64; 2]; 3] {
        if self.three_d() {
            return self.view3.bounds();
        }
        let vp = &self.viewport;
        let a = vp.to_world(0.0, vp.height_px);
        let b = vp.to_world(vp.width_px, 0.0);
        [[a[0], b[0]], [a[1], b[1]], [0.0, 0.0]]
    }

    /// The flat graph's x and y range typed in the wrench menu, as Desmos's
    /// graph settings take them: each axis shows exactly that range.
    fn set_bounds_2d(&mut self, typed: &serde_json::Value) {
        if self.viewport.any_log() {
            return;
        }
        let read = |key: &str| typed[key].as_str().and_then(interact3::constant);
        let now = self.bounds_now();
        let x = match (read("xmin"), read("xmax")) {
            (Some(lo), Some(hi)) if lo < hi => [lo, hi],
            _ => now[0],
        };
        let y = match (read("ymin"), read("ymax")) {
            (Some(lo), Some(hi)) if lo < hi => [lo, hi],
            _ => now[1],
        };
        if [x, y] == [now[0], now[1]] {
            return;
        }
        let vp = &mut self.viewport;
        self.engine.anchor = None;
        vp.center = [(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0];
        vp.units_per_px = (x[1] - x[0]) / vp.width_px;
        vp.y_scale = (y[1] - y[0]) / vp.height_px / vp.units_per_px;
        self.bounds_shown = Some(self.bounds_now());
        self.window.request_redraw();
    }

    /// The wrench menu's range fields, as typed: each axis whose low and
    /// high are numbers, low below high, shows that range.
    fn set_bounds_3d(&mut self, typed: &serde_json::Value) {
        if !self.three_d() {
            return self.set_bounds_2d(typed);
        }
        let mut changed = false;
        for (axis, name) in ["x", "y", "z"].iter().enumerate() {
            let read = |end: &str| {
                typed[format!("{name}{end}")]
                    .as_str()
                    .and_then(interact3::constant)
            };
            if let (Some(lo), Some(hi)) = (read("min"), read("max")) {
                let before = self.view3.bounds()[axis];
                if before != [lo, hi] && self.view3.set_bounds(axis, lo, hi) {
                    changed = true;
                }
            }
        }
        if changed {
            self.glide = None;
            // The menu keeps what was typed rather than an echo of it.
            self.bounds_shown = Some(self.view3.bounds());
            self.window.request_redraw();
        }
    }

    fn render(&mut self) {
        // The document covers the graph, so there is nothing to draw.
        if self.doc_view {
            return;
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.gpu.device, &self.config);
                self.window.request_redraw();
                return;
            }
            _ => return,
        };
        let start = Instant::now();
        let scale = self.window.scale_factor() as f32;
        if self.three_d() {
            let moving = self.move_camera();
            let changed = moving || self.dragging || self.drawn_view3 != Some(self.view3);
            self.drawn_view3 = Some(self.view3);
            self.draft_fractals(changed);
            self.draft_meshes(changed);
            let view = frame.texture.create_view(&Default::default());
            let size = (self.config.width, self.config.height);
            let area = self.graph_area();
            // Over the box: the trace point and the corner buttons.
            let mut extra = Vec::new();
            interact3::follow(&self.engine, &mut self.trace3);
            if let Some(trace) = &self.trace3 {
                if let Some(at) = interact3::trace_px(&self.view3, trace) {
                    graph_core::scene::trace_mark_px(
                        [at[0] as f32, at[1] as f32],
                        [area.width as f32, area.height as f32],
                        scale,
                        trace.hit.color,
                        &interact3::trace_text(&self.view3, trace.hit.at),
                        &mut self.text,
                        &mut extra,
                    );
                }
            }
            // A recording shows the graph without the corner buttons.
            if self.recording.is_none() {
                controls::draw_controls(
                    area.width as f32,
                    scale,
                    !self.view3.is_home(),
                    self.hover_button,
                    &mut extra,
                );
            }
            let (gpu, renderer, renderer3) = (&self.gpu, &mut self.renderer, &mut self.renderer3);
            let mut scene_time = Duration::ZERO;
            let vertices = self.engine.with_frame_3d(
                &self.view3,
                scale,
                &mut self.text,
                &extra,
                |frame, overlay, text| {
                    scene_time = start.elapsed();
                    renderer.draw_3d(gpu, &view, size, area, frame, overlay, text, renderer3);
                    frame
                        .surfaces
                        .iter()
                        .map(|m| m.indices.len())
                        .sum::<usize>()
                },
            );
            self.capture(&frame.texture);
            self.present(frame, start, scene_time, vertices);
            self.show_bounds(false);
            self.show_sims();
            if self.engine.has_draft_meshes() {
                let due = Instant::now() + SMOOTH_AFTER;
                self.smooth_due = Some(self.smooth_due.map_or(due, |d| d.max(due)));
            }
            if moving || self.engine.animating() {
                self.window.request_redraw();
            }
            return;
        }
        self.interact.scale = scale as f64;
        self.show_bounds(false);
        let changed = self.dragging || self.drawn_view != Some(self.viewport);
        self.drawn_view = Some(self.viewport);
        self.draft_fractals(changed);
        self.settle_anchor();
        // Extreme zoom's deep views show only fractals: the grid, axes and
        // other rows can't be placed that finely.
        let anchored = self.engine.anchor.is_some();
        let marks = self.interact.marks(&self.engine, &self.viewport);
        let (viewport, text, lines) = (&self.viewport, &mut self.text, &mut self.lines);
        let mut scene = if anchored {
            graph_core::Scene {
                vertices: Vec::new(),
                grid_after: 0,
                shade_after: 0,
            }
        } else {
            self.engine
                .with_plot_marks(viewport, scale, &marks, |plot| {
                    build_scene_cached(viewport, scale, plot, text, lines)
                })
        };
        if self.recording.is_none() {
            controls::draw_controls(
                self.viewport.width_px as f32,
                scale,
                !self.is_home_2d(),
                self.hover_button,
                &mut scene.vertices,
            );
        }
        let scene_time = start.elapsed();

        let view = frame.texture.create_view(&Default::default());
        let size = (self.config.width, self.config.height);
        let area = self.graph_area();
        // The shader works in target pixels, so the graph area's offset is
        // folded into the world position of the target's own first pixel.
        let origin = self.viewport.to_world(-(area.x as f64), 0.0);
        let mut shadings = self.engine.shadings(
            self.viewport.screen_to_paper(-(area.x as f64), 0.0),
            [self.viewport.units_per_px, self.viewport.y_units_per_px()],
            self.viewport.log,
            scale,
        );
        if anchored {
            shadings.clear();
        }
        let fractals = self
            .engine
            .fractals(origin, self.viewport.units_per_px, size);
        self.renderer.draw_scene(
            &self.gpu,
            &view,
            size,
            area,
            &scene,
            &self.text,
            &shadings,
            &fractals,
            &mut self.shader,
        );
        self.capture(&frame.texture);
        self.present(frame, start, scene_time, scene.vertices.len());
        self.show_sims();
        // Particles drift along vector fields' flow lines, and simulations
        // play.
        if self.engine.animating() {
            self.window.request_redraw();
        }
    }

    /// Tells the panel where each simulation has got to, ten times a
    /// second at most, and whenever that changes once it stops.
    fn show_sims(&mut self) {
        if self.engine.sims.is_empty() && self.sim_shown.0.is_empty() {
            return;
        }
        let status = self.engine.sim_status().to_string();
        let due = self
            .sim_shown
            .1
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(100));
        if status != self.sim_shown.0 && (due || !self.engine.animating()) {
            self.run_script(&format!("window.pdeStatus && window.pdeStatus({status})"));
            self.sim_shown = (status, Some(Instant::now()));
        }
    }

    /// Shows a drawn frame and, now and then, its timings in the panel.
    fn present(
        &mut self,
        frame: wgpu::SurfaceTexture,
        start: Instant,
        scene_time: Duration,
        vertices: usize,
    ) {
        self.window.pre_present_notify();
        self.gpu.queue.present(frame);
        self.frames += 1;
        if self.smoke_test && self.rows_received {
            self.play_frames.push(Instant::now());
        }

        if self.panel_ready && self.last_stats.elapsed() >= STATS_INTERVAL {
            self.last_stats = Instant::now();
            self.run_script(&format!(
                "window.engine.stats({:.3}, {:.3}, {}, {:.3})",
                scene_time.as_secs_f64() * 1000.0,
                start.elapsed().as_secs_f64() * 1000.0,
                vertices,
                self.update_time.as_secs_f64() * 1000.0
            ));
        }
    }

    /// What the GIF and video box needs: the sliders it can sweep, the
    /// graph's size and how wide the view is.
    fn record_info(&mut self) {
        let area = self.graph_area();
        let vp = self.saved_viewport();
        let format_ok = capture_format(self.config.format).is_some()
            && self
                .surface
                .get_capabilities(&self.gpu.adapter)
                .usages
                .contains(wgpu::TextureUsages::COPY_SRC);
        let name = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "graph".into());
        let info = serde_json::json!({
            "threeD": self.three_d(),
            "sliders": record::sliders(&self.rows, &self.engine),
            "width": area.width,
            "height": area.height,
            "scale": self.window.scale_factor(),
            "viewWidth": if self.three_d() {
                2.0 * self.view3.half[0]
            } else {
                vp.units_per_px * vp.width_px
            },
            "homeWidth": if self.three_d() {
                2.0 * self.view3.home().half[0]
            } else {
                let home = self.home_2d();
                home.units_per_px * home.width_px
            },
            "extreme": self.engine.grid.extreme_zoom,
            "canRecord": format_ok,
            "busy": self.recording.is_some()
                || self.export.as_ref().is_some_and(|j| !j.done.load(std::sync::atomic::Ordering::Relaxed)),
            "name": name,
        });
        self.run_script(&format!("window.recorder && window.recorder.info({info})"));
    }

    /// Asks where to save, then starts an export (or a recording).
    fn record_start(&mut self, value: &serde_json::Value) {
        let busy = self.recording.is_some()
            || self
                .export
                .as_ref()
                .is_some_and(|j| !j.done.load(std::sync::atomic::Ordering::Relaxed));
        if busy {
            return;
        }
        self.flush_rows();
        let format = record::Format::named(value["format"].as_str().unwrap_or("gif"));
        let stem = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "graph".into());
        let folder = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(documents_dir);
        let start = folder.join(format!("{stem}.{}", format.extension()));
        let Some(mut path) = dialogs::save_video(&self.window, &start, format.extension()) else {
            self.run_script(
                "window.recorder && window.recorder.done({cancelled: true, unasked: true})",
            );
            return;
        };
        if record::Format::of(&path) != Some(format) {
            path.set_extension(format.extension());
        }
        let fps = value["fps"].as_f64().unwrap_or(30.0);
        let proxy = self.proxy.clone();
        let report = move |script: String| {
            let _ = proxy.send_event(UserEvent::Script(script));
        };
        let area = self.graph_area();
        if value["motion"]["kind"] == "live" {
            match record::Recording::start(path, format, area.width, area.height, fps, report) {
                Ok(rec) => {
                    self.config.usage |= wgpu::TextureUsages::COPY_SRC;
                    self.surface.configure(&self.gpu.device, &self.config);
                    let padded = (area.width * 4).div_ceil(256) * 256;
                    let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("recording readback"),
                        size: (padded * area.height) as u64,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    });
                    self.capture = Some((buffer, padded));
                    self.recording = Some(rec);
                    self.run_script("window.recorder && window.recorder.recording(true)");
                    self.window.request_redraw();
                }
                Err(e) => {
                    let e = serde_json::json!({ "error": e });
                    self.run_script(&format!("window.recorder && window.recorder.done({e})"));
                }
            }
            return;
        }
        let motion = match record::Motion::from_json(&value["motion"]) {
            Ok(m) => m,
            Err(e) => {
                let e = serde_json::json!({ "error": e });
                self.run_script(&format!("window.recorder && window.recorder.done({e})"));
                return;
            }
        };
        let custom = value["size"][0].as_u64().zip(value["size"][1].as_u64());
        let (width, height, scale) = match custom {
            Some((w, h)) => {
                let (w, h) = (w.clamp(16, 4096) as u32, h.clamp(16, 4096) as u32);
                (w, h, (w.min(h) as f32 / 720.0).clamp(1.0, 3.0))
            }
            None => (area.width, area.height, self.window.scale_factor() as f32),
        };
        let job = record::Job {
            graph: record::Graph {
                rows: self.rows.clone(),
                grid: self.engine.grid.clone(),
                mode: self.engine.mode,
                geometry: self.engine.geometry,
                viewport: self.viewport,
                anchor: self.engine.anchor.clone(),
                view3: self.view3,
                scale,
            },
            motion,
            path,
            format,
            width,
            height,
            fps,
            seconds: value["seconds"].as_f64().unwrap_or(4.0),
        };
        self.export = Some(record::start(&self.gpu, job, report));
    }

    /// Ends a recording: its file is finished in the background.
    fn record_stop(&mut self) {
        let Some(rec) = self.recording.take() else {
            return;
        };
        rec.stop();
        self.capture = None;
        self.config.usage.remove(wgpu::TextureUsages::COPY_SRC);
        self.surface.configure(&self.gpu.device, &self.config);
        self.run_script("window.recorder && window.recorder.recording(false)");
        self.window.request_redraw();
    }

    /// While recording, reads the graph's part of the frame just drawn
    /// back from the GPU and hands it to the recording.
    fn capture(&mut self, texture: &wgpu::Texture) {
        let Some(size) = self.recording.as_ref().map(|r| (r.width, r.height)) else {
            return;
        };
        let area = self.graph_area();
        if (area.width, area.height) != size {
            // A recording keeps one size: resizing the window ends it.
            self.record_stop();
            self.run_script(
                "window.recorder && window.recorder.note('The window changed size, so the recording stopped there.')",
            );
            return;
        }
        let (Some(rec), Some((buffer, padded))) = (&self.recording, &self.capture) else {
            return;
        };
        let Some(swap) = capture_format(self.config.format) else {
            return;
        };
        let (width, height, padded) = (rec.width, rec.height, *padded);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: area.x,
                    y: area.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| ());
        if self
            .gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .is_err()
        {
            return;
        }
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        if let Ok(data) = slice.get_mapped_range() {
            for row in data.chunks(padded as usize) {
                pixels.extend_from_slice(&row[..(width * 4) as usize]);
            }
        }
        buffer.unmap();
        if pixels.len() != (width * height * 4) as usize {
            return;
        }
        for px in pixels.chunks_exact_mut(4) {
            if swap {
                px.swap(0, 2);
            }
            px[3] = 255;
        }
        rec.frame(pixels);
    }

    /// Has the engine read the rows the panel last sent, if it hasn't
    /// yet. Anything that reads the engine's results calls this first.
    fn flush_rows(&mut self) {
        if !self.rows_pending {
            return;
        }
        self.rows_pending = false;
        let start = Instant::now();
        let results = self.engine.update(&self.rows);
        self.update_time = start.elapsed();
        self.show_analysis(results);
        self.window.request_redraw();
    }

    fn on_panel_message(&mut self, message: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(message) else {
            return;
        };
        // Other messages see the engine as the panel left it.
        if value["type"] != "rows" {
            self.flush_rows();
        }
        match value["type"].as_str() {
            Some("ready") => {
                self.panel_ready = true;
                crate::giac::warm_up();
                self.place_panel();
                let info = format!(
                    "{}, {}x MSAA",
                    self.gpu.describe(),
                    self.renderer.sample_count()
                );
                let info = serde_json::to_string(&info).unwrap_or_default();
                self.run_script(&format!("window.engine.info({info})"));
                if self.smoke_test {
                    // Add a slider and play it, so the report shows the frame
                    // rate while the graph animates.
                    self.run_script("window.engine.demo()");
                } else if let Some(path) = self.open_on_start.take() {
                    self.open_path(path);
                } else {
                    self.restore();
                }
                self.update_title();
                self.window.request_redraw();
            }
            Some("select") => {
                let row = value["id"].as_u64();
                if self.engine.selected != row {
                    self.engine.selected = row;
                    self.interact.selection_changed();
                    self.window.request_redraw();
                }
            }
            Some("paste") => {
                let text = value["text"].as_str().unwrap_or_default().to_owned();
                self.paste(&text);
            }
            // A geometry tool is chosen (or Select, which is none): clicks
            // on the graph go to the panel to build objects.
            Some("geoTool") => {
                self.geo_tool = value["on"].as_bool().unwrap_or(false);
            }
            Some("mode") => {
                let mode = value["mode"].as_str().unwrap_or("2d");
                let now = if self.three_d() {
                    "3d"
                } else if self.engine.geometry {
                    "geometry"
                } else if self.engine.physics {
                    "physics"
                } else {
                    "2d"
                };
                if mode != now {
                    self.set_mode_named(mode);
                    if !self.smoke_test && self.autosave_due.is_none() {
                        self.autosave_due = Some(Instant::now() + AUTOSAVE_DELAY);
                    }
                }
            }
            // The wrench menu opened or closed: its 3D range fields follow
            // the box while it is open.
            Some("settingsOpen") => {
                self.settings_open = value["open"] == true;
                self.bounds_shown = None;
                self.show_bounds(true);
            }
            // The wrench menu's 3D range fields, as typed.
            Some("bounds3") => self.set_bounds_3d(&value["bounds"]),
            // The wrench menu's view buttons: Default, Top, Front, Side.
            Some("facing") => {
                if let Some(facing) = value["facing"].as_str().and_then(Facing::named) {
                    let to = self.glide.as_ref().map_or(self.view3, |g| g.to);
                    self.glide_to(to.facing(facing));
                }
            }
            // The wrench menu's Spin, and its speed (1 is the usual).
            Some("spin") => {
                let speed = value["speed"]
                    .as_f64()
                    .filter(|s| s.is_finite())
                    .unwrap_or(1.0);
                self.spin = (value["on"] == true).then_some(SPIN_SPEED * speed);
                self.spun_at = Instant::now();
                self.window.request_redraw();
            }
            // The wrench menu's "Zoom to fit" for the normal helper.
            Some("fitNormal") => self.fit_normal(),
            // Desmos's Zoom Fit (Shift+Alt+Z): every point and polygon in view.
            Some("zoomFit") => self.zoom_fit(),
            // Desmos's Zoom Square: one unit as tall as it is wide.
            Some("zoomSquare") => {
                if !self.three_d() {
                    self.viewport.y_scale = 1.0;
                    self.window.request_redraw();
                }
            }
            // The wrench menu.
            Some("settings") => {
                let settings = files::settings_from(&value["settings"]);
                if settings != self.engine.grid {
                    // Turning an axis log (or back) keeps about the same
                    // stretch of the world in view.
                    self.unanchor();
                    self.viewport.set_log(settings.log_axes());
                    self.show_settings(settings);
                    if self.block_edit.is_some() {
                        let reply = serde_json::json!({
                            "rows": self.rows,
                            "settings": value["settings"],
                            "done": false,
                        });
                        self.doc_reply("graphEdited", reply);
                    } else {
                        self.update_title();
                        if !self.smoke_test && self.autosave_due.is_none() {
                            self.autosave_due = Some(Instant::now() + AUTOSAVE_DELAY);
                        }
                    }
                }
            }
            Some("exportDesmos") => {
                let (state, warnings) =
                    files::to_desmos(&self.rows, &self.saved_viewport(), &self.space());
                let reply = serde_json::json!({
                    "state": state.to_string(),
                    "threeD": self.three_d(),
                    "warnings": warnings,
                });
                self.run_script(&format!("window.engine.exported({reply})"));
            }
            Some(command @ ("new" | "open" | "save" | "saveAs")) => {
                let command = command.to_owned();
                self.file_command(&command);
            }
            Some("reference") => {
                self.reference_open = value["open"] == true;
                self.place_panel();
            }
            // The divider on the list's edge was dragged (or double-clicked
            // back to the default). The graph follows live; the width is
            // remembered once the drag ends.
            // Solve's complex letters were chosen: the default for graphs
            // and documents that haven't chosen their own.
            Some("complexDefault") => {
                self.docs.complex = value["value"].clone();
                self.remember_docs();
            }
            Some("recordInfo") => self.record_info(),
            Some("recordStart") => self.record_start(&value),
            Some("recordCancel") => {
                if let Some(job) = &self.export {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Some("recordStop") => self.record_stop(),
            Some("recordOpen") => {
                if let Some(path) = value["path"].as_str() {
                    open_file(std::path::Path::new(path));
                }
            }
            Some("listWidth") => {
                if let Some(width) = value["width"].as_f64().filter(|w| w.is_finite()) {
                    self.docs.panel_width = Some(list_width(&self.window, Some(width)));
                    self.place_panel();
                    let area = self.graph_area();
                    self.viewport.resize(area.width as f64, area.height as f64);
                    self.view3.resize(area.width as f64, area.height as f64);
                    self.window.request_redraw();
                }
                if value["done"] == true {
                    self.remember_docs();
                }
            }
            Some("view") => {
                let doc_view = value["view"] == "doc";
                if doc_view && self.block_edit.is_some() {
                    self.end_block_edit(true);
                } else {
                    self.set_view(doc_view);
                }
            }
            // A graph block drawn for the page.
            Some("docGraph") => {
                let reply = match headless::block_image(&self.gpu, &mut self.text, &value) {
                    Ok(png) => {
                        serde_json::json!({ "id": value["id"], "seq": value["seq"], "png": png })
                    }
                    Err(e) => {
                        serde_json::json!({ "id": value["id"], "seq": value["seq"], "error": e })
                    }
                };
                self.doc_reply("graphRendered", reply);
            }
            Some("graphEdit") => self.start_block_edit(&value),
            Some("graphDone") => self.end_block_edit(true),
            Some("docInit") => self.doc_init(),
            Some("docSave") => self.doc_save(&value),
            Some("docSaveAs") => self.doc_save_as(&value),
            Some("docOpen") => self.doc_open(value["path"].as_str().map(PathBuf::from)),
            Some("docRename") => self.doc_rename(&value),
            Some("docList") => self.doc_list(),
            Some("exportPdf") => self.export_pdf(&value),
            Some("shortcutsSave") => {
                if let Err(e) = docs::write_shortcuts(&value["list"]) {
                    self.doc_error(format!("Could not save the shortcuts: {e}"));
                }
            }
            Some("updateInit") => self.update_reply("init", crate::update::status()),
            Some("updateSettings") => {
                let mut settings = crate::update::read_settings();
                for key in [
                    "autoCheck",
                    "autoInstall",
                    "intervalMinutes",
                    "changelogSeen",
                ] {
                    if !value[key].is_null() {
                        settings[key] = value[key].clone();
                    }
                }
                if let Err(e) = crate::update::write_settings(&settings) {
                    show_error(&format!("Couldn't save the update settings.\n\n{e}"));
                }
                self.update_reply("init", crate::update::status());
            }
            Some("updateCheck") if !self.smoke_test => {
                let quiet = value["quiet"] == true;
                self.in_background(move || {
                    let mut found = crate::update::check();
                    found["quiet"] = serde_json::json!(quiet);
                    format!("window.updater && window.updater.checked({found})")
                });
            }
            Some("updateInstall") if !self.smoke_test => {
                let url = value["exe"].as_str().unwrap_or("").to_owned();
                let label = value["label"]
                    .as_str()
                    .unwrap_or("the new build")
                    .to_owned();
                let then = value["then"].clone();
                self.in_background(move || {
                    let mut done = crate::update::install(&url, &label);
                    done["then"] = then;
                    format!("window.updater && window.updater.installed({done})")
                });
            }
            Some("updateGoBack") => {
                let done = crate::update::go_back();
                self.update_reply("wentBack", done);
            }
            Some("updateRestart") => self.restart = true,
            Some("dailyInit") => self.daily_init(),
            Some("dailyFetch") => self.daily_start(false),
            Some("dailySetting") => {
                self.daily["autoFetch"] = serde_json::Value::Bool(value["autoFetch"] == true);
                self.daily_save();
                self.daily_schedule();
                self.daily_clock();
            }
            Some("dailySolve") => {
                let token = value["token"].clone();
                let latex = value["latex"].as_str().unwrap_or_default().to_owned();
                let op = value["op"].as_str().map(str::to_owned);
                let rows = crate::solve::doc_rows(&value["lines"]);
                let complex = crate::solve::complex_letters(&value["complex"]);
                self.in_background(move || {
                    graph_expr::symbolic::cplx::set_complex_letters(complex);
                    let reply = crate::solve::reply(&rows, 0, &latex, op.as_deref());
                    let reply = serde_json::json!({ "token": token, "reply": reply });
                    format!("window.daily.solved({reply})")
                });
            }
            Some("physics") => {
                // Solving can take a moment; drawing is quick but shares the path.
                let msg = value.clone();
                self.in_background(move || {
                    let reply = crate::physics::reply(&msg);
                    format!("window.physics && window.physics.reply({reply})")
                });
            }
            Some("practiceInit" | "practiceSave") => {
                if let Some(script) = crate::practice::reply(&value, &mut self.practice) {
                    self.run_script(&script);
                }
            }
            Some("practiceGraph") => self.practice_graph(&value),
            Some(t) if t.starts_with("practice") => {
                // Making a problem or marking an answer runs the engine.
                let msg = value.clone();
                self.in_background(move || {
                    crate::practice::reply(&msg, &mut serde_json::Value::Null).unwrap_or_default()
                });
            }
            Some("dailyNewDoc") => self.daily_new_doc(&value["doc"], value["folder"].as_str()),
            Some("dailyAppend") => self.daily_append(&value),
            Some("deleteGraph") => self.ask_delete_graph(),
            Some("deleteGraphConfirmed") => self.delete_graph(value["path"].as_str()),
            Some("graphList") => self.graph_list(),
            Some("openGraph") => self.open_graph(value["path"].as_str()),
            Some("docDelete") => self.doc_delete(value["path"].as_str()),
            Some("docNew") => {
                self.docs.path = None;
                self.remember_docs();
            }
            // Solving runs off the UI thread, so the window never freezes.
            // A Python script row's Run (python.rs), off the UI thread.
            Some("runScript") => {
                let id = value["id"].as_u64().unwrap_or(0);
                let code = value["code"].as_str().unwrap_or_default().to_owned();
                let tick = value["tick"].as_u64().unwrap_or(0);
                let run = value["run"].as_u64().unwrap_or(0);
                let rows = self.rows.clone();
                let degrees = self.engine.grid.degrees;
                let digits = self
                    .engine
                    .grid
                    .round_script_data
                    .then_some(crate::python::SCRIPT_DIGITS);
                // A script that sleeps shows its progress as it goes.
                let proxy = self.proxy.clone();
                self.in_background(move || {
                    let progress = move |so_far: serde_json::Value| {
                        let _ = proxy.send_event(UserEvent::Script(format!(
                            "window.engine.scriptProgress({so_far})"
                        )));
                    };
                    let reply = crate::python::run_script(
                        &rows, id, run, &code, tick, degrees, digits, &progress,
                    );
                    format!("window.engine.scriptDone({reply})")
                });
            }
            Some("pdeSeek") => {
                let t = value["t"].as_f64().unwrap_or(f64::NAN);
                self.engine.seek_sim(value["id"].as_u64().unwrap_or(0), t);
                self.window.request_redraw();
            }
            Some("stopScript") => crate::python::cancel(value["run"].as_u64().unwrap_or(0)),
            Some("scriptShown") => crate::python::progress_shown(),
            Some("solve") => {
                let id = value["id"].as_u64().unwrap_or(0);
                let latex = value["latex"].as_str().unwrap_or_default().to_owned();
                let op = value["op"].as_str().map(str::to_owned);
                let rows = self.rows.clone();
                let degrees = self.engine.grid.degrees;
                let complex = crate::solve::complex_letters(&value["complex"]);
                self.in_background(move || {
                    graph_expr::symbolic::cplx::set_complex_letters(complex);
                    let reply = crate::solve::reply_in(&rows, id, &latex, op.as_deref(), degrees);
                    format!("window.engine.solved({reply})")
                });
            }
            Some("docSolve") => {
                let token = value["token"].clone();
                let latex = value["latex"].as_str().unwrap_or_default().to_owned();
                let op = value["op"].as_str().map(str::to_owned);
                let rows = crate::solve::doc_rows(&value["lines"]);
                let complex = crate::solve::complex_letters(&value["complex"]);
                self.in_background(move || {
                    graph_expr::symbolic::cplx::set_complex_letters(complex);
                    let reply = crate::solve::reply(&rows, 0, &latex, op.as_deref());
                    let reply = serde_json::json!({ "token": token, "reply": reply });
                    format!("window.doc.solved({reply})")
                });
            }
            // F9: whether each step follows, worked out off the UI thread.
            Some("docCheck") => {
                let request = value.clone();
                self.in_background(move || {
                    let reply = crate::solve::check_reply(&request);
                    format!("window.doc.checked({reply})")
                });
            }
            // Show correct step: the step a wrong line should have been,
            // worked out by Solve off the UI thread.
            Some("checkFix") => {
                let request = value.clone();
                let target = if value["doc"].as_bool().unwrap_or(false) {
                    "window.doc.fixed"
                } else {
                    "window.engine.fixed"
                };
                self.in_background(move || {
                    let reply = crate::solve::fix_reply(&request);
                    format!("{target}({reply})")
                });
            }
            // Esc while solving: Giac stops; the answer is dropped.
            Some("docCancel") => crate::giac::cancel(),
            // The live lines, in chunks: a name defined again starts a new
            // chunk, so each definition holds for the lines below it.
            Some("docEval") => {
                let chunks = value["chunks"].as_array().map_or(&[][..], Vec::as_slice);
                let results: Vec<serde_json::Value> = chunks
                    .iter()
                    .map(|rows| self.doc_engine.update(rows))
                    .collect();
                let reply = serde_json::json!({ "seq": value["seq"], "results": results });
                self.doc_reply("evaluated", reply);
            }
            Some("rows") => {
                self.rows = value["rows"].clone();
                // A graph with a script row gets Python ready before Run.
                let scripts = self
                    .rows
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|r| r.get("script").is_some()));
                if scripts {
                    crate::python::warm_up();
                }
                if self.block_edit.is_some() {
                    // The document keeps the block's rows as they change.
                    let reply = serde_json::json!({ "rows": self.rows, "done": false });
                    self.doc_reply("graphEdited", reply);
                } else {
                    self.doc.rows_changed(&self.rows);
                    self.update_title();
                    if !self.smoke_test && self.autosave_due.is_none() {
                        self.autosave_due = Some(Instant::now() + AUTOSAVE_DELAY);
                    }
                }
                self.rows_received = true;
                self.rows_pending = true;
            }
            _ => {}
        }
    }

    /// Hands the panel the rows' results, and the wrench menu what its
    /// axis fields came to; the grid takes the steps' scale.
    fn show_analysis(&mut self, results: serde_json::Value) {
        self.run_script(&format!("window.engine.analysis({results})"));
        let axes = &self.engine.axes.json;
        self.run_script(&format!("window.engine.axes({axes})"));
        self.sync_axes();
    }

    /// Gives the viewport the wrench menu's log axes, and on linear axes
    /// the y scale the axis steps make. A log graph keeps its own.
    fn sync_axes(&mut self) {
        self.viewport.log = self.engine.grid.log_axes();
        if !self.viewport.any_log() {
            self.viewport.y_scale = self.engine.axes.steps.y_scale();
        }
    }

    /// Zooms to the whole bell of the normal helper's μ and σ.
    /// Extreme zoom's anchor follows the view: once a pixel is smaller than
    /// f64 can place near the view, the view's centre moves into the anchor
    /// (kept with as many digits as needed) and the viewport keeps only the
    /// offset from it; zooming back out puts it back.
    /// Fractals draw one sample per pixel while the view changes, so it
    /// keeps up, and smoothed again a moment after it stops.
    fn draft_fractals(&mut self, changed: bool) {
        let smoothing = self.engine.grid.fractal_quality > 1 && self.engine.has_fractals();
        self.engine.fractal_draft = changed && smoothing;
        if self.engine.fractal_draft {
            self.smooth_due = Some(Instant::now() + SMOOTH_AFTER);
        }
    }

    /// Surfaces are meshed coarsely while the graph keeps changing, frame
    /// after frame: a slider dragged or playing, or the view zoomed. A single
    /// change (a key typed) is meshed in full straight away.
    fn draft_meshes(&mut self, view_changed: bool) {
        let rows_changed = self.drawn_generation != self.engine.generation;
        self.drawn_generation = self.engine.generation;
        let now = Instant::now();
        if view_changed || rows_changed {
            self.engine.mesh_draft = self
                .last_change3
                .is_some_and(|t| now.duration_since(t) < DRAFT_WITHIN);
            self.last_change3 = Some(now);
        } else {
            self.engine.mesh_draft = false;
        }
    }

    fn settle_anchor(&mut self) {
        let extreme = self.engine.grid.extreme_zoom && !self.viewport.any_log();
        self.viewport.extreme = extreme;
        let upp = self.viewport.units_per_px;
        if !extreme {
            self.unanchor();
            self.viewport.units_per_px = upp.max(graph_core::viewport::MIN_UNITS_PER_PX);
            return;
        }
        let center = self.viewport.center;
        match &self.engine.anchor {
            Some(_) if upp >= 2.0 * crate::deep::ANCHOR_BELOW => self.unanchor(),
            Some(a) => {
                if center != [0.0, 0.0] {
                    let moved = a.shifted(center, crate::deep::bits_for(upp));
                    self.engine.anchor = Some(moved);
                    self.viewport.center = [0.0, 0.0];
                }
            }
            None if upp < crate::deep::ANCHOR_BELOW => {
                self.engine.anchor = Some(crate::deep::Anchor::new(center));
                self.viewport.center = [0.0, 0.0];
            }
            None => {}
        }
    }

    /// Puts an extreme zoom's anchor back into the view's centre.
    fn unanchor(&mut self) {
        if let Some(a) = self.engine.anchor.take() {
            let at = a.to_f64();
            self.viewport.center[0] += at[0];
            self.viewport.center[1] += at[1];
        }
    }

    /// The view with its centre in world units, as files keep it.
    fn saved_viewport(&self) -> Viewport {
        let mut vp = self.viewport;
        if let Some(a) = &self.engine.anchor {
            let at = a.to_f64();
            vp.center = [vp.center[0] + at[0], vp.center[1] + at[1]];
        }
        vp
    }

    fn zoom_fit(&mut self) {
        if self.three_d() || self.viewport.any_log() {
            return;
        }
        let Some([x0, x1, y0, y1]) = self.engine.data_bounds() else {
            return;
        };
        let area = self.graph_area();
        let (w, h) = (area.width as f64, area.height as f64);
        // A margin round the data, and some size for a single point.
        let (dx, dy) = ((x1 - x0).max(1e-9), (y1 - y0).max(1e-9));
        let (dx, dy) = if dx < 1e-6 && dy < 1e-6 {
            (2.0, 2.0)
        } else {
            (dx, dy)
        };
        let (dx, dy) = (dx.max(dy * 1e-3), dy.max(dx * 1e-3));
        self.engine.anchor = None;
        self.viewport.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.viewport.units_per_px = dx * 1.2 / w;
        self.viewport.y_scale = (dy * 1.2 / h) / self.viewport.units_per_px;
        self.window.request_redraw();
    }

    fn fit_normal(&mut self) {
        let Some(normal) = self.engine.axes.normal else {
            return;
        };
        if self.viewport.any_log() {
            return;
        }
        let area = self.graph_area();
        let y_scale = self.engine.axes.steps.y_scale();
        let (center, units) =
            crate::axes::fit(normal, y_scale, area.width as f64, area.height as f64);
        self.engine.anchor = None;
        self.viewport.center = center;
        self.viewport.units_per_px = units;
        self.viewport.y_scale = y_scale;
        self.window.request_redraw();
    }

    fn update_title(&self) {
        if self.block_edit.is_some() {
            self.window.set_title("Graph in a document");
        } else {
            self.window.set_title(&self.doc.title());
        }
    }

    /// Opens a document's graph block in the graph view: its rows and view
    /// replace the graph until Done, which puts the graph back.
    fn start_block_edit(&mut self, value: &serde_json::Value) {
        if self.block_edit.is_none() {
            self.block_edit = Some(BlockEdit {
                doc: std::mem::take(&mut self.doc),
                rows: self.rows.clone(),
                viewport: self.saved_viewport(),
                space: self.space(),
            });
        }
        self.set_mode(false);
        let area = self.graph_area();
        let mut vp = Viewport::new(area.width as f64, area.height as f64);
        let view = &value["view"];
        if let (Some(x), Some(y), Some(w)) =
            (view["x"].as_f64(), view["y"].as_f64(), view["w"].as_f64())
        {
            if w > 0.0 && w.is_finite() {
                vp.center = [x, y];
                vp.units_per_px = w / area.width.max(1) as f64;
                // A log graph's own scale up, as a ratio to across.
                if let Some(ys) = view["ys"].as_f64().filter(|v| v.is_finite() && *v > 0.0) {
                    vp.y_scale = ys;
                }
            }
        }
        self.engine.anchor = None;
        self.viewport = vp;
        self.show_settings(files::settings_from(&value["settings"]));
        let rows = headless::block_rows(&value["rows"]);
        let title = serde_json::Value::String(value["title"].as_str().unwrap_or("").to_owned());
        self.run_script(&format!("window.engine.load({rows})"));
        self.run_script(&format!("window.engine.blockMode({title})"));
        self.set_view(false);
        self.update_title();
        self.window.request_redraw();
    }

    /// Ends editing a graph block: the document gets its rows and view, and
    /// the graph that was put aside comes back.
    fn end_block_edit(&mut self, to_doc: bool) {
        let Some(saved) = self.block_edit.take() else {
            if to_doc {
                self.set_view(true);
            }
            return;
        };
        let area = self.graph_area();
        let vp = self.saved_viewport();
        let mut view = serde_json::json!({
            "x": vp.center[0],
            "y": vp.center[1],
            "w": self.viewport.units_per_px * area.width as f64,
        });
        if self.viewport.any_log() {
            view["ys"] = serde_json::json!(self.viewport.y_scale);
        }
        let settings = files::settings_json(&self.engine.grid);
        self.doc_reply(
            "graphEdited",
            serde_json::json!({ "rows": self.rows, "view": view, "settings": settings, "done": true }),
        );
        self.doc = saved.doc;
        self.engine.anchor = None;
        self.viewport = saved.viewport;
        self.apply_space(saved.space);
        let rows = saved.rows.clone();
        self.rows = saved.rows;
        self.run_script("window.engine.blockMode(null)");
        self.run_script(&format!("window.engine.load({rows})"));
        if to_doc {
            self.set_view(true);
        }
        self.update_title();
        self.window.request_redraw();
    }

    /// New, open, save or save as, from the panel's menu or a shortcut.
    fn file_command(&mut self, command: &str) {
        if self.block_edit.is_some() {
            // The document saves the block itself; anything else puts the
            // graph back first.
            if command == "save" || command == "saveAs" {
                return;
            }
            self.end_block_edit(false);
        }
        match command {
            "new" => {
                if self.keep_changes() {
                    return;
                }
                self.blank_graph();
            }
            "open" => {
                if self.keep_changes() {
                    return;
                }
                if let Some(path) = dialogs::open(&self.window) {
                    self.open_path(path);
                }
            }
            "save" => match self.doc.path.clone() {
                Some(path) => self.save_to(path),
                None => self.file_command("saveAs"),
            },
            "saveAs" => {
                if let Some(path) = dialogs::save(&self.window, self.doc.path.as_deref()) {
                    self.save_to(files::with_extension(path));
                }
            }
            _ => {}
        }
        self.update_title();
        self.window.request_redraw();
    }

    /// Starts an empty, unsaved graph, as New graph does.
    fn blank_graph(&mut self) {
        self.doc.loading(None);
        let area = self.graph_area();
        self.engine.anchor = None;
        self.viewport = Viewport::new(area.width as f64, area.height as f64);
        // A new graph keeps the mode, with the box as it starts.
        self.apply_space(Space {
            three_d: self.three_d(),
            geometry: self.engine.geometry,
            physics: self.engine.physics,
            view: None,
            settings: Default::default(),
        });
        self.run_script("window.engine.load([])");
    }

    /// A practice problem's graph or live simulation, in a new graph (after
    /// asking to save the one open): `{ rows: [latex], threeD, range? }`.
    fn practice_graph(&mut self, value: &serde_json::Value) {
        if self.block_edit.is_some() {
            self.end_block_edit(false);
        }
        if self.keep_changes() {
            return;
        }
        self.blank_graph();
        self.apply_space(Space {
            three_d: value["threeD"] == true,
            geometry: false,
            physics: false,
            view: None,
            settings: Default::default(),
        });
        if let Some([x0, x1, y0, y1]) = value["range"]
            .as_array()
            .map(|r| r.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>())
            .and_then(|r| <[f64; 4]>::try_from(r).ok())
        {
            if value["threeD"] != true && x1 > x0 && y1 > y0 {
                self.viewport.show_range((x0, x1), (y0, y1));
            }
        }
        let rows: Vec<serde_json::Value> = value["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str())
            .map(|l| serde_json::json!({ "latex": l }))
            .collect();
        let rows = headless::block_rows(&serde_json::Value::Array(rows));
        self.run_script(&format!("window.engine.load({rows})"));
        self.set_view(false);
        self.update_title();
        self.window.request_redraw();
    }

    /// ☰ → Delete graph: the panel asks to be sure before anything goes.
    fn ask_delete_graph(&mut self) {
        if self.block_edit.is_some() {
            return;
        }
        let reply = match &self.doc.path {
            Some(path) => serde_json::json!({
                "path": path,
                "name": path.file_stem().map(|s| s.to_string_lossy().into_owned()),
            }),
            None => serde_json::json!({ "unsaved": true }),
        };
        self.run_script(&format!("window.engine.confirmDelete({reply})"));
    }

    /// The person said yes: the graph file goes to the Recycle Bin (the
    /// Trash on a Mac). When it is the open graph, a new graph takes its
    /// place. Only graph files.
    fn delete_graph(&mut self, asked: Option<&str>) {
        let Some(path) = asked.map(PathBuf::from) else {
            return;
        };
        if !graphs::is_graph(&path) {
            return;
        }
        let open = self.doc.path.as_ref() == Some(&path);
        if open && self.block_edit.is_some() {
            return;
        }
        match platform::move_to_trash(&path) {
            Ok(()) => {
                if let Some(store) = self.graph_store() {
                    graphs::forget(&store, &path);
                }
                if open {
                    self.blank_graph();
                }
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let reply = serde_json::json!({ "name": name });
                self.run_script(&format!("window.engine.deleted({reply})"));
                self.graph_list();
                self.update_title();
                self.window.request_redraw();
            }
            Err(e) => show_error(&format!("Could not delete {}.\n\n{e}", path.display())),
        }
    }

    /// Where the My graphs list is kept; nowhere in the smoke test.
    fn graph_store(&self) -> Option<PathBuf> {
        if self.smoke_test {
            None
        } else {
            graphs::store_path()
        }
    }

    fn remember_graph(&self, path: &std::path::Path) {
        if let Some(store) = self.graph_store() {
            graphs::remember(&store, path);
        }
    }

    /// ☰ → My graphs: every graph file opened or saved here, and the others
    /// beside them.
    fn graph_list(&self) {
        let remembered = self
            .graph_store()
            .map(|s| graphs::read(&s))
            .unwrap_or_default();
        let items = graphs::list(&remembered, self.doc.path.as_deref());
        let reply = serde_json::json!({ "items": items, "current": self.doc.path });
        self.run_script(&format!("window.engine.graphs({reply})"));
    }

    /// A graph picked in My graphs, after offering to save this one.
    fn open_graph(&mut self, path: Option<&str>) {
        let Some(path) = path.map(PathBuf::from) else {
            return;
        };
        if self.doc.path.as_ref() == Some(&path) && self.block_edit.is_none() {
            return;
        }
        self.end_block_edit(false);
        if self.keep_changes() {
            return;
        }
        self.open_path(path);
        self.update_title();
        self.window.request_redraw();
    }

    /// When the graph has unsaved changes, asks whether to save them first.
    /// Returns true when the person cancelled, so nothing should happen.
    fn keep_changes(&mut self) -> bool {
        if !self.doc.dirty() {
            return false;
        }
        match dialogs::ask_to_save(&self.window, &self.doc.title()) {
            dialogs::Answer::Save => {
                self.file_command("save");
                self.doc.dirty()
            }
            dialogs::Answer::Discard => false,
            dialogs::Answer::Cancel => true,
        }
    }

    fn save_to(&mut self, path: PathBuf) {
        let text = files::to_file(&self.rows, &self.saved_viewport(), &self.space());
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.remember_graph(&path);
                self.doc.saved_to(path);
                self.autosave();
            }
            Err(e) => show_error(&format!("Could not save {}.\n\n{e}", path.display())),
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        let opened = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| Ok((files::open_any(&text)?, files::space_of(&text))));
        match opened {
            Ok(((rows, view, imported), space)) => {
                // An imported Desmos graph saves to a new graph file.
                if !imported {
                    self.remember_graph(&path);
                }
                self.doc.loading((!imported).then_some(path));
                if let Some(view) = view {
                    self.engine.anchor = None;
                    view.apply(&mut self.viewport);
                }
                self.apply_space(space);
                self.run_script(&format!("window.engine.load({rows})"));
            }
            Err(e) => show_error(&format!("Could not open {}.\n\n{e}", path.display())),
        }
    }

    /// A Desmos graph pasted into the panel: a desmos.com link, which is
    /// fetched, or the text `Calc.getState()` gives, which opens at once.
    fn paste(&mut self, text: &str) {
        self.end_block_edit(false);
        if let Some(url) = files::desmos_link(text) {
            if self.keep_changes() {
                return;
            }
            self.run_script("window.engine.fetching(true)");
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                let reply = fetch_desmos(&url);
                let _ = proxy.send_event(UserEvent::Fetched { url, reply });
            });
        } else if files::desmos_state(text).is_some() {
            if !self.keep_changes() {
                self.open_desmos(text, false);
            }
        } else {
            show_error(
                "That isn't a Desmos graph.\n\nPaste a desmos.com/calculator or desmos.com/3d link, or the text \
                 Calc.getState() gives in Desmos's browser console.",
            );
        }
    }

    fn fetched(&mut self, url: &str, reply: Result<String, String>) {
        self.run_script("window.engine.fetching(false)");
        match reply {
            Ok(body) if files::desmos_state(&body).is_some() => {
                self.open_desmos(&body, url.contains("desmos.com/3d/"))
            }
            Ok(_) => show_error(&format!("desmos.com did not send a graph for {url}.")),
            Err(e) => show_error(&format!("Could not get {url}.\n\n{e}")),
        }
    }

    /// Opens Desmos's state for a graph, in 3D when it is from Desmos 3D
    /// (or `three_d`, for a desmos.com/3d link).
    fn open_desmos(&mut self, text: &str, three_d: bool) {
        match files::open_any(text) {
            Ok((rows, view, _)) => {
                // Like an opened Desmos file, it saves to a new graph file.
                self.doc.loading(None);
                if let Some(view) = view {
                    self.engine.anchor = None;
                    view.apply(&mut self.viewport);
                }
                let mut space = files::space_of(text);
                space.three_d |= three_d;
                self.apply_space(space);
                self.run_script(&format!("window.engine.load({rows})"));
                self.update_title();
            }
            Err(e) => show_error(&format!("Could not open the Desmos graph.\n\n{e}")),
        }
    }

    /// Brings back the last session, unsaved changes included.
    fn restore(&mut self) {
        let Some(path) = files::autosave_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let Some(restored) = files::read_autosave(&text) else {
            return;
        };
        restored.resume(&mut self.doc);
        if let Some(view) = restored.view {
            self.engine.anchor = None;
            view.apply(&mut self.viewport);
        }
        self.apply_space(restored.space);
        self.run_script(&format!("window.engine.load({})", restored.rows));
    }

    /// Saves the session now, before the app closes or restarts.
    fn autosave(&mut self) {
        if let Some((path, contents, seq)) = self.autosave_job() {
            // Losing the autosave is not worth interrupting anyone over.
            let _ = files::write_autosave_numbered(&path, &contents, seq);
        }
    }

    /// Saves the session while typing goes on: the disk (and a virus
    /// scanner looking at each new file) can take a while, so the write
    /// happens on a thread of its own.
    fn autosave_in_background(&mut self) {
        if let Some((path, contents, seq)) = self.autosave_job() {
            std::thread::spawn(move || {
                let _ = files::write_autosave_numbered(&path, &contents, seq);
            });
        }
    }

    fn autosave_job(&mut self) -> Option<(PathBuf, String, u64)> {
        self.autosave_due = None;
        if self.smoke_test || !self.rows_received {
            return None;
        }
        let path = files::autosave_path()?;
        let contents = match &self.block_edit {
            Some(b) => files::autosave_contents(&b.doc, &b.rows, &b.viewport, &b.space),
            None => {
                let vp = self.saved_viewport();
                files::autosave_contents(&self.doc, &self.rows, &vp, &self.space())
            }
        };
        self.autosave_seq += 1;
        Some((path, contents, self.autosave_seq))
    }

    /// Shows the Document view (the panel fills the window) or the graph.
    fn set_view(&mut self, doc_view: bool) {
        if doc_view == self.doc_view {
            return;
        }
        self.doc_view = doc_view;
        self.place_panel();
        if let Some(webview) = &self.webview {
            if doc_view {
                let _ = webview.focus();
            }
        }
        self.docs.doc_view = doc_view;
        self.remember_docs();
        self.window.request_redraw();
    }

    fn library(&self) -> PathBuf {
        self.docs
            .library
            .clone()
            .unwrap_or_else(|| documents_dir().join(docs::LIBRARY_NAME))
    }

    fn remember_docs(&self) {
        if !self.smoke_test {
            docs::write_state(&self.docs);
        }
    }

    /// Runs `work` on its own thread; the script it returns runs in the
    /// panel when it is done.
    fn in_background(&self, work: impl FnOnce() -> String + Send + 'static) {
        let proxy = self.proxy.clone();
        // Solve's working recurses deeply on big rows (nested sums): a
        // large stack, reserved but only committed as it is used, keeps a
        // deep one from taking the whole app down.
        let spawned = std::thread::Builder::new()
            .stack_size(crate::solve::STACK)
            .spawn(move || {
                let _ = proxy.send_event(UserEvent::Script(work()));
            });
        if let Err(e) = spawned {
            eprintln!("couldn't start a background thread: {e}");
        }
    }

    fn update_reply(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!(
            "window.updater && window.updater.{function}({value})"
        ));
    }

    fn doc_reply(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!("window.doc.{function}({value})"));
    }

    fn doc_error(&self, message: String) {
        self.doc_reply("error", serde_json::Value::String(message));
    }

    /// The panel's document view starts: which document to show and where
    /// the library is. The view comes back as it was left.
    fn doc_init(&mut self) {
        let mut opened = serde_json::Value::Null;
        if let Some(path) = self.docs.path.clone() {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| docs::from_file(&t))
            {
                Ok(doc) => opened = serde_json::json!({ "path": path, "doc": doc }),
                // Moved or deleted since: start with a new document.
                Err(_) => self.docs.path = None,
            }
        }
        let view = self.docs.doc_view && !self.smoke_test && self.open_on_start.is_none();
        self.doc_reply(
            "init",
            serde_json::json!({
                "library": self.library(),
                "opened": opened,
                "view": if view { "doc" } else { "graph" },
                "shortcuts": docs::read_shortcuts(),
                "pdf": self.docs.pdf,
                "complex": self.docs.complex,
            }),
        );
        self.doc_list();
    }

    /// Writes the document. A new one gets a file in the library named
    /// after its title.
    fn doc_save(&mut self, value: &serde_json::Value) {
        let title = value["doc"]["title"].as_str().unwrap_or_default();
        let path = match value["path"].as_str() {
            Some(p) => PathBuf::from(p),
            None => docs::free_path(&self.library(), title, None),
        };
        self.write_doc(path, &value["doc"]);
    }

    fn write_doc(&mut self, path: PathBuf, doc: &serde_json::Value) {
        let written = docs::to_file(doc).and_then(|text| docs::write(&path, &text));
        match written {
            Ok(()) => {
                let fresh = self.docs.path.as_ref() != Some(&path);
                self.docs.path = Some(path.clone());
                self.remember_docs();
                self.doc_reply("saved", serde_json::json!({ "path": path }));
                if fresh {
                    self.doc_list();
                }
            }
            Err(e) => self.doc_error(format!("Could not save {}: {e}", path.display())),
        }
    }

    fn doc_save_as(&mut self, value: &serde_json::Value) {
        let title = value["doc"]["title"].as_str().unwrap_or_default();
        let start = docs::free_path(&self.library(), title, None);
        if let Some(path) = dialogs::save_doc(&self.window, &start) {
            let path = path.with_extension(docs::EXTENSION);
            self.write_doc(path, &value["doc"]);
        }
    }

    /// Opens a document from the library, or one picked in the open dialog.
    fn doc_open(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| dialogs::open_doc(&self.window, &self.library())) else {
            return;
        };
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| docs::from_file(&t))
        {
            Ok(doc) => {
                self.docs.path = Some(path.clone());
                self.remember_docs();
                self.doc_reply("load", serde_json::json!({ "path": path, "doc": doc }));
            }
            Err(e) => self.doc_error(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Moves a math document to the Recycle Bin (the Trash on a Mac),
    /// once the panel has asked to be sure. Only .gcdoc files.
    fn doc_delete(&mut self, path: Option<&str>) {
        let Some(path) = path.map(PathBuf::from) else {
            return;
        };
        if path.extension().and_then(|e| e.to_str()) != Some(docs::EXTENSION) {
            return;
        }
        match platform::move_to_trash(&path) {
            Ok(()) => {
                if self.docs.path.as_ref() == Some(&path) {
                    self.docs.path = None;
                    self.remember_docs();
                }
                self.doc_reply("deleted", serde_json::json!({ "path": path }));
                self.doc_list();
            }
            Err(e) => {
                self.doc_error(format!("Could not delete {}: {e}", path.display()));
                self.doc_list();
            }
        }
    }

    /// Renames the document's file after its title changed.
    fn doc_rename(&mut self, value: &serde_json::Value) {
        let Some(old) = value["path"].as_str().map(PathBuf::from) else {
            return;
        };
        let Some(dir) = old.parent() else { return };
        let new = docs::free_path(dir, value["title"].as_str().unwrap_or_default(), Some(&old));
        if new == old {
            return;
        }
        match std::fs::rename(&old, &new) {
            Ok(()) => {
                self.docs.path = Some(new.clone());
                self.remember_docs();
                self.doc_reply("saved", serde_json::json!({ "path": new }));
                self.doc_list();
            }
            Err(e) => self.doc_error(format!("Could not rename {}: {e}", old.display())),
        }
    }

    /// Asks where to save, then has WebView2 print the document (with its
    /// print styles) to a PDF. The panel has already laid it out for print.
    fn export_pdf(&mut self, value: &serde_json::Value) {
        let options = &value["options"];
        self.docs.pdf = options.clone();
        self.remember_docs();
        let title = value["title"].as_str().unwrap_or_default();
        let start = match &self.docs.path {
            Some(doc) => doc.with_extension("pdf"),
            None => self
                .library()
                .join(format!("{}.pdf", docs::file_stem(title))),
        };
        let Some(path) = dialogs::save_pdf(&self.window, &start) else {
            self.doc_reply("pdfDone", serde_json::json!({ "cancelled": true }));
            return;
        };
        let path = path.with_extension("pdf");
        let letter = options["page"] != "a4";
        let header = options["header"] != false;
        let name = options["name"].as_str().unwrap_or_default().trim();
        let header_title = match (name.is_empty(), title.trim().is_empty()) {
            (false, false) => format!("{name} \u{b7} {}", title.trim()),
            (false, true) => name.to_owned(),
            _ => title.trim().to_owned(),
        };
        let settings = pdf::Settings {
            width: if letter { 8.5 } else { 8.27 },
            height: if letter { 11.0 } else { 11.69 },
            header,
            title: header_title,
        };
        let open = options["open"] != false;
        let proxy = self.proxy.clone();
        let done_path = path.clone();
        let started = match &self.webview {
            Some(webview) => pdf::print(webview, &path, &settings, move |result| {
                let _ = proxy.send_event(UserEvent::PdfSaved {
                    path: done_path,
                    result,
                    open,
                });
            }),
            None => Err("the panel is not running".into()),
        };
        if let Err(e) = started {
            self.pdf_saved(path, Err(e), false);
        }
    }

    fn pdf_saved(&mut self, path: PathBuf, result: Result<(), String>, open: bool) {
        match result {
            Ok(()) => {
                self.doc_reply("pdfDone", serde_json::json!({ "path": path }));
                if open {
                    open_file(&path);
                }
            }
            Err(e) => self.doc_reply(
                "pdfDone",
                serde_json::json!({ "error": format!("Could not save the PDF: {e}") }),
            ),
        }
    }

    fn doc_list(&self) {
        let library = self.library();
        let items = docs::list(&library);
        self.doc_reply(
            "library",
            serde_json::json!({ "folder": library, "items": items }),
        );
    }

    // ---- Daily problems archive --------------------------------------------

    fn daily_reply(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!("window.daily.{function}({value})"));
    }

    fn daily_save(&mut self) {
        if self.smoke_test {
            return;
        }
        if let Err(e) = daily::write(&self.daily) {
            self.daily_reply(
                "status",
                serde_json::json!({ "error": format!("Could not save the archive: {e}") }),
            );
        }
    }

    /// The archive's page starts: what is saved, and whether a fetch is
    /// running. The first start in a run of the app also starts the clock
    /// that fetches each new day as soon as the site puts it up (and today's
    /// straight away, if it isn't saved yet).
    fn daily_init(&mut self) {
        self.daily_reply(
            "init",
            serde_json::json!({ "archive": self.daily, "busy": self.daily_fetch.is_some() }),
        );
        self.daily_schedule();
        if !self.daily_opened {
            self.daily_opened = true;
            if !self.smoke_test {
                let proxy = self.proxy.clone();
                std::thread::spawn(move || loop {
                    if proxy.send_event(UserEvent::DailyClock).is_err() {
                        break;
                    }
                    std::thread::sleep(DAILY_CLOCK);
                });
            }
        }
    }

    /// Tells the page when the next day comes out, and whether it will be
    /// fetched then.
    fn daily_schedule(&self) {
        let now = now_secs();
        let next = daily::release_time(daily::site_day(now) + 1);
        self.daily_reply(
            "schedule",
            serde_json::json!({
                "auto": self.daily["autoFetch"] == true,
                "next": next * 1000,
            }),
        );
    }

    /// Once a minute (and when the app opens): if the site's current day
    /// isn't all saved, fetch it, trying again a little later each time it
    /// doesn't all come, up to a few hours.
    fn daily_clock(&mut self) {
        if self.smoke_test || self.daily["autoFetch"] != true || self.daily_fetch.is_some() {
            return;
        }
        let now = now_secs();
        let today = daily::site_day(now);
        if daily::has_day(&self.daily, today) {
            return;
        }
        let (day, tries, next) = &mut self.daily_auto;
        if *day != today {
            *day = today;
            *tries = 0;
            *next = daily::release_time(today) + DAILY_RELEASE_GRACE;
        }
        if now < *next {
            return;
        }
        *tries += 1;
        *next = match daily::retry_after(*tries) {
            Some(wait) => now + wait,
            // Given up on today: wait for tomorrow.
            None => i64::MAX,
        };
        self.daily_start(true);
    }

    fn daily_start(&mut self, auto: bool) {
        if self.daily_fetch.is_some() {
            return;
        }
        let proxy = self.proxy.clone();
        let url = format!("{}{}", daily::SITE, daily::PAGES[0].path);
        // Off screen and hidden: it only loads the pages.
        let webview = WebViewBuilder::new()
            .with_bounds(Rect {
                position: wry::dpi::LogicalPosition::new(-2000.0, -2000.0).into(),
                size: wry::dpi::LogicalSize::new(1000.0, 800.0).into(),
            })
            .with_visible(false)
            .with_initialization_script(daily::CAPTURE_SCRIPT)
            .with_navigation_handler(|url| daily::allowed_url(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                let _ = proxy.send_event(UserEvent::DailyCaptured(request.body().clone()));
            })
            .with_url(&url)
            .build_as_child(&self.window);
        match webview {
            Ok(webview) => {
                self.daily_fetch = Some(DailyFetch {
                    webview,
                    page: 0,
                    seq: 0,
                    puzzle: false,
                    hints: [false; 2],
                    saved: 0,
                    failed: Vec::new(),
                    auto,
                });
                self.daily_progress();
                self.daily_timer(0, DAILY_PAGE_TIMEOUT);
            }
            Err(e) => self.daily_reply(
                "fetched",
                serde_json::json!({ "error": format!("Could not open the site: {e}") }),
            ),
        }
    }

    fn daily_timer(&self, seq: u64, after: Duration) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(after);
            let _ = proxy.send_event(UserEvent::DailyTick { seq });
        });
    }

    fn daily_progress(&self) {
        if let Some(fetch) = &self.daily_fetch {
            let page = daily::PAGES[fetch.page];
            self.daily_reply(
                "progress",
                serde_json::json!({
                    "at": fetch.page,
                    "total": daily::PAGES.len(),
                    "kind": page.kind,
                    "level": page.level,
                }),
            );
        }
    }

    /// Something the page loaded. Its own problem and hints go in the
    /// archive; once all three have come, the next page loads.
    fn daily_captured(&mut self, message: &str) {
        let Some(fetch) = &mut self.daily_fetch else {
            return;
        };
        let Some(captured) = daily::parse_capture(message) else {
            return;
        };
        let page = daily::PAGES[fetch.page];
        let (kind, level) = match &captured {
            daily::Captured::Puzzle { kind, level, .. } => (kind, level),
            daily::Captured::Hint { kind, level, .. } => (kind, level),
        };
        let mine = kind == page.kind && *level == page.level;
        let mut first_puzzle = false;
        if mine {
            match &captured {
                daily::Captured::Puzzle { .. } => {
                    first_puzzle = !fetch.puzzle;
                    if first_puzzle {
                        fetch.saved += 1;
                    }
                    fetch.puzzle = true;
                }
                daily::Captured::Hint { index, .. } => fetch.hints[*index] = true,
            }
        }
        let (done, seq) = (fetch.puzzle && fetch.hints == [true; 2], fetch.seq);
        if daily::add(&mut self.daily, &captured) {
            self.daily_save();
            self.daily_reply("archive", self.daily.clone());
        }
        if done {
            self.daily_next();
        } else if first_puzzle {
            // Some levels have no hints: don't wait the whole page timeout.
            self.daily_timer(seq, DAILY_HINT_WAIT);
        }
    }

    fn daily_tick(&mut self, seq: u64) {
        let Some(fetch) = &mut self.daily_fetch else {
            return;
        };
        if fetch.seq != seq {
            return;
        }
        if !fetch.puzzle {
            let page = daily::PAGES[fetch.page];
            fetch.failed.push(format!("{} {}", page.kind, page.level));
        }
        self.daily_next();
    }

    fn daily_next(&mut self) {
        let Some(fetch) = &mut self.daily_fetch else {
            return;
        };
        fetch.page += 1;
        fetch.seq += 1;
        fetch.puzzle = false;
        fetch.hints = [false; 2];
        if fetch.page < daily::PAGES.len() {
            let url = format!("{}{}", daily::SITE, daily::PAGES[fetch.page].path);
            let _ = fetch.webview.load_url(&url);
            let seq = fetch.seq;
            self.daily_progress();
            self.daily_timer(seq, DAILY_PAGE_TIMEOUT);
            return;
        }
        let fetch = self.daily_fetch.take().expect("fetching");
        drop(fetch.webview);
        if fetch.saved > 0 {
            self.daily["lastFetch"] = serde_json::Value::String(now_stamp());
            self.daily_save();
        }
        let today = daily::site_day(now_secs());
        self.daily_reply(
            "fetched",
            serde_json::json!({
                "saved": fetch.saved,
                "failed": fetch.failed,
                "archive": self.daily,
                "auto": fetch.auto,
                "complete": daily::has_day(&self.daily, today),
            }),
        );
        self.daily_schedule();
    }

    /// A whole day as a new document, in the library's Daily Integrals
    /// folder, opened in the Document view.
    fn daily_new_doc(&mut self, doc: &serde_json::Value, folder: Option<&str>) {
        let title = doc["title"].as_str().unwrap_or_default();
        // Practice problems go in their own folder.
        let folder = match folder {
            Some("Practice") => "Practice",
            _ => "Daily Integrals",
        };
        let dir = self.library().join(folder);
        let path = docs::free_path(&dir, title, None);
        let written = docs::to_file(doc).and_then(|text| docs::write(&path, &text));
        match written {
            Ok(()) => {
                self.doc_open(Some(path));
                self.doc_list();
                self.daily_reply("opened", serde_json::json!({}));
            }
            Err(e) => self.daily_reply(
                "status",
                serde_json::json!({ "error": format!("Could not make the document: {e}") }),
            ),
        }
    }

    /// Problems added at the bottom of a document that isn't open (the
    /// panel adds them itself to the open one), which then opens.
    fn daily_append(&mut self, value: &serde_json::Value) {
        let Some(path) = value["path"].as_str().map(PathBuf::from) else {
            return;
        };
        let added = value["lines"].as_array().cloned().unwrap_or_default();
        let result = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| docs::from_file(&t))
            .and_then(|mut doc| {
                if let Some(lines) = doc["lines"].as_array_mut() {
                    // A document's last line is often an empty one to type in.
                    while lines.len() > 1
                        && lines.last().is_some_and(|l| {
                            l["type"] == "math" && l["latex"].as_str().unwrap_or("").is_empty()
                        })
                    {
                        lines.pop();
                    }
                    lines.extend(added);
                }
                docs::to_file(&doc).and_then(|text| docs::write(&path, &text))
            });
        match result {
            Ok(()) => {
                self.doc_open(Some(path));
                self.doc_list();
                self.daily_reply("opened", serde_json::json!({}));
            }
            Err(e) => self.daily_reply(
                "status",
                serde_json::json!({ "error": format!("Could not add to {}: {e}", path.display()) }),
            ),
        }
    }

    /// Gives the panel the keyboard and opens its command palette, for
    /// Ctrl+Shift+P or Ctrl+K pressed while the graph has the keyboard.
    fn open_palette(&self) {
        if let Some(webview) = &self.webview {
            let _ = webview.focus();
        }
        self.run_script("window.palette && window.palette.open('')");
    }

    fn run_script(&self, js: &str) {
        if let Some(webview) = &self.webview {
            let _ = webview.evaluate_script(js);
        }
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
