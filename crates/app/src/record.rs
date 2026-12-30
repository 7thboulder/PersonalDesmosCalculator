//! GIF and MP4 export: a slider swept across its range, a 3D box spun, a
//! zoom into the view (an extreme fractal zoom too), drawn offscreen frame
//! by frame, or the graph recorded as it is used.
//!
//! Both formats are written here, with nothing to install: GIFs with the
//! `gif` crate (each frame keeps only the pixels that changed, in a palette
//! of its own), MP4s as H.264 from OpenH264, built from source into the exe.

use crate::deep::{self, Anchor};
use crate::engine::Engine;
use graph_core::{build_scene, GridSettings, TextAtlas, View3, Viewport};
use graph_expr::Mode;
use graph_render::{Gpu, Offscreen};
use serde_json::{json, Value};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The fastest a GIF plays: its frame delays are in hundredths of a
/// second, and browsers slow anything under 2 to 10.
pub const GIF_MAX_FPS: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gif,
    Mp4,
}

impl Format {
    pub fn of(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "gif" => Some(Format::Gif),
            "mp4" | "m4v" => Some(Format::Mp4),
            _ => None,
        }
    }

    pub fn named(name: &str) -> Format {
        if name.eq_ignore_ascii_case("mp4") {
            Format::Mp4
        } else {
            Format::Gif
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Gif => "gif",
            Format::Mp4 => "mp4",
        }
    }

    /// The frame rate a file of this kind is written at.
    pub fn fps(self, fps: f64) -> f64 {
        let fps = if fps.is_finite() { fps } else { 30.0 };
        match self {
            Format::Gif => fps.clamp(1.0, GIF_MAX_FPS),
            Format::Mp4 => fps.clamp(1.0, 120.0),
        }
    }
}

/// Writes frames of one size, each shown for a whole number of frame
/// times, into a GIF or an MP4.
pub struct Writer {
    out: Out,
    width: u32,
    height: u32,
    frames: u64,
}

enum Out {
    Gif(Box<GifOut>),
    Mp4(Box<Mp4Out>),
}

impl Writer {
    /// A new file at `path`, `fps` frames a second. An MP4 drops an odd
    /// last column or row, as H.264 needs even sizes.
    pub fn create(
        path: &Path,
        format: Format,
        width: u32,
        height: u32,
        fps: f64,
    ) -> Result<Writer, String> {
        if width < 2 || height < 2 {
            return Err("the picture is too small to record".into());
        }
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = BufWriter::new(file);
        let fps = format.fps(fps);
        let out = match format {
            Format::Gif => Out::Gif(Box::new(GifOut::new(file, width, height, fps)?)),
            Format::Mp4 => Out::Mp4(Box::new(Mp4Out::new(file, width, height, fps)?)),
        };
        Ok(Writer {
            out,
            width,
            height,
            frames: 0,
        })
    }

    /// Adds a frame, RGBA rows top first, shown for `ticks` frame times.
    pub fn push(&mut self, rgba: Vec<u8>, ticks: u32) -> Result<(), String> {
        if rgba.len() != (self.width * self.height * 4) as usize {
            return Err("a frame came in at the wrong size".into());
        }
        self.frames += 1;
        match &mut self.out {
            Out::Gif(g) => g.push(rgba, ticks.max(1)),
            Out::Mp4(m) => m.push(&rgba, ticks.max(1)),
        }
    }

    /// Writes what is left and closes the file.
    pub fn finish(self) -> Result<u64, String> {
        match self.out {
            Out::Gif(g) => g.finish()?,
            Out::Mp4(m) => m.finish()?,
        }
        Ok(self.frames)
    }
}

// ---------------------------------------------------------------- GIF ---

/// The palette index left for "unchanged since the last frame".
const CLEAR: u8 = 255;

struct GifOut {
    encoder: gif::Encoder<BufWriter<File>>,
    width: u32,
    height: u32,
    fps: f64,
    /// Frames waiting to be turned into palettes together, with how long
    /// each shows (in frame times).
    pending: Vec<(Vec<u8>, u32)>,
    /// The last frame written, which the next one is compared with.
    last: Option<Vec<u8>>,
    /// Hundredths of a second owed to later frames by rounding.
    carry: f64,
}

impl GifOut {
    fn new(file: BufWriter<File>, width: u32, height: u32, fps: f64) -> Result<GifOut, String> {
        let (w, h) = (
            u16::try_from(width).map_err(|_| "a GIF is at most 65535 pixels wide")?,
            u16::try_from(height).map_err(|_| "a GIF is at most 65535 pixels high")?,
        );
        let mut encoder = gif::Encoder::new(file, w, h, &[]).map_err(|e| e.to_string())?;
        encoder
            .set_repeat(gif::Repeat::Infinite)
            .map_err(|e| e.to_string())?;
        Ok(GifOut {
            encoder,
            width,
            height,
            fps,
            pending: Vec::new(),
            last: None,
            carry: 0.0,
        })
    }

    fn push(&mut self, rgba: Vec<u8>, ticks: u32) -> Result<(), String> {
        // The same picture again only shows the one before for longer.
        let same = match self.pending.last() {
            Some((prev, _)) => *prev == rgba,
            None => self.last.as_deref() == Some(&rgba[..]),
        };
        if same {
            if let Some(p) = self.pending.last_mut() {
                p.1 += ticks;
                return Ok(());
            }
        }
        self.pending.push((rgba, ticks));
        if self.pending.len() >= batch_size() {
            self.flush()?;
        }
        Ok(())
    }

