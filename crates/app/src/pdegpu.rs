//! Steps a simulation on the GPU, for a finer grid than the CPU keeps up
//! with. It takes plane simulations stepped explicitly (waves, transport,
//! reactions) that read u's derivatives up to twice along each axis: the
//! equation and its edge values become WGSL, every grid point is one GPU
//! thread, and each classical Runge–Kutta stage is one pass, so a batch
//! of steps runs without the CPU. The state comes back once per batch,
//! for drawing, the saved states and the checks a step makes.
//!
//! The GPU counts in f32, which is plenty for a picture: a second
//! difference loses about 1e-7 / h² of u, a few thousandths here.

use graph_expr::pdesim::{Field, PdeSim, Side};
use std::sync::{Arc, Mutex, OnceLock};

/// Most steps sent to the GPU at once.
pub const MAX_BATCH: usize = 64;
/// Each pass's numbers sit this far apart in one buffer (the alignment
/// a uniform's dynamic offset needs).
const PARAM_STRIDE: u64 = 256;
const WORKGROUP: u32 = 64;

struct Device {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Pipelines built, by their WGSL: a slider changes only the numbers,
    /// not the code, so restarting under it reuses its pipeline.
    pipelines: Mutex<Vec<(String, Arc<Pipeline>)>>,
}

struct Pipeline {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

/// Pipelines kept for reuse.
const KEPT_PIPELINES: usize = 8;

/// The GPU simulations share, opened the first time one asks: `None`
/// when there is no adapter, or when GRAPHCALC_SIM_GPU=0 turns it off
/// (tests leave it off unless it is 1, so their answers stay the CPU's).
fn device() -> Option<Arc<Device>> {
    static DEVICE: OnceLock<Option<Arc<Device>>> = OnceLock::new();
    DEVICE
        .get_or_init(|| {
            let wanted = std::env::var("GRAPHCALC_SIM_GPU").ok();
            if wanted.as_deref() == Some("0") || (cfg!(test) && wanted.as_deref() != Some("1")) {
                return None;
            }
            let instance = graph_render::new_instance();
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                    ..Default::default()
                }))
                .ok()?;
            // A software adapter is slower than the CPU's own stepping.
            if adapter.get_info().device_type == wgpu::DeviceType::Cpu
                && wanted.as_deref() != Some("1")
            {
                return None;
            }
            let (device, queue) =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    label: Some("simulation device"),
                    required_limits:
                        wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                    ..Default::default()
                }))
                .ok()?;
            Some(Arc::new(Device {
                device,
                queue,
                pipelines: Mutex::new(Vec::new()),
            }))
        })
        .clone()
}

/// Whether a simulation could be stepped on the GPU at all (before
/// asking for one): a plane in x and y, the top time derivative read only
/// by itself, u's derivatives at most twice along each axis, u_t's only
/// as itself, and no center edge.
pub fn suits(spec: &PdeSim) -> bool {
    spec.dims == 2
        && !spec.polar
        && !spec.implicit()
        && spec.sides.iter().all(|s| !matches!(s, Side::Center))
        && spec.reads.iter().all(|d| match d.field {
            Field::U => d.x <= 2 && d.y <= 2,
            Field::Ut => d.x == 0 && d.y == 0,
            Field::Top => d.x == 0 && d.y == 0,
        })
}

/// Whether a GPU is there to step on.
pub fn available() -> bool {
    device().is_some()
}

/// The grid a GPU simulation is laid on.
pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub dx: f64,
    pub y0: f64,
    pub dy: f64,
}

pub struct GpuSim {
    dev: Arc<Device>,
    pipeline: Arc<Pipeline>,
    states: [wgpu::Buffer; 3],
    acc: wgpu::Buffer,
    params: wgpu::Buffer,
    consts: wgpu::Buffer,
    readback: wgpu::Buffer,
    /// Bind groups by (input, output, step start) state buffer.
    groups: Mutex<Vec<Option<wgpu::BindGroup>>>,
    n: usize,
}

