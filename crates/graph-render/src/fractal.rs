//! Fractal rows drawn by the GPU: escape-time sets (Mandelbrot and Julia)
//! and bifurcation diagrams.
//!
//! The GPU only has f32, which runs out of digits once the view is about
//! 1e-5 wide. Escape-time sets are therefore drawn by perturbation: the CPU
//! iterates one reference point in f64 and the shader iterates only each
//! pixel's small offset from it, which f32 holds to any depth the f64 view
//! can reach. When the offset stops being small (the pixel's orbit passes
//! nearer 0 than the reference's does, or the reference escapes), the
//! pixel moves onto the orbit of 0 instead and carries on ("rebasing"), so
//! one reference serves the whole view.
//!
//! A bifurcation diagram is worked out by a compute pass: each thread runs
//! x → f(r, x) for one r and counts where the orbit lands in that column,
//! and a full-area pass turns the counts into ink.

use std::collections::HashMap;
use wgpu::util::DeviceExt;

/// One fractal row for the GPU to draw this frame.
#[derive(Clone, Debug)]
pub enum Fractal {
    Escape(Escape),
    Bifurcation(Bifurcation),
    Formula(Formula),
}

/// Most colour stops a gradient can have.
pub const MAX_STOPS: usize = 16;

/// How an escape-time fractal is coloured: a gradient along how fast each
/// point escapes (or settles), and one colour for points that never do.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    /// Straight sRGB colours and where they sit along the gradient, 0 to 1,
    /// in order.
    pub stops: Vec<([f32; 3], f32)>,
    /// Points that never escape (or never settle).
    pub interior: [f32; 4],
    /// Iterations for one pass through the gradient, which then repeats;
    /// 0 spreads the gradient once over all the iterations.
    pub cycle: f32,
    /// Shifts where the gradient starts, as a share of it.
    pub offset: f32,
    pub scale: Scale,
    /// Smooth escape time rather than whole steps, which band.
    pub smooth: bool,
    /// For settling fractals, hue by where a point settles (which root),
    /// darker the longer it takes.
    pub by_root: bool,
}

/// How escape time is stretched before it picks a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
    Log,
    Sqrt,
}

/// A fractal from any recurrence z_{n+1} = f(z_n, p), one pixel per point
/// p, in f32 on the GPU.
#[derive(Clone, Debug)]
pub struct Formula {
    /// The WGSL bodies of `step` and `start`, as graph-expr writes them.
    pub step: String,
    pub start: String,
    pub constants: Vec<f32>,
    /// The world point at `reference_px`, split into a large part and
    /// the small rest, so pixels just off it keep their digits.
    pub center: [f64; 2],
    pub reference_px: [f32; 2],
    pub units_per_px: f32,
    pub iterations: u32,
    /// Escape when |z| passes this.
    pub bailout: f32,
    /// Colour by how fast z settles (|z_{n+1} - z_n| small) rather than by
    /// how fast it escapes.
    pub converge: bool,
    pub palette: Palette,
    /// The row's opacity.
    pub opacity: f32,
}

/// A Mandelbrot or Julia set, by perturbation around a reference orbit.
#[derive(Clone, Debug)]
pub struct Escape {
    /// The orbit of the reference point (Julia sets only), then the orbit
    /// of 0, each as far as it goes before escaping.
    pub orbits: Vec<[f32; 2]>,
    /// How many of `orbits` belong to the reference point; 0 for the
    /// Mandelbrot set, whose pixels all start on the orbit of 0.
    pub start_len: u32,
    /// For a Julia set each pixel starts at its own z with the same c;
    /// for the Mandelbrot set at z = 0 with its own c.
    pub julia: bool,
    /// The target pixel the reference point sits at.
    pub reference_px: [f32; 2],
    /// World units per physical pixel.
    pub units_per_px: f32,
    pub iterations: u32,
    /// Straight (not premultiplied) colour.
    pub color: [f32; 4],
    /// z → z^power + c; 2 for the Mandelbrot set.
    pub power: u32,
    /// Colours by escape time; without one, the row's colour shades the
    /// set and its filaments.
    pub palette: Option<Palette>,
}