    /// Works out the waiting frames' palettes on every core, then writes
    /// them in order.
    fn flush(&mut self) -> Result<(), String> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let pending = std::mem::take(&mut self.pending);
        let delays: Vec<u16> = pending
            .iter()
            .map(|(_, ticks)| {
                let exact = *ticks as f64 * 100.0 / self.fps + self.carry;
                let cs = exact.round().max(2.0);
                self.carry = exact - cs;
                cs.min(u16::MAX as f64) as u16
            })
            .collect();
        let (width, height) = (self.width, self.height);
        let last = self.last.take();
        let frames: Vec<Result<gif::Frame<'static>, String>> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..pending.len())
                .map(|i| {
                    let before = if i == 0 {
                        last.as_deref()
                    } else {
                        Some(&pending[i - 1].0[..])
                    };
                    let now = &pending[i].0;
                    let delay = delays[i];
                    s.spawn(move || gif_frame(now, before, width, height, delay))
                })
                .collect();
            jobs.into_iter()
                .map(|j| {
                    j.join()
                        .unwrap_or_else(|_| Err("a GIF frame failed".into()))
                })
                .collect()
        });
        for frame in frames {
            self.encoder
                .write_lzw_pre_encoded_frame(&frame?)
                .map_err(|e| e.to_string())?;
        }
        self.last = pending.into_iter().last().map(|(px, _)| px);
        Ok(())
    }

    fn finish(mut self) -> Result<(), String> {
        self.flush()?;
        let file = self.encoder.into_inner().map_err(|e| e.to_string())?;
        file.into_inner()
            .map_err(|e| e.to_string())?
            .sync_all()
            .map_err(|e| e.to_string())
    }
}

fn batch_size() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 16))
}

/// One GIF frame: the box around the pixels that changed since `before`,
/// with unchanged pixels clear, in a palette made for this frame alone.
/// Graphs often use few enough colors to keep every one exactly; the rest
/// go through NeuQuant.
fn gif_frame(
    now: &[u8],
    before: Option<&[u8]>,
    width: u32,
    height: u32,
    delay: u16,
) -> Result<gif::Frame<'static>, String> {
    let (w, h) = (width as usize, height as usize);
    let px = |buf: &[u8], i: usize| -> u32 {
        u32::from_le_bytes([buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], 0])
    };
    // The changed box.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    match before {
        Some(b) => {
            for y in 0..h {
                let row = y * w;
                let first = (0..w).find(|&x| px(now, row + x) != px(b, row + x));
                if let Some(first) = first {
                    let last = (first..w)
                        .rev()
                        .find(|&x| px(now, row + x) != px(b, row + x))
                        .unwrap_or(first);
                    x0 = x0.min(first);
                    x1 = x1.max(last + 1);
                    y0 = y0.min(y);
                    y1 = y + 1;
                }
            }
        }
        None => (x0, y0, x1, y1) = (0, 0, w, h),
    }
    if x1 <= x0 || y1 <= y0 {
        // Nothing changed: one clear pixel holds the delay.
        (x0, y0, x1, y1) = (0, 0, 1, 1);
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    // The changed pixels' colors, and the box's pixels as colors or clear.
    let mut cells: Vec<Option<u32>> = Vec::with_capacity(bw * bh);
    let mut changed: Vec<u8> = Vec::new();
    let mut exact: std::collections::HashMap<u32, u8> = std::collections::HashMap::new();
    let mut too_many = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * w + x;
            let c = px(now, i);
            let keep = before.is_none_or(|b| px(b, i) != c);
            if keep {
                changed.extend_from_slice(&[now[i * 4], now[i * 4 + 1], now[i * 4 + 2], 255]);
                if !too_many && !exact.contains_key(&c) {
                    if exact.len() < CLEAR as usize {
                        let n = exact.len() as u8;
                        exact.insert(c, n);
                    } else {
                        too_many = true;
                    }
                }
                cells.push(Some(c));
            } else {
                cells.push(None);
            }
        }
    }
    let mut palette = vec![0u8; 256 * 3];
    let indices: Vec<u8> = if !too_many {
        for (&c, &n) in &exact {
            let n = n as usize * 3;
            palette[n..n + 3].copy_from_slice(&c.to_le_bytes()[..3]);
        }
        cells
            .iter()
            .map(|c| c.map_or(CLEAR, |c| exact[&c]))
            .collect()
    } else {
        // Sample about 100,000 pixels to learn from: quick, and plenty.
        let sample = (changed.len() / 4 / 100_000).clamp(1, 30) as i32;
        let quant = color_quant::NeuQuant::new(sample, CLEAR as usize, &changed);
        for (i, rgb) in quant.color_map_rgb().chunks(3).enumerate() {
            palette[i * 3..i * 3 + 3].copy_from_slice(rgb);
        }
        // Many neighbouring pixels share a color: remember the last few.
        let mut cache = vec![(u32::MAX, 0u8); 4096];
        cells
            .iter()
            .map(|c| match c {
                None => CLEAR,
                Some(c) => {
                    let slot = ((c.wrapping_mul(2_654_435_761)) >> 20) as usize & 4095;
                    if cache[slot].0 == *c {
                        return cache[slot].1;
                    }
                    let b = c.to_le_bytes();
                    let n = quant.index_of(&[b[0], b[1], b[2], 255]) as u8;
                    cache[slot] = (*c, n);
                    n
                }
            })
            .collect()
    };
    let mut frame = gif::Frame {
        left: x0 as u16,
        top: y0 as u16,
        width: bw as u16,
        height: bh as u16,
        delay,
        dispose: gif::DisposalMethod::Keep,
        transparent: before.map(|_| CLEAR),
        palette: Some(palette),
        buffer: std::borrow::Cow::Owned(indices),
        ..Default::default()
    };
    frame.make_lzw_pre_encoded();
    Ok(frame)
}

// ---------------------------------------------------------------- MP4 ---

struct Mp4Out {
    encoder: openh264::encoder::Encoder,
    mux: mp4::Mp4Writer<BufWriter<File>>,
    /// The track is added with the first frame, which brings the stream's
    /// parameter sets.
    track: bool,
    width: u32,
    /// The picture's size in the video: even, as H.264 needs.
    vw: usize,
    vh: usize,
    fps: f64,
    /// Frame times written so far.
    ticks: u64,
    /// The last frame's sample, written once the next one says how long
    /// it shows.
    held: Option<mp4::Mp4Sample>,
    yuv: Vec<u8>,
}

/// The track's clock: a frame time is `TICK` of these.
const TICK: u32 = 1000;

