//! 3D fractals, drawn by marching rays through the box.
//!
//! Each pixel casts the same ray the camera does through it, from where it
//! enters the box to where it leaves. A 3D fractal has no formula for its
//! surface, but it does have a distance estimate: from how fast a point's
//! orbit runs away, and how fast that changes as the point moves, comes a
//! distance within which nothing of the set can lie. The ray steps that
//! far each time, so it crosses empty space in a few long steps and creeps
//! up on the surface, stopping once it is within a pixel of it.
//!
//! `p^d + c` (the Mandelbulb and its Julia sets) tracks the derivative
//! exactly, alongside the orbit. Any other formula estimates it from a
//! second orbit started a little way off: the two orbits' separation,
//! against how far apart they began, is how much the formula stretches.
//!
//! The fractal is trimmed to the box like any surface, writes its depth
//! so surfaces, curves and the box's lines in front of it hide it (and
//! those behind it are hidden), and is coloured by the row's gradient.

use std::collections::HashMap;
use wgpu::util::DeviceExt;

use crate::fractal::{Palette, PaletteUniforms, PALETTE};

/// One 3D fractal row to draw this frame.
#[derive(Clone, Debug)]
pub struct Fractal3 {
    /// The bodies of `step3` and `start3`, as graph-expr's
    /// `recurrence3_body` writes them.
    pub step: String,
    pub start: String,
    pub constants: Vec<f32>,
    /// `p^d + c`: the power, and the fixed c of a Julia bulb.
    pub bulb: Option<(f32, Option<[f32; 3]>)>,
    pub iterations: u32,
    /// Escape once |p| passes this.
    pub bailout: f32,
    /// Colour by the orbit trap (how near the orbit comes to the origin)
    /// rather than by escape time.
    pub trap: bool,
    pub palette: Palette,
    pub opacity: f32,
    /// Rays per pixel along each side (1 to 4), averaged: more smooths
    /// detail finer than a pixel.
    pub aa: u32,
}

/// Where the box is and how the camera sees it, shared by every 3D
/// fractal in a frame.
#[derive(Clone, Copy, Debug)]
pub struct Rays {
    /// Box coordinates to clip space, by rows.
    pub matrix: [[f32; 4]; 4],
    /// Screen right, screen up and toward the camera, in box coordinates.
    pub axes: [[f32; 3]; 3],
    /// Pixels per box unit at one unit's depth.
    pub focal: f32,
    /// The camera's distance from the box's centre.
    pub eye: f32,
    /// The box's centre and half its extent on each axis, in graph units.
    pub center: [f64; 3],
    pub half: [f64; 3],
    /// How far from the centre rays look, in box units: 1 for the box,
    /// more for the open world (Clip to box off), so the fractal fills
    /// the view however far in it is zoomed.
    pub reach: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    m: [[f32; 4]; 4],
    /// xyz: screen right; w: focal length.
    right: [f32; 4],
    /// xyz: screen up; w: whether to linearize colours.
    up: [f32; 4],
    /// xyz: toward the camera; w: the camera's distance.
    toward: [f32; 4],
    /// The graph area in target pixels: x, y, width, height.
    area: [f32; 4],
    center_hi: [f32; 4],
    center_lo: [f32; 4],
    /// xyz: half the box on each axis; w: the largest of them.
    half: [f32; 4],
    /// Iterations, |p| to escape, the bulb's power, the share of the
    /// distance estimate each step goes.
    params: [f32; 4],
    /// A Julia bulb's c (xyz); how far rays look, in box units (w).
    julia: [f32; 4],
    /// 0 for any formula, 1 for a Mandelbulb, 2 for a Julia bulb; colour
    /// by orbit trap; most steps per ray; unused.
    flags: [u32; 4],
    k: [[f32; 4]; crate::MAX_CONSTANTS / 4],
}

/// Pipelines unused for this many frames are dropped.
const PIPELINE_LIFETIME: u64 = 600;