/// Where x → f(r, x) settles for each r across the view.
#[derive(Clone, Debug)]
pub struct Bifurcation {
    /// WGSL body of `fn relation(x: f32, y: f32) -> f32`, reading r as x
    /// and the orbit's value as y, as graph-expr writes it.
    pub body: String,
    pub constants: Vec<f32>,
    /// World coordinates of the target's pixel (0, 0).
    pub origin: [f32; 2],
    pub units_per_px: f32,
    /// Where every orbit starts.
    pub start: f32,
    pub color: [f32; 4],
}

/// Steps run before an orbit is counted, so it has settled.
const TRANSIENT: u32 = 1000;
/// Steps counted per orbit.
const KEPT: u32 = 1000;
/// Orbits per pixel column, at r spread across the column.
const SAMPLES: u32 = 16;
const WORKGROUP: u32 = 64;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct EscapeUniforms {
    color: [f32; 4],
    reference_px: [f32; 2],
    units_per_px: f32,
    iterations: u32,
    start_len: u32,
    crit_offset: u32,
    crit_len: u32,
    julia: u32,
    linearize: u32,
    power: u32,
    _pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PaletteUniforms {
    /// sRGB colour, then position.
    stops: [[f32; 4]; MAX_STOPS],
    interior: [f32; 4],
    /// cycle, offset, iterations, opacity.
    params: [f32; 4],
    /// stop count (0 for none), scale, smooth, by root.
    flags: [u32; 4],
}

impl PaletteUniforms {
    fn new(palette: Option<&Palette>, iterations: u32, opacity: f32) -> Self {
        let mut out = PaletteUniforms {
            stops: [[0.0; 4]; MAX_STOPS],
            interior: [0.0; 4],
            params: [0.0, 0.0, iterations as f32, opacity],
            flags: [0; 4],
        };
        let Some(p) = palette else {
            return out;
        };
        let n = p.stops.len().min(MAX_STOPS);
        for (i, (rgb, at)) in p.stops.iter().take(n).enumerate() {
            out.stops[i] = [rgb[0], rgb[1], rgb[2], *at];
        }
        out.interior = [
            p.interior[0],
            p.interior[1],
            p.interior[2],
            p.interior[3] * opacity,
        ];
        out.params[0] = p.cycle.max(0.0);
        out.params[1] = p.offset;
        out.flags = [
            n as u32,
            match p.scale {
                Scale::Linear => 0,
                Scale::Log => 1,
                Scale::Sqrt => 2,
            },
            p.smooth as u32,
            p.by_root as u32,
        ];
        out
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FormulaUniforms {
    center_hi: [f32; 2],
    center_lo: [f32; 2],
    reference_px: [f32; 2],
    units_per_px: f32,
    iterations: u32,
    bailout: f32,
    converge: u32,
    linearize: u32,
    _pad: u32,
    k: [[f32; 4]; crate::MAX_CONSTANTS / 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BifurcationUniforms {
    color: [f32; 4],
    origin: [f32; 2],
    units_per_px: f32,
    start: f32,
    width: u32,
    height: u32,
    samples: u32,
    transient: u32,
    kept: u32,
    linearize: u32,
    _pad: [u32; 2],
    k: [[f32; 4]; crate::MAX_CONSTANTS / 4],
}

struct BifurcationPipelines {
    compute: wgpu::ComputePipeline,
    render: wgpu::RenderPipeline,
    last_used: u64,
}

/// What a prepared fractal draws with.
enum Prepared {
    Escape(wgpu::BindGroup),
    Bifurcation(String, wgpu::BindGroup),
    Formula(String, wgpu::BindGroup),
}

pub struct FractalRenderer {
    escape_layout: wgpu::BindGroupLayout,
    escape: Option<(wgpu::TextureFormat, u32, wgpu::RenderPipeline)>,
    count_layout: wgpu::BindGroupLayout,
    ink_layout: wgpu::BindGroupLayout,
    bifurcations: HashMap<String, BifurcationPipelines>,
    /// Formula fractals' pipelines, by their source, with the frame each
    /// was last used.
    formulas: HashMap<String, (wgpu::RenderPipeline, u64)>,
    /// One count buffer per bifurcation row, kept between frames.
    counts: Vec<wgpu::Buffer>,
    prepared: Vec<Prepared>,
    frame: u64,
}

/// Bifurcation pipelines unused for this many frames are dropped.
const PIPELINE_LIFETIME: u64 = 600;

impl FractalRenderer {
    pub fn new(gpu: &crate::Gpu) -> Self {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let storage = |read_only| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            gpu.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some(label),
                    entries,
                })
        };
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let compute = wgpu::ShaderStages::COMPUTE;
        Self {
            escape_layout: layout(
                "escape",
                &[
                    entry(0, fragment, uniform),
                    entry(1, fragment, storage(true)),
                    entry(2, fragment, uniform),
                ],
            ),
            escape: None,
            count_layout: layout(
                "bifurcation count",
                &[
                    entry(0, compute, uniform),
                    entry(1, compute, storage(false)),
                ],
            ),
            ink_layout: layout(
                "bifurcation ink",
                &[
                    entry(0, fragment, uniform),
                    entry(1, fragment, storage(true)),
                ],
            ),
            bifurcations: HashMap::new(),
            formulas: HashMap::new(),
            counts: Vec::new(),
            prepared: Vec::new(),
            frame: 0,
        }
    }

    /// Compiles what this frame needs, uploads each fractal's data and runs
    /// the bifurcation counts, ahead of the pass that draws them.
    pub fn prepare(
        &mut self,
        gpu: &crate::Gpu,
        format: wgpu::TextureFormat,
        samples: u32,
        target_size: (u32, u32),
        fractals: &[Fractal],
    ) {
        self.frame += 1;
        self.prepared.clear();
        let device = &gpu.device;
        let linearize = format.is_srgb() as u32;
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut bifurcation = 0;
        for fractal in fractals {
            match fractal {
                Fractal::Escape(e) => {
                    if !matches!(&self.escape, Some((f, s, _)) if *f == format && *s == samples) {
                        let pipeline = self.render_pipeline(
                            gpu,
                            format,
                            samples,
                            &self.escape_layout,
                            &escape_source(),
                        );
                        self.escape = Some((format, samples, pipeline));
                    }
                    let crit_len = e.orbits.len() as u32 - e.start_len;
                    let uniforms = EscapeUniforms {
                        color: e.color,
                        reference_px: e.reference_px,
                        units_per_px: e.units_per_px,
                        iterations: e.iterations,
                        start_len: if e.julia { e.start_len } else { crit_len },
                        crit_offset: e.start_len,
                        crit_len,
                        julia: e.julia as u32,
                        linearize,
                        power: e.power.max(2),
                        _pad: [0; 2],
                    };
                    let palette =
                        PaletteUniforms::new(e.palette.as_ref(), e.iterations, e.color[3]);
                    let orbits = if e.orbits.is_empty() {
                        &[[0.0, 0.0]][..]
                    } else {
                        &e.orbits[..]
                    };
                    let bind = self.bind_with(
                        gpu,
                        &self.escape_layout,
                        bytemuck::bytes_of(&uniforms),
                        &device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("escape orbits"),
                            contents: bytemuck::cast_slice(orbits),
                            usage: wgpu::BufferUsages::STORAGE,
                        }),
                        Some(bytemuck::bytes_of(&palette)),
                    );
                    self.prepared.push(Prepared::Escape(bind));
                }
                Fractal::Formula(f) => {
                    let source = formula_source(&f.step, &f.start);
                    let key = format!("{format:?}/{samples}/{source}");
                    if !self.formulas.contains_key(&key) {
                        let pipeline = self.render_pipeline(
                            gpu,
                            format,
                            samples,
                            &self.escape_layout,
                            &source,
                        );
                        self.formulas.insert(key.clone(), (pipeline, self.frame));
                    }
                    if let Some(entry) = self.formulas.get_mut(&key) {
                        entry.1 = self.frame;
                    }
                    let split = |v: f64| {
                        let hi = v as f32;
                        (hi, (v - hi as f64) as f32)
                    };
                    let (cx, cx_lo) = split(f.center[0]);
                    let (cy, cy_lo) = split(f.center[1]);
                    let mut k = [[0.0; 4]; crate::MAX_CONSTANTS / 4];
                    for (i, &v) in f.constants.iter().take(crate::MAX_CONSTANTS).enumerate() {
                        k[i / 4][i % 4] = v;
                    }
                    let uniforms = FormulaUniforms {
                        center_hi: [cx, cy],
                        center_lo: [cx_lo, cy_lo],
                        reference_px: f.reference_px,
                        units_per_px: f.units_per_px,
                        iterations: f.iterations,
                        bailout: f.bailout * f.bailout,
                        converge: f.converge as u32,
                        linearize,
                        _pad: 0,
                        k,
                    };
                    let palette = PaletteUniforms::new(Some(&f.palette), f.iterations, f.opacity);
                    // The layout wants a storage buffer; this pass reads none.
                    let empty = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("formula unused"),
                        contents: bytemuck::cast_slice(&[[0.0f32; 2]]),
                        usage: wgpu::BufferUsages::STORAGE,
                    });
                    let bind = self.bind_with(
                        gpu,
                        &self.escape_layout,
                        bytemuck::bytes_of(&uniforms),
                        &empty,
                        Some(bytemuck::bytes_of(&palette)),
                    );
                    self.prepared.push(Prepared::Formula(key, bind));
                }
                Fractal::Bifurcation(b) => {
                    if !self.bifurcations.contains_key(&b.body) {
                        let source = bifurcation_source(&b.body);
                        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                            label: Some("bifurcation"),
                            source: wgpu::ShaderSource::Wgsl(source.clone().into()),
                        });
                        let layout =
                            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                                label: Some("bifurcation count"),
                                bind_group_layouts: &[Some(&self.count_layout)],
                                immediate_size: 0,
                            });
                        let compute =
                            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                                label: Some("bifurcation count"),
                                layout: Some(&layout),
                                module: &module,
                                entry_point: Some("count"),
                                compilation_options: Default::default(),
                                cache: None,
                            });
                        let render = self.render_pipeline(
                            gpu,
                            format,
                            samples,
                            &self.ink_layout,
                            &ink_source(),
                        );
                        self.bifurcations.insert(
                            b.body.clone(),
                            BifurcationPipelines {
                                compute,
                                render,
                                last_used: self.frame,
                            },
                        );
                    }
                    let pipelines = self.bifurcations.get_mut(&b.body).expect("inserted");
                    pipelines.last_used = self.frame;
                    let (w, h) = (target_size.0.max(1), target_size.1.max(1));
                    let size = w as u64 * h as u64 * 4;
                    if self.counts.len() <= bifurcation || self.counts[bifurcation].size() != size {
                        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("bifurcation counts"),
                            size,
                            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        if self.counts.len() <= bifurcation {
                            self.counts.push(buffer);
                        } else {
                            self.counts[bifurcation] = buffer;
                        }
                    }
                    let counts = &self.counts[bifurcation];
                    bifurcation += 1;
                    let mut k = [[0.0; 4]; crate::MAX_CONSTANTS / 4];
                    for (i, &v) in b.constants.iter().take(crate::MAX_CONSTANTS).enumerate() {
                        k[i / 4][i % 4] = v;
                    }
                    let uniforms = BifurcationUniforms {
                        color: b.color,
                        origin: b.origin,
                        units_per_px: b.units_per_px,
                        start: b.start,
                        width: w,
                        height: h,
                        samples: SAMPLES,
                        transient: TRANSIENT,
                        kept: KEPT,
                        linearize,
                        _pad: [0; 2],
                        k,
                    };
                    let bytes = bytemuck::bytes_of(&uniforms);
                    let count_bind = self.bind(gpu, &self.count_layout, bytes, counts);
                    encoder.clear_buffer(counts, 0, None);
                    {
                        let mut pass = encoder.begin_compute_pass(&Default::default());
                        let pipelines = &self.bifurcations[&b.body];
                        pass.set_pipeline(&pipelines.compute);
                        pass.set_bind_group(0, &count_bind, &[]);
                        pass.dispatch_workgroups((w * SAMPLES).div_ceil(WORKGROUP), 1, 1);
                    }
                    let ink_bind = self.bind(gpu, &self.ink_layout, bytes, counts);
                    self.prepared
                        .push(Prepared::Bifurcation(b.body.clone(), ink_bind));
                }
            }
        }
        gpu.queue.submit(Some(encoder.finish()));
        let frame = self.frame;
        self.bifurcations
            .retain(|_, p| frame - p.last_used < PIPELINE_LIFETIME);
        self.formulas
            .retain(|_, (_, used)| frame - *used < PIPELINE_LIFETIME);
        self.counts.truncate(bifurcation);
    }

    /// Draws every fractal prepared this frame, one full-area triangle each.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        for prepared in &self.prepared {
            let (pipeline, bind) = match prepared {
                Prepared::Escape(bind) => match &self.escape {
                    Some((_, _, pipeline)) => (pipeline, bind),
                    None => continue,
                },
                Prepared::Bifurcation(body, bind) => match self.bifurcations.get(body) {
                    Some(p) => (&p.render, bind),
                    None => continue,
                },
                Prepared::Formula(key, bind) => match self.formulas.get(key) {
                    Some((p, _)) => (p, bind),
                    None => continue,
                },
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    pub fn has_work(&self) -> bool {
        !self.prepared.is_empty()
    }

    fn bind(
        &self,
        gpu: &crate::Gpu,
        layout: &wgpu::BindGroupLayout,
        uniforms: &[u8],
        storage: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        self.bind_with(gpu, layout, uniforms, storage, None)
    }

    fn bind_with(
        &self,
        gpu: &crate::Gpu,
        layout: &wgpu::BindGroupLayout,
        uniforms: &[u8],
        storage: &wgpu::Buffer,
        palette: Option<&[u8]>,
    ) -> wgpu::BindGroup {
        let palette = palette.map(|bytes| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("fractal palette"),
                    contents: bytes,
                    usage: wgpu::BufferUsages::UNIFORM,
                })
        });
        let uniforms = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fractal uniforms"),
                contents: uniforms,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fractal"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: storage.as_entire_binding(),
                },
            ]
            .into_iter()
            .chain(palette.as_ref().map(|p| wgpu::BindGroupEntry {
                binding: 2,
                resource: p.as_entire_binding(),
            }))
            .collect::<Vec<_>>(),
        })
    }

    fn render_pipeline(
        &self,
        gpu: &crate::Gpu,
        format: wgpu::TextureFormat,
        samples: u32,
        bind_layout: &wgpu::BindGroupLayout,
        source: &str,
    ) -> wgpu::RenderPipeline {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fractal"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fractal"),
            bind_group_layouts: &[Some(bind_layout)],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fractal"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    }
}