impl Mp4Out {
    fn new(file: BufWriter<File>, width: u32, height: u32, fps: f64) -> Result<Mp4Out, String> {
        use openh264::encoder::{
            BitRate, EncoderConfig, FrameRate, IntraFramePeriod, QpRange, RateControlMode,
            VuiConfig,
        };
        let (vw, vh) = ((width & !1) as usize, (height & !1) as usize);
        // Graphs are sharp lines on flat paper: a generous rate keeps them
        // crisp (about 12 Mbit/s at 1080p and 30 frames a second).
        let bps = (vw as f64 * vh as f64 * fps * 0.2).clamp(2e6, 60e6) as u32;
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bps))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .rate_control_mode(RateControlMode::Quality)
            .skip_frames(false)
            // Faint gridlines vanish past about 26; this keeps them.
            .qp(QpRange::new(8, 20))
            .background_detection(false)
            .adaptive_quantization(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames((fps * 2.0).round() as u32))
            .vui(VuiConfig::bt709());
        let encoder = openh264::encoder::Encoder::with_api_config(
            openh264::OpenH264API::from_source(),
            config,
        )
        .map_err(|e| format!("could not start the video encoder: {e}"))?;
        let config = mp4::Mp4Config {
            major_brand: "isom".parse().map_err(|_| "mp4 brand")?,
            minor_version: 512,
            compatible_brands: ["isom", "iso2", "avc1", "mp41"]
                .iter()
                .filter_map(|b| b.parse().ok())
                .collect(),
            timescale: 1000,
        };
        let mux = mp4::Mp4Writer::write_start(file, &config).map_err(|e| e.to_string())?;
        Ok(Mp4Out {
            encoder,
            mux,
            track: false,
            width,
            vw,
            vh,
            fps,
            ticks: 0,
            held: None,
            yuv: vec![0; vw * vh * 3 / 2],
        })
    }

    fn timescale(&self) -> u32 {
        (self.fps * TICK as f64).round() as u32
    }

    fn push(&mut self, rgba: &[u8], ticks: u32) -> Result<(), String> {
        rgba_to_yuv420(rgba, self.width as usize, self.vw, self.vh, &mut self.yuv);
        let yuv = openh264::formats::YUVBuffer::from_vec(self.yuv.clone(), self.vw, self.vh);
        let millis = (self.ticks as f64 * 1000.0 / self.fps) as u64;
        let stream = self
            .encoder
            .encode_at(&yuv, openh264::Timestamp::from_millis(millis))
            .map_err(|e| format!("video encoder: {e}"))?;
        let sync = matches!(stream.frame_type(), openh264::encoder::FrameType::IDR);
        let (mut sps, mut pps, mut sample) = (None, None, Vec::new());
        for l in 0..stream.num_layers() {
            let Some(layer) = stream.layer(l) else {
                continue;
            };
            for n in 0..layer.nal_count() {
                let Some(nal) = layer.nal_unit(n) else {
                    continue;
                };
                let body = strip_start_code(nal);
                match body.first().map(|b| b & 0x1f) {
                    Some(7) => sps = Some(body.to_vec()),
                    Some(8) => pps = Some(body.to_vec()),
                    Some(_) => {
                        sample.extend_from_slice(&(body.len() as u32).to_be_bytes());
                        sample.extend_from_slice(body);
                    }
                    None => {}
                }
            }
        }
        if !self.track {
            let (Some(sps), Some(pps)) = (sps, pps) else {
                return Err("the video encoder gave no stream header".into());
            };
            let track = mp4::TrackConfig {
                track_type: mp4::TrackType::Video,
                timescale: self.timescale(),
                language: "und".into(),
                media_conf: mp4::MediaConfig::AvcConfig(mp4::AvcConfig {
                    width: self.vw as u16,
                    height: self.vh as u16,
                    seq_param_set: sps,
                    pic_param_set: pps,
                }),
            };
            self.mux.add_track(&track).map_err(|e| e.to_string())?;
            self.track = true;
        }
        let start = self.ticks * TICK as u64;
        self.ticks += ticks as u64;
        if sample.is_empty() {
            // A skipped frame: the one before shows for longer.
            if let Some(h) = &mut self.held {
                h.duration += ticks * TICK;
            }
            return Ok(());
        }
        let next = mp4::Mp4Sample {
            start_time: start,
            duration: ticks * TICK,
            rendering_offset: 0,
            is_sync: sync,
            bytes: sample.into(),
        };
        if let Some(h) = self.held.replace(next) {
            self.mux.write_sample(1, &h).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(), String> {
        if let Some(h) = self.held.take() {
            self.mux.write_sample(1, &h).map_err(|e| e.to_string())?;
        }
        if !self.track {
            return Err("nothing was recorded".into());
        }
        self.mux.write_end().map_err(|e| e.to_string())?;
        let file = self.mux.into_writer();
        file.into_inner()
            .map_err(|e| e.to_string())?
            .sync_all()
            .map_err(|e| e.to_string())
    }
}

fn strip_start_code(nal: &[u8]) -> &[u8] {
    if nal.starts_with(&[0, 0, 0, 1]) {
        &nal[4..]
    } else if nal.starts_with(&[0, 0, 1]) {
        &nal[3..]
    } else {
        nal
    }
}

/// RGBA (rows `stride` pixels wide) to planar 4:2:0 YUV, BT.709 at video
/// levels, the first `w` x `h` pixels (both even).
fn rgba_to_yuv420(rgba: &[u8], stride: usize, w: usize, h: usize, out: &mut [u8]) {
    let (ys, rest) = out.split_at_mut(w * h);
    let (us, vs) = rest.split_at_mut(w * h / 4);
    let at = |x: usize, y: usize| {
        let i = (y * stride + x) * 4;
        [rgba[i] as f32, rgba[i + 1] as f32, rgba[i + 2] as f32]
    };
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = at(x, y);
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            ys[y * w + x] = (16.0 + luma * (219.0 / 255.0)).round() as u8;
        }
    }
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let mut sum = [0.0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = at(2 * x + dx, 2 * y + dy);
                for k in 0..3 {
                    sum[k] += p[k] * 0.25;
                }
            }
            let [r, g, b] = sum;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let cb = (b - luma) / 1.8556;
            let cr = (r - luma) / 1.5748;
            us[y * (w / 2) + x] = (128.0 + cb * (224.0 / 255.0)).round().clamp(0.0, 255.0) as u8;
            vs[y * (w / 2) + x] = (128.0 + cr * (224.0 / 255.0)).round().clamp(0.0, 255.0) as u8;
        }
    }
}