impl GpuSim {
    /// The simulation's pipeline, or `None` when there is no GPU or part
    /// of the equation or its edges has no GPU form.
    pub fn new(spec: &PdeSim, grid: &Grid) -> Option<GpuSim> {
        if !suits(spec) {
            return None;
        }
        let dev = device()?;
        let source = source(spec, grid)?;
        let device = &dev.device;
        let pipeline = pipeline(&dev, &source.0)?;
        let n = grid.nx * grid.ny;
        let state = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (n * 8) as u64,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let states = [state("state a"), state("state b"), state("state c")];
        let acc = state("stage sum");
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage numbers"),
            size: PARAM_STRIDE * 4 * MAX_BATCH as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut k = vec![0u8; graph_expr::wgsl::MAX_CONSTANTS * 4];
        for (i, c) in source
            .1
            .iter()
            .take(graph_expr::wgsl::MAX_CONSTANTS)
            .enumerate()
        {
            k[i * 4..i * 4 + 4].copy_from_slice(&c.to_le_bytes());
        }
        let consts = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("equation numbers"),
            size: k.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        dev.queue.write_buffer(&consts, 0, &k);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("state readback"),
            size: (n * 8) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(GpuSim {
            dev,
            pipeline,
            states,
            acc,
            params,
            consts,
            readback,
            groups: Mutex::new(vec![None; 27]),
            n,
        })
    }

    fn group(&self, input: usize, output: usize, base: usize) -> wgpu::BindGroup {
        let mut groups = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        let at = input * 9 + output * 3 + base;
        groups[at]
            .get_or_insert_with(|| {
                fn whole(b: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
                    b.as_entire_binding()
                }
                self.dev
                    .device
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("simulation stage"),
                        layout: &self.pipeline.layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: whole(&self.consts),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &self.params,
                                    offset: 0,
                                    size: wgpu::BufferSize::new(32),
                                }),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: whole(&self.states[input]),
                            },
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: whole(&self.states[base]),
                            },
                            wgpu::BindGroupEntry {
                                binding: 4,
                                resource: whole(&self.acc),
                            },
                            wgpu::BindGroupEntry {
                                binding: 5,
                                resource: whole(&self.states[output]),
                            },
                        ],
                    })
            })
            .clone()
    }

    /// Runs `count` (at most [`MAX_BATCH`]) classical Runge–Kutta steps
    /// of `dt` from u and u_t at time `t`, and returns them at the end,
    /// with each step's held edges set as it ends.
    pub fn steps(
        &self,
        u: &[f64],
        v: &[f64],
        t: f64,
        dt: f64,
        count: usize,
    ) -> (Vec<f64>, Vec<f64>) {
        let count = count.clamp(1, MAX_BATCH);
        let queue = &self.dev.queue;
        let mut start = vec![0u8; self.n * 8];
        for i in 0..self.n {
            start[i * 8..i * 8 + 4].copy_from_slice(&(u[i] as f32).to_le_bytes());
            start[i * 8 + 4..i * 8 + 8].copy_from_slice(&(v[i] as f32).to_le_bytes());
        }
        queue.write_buffer(&self.states[0], 0, &start);
        // Each pass's numbers: the time its rates are taken at, how much of
        // its rate goes to the next stage, its weight in the step, whether
        // it starts or ends the step and when the step ends.
        let mut params = vec![0u8; (PARAM_STRIDE as usize) * 4 * count];
        let mut put = |pass: usize, at: f64, a: f64, wk: f64, first: u32, last: u32, end: f64| {
            let o = pass * PARAM_STRIDE as usize;
            let words: [[u8; 4]; 8] = [
                (at as f32).to_le_bytes(),
                (a as f32).to_le_bytes(),
                (wk as f32).to_le_bytes(),
                first.to_le_bytes(),
                last.to_le_bytes(),
                (end as f32).to_le_bytes(),
                [0; 4],
                [0; 4],
            ];
            for (k, w) in words.iter().enumerate() {
                params[o + 4 * k..o + 4 * k + 4].copy_from_slice(w);
            }
        };
        for s in 0..count {
            let t0 = t + s as f64 * dt;
            let end = t0 + dt;
            put(4 * s, t0, 0.5 * dt, 1.0, 1, 0, end);
            put(4 * s + 1, t0 + 0.5 * dt, 0.5 * dt, 2.0, 0, 0, end);
            put(4 * s + 2, t0 + 0.5 * dt, dt, 2.0, 0, 0, end);
            put(4 * s + 3, end, dt / 6.0, 1.0, 0, 1, end);
        }
        queue.write_buffer(&self.params, 0, &params);
        let mut encoder = self.dev.device.create_command_encoder(&Default::default());
        let groups = (self.n as u32).div_ceil(WORKGROUP);
        // Each step from state a: a→b, b→c, c→b, b→c, then c starts the next.
        let mut a = 0usize;
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline.pipeline);
            for s in 0..count {
                let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                for (k, (input, output)) in [(a, b), (b, c), (c, b), (b, c)].into_iter().enumerate()
                {
                    let offset = ((4 * s + k) as u64 * PARAM_STRIDE) as u32;
                    pass.set_bind_group(0, &self.group(input, output, a), &[offset]);
                    pass.dispatch_workgroups(groups, 1, 1);
                }
                a = c;
            }
        }
        encoder.copy_buffer_to_buffer(&self.states[a], 0, &self.readback, 0, (self.n * 8) as u64);
        queue.submit(Some(encoder.finish()));
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| ());
        let _ = self.dev.device.poll(wgpu::PollType::wait_indefinitely());
        let (mut uo, mut vo) = (vec![0.0; self.n], vec![0.0; self.n]);
        {
            let Ok(data) = slice.get_mapped_range() else {
                return (vec![f64::NAN; self.n], v.to_vec());
            };
            for i in 0..self.n {
                let f = |o: usize| {
                    f32::from_le_bytes(data[o..o + 4].try_into().expect("four bytes")) as f64
                };
                uo[i] = f(i * 8);
                vo[i] = f(i * 8 + 4);
            }
        }
        self.readback.unmap();
        (uo, vo)
    }
}