/// The vertex stage and colour helpers every fractal pass shares.
const COMMON: &str = r#"
fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle that covers the whole viewport.
    let p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0), vec2<f32>(-1.0, 1.0), vec2<f32>(3.0, 1.0));
    return vec4<f32>(p[i], 0.0, 1.0);
}

fn ink(color: vec4<f32>, alpha: f32, linearize: u32) -> vec4<f32> {
    var rgb = color.rgb;
    if (linearize != 0u) {
        rgb = to_linear(rgb);
    }
    return vec4<f32>(rgb, color.a * alpha);
}
"#;

/// The gradient colouring escape-time fractals share. `mu` is the smooth
/// escape time and `n` the whole one; `root` where a settling point ends.
const PALETTE: &str = r#"
struct Palette {
    stops: array<vec4<f32>, 16>,
    interior: vec4<f32>,
    params: vec4<f32>,
    flags: vec4<u32>,
};
@group(0) @binding(2) var<uniform> pal: Palette;

fn pal_scaled(v: f32) -> f32 {
    let m = max(v, 0.0);
    switch pal.flags.y {
        case 1u: { return log(1.0 + m); }
        case 2u: { return sqrt(m); }
        default: { return m; }
    }
}

// The gradient at t in [0, 1). When it repeats, the last stop blends back
// into the first across the gap, so the bands have no seam.
fn pal_gradient(t: f32, wrap: bool) -> vec3<f32> {
    let n = pal.flags.x;
    let first = pal.stops[0];
    let last = pal.stops[n - 1u];
    if (t <= first.w || t >= last.w) {
        if (!wrap) {
            return select(last.rgb, first.rgb, t <= first.w);
        }
        let gap = 1.0 - last.w + first.w;
        var s = t - last.w;
        if (t <= first.w) {
            s = t + 1.0 - last.w;
        }
        let f = select(0.0, clamp(s / gap, 0.0, 1.0), gap > 1e-6);
        return mix(last.rgb, first.rgb, f);
    }
    for (var i = 1u; i < n; i += 1u) {
        let b = pal.stops[i];
        if (t <= b.w) {
            let a = pal.stops[i - 1u];
            let f = select(0.0, (t - a.w) / (b.w - a.w), b.w - a.w > 1e-6);
            return mix(a.rgb, b.rgb, f);
        }
    }
    return last.rgb;
}