pub(crate) struct Fractal3Renderer {
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<String, (wgpu::RenderPipeline, u64)>,
    prepared: Vec<(String, wgpu::BindGroup)>,
    frame: u64,
}

impl Fractal3Renderer {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let uniform = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("3d fractal"),
            entries: &[uniform(0), uniform(2)],
        });
        Self {
            layout,
            pipelines: HashMap::new(),
            prepared: Vec::new(),
            frame: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        gpu: &crate::Gpu,
        format: wgpu::TextureFormat,
        samples: u32,
        depth: wgpu::TextureFormat,
        area: crate::Area,
        linearize: bool,
        rays: &Rays,
        fractals: &[Fractal3],
    ) {
        self.frame += 1;
        self.prepared.clear();
        for f in fractals {
            let source = smoothed(&source(&f.step, &f.start), f.aa);
            let key = format!("{format:?}/{samples}/{source}");
            if !self.pipelines.contains_key(&key) {
                let pipeline = pipeline(gpu, format, samples, depth, &self.layout, &source);
                self.pipelines.insert(key.clone(), (pipeline, self.frame));
            }
            if let Some(entry) = self.pipelines.get_mut(&key) {
                entry.1 = self.frame;
            }
            let mut k = [[0.0; 4]; crate::MAX_CONSTANTS / 4];
            for (i, &v) in f.constants.iter().take(crate::MAX_CONSTANTS).enumerate() {
                k[i / 4][i % 4] = v;
            }
            let split = |v: f64| {
                let hi = v as f32;
                (hi, (v - hi as f64) as f32)
            };
            let c = rays.center.map(split);
            let h = rays.half.map(|v| v as f32);
            let [r, up, t] = rays.axes;
            // Shorter, more steps as the box shrinks: the estimates get
            // rougher deep in, and a full step can skip a thin piece.
            let zoom = (5.0 / rays.half.iter().fold(0.0f64, |a, &v| a.max(v)))
                .log2()
                .max(0.0);
            let stride = (0.9 - 0.025 * zoom).max(0.55) as f32;
            let max_steps = (320.0 + 40.0 * zoom).min(1000.0) as u32;
            let (mode, d, julia) = match f.bulb {
                None => (0, 2.0, [0.0; 3]),
                Some((d, None)) => (1, d, [0.0; 3]),
                Some((d, Some(c))) => (2, d, c),
            };
            let uniforms = Uniforms {
                m: rays.matrix,
                right: [r[0], r[1], r[2], rays.focal],
                up: [up[0], up[1], up[2], linearize as u32 as f32],
                toward: [t[0], t[1], t[2], rays.eye],
                area: [
                    area.x as f32,
                    area.y as f32,
                    area.width.max(1) as f32,
                    area.height.max(1) as f32,
                ],
                center_hi: [c[0].0, c[1].0, c[2].0, 0.0],
                center_lo: [c[0].1, c[1].1, c[2].1, 0.0],
                half: [h[0], h[1], h[2], h[0].max(h[1]).max(h[2])],
                params: [f.iterations.max(1) as f32, f.bailout.max(1.0001), d, stride],
                julia: [julia[0], julia[1], julia[2], rays.reach.max(1.0)],
                flags: [mode, f.trap as u32, max_steps, 0],
                k,
            };
            let palette = PaletteUniforms::new(Some(&f.palette), f.iterations, f.opacity);
            let buffer = |label, bytes: &[u8]| {
                gpu.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(label),
                        contents: bytes,
                        usage: wgpu::BufferUsages::UNIFORM,
                    })
            };
            let u = buffer("3d fractal uniforms", bytemuck::bytes_of(&uniforms));
            let p = buffer("3d fractal palette", bytemuck::bytes_of(&palette));
            let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3d fractal"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: u.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: p.as_entire_binding(),
                    },
                ],
            });
            self.prepared.push((key, bind));
        }
        let frame = self.frame;
        self.pipelines
            .retain(|_, (_, used)| frame - *used < PIPELINE_LIFETIME);
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        for (key, bind) in &self.prepared {
            if let Some((pipeline, _)) = self.pipelines.get(key) {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..3, 0..1);
            }
        }
    }
}