// ------------------------------------------------------------- frames ---

/// What changes from frame to frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    /// The slider row `id` goes from `from` to `to` (and back, with
    /// `back`), in steps of `step` when it has one.
    Slider {
        id: u64,
        from: f64,
        to: f64,
        back: bool,
    },
    /// The 3D box turns round `turns` times (negative turns go the other
    /// way); it loops without a seam.
    Spin { turns: f64 },
    /// The view zooms in on its middle from `from_width` units across to
    /// the view as it is (out, the other way, with `out`).
    Zoom { from_width: f64, out: bool },
}

impl Motion {
    /// From the panel's `{kind, ...}`.
    pub fn from_json(m: &Value) -> Result<Motion, String> {
        let num = |k: &str| m[k].as_f64().filter(|v| v.is_finite());
        match m["kind"].as_str() {
            Some("slider") => Ok(Motion::Slider {
                id: m["id"].as_u64().ok_or("pick a slider")?,
                from: num("from").ok_or("the slider needs a start")?,
                to: num("to").ok_or("the slider needs an end")?,
                back: m["back"].as_bool().unwrap_or(false),
            }),
            Some("spin") => Ok(Motion::Spin {
                turns: num("turns").filter(|t| *t != 0.0).unwrap_or(1.0),
            }),
            Some("zoom") => Ok(Motion::Zoom {
                from_width: num("fromWidth")
                    .filter(|w| *w > 0.0)
                    .ok_or("the zoom needs a width to start from")?,
                out: m["out"].as_bool().unwrap_or(false),
            }),
            _ => Err("pick what to animate".into()),
        }
    }

    /// Where frame `i` of `n` is along the motion, from 0 to 1. Loops (a
    /// spin, a slider there and back) leave out the last frame, which is
    /// the first again; the rest end on it.
    fn at(&self, i: usize, n: usize) -> f64 {
        let n = n.max(1);
        match self {
            Motion::Spin { .. } => i as f64 / n as f64,
            Motion::Slider { back: true, .. } => {
                let t = 2.0 * i as f64 / n as f64;
                if t <= 1.0 {
                    t
                } else {
                    2.0 - t
                }
            }
            _ if n == 1 => 1.0,
            _ => i as f64 / (n - 1) as f64,
        }
    }
}

/// Everything an export draws from: a copy of the graph as it is, taken
/// on the UI thread, so the work can go on in the background.
#[derive(Clone)]
pub struct Graph {
    pub rows: Value,
    pub grid: GridSettings,
    pub mode: Mode,
    pub geometry: bool,
    /// The 2D view with its centre in world units, and an extreme zoom's
    /// many-digit centre when there is one (the view's centre is then an
    /// offset from it).
    pub viewport: Viewport,
    pub anchor: Option<Anchor>,
    pub view3: View3,
    /// Screen pixels per CSS pixel the view was drawn at.
    pub scale: f32,
}

/// An export to make.
pub struct Job {
    pub graph: Graph,
    pub motion: Motion,
    pub path: PathBuf,
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub seconds: f64,
}

impl Job {
    pub fn frames(&self) -> usize {
        let fps = self.format.fps(self.fps);
        ((self.seconds.clamp(0.1, 600.0) * fps).round() as usize).max(1)
    }
}

/// The slider rows a motion can sweep: `[{id, name, min, max, step,
/// value}]`, for the export box.
pub fn sliders(rows: &Value, engine: &Engine) -> Value {
    let mut out = Vec::new();
    let mut named: Vec<(&String, &u64)> = engine.sliders.iter().collect();
    named.sort_by_key(|(_, id)| **id);
    for (name, id) in named {
        let Some(row) = rows
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["id"].as_u64() == Some(*id))
        else {
            continue;
        };
        let latex = row["latex"].as_str().unwrap_or("");
        let Some((lhs, rhs)) = latex.split_once('=') else {
            continue;
        };
        let s = &row["slider"];
        let value: f64 = rhs.trim().parse().unwrap_or(0.0);
        out.push(json!({
            "id": id,
            "name": name,
            "latex": lhs,
            "min": s["min"].as_f64().unwrap_or(-10.0),
            "max": s["max"].as_f64().unwrap_or(10.0),
            "step": s["step"].as_f64(),
            "value": value,
        }));
    }
    Value::Array(out)
}

/// A slider's value as the panel would type it.
fn slider_text(v: f64, step: Option<f64>) -> String {
    let v = match step.filter(|s| *s > 0.0) {
        Some(s) => (v / s).round() * s,
        None => v,
    };
    let mut text = format!("{v:.10}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    if text == "-0" {
        text = "0".into();
    }
    text
}

/// Draws the job's frames offscreen and writes them, calling `progress`
/// with frames done and the total now and then. Stops early, deleting the
/// file, once `cancel` is set. Returns the frames written.
pub fn render(
    gpu: &Gpu,
    job: &Job,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Result<u64, String> {
    let result = render_frames(gpu, job, cancel, &mut progress);
    if result.is_err() || cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&job.path);
    }
    result
}