fn pal_color(mu: f32, n: u32, root: vec2<f32>) -> vec4<f32> {
    var m = f32(n);
    if (pal.flags.z != 0u) {
        m = mu;
    }
    let cycle = pal.params.x;
    let offset = pal.params.y;
    var rgb: vec3<f32>;
    if (pal.flags.w != 0u) {
        // Hue by which point it settles on, darker the longer it took.
        let t = fract(atan2(root.y, root.x) / 6.2831853 + offset);
        let speed = select(pal_scaled(m) / max(pal_scaled(pal.params.z), 1e-6),
            pal_scaled(m) / max(pal_scaled(cycle), 1e-6), cycle > 0.0);
        rgb = pal_gradient(t, true) * (0.25 + 0.75 * exp(-2.0 * speed));
    } else if (cycle > 0.0) {
        let t = fract(pal_scaled(m) / max(pal_scaled(cycle), 1e-6) + offset);
        rgb = pal_gradient(t, true);
    } else {
        let t = clamp(pal_scaled(m) / max(pal_scaled(pal.params.z), 1e-6) + offset, 0.0, 1.0);
        rgb = pal_gradient(t, false);
    }
    return vec4<f32>(rgb, pal.params.w);
}
"#;

fn escape_source() -> String {
    format!(
        r#"
struct Uniforms {{
    color: vec4<f32>,
    reference_px: vec2<f32>,
    units_per_px: f32,
    iterations: u32,
    start_len: u32,
    crit_offset: u32,
    crit_len: u32,
    julia: u32,
    linearize: u32,
    power: u32,
}};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> orbits: array<vec2<f32>>;
{COMMON}
{PALETTE}

fn mul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {{
    return vec2<f32>(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}}

const BAILOUT: f32 = 4096.0;

// a to the power k, for a whole k from 0 up.
fn cpow(a: vec2<f32>, k: u32) -> vec2<f32> {{
    var r = vec2<f32>(1.0, 0.0);
    for (var i = 0u; i < k; i += 1u) {{
        r = mul(r, a);
    }}
    return r;
}}

// (Z + dz)^d - Z^d, without subtracting two nearly equal numbers: the sum
// of C(d, j) Z^(d-j) dz^j for j from 1 to d, by Horner's rule in dz.
fn pdelta(zr: vec2<f32>, dz: vec2<f32>, d: u32) -> vec2<f32> {{
    if (d == 2u) {{
        return mul(2.0 * zr + dz, dz);
    }}
    var acc = vec2<f32>(0.0);
    var binom = 1.0;
    for (var j = d; j >= 1u; j -= 1u) {{
        acc = mul(acc + binom * cpow(zr, d - j), dz);
        // C(d, j - 1) from C(d, j).
        binom = binom * f32(j) / f32(d - j + 1u);
    }}
    return acc;
}}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    // This pixel's offset from the reference point, in world units; y
    // grows upwards on the graph.
    let d = (pos.xy - u.reference_px) * vec2<f32>(u.units_per_px, -u.units_per_px);
    var dz = select(vec2<f32>(0.0), d, u.julia != 0u);
    let dc = select(d, vec2<f32>(0.0), u.julia != 0u);
    // Which orbit the pixel follows (it starts on the reference's and may
    // move to the orbit of 0), and how far along it is.
    var base = 0u;
    var len = u.start_len;
    var m = 0u;
    var z = orbits[0] + dz;
    var n = 0u;
    var r2 = dot(z, z);
    // dz/dc (or dz/dz₀ for a Julia set), for the distance to the set.
    var der = select(vec2<f32>(0.0), vec2<f32>(1.0, 0.0), u.julia != 0u);
    let one = select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0), u.julia != 0u);
    loop {{
        if (n >= u.iterations || r2 > BAILOUT) {{
            break;
        }}
        der = f32(u.power) * mul(cpow(z, u.power - 1u), der) + one;
        // (Z + dz)^d + c = Z^d + C + ((Z + dz)^d - Z^d) + dc, and Z^d + C
        // is the next step of the orbit.
        dz = pdelta(orbits[base + m], dz, u.power) + dc;
        m += 1u;
        z = orbits[base + m] + dz;
        r2 = dot(z, z);
        n += 1u;
        if (r2 < dot(dz, dz) || m + 1u >= len) {{
            // The pixel is nearer 0 than to the orbit it follows, or that
            // orbit ends: carry on along the orbit of 0, which starts there.
            dz = z;
            base = u.crit_offset;
            len = u.crit_len;
            m = 0u;
        }}
    }}
    let logd = log2(f32(u.power));
    if (pal.flags.x != 0u) {{
        if (r2 <= BAILOUT) {{
            return ink(pal.interior, 1.0, u.linearize);
        }}
        let mu = f32(n) + 1.0 - log2(max(log2(r2) * 0.5, 1.0)) / logd;
        return ink(pal_color(mu, n, vec2<f32>(0.0)), 1.0, u.linearize);
    }}
    if (r2 <= BAILOUT) {{
        return ink(u.color, 1.0, u.linearize); // Never escaped: in the set.
    }}
    // How far the pixel is from the set, in pixels: dark on its thinnest
    // filaments however deep the view, fading away from it.
    let distance = sqrt(r2) * log(r2) * 0.5 / length(der) / u.units_per_px;
    let edge = select(1.0, 1.0 / (1.0 + 4.0 * distance * distance), distance == distance);
    // Escape time, smoothed so it doesn't step, gives bands between, darker
    // nearer the set.
    let mu = f32(n) + 1.0 - log2(max(log2(r2) * 0.5, 1.0)) / logd;
    let wave = 0.5 - 0.5 * cos(log2(mu + 1.0) * 3.0);
    let glow = 1.0 / (1.0 + distance * 0.05);
    // Never quite solid, so the set itself stands out from its filaments.
    return ink(u.color, max(0.9 * edge, 0.05 + (0.1 + 0.25 * wave) * glow), u.linearize);
}}
"#
    )
}