fn pipeline(
    gpu: &crate::Gpu,
    format: wgpu::TextureFormat,
    samples: u32,
    depth: wgpu::TextureFormat,
    bind_layout: &wgpu::BindGroupLayout,
    source: &str,
) -> wgpu::RenderPipeline {
    let device = &gpu.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("3d fractal"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("3d fractal"),
        bind_group_layouts: &[Some(bind_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("3d fractal"),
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
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

/// The ray marcher for one formula.
/// The marcher's source with `aa` by `aa` rays per pixel.
fn smoothed(source: &str, aa: u32) -> String {
    format!("{source}\nconst AA: u32 = {}u;\n", aa.clamp(1, 4))
}

pub(crate) fn source(step: &str, start: &str) -> String {
    format!(
        r#"
struct Uniforms {{
    m: array<vec4<f32>, 4>,
    right: vec4<f32>,
    up: vec4<f32>,
    toward: vec4<f32>,
    area: vec4<f32>,
    center_hi: vec4<f32>,
    center_lo: vec4<f32>,
    half: vec4<f32>,
    params: vec4<f32>,
    julia: vec4<f32>,
    flags: vec4<u32>,
    k: array<vec4<f32>, {constants}>,
}};
@group(0) @binding(0) var<uniform> u: Uniforms;
{PALETTE}
{prelude}
{MARCH}

fn step3(x: f32, y: f32, z: f32, e0: f32, e1: f32, e2: f32, e3: f32) -> vec3<f32> {{
{step}}}

fn start3(x: f32, y: f32, z: f32, e0: f32, e1: f32, e2: f32, e3: f32) -> vec3<f32> {{
{start}}}
"#,
        prelude = graph_core::shader::PRELUDE,
        constants = crate::MAX_CONSTANTS / 4,
    )
}

const MARCH: &str = r#"
// The longest step a ray takes in the open world, in box units.
const WORLD_STEP: f32 = 0.5;
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0), vec2<f32>(-1.0, 1.0), vec2<f32>(3.0, 1.0));
    return vec4<f32>(p[i], 0.0, 1.0);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

// A box point in graph units. The centre is split in two so a small box
// far from the origin keeps its digits.
fn world(b: vec3<f32>) -> vec3<f32> {
    return u.center_hi.xyz + (u.center_lo.xyz + b * u.half.xyz);
}

// The triplex power: |p|^d, with both of p's angles times d.
fn triplex(p: vec3<f32>, r: f32, d: f32) -> vec3<f32> {
    if (r <= 0.0) {
        return vec3<f32>(0.0);
    }
    let theta = atan2(length(p.xy), p.z) * d;
    let phi = atan2(p.y, p.x) * d;
    let rd = pow(r, d);
    return rd * vec3<f32>(sin(theta) * cos(phi), sin(theta) * sin(phi), cos(theta));
}

fn finite(p: vec3<f32>) -> bool {
    return all(abs(p) < vec3<f32>(1.0e30));
}

// |p|, without overflowing for the huge points an escaping orbit reaches.
fn size(p: vec3<f32>) -> f32 {
    let m = max(max(abs(p.x), abs(p.y)), abs(p.z));
    if (m <= 0.0) {
        return 0.0;
    }
    return m * length(p / m);
}

struct Orbit {
    // The distance estimate, in graph units; 0 inside the set.
    distance: f32,
    // Smooth escape time, and whether the point escaped at all.
    mu: f32,
    n: u32,
    escaped: bool,
    // The nearest the orbit came to the origin.
    trap: f32,
};

// How fast |p| grew over the last step, as a power: d for p^d + c, about 1
// for a fold and scale.
fn growth(r: f32, last: f32) -> f32 {
    if (last > 1.0001 && r > last) {
        return clamp(log(r) / log(last), 1.0, 64.0);
    }
    return 2.0;
}

fn smooth_time(n: u32, r: f32, last: f32) -> f32 {
    let degree = growth(r, last);
    if (degree < 1.05) {
        return f32(n);
    }
    return f32(n) + 1.0 - log(max(log(r) / log(max(u.params.y, 1.0001)), 1.0)) / log(degree);
}

// The Mandelbulb, or a Julia bulb: the orbit with its exact derivative.
fn bulb(c: vec3<f32>) -> Orbit {
    let julia = u.flags.x == 2u;
    let d = u.params.z;
    var p = c;
    var add = c;
    if (julia) {
        add = u.julia.xyz;
    }
    var dr = 1.0;
    var o: Orbit;
    var r = size(p);
    o.trap = r;
    var last = r;
    var n = 0u;
    let limit = u32(u.params.x);
    loop {
        if (n >= limit || r > u.params.y) {
            break;
        }
        dr = d * pow(r, d - 1.0) * dr + select(1.0, 0.0, julia);
        p = triplex(p, r, d) + add;
        last = r;
        r = size(p);
        o.trap = min(o.trap, r);
        n += 1u;
    }
    o.n = n;
    o.escaped = r > u.params.y;
    if (!o.escaped) {
        o.distance = 0.0;
        o.mu = f32(n);
        return o;
    }
    o.distance = 0.5 * log(r) * (r / max(dr, 1e-30));
    o.mu = smooth_time(n, r, last);
    return o;
}

// Any formula: the orbit, with a second one started `h` away along a
// diagonal to see how much the formula stretches space there.
fn formula(c: vec3<f32>, h: f32) -> Orbit {
    let dir = vec3<f32>(0.57735, 0.57735, 0.57735);
    let c2 = c + dir * h;
    var p = start3(0.0, 0.0, 0.0, c.x, c.y, c.z, 0.0);
    var q = start3(0.0, 0.0, 0.0, c2.x, c2.y, c2.z, 0.0);
    var o: Orbit;
    var r = size(p);
    var last = r;
    o.trap = 3.0e38;
    var gone = false;
    var n = 0u;
    let limit = u32(u.params.x);
    loop {
        if (n >= limit || r > u.params.y) {
            break;
        }
        let np = step3(p.x, p.y, p.z, c.x, c.y, c.z, f32(n));
        let nq = step3(q.x, q.y, q.z, c2.x, c2.y, c2.z, f32(n));
        n += 1u;
        if (!finite(np)) {
            // Undefined or overflowed: it has gone.
            gone = true;
            break;
        }
        p = np;
        q = nq;
        last = r;
        r = size(p);
        o.trap = min(o.trap, r);
    }
    o.n = n;
    o.escaped = gone || r > u.params.y;
    if (!o.escaped) {
        o.distance = 0.0;
        o.mu = f32(n);
        return o;
    }
    o.mu = smooth_time(n, r, last);
    if (gone || !finite(q)) {
        o.distance = h;
        return o;
    }
    let dr = max(size(q - p) / h, 1e-30);
    let degree = growth(r, last);
    if (degree < 1.5) {
        // Linear growth, as by a fold and a scale: the Mandelbox's estimate.
        o.distance = r / dr;
    } else {
        o.distance = 0.5 * log(r) * (r / dr);
    }
    return o;
}

// The orbit of the box point b; `pixel` is a pixel's size there, in graph
// units, which sets how finely the stretch is measured.
fn orbit(b: vec3<f32>, pixel: f32) -> Orbit {
    let c = world(b);
    if (u.flags.x != 0u) {
        return bulb(c);
    }
    let h = max(pixel * 0.5, 1e-4 * (1.0 + length(c)));
    return formula(c, h);
}

// The distance to the set in box units: safe along every axis, however the
// box is stretched.
fn distance(b: vec3<f32>, pixel: f32) -> f32 {
    return orbit(b, pixel).distance / u.half.w;
}

struct Out {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

// A ray that meets nothing.
fn missed() -> Out {
    var out: Out;
    out.color = vec4<f32>(0.0);
    out.depth = 2.0;
    return out;
}

fn shade(pos: vec4<f32>) -> Out {
    let max_steps = u.flags.z;
    let focal = u.right.w;
    let px = pos.xy - u.area.xy;
    let sx = (px.x - u.area.z * 0.5) / focal;
    let sy = (u.area.w * 0.5 - px.y) / focal;
    let eye = u.toward.xyz * u.toward.w;
    let dir = normalize(u.right.xyz * sx + u.up.xyz * sy - u.toward.xyz);
    // Where the ray enters and leaves the box (or the open world).
    let reach = u.julia.w;
    let inv = 1.0 / select(dir, vec3<f32>(1e-12), abs(dir) < vec3<f32>(1e-12));
    let ta = (vec3<f32>(-reach) - eye) * inv;
    let tb = (vec3<f32>(reach) - eye) * inv;
    let tmin = min(ta, tb);
    let tmax = max(ta, tb);
    // Not right at the eye, which the open world surrounds.
    let t_in = max(max(tmin.x, tmin.y), max(tmin.z, 0.06));
    let t_out = min(min(tmax.x, tmax.y), tmax.z);
    if (t_in >= t_out) {
        return missed();
    }
    // A pixel's width in box units, per unit of distance from the eye.
    let spread = 1.0 / focal;
    var t = t_in;
    var hit = false;
    var steps = 0u;
    var o: Orbit;
    // In the open world, zoomed in close, the camera itself can sit inside
    // the set: go on through the solid part, in growing steps, to where
    // space opens up, so what shows is the surface around the camera
    // rather than nothing.
    if (reach > 1.0) {
        var inside = 0u;
        loop {
            let d0 = orbit(eye + dir * t, t * spread * 0.6 * u.half.w).distance / u.half.w;
            if (d0 >= t * spread * 0.6 || inside >= 96u || t > t_out) {
                break;
            }
            t += max(t * 0.04, 0.005);
            inside += 1u;
        }
        // Solid all the way: show where the view starts cutting it, as the
        // box shows its cut faces.
        if (inside >= 96u) {
            t = t_in;
        }
    }
    loop {
        if (steps >= max_steps || t > t_out) {
            break;
        }
        let b = eye + dir * t;
        let eps = t * spread * 0.6;
        o = orbit(b, eps * u.half.w);
        let d = o.distance / u.half.w;
        if (d < eps) {
            hit = true;
            break;
        }
        // The distance estimate runs high far from the set, which the box
        // never sees (its rays start beside it); in the open world rays
        // start at the camera, so steps are kept short enough not to jump
        // past it.
        t += min(d * u.params.w, select(1e9, WORLD_STEP, reach > 1.0));
        steps += 1u;
    }
    if (!hit) {
        return missed();
    }
    let b = eye + dir * t;
    let eps = t * spread;
    // Steps smaller than this (box units) are lost in f32's last digits.
    let floor = 4e-6 * (1.0 + length(world(b))) / u.half.w;
    var n: vec3<f32>;
    if (steps == 0u && !o.escaped) {
        // Where the box cuts through the set: the face's own direction.
        let a = abs(b);
        if (a.x >= a.y && a.x >= a.z) {
            n = vec3<f32>(sign(b.x), 0.0, 0.0);
        } else if (a.y >= a.z) {
            n = vec3<f32>(0.0, sign(b.y), 0.0);
        } else {
            n = vec3<f32>(0.0, 0.0, sign(b.z));
        }
    } else {
        // Which way the distance grows, from four nearby points: half a
        // pixel apart, but never so close that f32's last digits decide
        // it, which shades as grain.
        let e = max(eps * 0.5, floor);
        let k = vec2<f32>(1.0, -1.0);
        let px_world = eps * u.half.w;
        n = k.xyy * distance(b + k.xyy * e, px_world)
            + k.yyx * distance(b + k.yyx * e, px_world)
            + k.yxy * distance(b + k.yxy * e, px_world)
            + k.xxx * distance(b + k.xxx * e, px_world);
        if (dot(n, n) < 1e-30) {
            n = -dir;
        }
        n = normalize(n);
    }
    if (dot(n, dir) > 0.0) {
        n = -n;
    }
    // Light as the box's surfaces are lit: mostly from the camera, a little
    // from above.
    let light = normalize(u.toward.xyz + vec3<f32>(0.0, 0.0, 0.25));
    let diffuse = max(dot(n, light), 0.0);
    let half_way = normalize(light + u.toward.xyz);
    let shine = pow(max(dot(n, half_way), 0.0), 40.0) * 0.15;
    // Darker in crevices: how much of the space just off the surface is
    // still close to it.
    var occlusion = 0.0;
    var weight = 1.0;
    for (var i = 1u; i <= 3u; i += 1u) {
        let reach = max(eps * 6.0, floor * 4.0) * f32(i);
        let free = distance(b + n * reach, reach * u.half.w);
        occlusion += weight * max(reach - free, 0.0) / reach;
        weight *= 0.5;
    }
    let ao = clamp(1.0 - 0.45 * occlusion, 0.35, 1.0) * clamp(1.0 - f32(steps) / f32(max_steps) * 0.6, 0.4, 1.0);
    // The colour, from the row's gradient.
    var base: vec4<f32>;
    if (u.flags.y != 0u) {
        base = vec4<f32>(pal_gradient_at(o.trap), pal.params.w);
    } else if (o.escaped) {
        base = pal_color(max(o.mu, 0.0), o.n, vec2<f32>(0.0));
    } else {
        base = pal.interior;
    }
    var rgb = base.rgb * (0.35 + 0.65 * diffuse) * ao + vec3<f32>(shine);
    rgb = min(rgb, vec3<f32>(1.0));
    if (u.up.w > 0.5) {
        rgb = to_linear(rgb);
    }
    var out: Out;
    out.color = vec4<f32>(rgb, base.a);
    let clip = vec4<f32>(dot(u.m[0], vec4<f32>(b, 1.0)), dot(u.m[1], vec4<f32>(b, 1.0)),
        dot(u.m[2], vec4<f32>(b, 1.0)), dot(u.m[3], vec4<f32>(b, 1.0)));
    out.depth = clamp(clip.z / clip.w, 0.0, 1.0);
    return out;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> Out {
    // AA by AA rays through each pixel, averaged by their cover; the
    // nearest hit sets the depth.
    var sum = vec4<f32>(0.0);
    var depth = 2.0;
    for (var i = 0u; i < AA; i += 1u) {
        for (var j = 0u; j < AA; j += 1u) {
            let at = (vec2<f32>(f32(i), f32(j)) + 0.5) / f32(AA) - 0.5;
            let o = shade(vec4<f32>(pos.xy + at, pos.zw));
            sum += vec4<f32>(o.color.rgb * o.color.a, o.color.a);
            if (o.color.a > 0.0) {
                depth = min(depth, o.depth);
            }
        }
    }
    if (depth > 1.5) {
        discard;
    }
    var out: Out;
    out.color = vec4<f32>(sum.rgb / max(sum.a, 1e-6), sum.a / f32(AA * AA));
    out.depth = depth;
    return out;
}

// The gradient at a trap value (the orbit's nearest distance to the
// origin): once through it per 2 units of distance at the menu's usual
// "repeat every" of 20, shifted and stretched as the menu says.
fn pal_gradient_at(v: f32) -> vec3<f32> {
    let cycle = select(20.0, pal.params.x, pal.params.x > 0.0);
    let t = fract(pal_scaled(v * 10.0) / max(pal_scaled(cycle), 1e-6) + pal.params.y);
    return pal_gradient(t, true);
}
"#;

#[cfg(test)]
mod tests {
    #[test]
    fn marcher_is_valid_wgsl_at_every_smoothing() {
        let body = "    return vec3<f32>(x, y, z);\n";
        for aa in 1..=4 {
            let source = super::smoothed(&super::source(body, body), aa);
            if let Err(e) = crate::fractal::tests::valid(&source) {
                panic!("at {aa}:\n{e}");
            }
        }
    }
}