/// The pipeline for `code`, built or kept from before.
fn pipeline(dev: &Device, code: &str) -> Option<Arc<Pipeline>> {
    if let Some((_, p)) = dev
        .pipelines
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(c, _)| c == code)
    {
        return Some(p.clone());
    }
    let device = &dev.device;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("simulation step"),
        source: wgpu::ShaderSource::Wgsl(code.to_owned().into()),
    });
    let storage = |read_only| wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty,
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("simulation step"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(32),
                },
            ),
            entry(2, storage(true)),
            entry(3, storage(true)),
            entry(4, storage(false)),
            entry(5, storage(false)),
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("simulation step"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("simulation step"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some("stage"),
        compilation_options: Default::default(),
        cache: None,
    });
    if pollster::block_on(scope.pop()).is_some() {
        return None;
    }
    let built = Arc::new(Pipeline { pipeline, layout });
    let mut kept = dev.pipelines.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() >= KEPT_PIPELINES {
        kept.remove(0);
    }
    kept.push((code.to_owned(), built.clone()));
    Some(built)
}

/// The step's WGSL and the numbers it reads, or `None` when part of the
/// equation or an edge has no GPU form.
fn source(spec: &PdeSim, g: &Grid) -> Option<(String, Vec<f32>)> {
    const E: usize = graph_expr::compile::MAX_EXTRA;
    let mut programs = vec![&spec.equation];
    let mut edge_fn = [None; 4];
    for (k, side) in spec.sides.iter().enumerate() {
        if let Side::Fixed(p) | Side::Slope(p) = side {
            edge_fn[k] = Some(programs.len());
            programs.push(p);
        }
    }
    let (bodies, constants) = graph_expr::wgsl::bodies(&programs)?;
    let es: Vec<String> = (0..E).map(|i| format!("e{i}: f32")).collect();
    let mut out = String::new();
    out.push_str(graph_core::shader::PRELUDE);
    out.push_str(&format!(
        "struct Consts {{ k: array<vec4<f32>, {} > }};\n",
        graph_expr::wgsl::MAX_CONSTANTS / 4
    ));
    out.push_str(
        "struct Params { at: f32, a: f32, wk: f32, first: u32, last: u32, end: f32, p0: f32, p1: f32 };\n\
         @group(0) @binding(0) var<uniform> u: Consts;\n\
         @group(0) @binding(1) var<uniform> p: Params;\n\
         @group(0) @binding(2) var<storage, read> s_in: array<vec2<f32>>;\n\
         @group(0) @binding(3) var<storage, read> base: array<vec2<f32>>;\n\
         @group(0) @binding(4) var<storage, read_write> acc: array<vec2<f32>>;\n\
         @group(0) @binding(5) var<storage, read_write> s_out: array<vec2<f32>>;\n",
    );
    let f = |v: f64| format!("{:e}", v as f32);
    let x1 = spec.domain[0][1];
    let y1 = spec.domain[1][1];
    out.push_str(&format!(
        "const NX: i32 = {}; const NY: i32 = {}; const X0: f32 = {}; const DX: f32 = {};\n\
         const Y0: f32 = {}; const DY: f32 = {}; const X1: f32 = {}; const Y1: f32 = {};\n",
        g.nx,
        g.ny,
        f(g.x0),
        f(g.dx),
        f(g.y0),
        f(g.dy),
        f(x1),
        f(y1)
    ));
    out.push_str(&format!(
        "fn equation(x: f32, y: f32, z: f32, {}) -> f32 {{\n{}}}\n",
        es.join(", "),
        bodies[0]
    ));
    for k in 0..4 {
        match edge_fn[k] {
            Some(b) => out.push_str(&format!(
                "fn edge{k}(x: f32, y: f32, z: f32) -> f32 {{\n{}}}\n",
                bodies[b]
            )),
            None => out.push_str(&format!(
                "fn edge{k}(x: f32, y: f32, z: f32) -> f32 {{ return 0.0; }}\n"
            )),
        }
    }
    out.push_str(
        "fn fin(v: f32) -> f32 { if (v != v || abs(v) > 3e38) { return 0.0; } return v; }\n\
         fn raw(i: i32, j: i32) -> f32 { return s_in[j * NX + i].x; }\n",
    );
    // Ghost points: x's past each end of a row, then y's past each end
    // of a column (corners from x's ghosts), as the CPU lays them.
    let low = |side: &Side, k: usize, inner: &str, wrap: &str, at: &str, d: &str| match side {
        Side::Periodic => wrap.to_string(),
        Side::Fixed(_) => format!("2.0 * fin(edge{k}({at}, p.at)) - {inner}"),
        Side::Slope(_) => format!("{inner} - 2.0 * {d} * fin(edge{k}({at}, p.at))"),
        _ => inner.to_string(),
    };
    let high = |side: &Side, k: usize, inner: &str, wrap: &str, at: &str, d: &str| match side {
        Side::Periodic => wrap.to_string(),
        Side::Fixed(_) => format!("2.0 * fin(edge{k}({at}, p.at)) - {inner}"),
        Side::Slope(_) => format!("{inner} + 2.0 * {d} * fin(edge{k}({at}, p.at))"),
        _ => inner.to_string(),
    };
    let s = &spec.sides;
    out.push_str(&format!(
        "fn gx(i: i32, j: i32) -> f32 {{\n    let y = Y0 + f32(j) * DY;\n    \
         if (i < 0) {{ return {}; }}\n    if (i >= NX) {{ return {}; }}\n    return raw(i, j);\n}}\n",
        low(&s[0], 0, "raw(1, j)", "raw(NX - 1, j)", "X0, y", "DX"),
        high(&s[1], 1, "raw(NX - 2, j)", "raw(0, j)", "X1, y", "DX"),
    ));
    out.push_str(&format!(
        "fn g(i: i32, j: i32) -> f32 {{\n    \
         var x = X0 + f32(i) * DX;\n    if (i < 0) {{ x = X0; }}\n    if (i >= NX) {{ x = X1; }}\n    \
         if (j < 0) {{ return {}; }}\n    if (j >= NY) {{ return {}; }}\n    return gx(i, j);\n}}\n",
        low(&s[2], 2, "gx(i, 1)", "gx(i, NY - 1)", "x, Y0", "DY"),
        high(&s[3], 3, "gx(i, NY - 2)", "gx(i, 0)", "x, Y1", "DY"),
    ));
    // Which held edge a point is on, if any: x's before y's.
    let fixed = |k: usize| matches!(s[k], Side::Fixed(_));
    let mut held = Vec::new();
    for (k, cond) in [
        (0, "i == 0"),
        (1, "i == NX - 1"),
        (2, "j == 0"),
        (3, "j == NY - 1"),
    ] {
        if fixed(k) {
            held.push(format!("if ({cond}) {{ return {k}; }}"));
        }
    }
    out.push_str(&format!(
        "fn held(i: i32, j: i32) -> i32 {{\n    {}\n    return -1;\n}}\n",
        held.join("\n    ")
    ));
    out.push_str(
        "fn edge_at(k: i32, x: f32, y: f32, t: f32) -> f32 {\n    \
         if (k == 0) { return edge0(X0, y, t); }\n    \
         if (k == 1) { return edge1(X1, y, t); }\n    \
         if (k == 2) { return edge2(x, Y0, t); }\n    \
         return edge3(x, Y1, t);\n}\n",
    );
    // The derivatives the equation reads, from the neighbours.
    let wx = |a: u8, h: &str| -> [String; 3] {
        match a {
            0 => ["0.0".into(), "1.0".into(), "0.0".into()],
            1 => [format!("-0.5 / {h}"), "0.0".into(), format!("0.5 / {h}")],
            _ => [
                format!("1.0 / ({h} * {h})"),
                format!("-2.0 / ({h} * {h})"),
                format!("1.0 / ({h} * {h})"),
            ],
        }
    };
    let mut main = String::new();
    let mut e = vec!["0.0".to_string(); E];
    let mut needed = [[false; 3]; 3];
    let mut derivs = String::new();
    for (k, d) in spec.reads.iter().enumerate() {
        let name = format!("d{k}");
        match d.field {
            Field::Top => continue,
            Field::Ut => derivs.push_str(&format!("    let {name} = here.y;\n")),
            Field::U => {
                let (cx, cy) = (wx(d.x, "DX"), wx(d.y, "DY"));
                let mut terms = Vec::new();
                for (di, cxi) in cx.iter().enumerate() {
                    for (dj, cyj) in cy.iter().enumerate() {
                        let zero = |c: &String| c == "0.0";
                        if zero(cxi) || zero(cyj) {
                            continue;
                        }
                        needed[di][dj] = true;
                        terms.push(format!("({cxi}) * ({cyj}) * q{di}{dj}"));
                    }
                }
                derivs.push_str(&format!("    let {name} = {};\n", terms.join(" + ")));
            }
        }
        e[k] = name;
    }
    for (di, row) in needed.iter().enumerate() {
        for (dj, &n) in row.iter().enumerate() {
            if n {
                main.push_str(&format!(
                    "    let q{di}{dj} = g(i + {}, j + {});\n",
                    di as i32 - 1,
                    dj as i32 - 1
                ));
            }
        }
    }
    main.push_str(&derivs);
    let call = |top: &str| {
        let mut args = e.clone();
        args[0] = top.to_string();
        format!("equation(x, y, p.at, {})", args.join(", "))
    };
    let second = spec.order == 2;
    out.push_str(&format!(
        "@compute @workgroup_size({WORKGROUP})\n\
         fn stage(@builtin(global_invocation_id) id: vec3<u32>) {{\n    \
         let idx = i32(id.x);\n    if (idx >= NX * NY) {{ return; }}\n    \
         let i = idx % NX;\n    let j = idx / NX;\n    \
         let x = X0 + f32(i) * DX;\n    let y = Y0 + f32(j) * DY;\n    \
         let here = s_in[idx];\n    let side = held(i, j);\n\
         {main}    \
         let f0 = {};\n    let f1 = {};\n    \
         var w = -f0 / (f1 - f0);\n    \
         if (side >= 0) {{ w = 0.0; }}\n    \
         var k = vec2<f32>(w, 0.0);\n    \
         if ({second}) {{ k = vec2<f32>(select(here.y, 0.0, side >= 0), w); }}\n    \
         let b0 = base[idx];\n    \
         if (p.last == 0u) {{\n        \
         if (p.first == 1u) {{ acc[idx] = p.wk * k; }} else {{ acc[idx] = acc[idx] + p.wk * k; }}\n        \
         s_out[idx] = b0 + p.a * k;\n        return;\n    }}\n    \
         var o = b0 + p.a * (acc[idx] + k);\n    \
         if (side >= 0) {{\n        \
         let value = edge_at(side, x, y, p.end);\n        \
         if (value == value && abs(value) < 3e38) {{ o.x = value; }}\n        \
         if ({second}) {{\n            \
         let h = 1e-3;\n            \
         let rate = (edge_at(side, x, y, p.end + h) - edge_at(side, x, y, p.end - h)) / (2.0 * h);\n            \
         o.y = fin(rate);\n        }}\n    }}\n    \
         s_out[idx] = o;\n}}\n",
        call("0.0"),
        call("1.0"),
    ));
    Some((out, constants))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generated WGSL must parse and validate, whether or not this
    /// machine has a GPU to run it on.
    #[test]
    fn step_shaders_validate() {
        for latex in [
            &["u_{tt}=u_{xx}+u_{yy}", "u(x,y,0)=e^{-10(x^2+y^2)}"][..],
            &[
                "u_{t}=-u_{x}+0.01u_{xy}",
                "u(x,y,0)=\\sin(x)",
                "u(-5,y,t)=\\sin(t)",
            ][..],
        ] {
            let rows: Vec<graph_expr::RowInput> = latex
                .iter()
                .enumerate()
                .map(|(i, l)| graph_expr::RowInput {
                    id: i as u64,
                    latex: l.to_string(),
                    ..Default::default()
                })
                .collect();
            let analysis = graph_expr::analyze(&rows);
            let spec = analysis
                .iter()
                .find_map(|r| r.pde.clone())
                .expect("a simulation");
            assert!(suits(&spec), "{latex:?} suits the GPU");
            let grid = Grid {
                nx: 33,
                ny: 32,
                x0: spec.domain[0][0],
                dx: 0.1,
                y0: spec.domain[1][0],
                dy: 0.1,
            };
            let (wgsl, _) = source(&spec, &grid).expect("a GPU form");
            let module = naga::front::wgsl::parse_str(&wgsl)
                .unwrap_or_else(|e| panic!("{}\n{wgsl}", e.emit_to_string(&wgsl)));
            naga::valid::Validator::new(Default::default(), naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{e:?}\n{wgsl}"));
        }
    }
}