fn formula_source(step: &str, start: &str) -> String {
    format!(
        r#"
struct Uniforms {{
    center_hi: vec2<f32>,
    center_lo: vec2<f32>,
    reference_px: vec2<f32>,
    units_per_px: f32,
    iterations: u32,
    bailout: f32,
    converge: u32,
    linearize: u32,
    k: array<vec4<f32>, {constants}>,
}};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> unused: array<vec2<f32>>;
{COMMON}
{PALETTE}
{prelude}

fn step(x: f32, y: f32, z: f32, e0: f32, e1: f32, e2: f32, e3: f32) -> vec2<f32> {{
{step}}}

fn start(x: f32, y: f32, z: f32, e0: f32, e1: f32, e2: f32, e3: f32) -> vec2<f32> {{
{start}}}

// Settled once a step moves z less than this (squared).
const SETTLED: f32 = 1e-10;

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    let d = (pos.xy - u.reference_px) * vec2<f32>(u.units_per_px, -u.units_per_px);
    let p = u.center_hi + (u.center_lo + d);
    var w = start(0.0, 0.0, p.x, p.y, 0.0, 0.0, 0.0);
    var prev = vec2<f32>(0.0);
    var n = 0u;
    var r2 = dot(w, w);
    var last = r2;
    var moved = 1e30;
    var moved_before = 1e30;
    var done = false;
    loop {{
        if (n >= u.iterations) {{
            break;
        }}
        let next = step(w.x, w.y, p.x, p.y, prev.x, prev.y, f32(n));
        n += 1u;
        if (!(abs(next.x) < 3.0e38 && abs(next.y) < 3.0e38)) {{
            // Undefined or overflowed: it has gone.
            done = u.converge == 0u;
            r2 = 3.0e38;
            break;
        }}
        prev = w;
        w = next;
        last = r2;
        r2 = dot(w, w);
        if (u.converge != 0u) {{
            moved_before = moved;
            let s = w - prev;
            moved = dot(s, s);
            if (moved < SETTLED) {{
                done = true;
                break;
            }}
        }} else if (r2 > u.bailout) {{
            done = true;
            break;
        }}
    }}
    if (!done) {{
        return ink(pal.interior, 1.0, u.linearize);
    }}
    var mu = f32(n);
    if (u.converge != 0u) {{
        // How far past the threshold the last step went, against how fast
        // the steps are shrinking.
        if (moved > 0.0 && moved_before < 1e29 && moved_before > moved) {{
            let rate = clamp(log(moved) / log(min(moved_before, 0.999)), 1.05, 8.0);
            mu = f32(n) + 1.0 - log(max(log(moved) / log(SETTLED), 1.0)) / log(rate);
        }}
    }} else if (r2 < 3.0e38) {{
        // How fast |z| grows: the formula's degree, as last seen.
        var degree = 2.0;
        if (last > 1.0001 && r2 > last) {{
            degree = clamp(log(r2) / log(last), 1.05, 64.0);
        }}
        mu = f32(n) + 1.0 - log(max(log(r2) / log(u.bailout), 1.0)) / log(degree);
    }}
    return ink(pal_color(max(mu, 0.0), n, w), 1.0, u.linearize);
}}
"#,
        prelude = graph_core::shader::PRELUDE,
        constants = crate::MAX_CONSTANTS / 4,
    )
}