fn render_frames(
    gpu: &Gpu,
    job: &Job,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<u64, String> {
    let (width, height) = (job.width.clamp(16, 4096), job.height.clamp(16, 4096));
    let (width, height) = if job.format == Format::Mp4 {
        (width & !1, height & !1)
    } else {
        (width, height)
    };
    let g = &job.graph;
    let mut engine = Engine::default();
    engine.grid = g.grid.clone();
    engine.mode = g.mode;
    engine.geometry = g.geometry;
    let mut rows = g.rows.clone();
    engine.update(&rows);
    let mut text = TextAtlas::system();
    let mut target = Offscreen::new(gpu, width, height);
    let mut writer = Writer::create(&job.path, job.format, width, height, job.fps)?;
    let n = job.frames();
    let three_d = g.mode == Mode::ThreeD;
    let scale = g.scale.clamp(0.5, 4.0);

    // The views the motion starts from, fitted to the new size.
    let mut view3 = g.view3;
    view3.resize(width as f64, height as f64);
    view3.set_clip(engine.grid.clip_box);
    let base_half = view3.half;
    let base_yaw = view3.yaw;
    let (vp0, deep) = fit_2d(g, width, height);

    // A slider's row and its name.
    let slider = match &job.motion {
        Motion::Slider { id, .. } => {
            let at = rows
                .as_array()
                .and_then(|a| a.iter().position(|r| r["id"].as_u64() == Some(*id)))
                .ok_or("that slider is no longer in the graph")?;
            let latex = rows[at]["latex"].as_str().unwrap_or("").to_owned();
            let (lhs, _) = latex
                .split_once('=')
                .ok_or("that row is no longer a slider")?;
            let step = rows[at]["slider"]["step"].as_f64();
            Some((at, lhs.to_owned(), step))
        }
        _ => None,
    };

    for i in 0..n {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let t = job.motion.at(i, n);
        match &job.motion {
            Motion::Slider { from, to, .. } => {
                let (at, lhs, step) = slider.as_ref().expect("slider found above");
                let v = from + (to - from) * t;
                rows[*at]["latex"] = json!(format!("{lhs}={}", slider_text(v, *step)));
                engine.update(&rows);
            }
            Motion::Spin { turns } => {
                view3.yaw = base_yaw + std::f64::consts::TAU * turns * t;
            }
            Motion::Zoom { from_width, out } => {
                let t = if *out { 1.0 - t } else { t };
                if three_d {
                    // From `from_width` across (the box's x) to as it is.
                    let k0 = (from_width / (2.0 * base_half[0])).max(1e-12);
                    let k = k0.powf(1.0 - t);
                    view3.half = base_half.map(|h| h * k);
                } else {
                    let to = vp0.units_per_px;
                    let from = from_width / width as f64;
                    let upp = from * (to / from).powf(t);
                    let mut vp = vp0;
                    place_zoom(&mut engine, &mut vp, upp, deep.as_ref());
                    let px = draw_2d(&mut engine, &vp, scale, &mut text, &mut target, gpu);
                    writer.push(px, 1)?;
                    progress(i + 1, n);
                    continue;
                }
            }
        }
        let px = if three_d {
            engine.with_frame_3d(&view3, scale, &mut text, &[], |frame, overlay, text| {
                target.draw_3d(gpu, frame, overlay, text)
            })
        } else {
            let mut vp = vp0;
            if let Some(a) = &deep {
                engine.anchor = Some(a.clone());
                vp.center = [0.0, 0.0];
            }
            draw_2d(&mut engine, &vp, scale, &mut text, &mut target, gpu)
        };
        writer.push(px, 1)?;
        progress(i + 1, n);
    }
    writer.finish()
}

/// One picture of the graph as it is now, `width` x `height` pixels (RGBA),
/// for Copy graph as image.
pub fn still(gpu: &Gpu, g: &Graph, width: u32, height: u32) -> Vec<u8> {
    let (width, height) = (width.clamp(16, 8192), height.clamp(16, 8192));
    let mut engine = Engine::default();
    engine.grid = g.grid.clone();
    engine.mode = g.mode;
    engine.geometry = g.geometry;
    engine.update(&g.rows);
    let mut text = TextAtlas::system();
    let mut target = Offscreen::new(gpu, width, height);
    let scale = g.scale.clamp(0.5, 4.0);
    if g.mode == Mode::ThreeD {
        let mut view3 = g.view3;
        view3.resize(width as f64, height as f64);
        view3.set_clip(engine.grid.clip_box);
        return engine.with_frame_3d(&view3, scale, &mut text, &[], |frame, overlay, text| {
            target.draw_3d(gpu, frame, overlay, text)
        });
    }
    let (mut vp, deep) = fit_2d(g, width, height);
    if let Some(a) = &deep {
        engine.anchor = Some(a.clone());
        vp.center = [0.0, 0.0];
    }
    draw_2d(&mut engine, &vp, scale, &mut text, &mut target, gpu)
}

/// RGBA pixels as PNG bytes.
pub fn png_bytes(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The graph's 2D view at the export's size: the same middle, showing at
/// least what the window showed. With an extreme zoom, also the view's
/// middle with all its digits (the viewport then holds its world centre
/// only roughly).
fn fit_2d(g: &Graph, width: u32, height: u32) -> (Viewport, Option<Anchor>) {
    let live = g.viewport;
    let mut vp = live;
    let (w_world, h_world) = (
        live.units_per_px * live.width_px,
        live.y_units_per_px() * live.height_px,
    );
    vp.resize(width as f64, height as f64);
    let y_ratio = live.y_units_per_px() / live.units_per_px;
    vp.units_per_px = (w_world / width as f64).max(h_world / (height as f64 * y_ratio));
    let deep = g.anchor.as_ref().map(|a| {
        let bits = deep::bits_for(vp.units_per_px);
        a.shifted(live.center, bits)
    });
    if let Some(a) = &deep {
        vp.center = a.to_f64();
    }
    (vp, deep)
}

/// Sets the view `upp` units a pixel across, round the zoom's middle:
/// with extreme zoom, small views are drawn about the many-digit centre.
fn place_zoom(engine: &mut Engine, vp: &mut Viewport, upp: f64, deep: Option<&Anchor>) {
    vp.units_per_px = upp;
    let extreme = engine.grid.extreme_zoom && !vp.any_log();
    vp.extreme = extreme;
    match deep {
        Some(a) if extreme && upp < deep::ANCHOR_BELOW => {
            engine.anchor = Some(a.shifted([0.0, 0.0], deep::bits_for(upp)));
            vp.center = [0.0, 0.0];
        }
        // Extreme zoom on, but the view was still wide: its middle becomes
        // the anchor once the zoom gets that deep.
        None if extreme && upp < deep::ANCHOR_BELOW => {
            let a = Anchor::new(vp.center);
            engine.anchor = Some(a.shifted([0.0, 0.0], deep::bits_for(upp)));
            vp.center = [0.0, 0.0];
        }
        _ => {
            engine.anchor = None;
            if !extreme {
                vp.units_per_px = upp.max(graph_core::viewport::MIN_UNITS_PER_PX);
            }
        }
    }
}

/// One 2D frame, as the window draws it but without the corner buttons.
pub fn draw_2d(
    engine: &mut Engine,
    vp: &Viewport,
    scale: f32,
    text: &mut TextAtlas,
    target: &mut Offscreen,
    gpu: &Gpu,
) -> Vec<u8> {
    let anchored = engine.anchor.is_some();
    let scene = if anchored {
        graph_core::Scene {
            vertices: Vec::new(),
            grid_after: 0,
            shade_after: 0,
        }
    } else {
        engine.with_plot(vp, scale, |plot| build_scene(vp, scale, plot, text))
    };
    let shadings = if anchored {
        Vec::new()
    } else {
        engine.shadings(
            vp.screen_to_paper(0.0, 0.0),
            [vp.units_per_px, vp.y_units_per_px()],
            vp.log,
            scale,
        )
    };
    let fractals = engine.fractals(
        vp.to_world(0.0, 0.0),
        vp.units_per_px,
        (target.width, target.height),
    );
    target.draw_2d(gpu, &scene, text, &shadings, &fractals)
}

/// An export running in the background.
pub struct Running {
    pub cancel: Arc<AtomicBool>,
    pub done: Arc<AtomicBool>,
}

/// Starts `job` on its own thread with a copy of the GPU's handles;
/// `report` gets script for the panel (progress, then the result).
pub fn start(gpu: &Gpu, job: Job, report: impl Fn(String) + Send + 'static) -> Running {
    let gpu = Gpu {
        adapter: gpu.adapter.clone(),
        device: gpu.device.clone(),
        queue: gpu.queue.clone(),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let (c, d) = (cancel.clone(), done.clone());
    std::thread::spawn(move || {
        let mut shown = std::time::Instant::now();
        let result = render(&gpu, &job, &c, |i, n| {
            if shown.elapsed().as_millis() >= 100 || i == n {
                shown = std::time::Instant::now();
                report(format!(
                    "window.recorder && window.recorder.progress({i}, {n})"
                ));
            }
        });
        d.store(true, Ordering::Relaxed);
        report(done_script(&job.path, result, c.load(Ordering::Relaxed)));
    });
    Running { cancel, done }
}

/// The panel's word that an export (or a recording) has finished.
pub fn done_script(path: &Path, result: Result<u64, String>, cancelled: bool) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let reply = match result {
        _ if cancelled => json!({"cancelled": true}),
        Ok(frames) => {
            let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            json!({"path": path.to_string_lossy(), "name": name, "frames": frames, "bytes": bytes})
        }
        Err(e) => json!({"error": e, "name": name}),
    };
    format!("window.recorder && window.recorder.done({reply})")
}

/// `graphcalc --record OUT.gif|OUT.mp4 [WxH] [LATEX...]`: the export
/// box's work from the command line. `--motion=JSON` is what the box sends
/// (`{"kind":"slider","id":1,"from":0,"to":5}`, `{"kind":"spin"}`,
/// `{"kind":"zoom","fromWidth":20}`), with `--seconds=`, `--fps=`,
/// `--open=FILE`, `--3d`, `--view=X,Y,WIDTH`, `--deep-view=X,Y,WIDTH`,
/// `--settings=JSON`, `--scale=` and `--camera=YAW,PITCH`.
pub fn record_cli(path: &str, width: u32, height: u32, args: &[String]) -> Result<(), String> {
    let flag = |name: &str| {
        args.iter()
            .find_map(|a| a.strip_prefix(name).map(str::to_owned))
    };
    let num = |name: &str, d: f64| {
        flag(name)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(d)
    };
    let path = PathBuf::from(path);
    let format = Format::of(&path).ok_or("--record writes a .gif or an .mp4")?;
    let latex: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let (rows, space) = match flag("--open=") {
        Some(file) => {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
            let (rows, _, _) = crate::files::open_any(&text)?;
            let mut rows = rows.as_array().cloned().unwrap_or_default();
            for (i, r) in rows.iter_mut().enumerate() {
                if r["id"].as_u64().is_none() {
                    r["id"] = json!(i + 1);
                }
            }
            (Value::Array(rows), Some(crate::files::space_of(&text)))
        }
        None => {
            let rows: Vec<Value> = latex
                .iter()
                .enumerate()
                .map(|(i, l)| json!({"id": i + 1, "latex": l}))
                .collect();
            (crate::headless::block_rows(&Value::Array(rows)), None)
        }
    };
    let three_d = flag("--3d").is_some() || space.as_ref().is_some_and(|s| s.three_d);
    let mut grid = space
        .as_ref()
        .map(|s| s.settings.clone())
        .unwrap_or_default();
    if let Some(json) = flag("--settings=") {
        let value = serde_json::from_str(&json).map_err(|e| format!("--settings: {e}"))?;
        grid = crate::files::settings_from(&value);
    }
    // The view, as the window would start it on a graph this size.
    let mut viewport = Viewport::new(width as f64, height as f64);
    let mut view3 = View3::new(width as f64, height as f64);
    if let Some(s) = &space {
        if let Some(v) = s.view {
            v.apply(&mut view3);
        }
    }
    if let Some(view) = flag("--view=") {
        let p: Vec<f64> = view.split(',').filter_map(|v| v.parse().ok()).collect();
        if let [x, y, w] = p[..] {
            viewport.center = [x, y];
            viewport.units_per_px = w / width as f64;
        }
    }
    let mut anchor = None;
    if let Some(view) = flag("--deep-view=") {
        let parts: Vec<&str> = view.split(',').collect();
        let [x, y, w] = parts[..] else {
            return Err("--deep-view=X,Y,WIDTH".into());
        };
        let upp = w
            .trim()
            .parse::<f64>()
            .map_err(|e| format!("--deep-view: {e}"))?
            / width as f64;
        grid.extreme_zoom = true;
        anchor = Some(
            Anchor::parse(x, y, deep::bits_for(upp))
                .ok_or("--deep-view: X and Y must be numbers")?,
        );
        viewport.extreme = true;
        viewport.center = [0.0, 0.0];
        viewport.units_per_px = upp;
    }
    if let Some((yaw, pitch)) = flag("--camera=").and_then(|c| {
        let (a, b) = c.split_once(',')?;
        Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))
    }) {
        view3.yaw = yaw;
        view3.pitch = pitch;
    }
    let motion = match flag("--motion=") {
        Some(m) => {
            Motion::from_json(&serde_json::from_str(&m).map_err(|e| format!("--motion: {e}"))?)?
        }
        None if three_d => Motion::Spin { turns: 1.0 },
        None => Motion::Zoom {
            from_width: viewport.units_per_px * width as f64 * 10.0,
            out: false,
        },
    };
    let job = Job {
        graph: Graph {
            rows,
            grid,
            mode: if three_d { Mode::ThreeD } else { Mode::Flat },
            geometry: space.as_ref().is_some_and(|s| s.geometry),
            viewport,
            anchor,
            view3,
            scale: num("--scale=", 1.0) as f32,
        },
        motion,
        path: path.clone(),
        format,
        width,
        height,
        fps: num("--fps=", 30.0),
        seconds: num("--seconds=", 3.0),
    };
    let gpu = Gpu::new(&graph_render::new_instance(), None)?;
    let start = std::time::Instant::now();
    let cancel = AtomicBool::new(false);
    let frames = render(&gpu, &job, &cancel, |i, n| {
        if i == n || i % 30 == 0 {
            eprintln!("frame {i} of {n}");
        }
    })?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    println!(
        "wrote {} ({width}x{height}, {frames} frames, {:.1} MB) on {} in {:.1} s",
        path.display(),
        bytes as f64 / 1e6,
        gpu.describe(),
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

// --------------------------------------------------------------- live ---

/// Frames the window drew, while the graph is recorded as it is used,
/// with when each was drawn.
pub enum Live {
    Frame(Vec<u8>, std::time::Instant),
    Stop(std::time::Instant),
}

/// A recording of the window: frames go to a thread that writes them, each
/// shown until the next one came.
pub struct Recording {
    pub width: u32,
    pub height: u32,
    send: std::sync::mpsc::Sender<Live>,
}

impl Recording {
    pub fn start(
        path: PathBuf,
        format: Format,
        width: u32,
        height: u32,
        fps: f64,
        report: impl Fn(String) + Send + 'static,
    ) -> Result<Recording, String> {
        let mut writer = Writer::create(&path, format, width, height, fps)?;
        let fps = format.fps(fps);
        let started = std::time::Instant::now();
        let (send, receive) = std::sync::mpsc::channel::<Live>();
        let at = path;
        std::thread::spawn(move || {
            let slot = |t: std::time::Instant| {
                (t.saturating_duration_since(started).as_secs_f64() * fps).floor() as u64
            };
            // The frame on screen, from its time slot on.
            let mut held: Option<(Vec<u8>, u64)> = None;
            let mut result = Ok(());
            let mut end = None;
            for live in receive {
                match live {
                    Live::Frame(px, t) => {
                        let s = slot(t);
                        held = match held.take() {
                            Some((prev, from)) if s > from => {
                                if result.is_ok() {
                                    result = writer.push(prev, (s - from) as u32);
                                }
                                Some((px, s))
                            }
                            // Two frames in one slot: the later one shows.
                            Some((_, from)) => Some((px, from)),
                            None => Some((px, s)),
                        };
                    }
                    Live::Stop(t) => {
                        end = Some(slot(t));
                        break;
                    }
                }
            }
            if let (Some((px, from)), Some(end)) = (held, end) {
                if result.is_ok() {
                    result = writer.push(px, end.saturating_sub(from).max(1) as u32);
                }
            }
            let result = result.and_then(|_| writer.finish());
            let cancelled = end.is_none();
            if result.is_err() || cancelled {
                let _ = std::fs::remove_file(&at);
            }
            report(done_script(&at, result, cancelled));
        });
        Ok(Recording {
            width,
            height,
            send,
        })
    }

    /// A frame the window drew, RGBA, `width` x `height`.
    pub fn frame(&self, rgba: Vec<u8>) {
        let _ = self.send.send(Live::Frame(rgba, std::time::Instant::now()));
    }

    pub fn stop(self) {
        let _ = self.send.send(Live::Stop(std::time::Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32, k: u32) -> Vec<u8> {
        let mut px = vec![255u8; (w * h * 4) as usize];
        // A dark bar that moves with k, and a gradient corner (many colors).
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if x / 4 == k % (w / 4) {
                    px[i..i + 3].copy_from_slice(&[45, 112, 179]);
                }
                if x < 40 && y < 40 {
                    px[i] = (x * 6) as u8;
                    px[i + 1] = (y * 6) as u8;
                    px[i + 2] = ((x + y) * 3) as u8;
                }
            }
        }
        px
    }

    #[test]
    fn gif_frames_decode_to_what_went_in() {
        let dir = std::env::temp_dir().join(format!("graphcalc-gif-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.gif");
        let (w, h) = (64, 48);
        let mut writer = Writer::create(&path, Format::Gif, w, h, 30.0).unwrap();
        for k in 0..6 {
            writer.push(picture(w, h, k), 1).unwrap();
        }
        // A repeat only lengthens the last frame.
        writer.push(picture(w, h, 5), 2).unwrap();
        assert_eq!(writer.finish().unwrap(), 7);

        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(File::open(&path).unwrap()).unwrap();
        let mut screen = gif_screen(w, h);
        let mut delays = Vec::new();
        let mut k = 0;
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            screen.blit(frame);
            delays.push(frame.delay);
            let want = picture(w, h, k);
            // The first frame has too many colors for a palette and is
            // close; after it only the bar changes, in exact colors.
            for i in (0..want.len()).step_by(4) {
                let (x, y) = ((i / 4) as u32 % w, (i / 4) as u32 / w);
                let off = (0..3)
                    .map(|c| screen.px[i + c].abs_diff(want[i + c]))
                    .max()
                    .unwrap();
                let most = if x < 40 && y < 40 {
                    40
                } else if k == 0 {
                    6
                } else {
                    0
                };
                assert!(off <= most, "frame {k} at {x},{y}: {off}");
            }
            k += 1;
        }
        assert_eq!(k, 6);
        // 30 a second is 3 or 4 hundredths; the last shows three times as long.
        assert!(delays[..5].iter().all(|d| *d == 3 || *d == 4), "{delays:?}");
        assert!(delays[5] >= 9, "{delays:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Screen {
        w: u32,
        px: Vec<u8>,
    }

    fn gif_screen(w: u32, h: u32) -> Screen {
        Screen {
            w,
            px: vec![0; (w * h * 4) as usize],
        }
    }

    impl Screen {
        fn blit(&mut self, f: &gif::Frame) {
            for y in 0..f.height as u32 {
                for x in 0..f.width as u32 {
                    let s = ((y * f.width as u32 + x) * 4) as usize;
                    if f.buffer[s + 3] == 0 {
                        continue;
                    }
                    let d = (((y + f.top as u32) * self.w + x + f.left as u32) * 4) as usize;
                    self.px[d..d + 4].copy_from_slice(&f.buffer[s..s + 4]);
                }
            }
        }
    }

    #[test]
    fn mp4_holds_one_h264_track_of_every_frame() {
        let dir = std::env::temp_dir().join(format!("graphcalc-mp4-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.mp4");
        let (w, h) = (65, 48); // odd: the video drops a column
        let mut writer = Writer::create(&path, Format::Mp4, w, h, 30.0).unwrap();
        for k in 0..10 {
            writer
                .push(picture(w, h, k), if k == 9 { 3 } else { 1 })
                .unwrap();
        }
        writer.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mp4 =
            mp4::Mp4Reader::read_header(std::io::Cursor::new(&bytes), bytes.len() as u64).unwrap();
        let (_, track) = mp4.tracks().iter().next().unwrap();
        assert_eq!(track.media_type().unwrap(), mp4::MediaType::H264);
        assert_eq!((track.width(), track.height()), (64, 48));
        assert_eq!(track.sample_count(), 10);
        // 12 frame times at 30 a second.
        let seconds = track.duration().as_secs_f64();
        assert!((seconds - 0.4).abs() < 0.01, "{seconds}");

        // It decodes, close to what went in.
        let (sps, pps) = (
            track.sequence_parameter_set().unwrap().to_vec(),
            track.picture_parameter_set().unwrap().to_vec(),
        );
        let id = track.track_id();
        let count = track.sample_count();
        let mut mp4 = mp4;
        let mut decoder = openh264::decoder::Decoder::new().unwrap();
        let mut decoded = 0;
        for i in 1..=count {
            let sample = mp4.read_sample(id, i).unwrap().unwrap();
            let mut annex = Vec::new();
            if i == 1 {
                for p in [&sps, &pps] {
                    annex.extend_from_slice(&[0, 0, 0, 1]);
                    annex.extend_from_slice(p);
                }
            }
            let mut b = &sample.bytes[..];
            while b.len() > 4 {
                let n = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
                annex.extend_from_slice(&[0, 0, 0, 1]);
                annex.extend_from_slice(&b[4..4 + n]);
                b = &b[4 + n..];
            }
            if let Some(image) = decoder.decode(&annex).unwrap() {
                use openh264::formats::YUVSource;
                // Brightness, against what went in.
                let mut yuv = vec![0u8; 64 * 48 * 3 / 2];
                rgba_to_yuv420(&picture(w, h, (i - 1) as u32), w as usize, 64, 48, &mut yuv);
                let (stride, _, _) = image.strides();
                let mut err = 0.0f64;
                for y in 0..48usize {
                    for x in 0..64usize {
                        let d = image.y()[y * stride + x] as f64 - yuv[y * 64 + x] as f64;
                        err += d * d;
                    }
                }
                let psnr = 10.0 * (255.0f64.powi(2) / (err / (64.0 * 48.0)).max(1e-9)).log10();
                println!("frame {i}: PSNR {psnr:.1} dB");
                assert!(psnr > 38.0, "frame {i}: PSNR {psnr:.1} dB");
                decoded += 1;
            }
        }
        assert!(decoded >= 8, "{decoded} frames decoded");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slider_sweep_draws_each_value() {
        let Ok(gpu) = Gpu::new(&graph_render::new_instance(), None) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("graphcalc-sweep-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let rows = crate::headless::block_rows(&json!([
            {"latex": "a=1", "slider": {"min": 0, "max": 4}},
            {"latex": "y=a"},
        ]));
        let (w, h) = (120, 90);
        let job = Job {
            graph: Graph {
                rows,
                grid: GridSettings::default(),
                mode: Mode::Flat,
                geometry: false,
                viewport: Viewport::new(w as f64, h as f64),
                anchor: None,
                view3: View3::new(w as f64, h as f64),
                scale: 1.0,
            },
            motion: Motion::Slider {
                id: 1,
                from: -4.0,
                to: 4.0,
                back: false,
            },
            path: dir.join("sweep.gif"),
            format: Format::Gif,
            width: w,
            height: h,
            fps: 10.0,
            seconds: 0.5,
        };
        let mut seen = Vec::new();
        let frames = render(&gpu, &job, &AtomicBool::new(false), |i, n| {
            seen.push((i, n))
        })
        .unwrap();
        assert_eq!(frames, 5);
        assert_eq!(seen.last(), Some(&(5, 5)));
        // The line y = a moves from frame to frame, so none repeats.
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(File::open(&job.path).unwrap()).unwrap();
        let mut count = 0;
        while decoder.read_next_frame().unwrap().is_some() {
            count += 1;
        }
        assert_eq!(count, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn motions_loop_or_end_where_they_should() {
        let spin = Motion::Spin { turns: 1.0 };
        assert_eq!(spin.at(0, 4), 0.0);
        assert_eq!(spin.at(3, 4), 0.75);
        let once = Motion::Slider {
            id: 1,
            from: 0.0,
            to: 1.0,
            back: false,
        };
        assert_eq!(once.at(4, 5), 1.0);
        let back = Motion::Slider {
            id: 1,
            from: 0.0,
            to: 1.0,
            back: true,
        };
        assert_eq!(back.at(2, 4), 1.0);
        assert_eq!(back.at(3, 4), 0.5);
        assert_eq!(slider_text(0.30000000000000004, None), "0.3");
        assert_eq!(slider_text(2.26, Some(0.5)), "2.5");
        assert_eq!(slider_text(-0.0001, Some(0.1)), "0");
    }
}