fn bifurcation_source(body: &str) -> String {
    format!(
        r#"
struct Uniforms {{
    color: vec4<f32>,
    origin: vec2<f32>,
    units_per_px: f32,
    start: f32,
    width: u32,
    height: u32,
    samples: u32,
    transient: u32,
    kept: u32,
    linearize: u32,
    k: array<vec4<f32>, {constants}>,
}};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read_write> counts: array<atomic<u32>>;

{prelude}

fn relation(x: f32, y: f32) -> f32 {{
{body}}}

@compute @workgroup_size({WORKGROUP})
fn count(@builtin(global_invocation_id) id: vec3<u32>) {{
    let column = id.x / u.samples;
    if (column >= u.width) {{
        return;
    }}
    let sample = id.x % u.samples;
    let r = u.origin.x + (f32(column) + (f32(sample) + 0.5) / f32(u.samples)) * u.units_per_px;
    var x = u.start;
    for (var i = 0u; i < u.transient; i += 1u) {{
        x = relation(r, x);
    }}
    for (var i = 0u; i < u.kept; i += 1u) {{
        x = relation(r, x);
        if (x != x || abs(x) > 3.0e38) {{
            return;
        }}
        let row = floor((u.origin.y - x) / u.units_per_px);
        if (row >= 0.0 && row < f32(u.height)) {{
            atomicAdd(&counts[u32(row) * u.width + column], 1u);
        }}
    }}
}}
"#,
        prelude = graph_core::shader::PRELUDE,
        constants = crate::MAX_CONSTANTS / 4,
    )
}

fn ink_source() -> String {
    format!(
        r#"
struct Uniforms {{
    color: vec4<f32>,
    origin: vec2<f32>,
    units_per_px: f32,
    start: f32,
    width: u32,
    height: u32,
    samples: u32,
    transient: u32,
    kept: u32,
    linearize: u32,
}};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> counts: array<u32>;
{COMMON}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    let p = vec2<u32>(pos.xy);
    let hits = counts[p.y * u.width + p.x];
    if (hits == 0u) {{
        discard;
    }}
    // As a share of a column's hits, times the column's height: 1 where
    // the orbit spreads evenly down the whole view, far more on a point it
    // settles on.
    let density = f32(hits) * f32(u.height) / f32(u.samples * u.kept);
    return ink(u.color, 1.0 - exp(-0.6 * density - 0.15), u.linearize);
}}
"#
    )
}
