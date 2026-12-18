//! Implicit relations drawn by the GPU: the shading inside an inequality
//! and, where the style allows it, the curve along its boundary.
//!
//! Each region arrives as the WGSL body of its relation (built by
//! graph-expr from the compiled expression). That body is pasted into a
//! fragment shader which turns the pixel into world coordinates and
//! evaluates the relation there. Dividing the value by the length of its
//! screen-space gradient turns it into a signed distance in pixels, which
//! both smooths the edge of the shading and draws the boundary at a chosen
//! thickness, however densely the curve folds. The pipeline for a given
//! body is compiled once and reused while the expression stays the same, so
//! dragging a slider only rewrites a uniform.
//!
//! Complex functions are drawn the same way, as domain coloring: the body
//! then gives w = f(x + iy), and each pixel is colored by w's angle (red
//! where w is a positive real) and darkened towards zeros and lightened
//! towards poles, with faint bands where |w| doubles.

use std::collections::HashMap;

/// Which side of the relation to shade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    /// f(x, y) < 0, with a boundary that is not part of the region.
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Test {
    /// Whether a boundary pixel belongs to the region. A strict inequality
    /// still covers its boundary: Desmos draws the line there regardless.
    pub fn includes_boundary(self) -> bool {
        matches!(self, Test::LessOrEqual | Test::GreaterOrEqual)
    }

    fn sense(self) -> f32 {
        match self {
            Test::Less | Test::LessOrEqual => -1.0,
            Test::Greater | Test::GreaterOrEqual => 1.0,
        }
    }
}

/// One relation for the GPU to draw this frame.
#[derive(Clone, Debug)]
pub struct Shading {
    /// WGSL body of `fn relation(x: f32, y: f32) -> f32`, including
    /// `return`. Its numbers are read from `u.k[i / 4][i % 4]`.
    pub body: String,
    /// The numbers the body reads, at most [`MAX_CONSTANTS`]. Only the body
    /// picks the compiled pipeline, so changing these is cheap.
    pub constants: Vec<f32>,
    /// Which side to fill, or `None` for an equation, which has no inside.
    pub test: Option<Test>,
    /// Straight (not premultiplied) colour.
    pub color: [f32; 4],
    /// How much colour the filled side gets; Desmos uses 0.4.
    pub fill_opacity: f32,
    /// Thickness of the boundary curve in physical pixels, negative for a
    /// dashed line (a strict inequality's boundary), or 0 to leave it
    /// to the CPU tracer (dashed and dotted styles, which a per-pixel
    /// shader cannot follow).
    pub line_px: f32,
    /// World coordinates of the target's pixel (0, 0).
    pub origin: [f32; 2],
    /// World units per physical pixel across.
    pub units_per_px: f32,
    /// World units per physical pixel up, which differs from across when
    /// the wrench menu's axis steps stretch the graph.
    pub y_units_per_px: f32,
    /// Whether x and y are logarithmic: `origin` and the units are then
    /// powers of ten along that axis, and the shader raises 10 to them.
    pub log: [bool; 2],
    /// Set when `body` is a complex function to color the plane by: the
    /// body of `fn complex_value(x: f32, y: f32) -> vec2<f32>`. `test`,
    /// `color` and `line_px` are then unused and `fill_opacity` is how
    /// opaque the coloring is.
    pub complex: bool,
    /// Set, with `complex`, when `body` is a real function of x and y to
    /// color the plane by, as for div F: the body of `fn relation`, shown
    /// blue where it is negative and red where it is positive, at full
    /// strength from `line_px` (a value, not pixels) on.
    pub heat: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    color: [f32; 4],
    origin: [f32; 2],
    units_per_px: f32,
    sense: f32,
    fill_opacity: f32,
    line_px: f32,
    y_units_per_px: f32,
    /// 1 for a log x axis plus 2 for a log y axis.
    log: f32,
    /// The relation's numbers, four to a vec4 as WGSL lays out arrays.
    k: [[f32; 4]; MAX_CONSTANTS / 4],
}

/// How many numbers a relation can pass in, as graph-expr's WGSL expects.
pub const MAX_CONSTANTS: usize = 256;

/// Uniform buffers are written at 256-byte aligned offsets, which is the
/// strictest alignment wgpu's downlevel defaults require.
const UNIFORM_STRIDE: u64 = (std::mem::size_of::<Uniforms>() as u64).next_multiple_of(256);
/// How many regions one frame can shade before the buffer is grown.
const INITIAL_REGIONS: u64 = 8;

struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    /// Frame counter when this pipeline was last used, for eviction.
    last_used: u64,
}

pub struct ShadingRenderer {
    layout: wgpu::BindGroupLayout,
    /// By whether the body is a complex function, and the body.
    pipelines: HashMap<(bool, bool, String), Pipeline>,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    capacity: u64,
    frame: u64,
    /// Made the first time a graph has a fractal row.
    fractals: Option<crate::FractalRenderer>,
}

/// Pipelines unused for this many frames are dropped.
const PIPELINE_LIFETIME: u64 = 600;

impl ShadingRenderer {
    pub fn new(gpu: &crate::Gpu) -> Self {
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shading uniforms"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<Uniforms>() as u64
                        ),
                    },
                    count: None,
                }],
            });
        let (uniforms, bind_group) = Self::buffer(gpu, &layout, INITIAL_REGIONS);
        Self {
            layout,
            pipelines: HashMap::new(),
            uniforms,
            bind_group,
            capacity: INITIAL_REGIONS,
            frame: 0,
            fractals: None,
        }
    }

    /// What draws fractal rows, which shares these passes.
    pub fn fractals(&mut self, gpu: &crate::Gpu) -> &mut crate::FractalRenderer {
        self.fractals
            .get_or_insert_with(|| crate::FractalRenderer::new(gpu))
    }

    fn buffer(
        gpu: &crate::Gpu,
        layout: &wgpu::BindGroupLayout,
        regions: u64,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shading uniforms"),
            size: regions * UNIFORM_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shading uniforms"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<Uniforms>() as u64),
                }),
            }],
        });
        (buffer, bind_group)
    }

    /// Compiles any pipeline this frame needs and writes the uniforms.
    pub fn prepare(
        &mut self,
        gpu: &crate::Gpu,
        format: wgpu::TextureFormat,
        samples: u32,
        shadings: &[Shading],
    ) {
        self.frame += 1;
        if shadings.len() as u64 > self.capacity {
            self.capacity = (shadings.len() as u64).next_power_of_two();
            let (buffer, bind_group) = Self::buffer(gpu, &self.layout, self.capacity);
            self.uniforms = buffer;
            self.bind_group = bind_group;
        }
        for (i, s) in shadings.iter().enumerate() {
            let key = (s.complex, s.heat, s.body.clone());
            if !self.pipelines.contains_key(&key) {
                let pipeline = self.compile(gpu, format, samples, s);
                self.pipelines.insert(
                    key.clone(),
                    Pipeline {
                        pipeline,
                        last_used: self.frame,
                    },
                );
            }
            if let Some(p) = self.pipelines.get_mut(&key) {
                p.last_used = self.frame;
            }
            let mut k = [[0.0; 4]; MAX_CONSTANTS / 4];
            for (i, &v) in s.constants.iter().take(MAX_CONSTANTS).enumerate() {
                k[i / 4][i % 4] = v;
            }
            let uniforms = Uniforms {
                color: s.color,
                origin: s.origin,
                units_per_px: s.units_per_px,
                sense: s.test.map_or(0.0, Test::sense),
                fill_opacity: if s.test.is_some() || s.complex {
                    s.fill_opacity
                } else {
                    0.0
                },
                line_px: s.line_px,
                y_units_per_px: s.y_units_per_px,
                log: (s.log[0] as u8 + 2 * s.log[1] as u8) as f32,
                k,
            };
            gpu.queue.write_buffer(
                &self.uniforms,
                i as u64 * UNIFORM_STRIDE,
                bytemuck::bytes_of(&uniforms),
            );
        }
        let frame = self.frame;
        self.pipelines
            .retain(|_, p| frame - p.last_used < PIPELINE_LIFETIME);
    }

    /// Draws the complex colorings prepared this frame, or else the
    /// regions, one full-area triangle each.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, shadings: &[Shading], complex: bool) {
        for (i, s) in shadings.iter().enumerate() {
            if s.complex != complex {
                continue;
            }
            let Some(p) = self.pipelines.get(&(s.complex, s.heat, s.body.clone())) else {
                continue;
            };
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[(i as u64 * UNIFORM_STRIDE) as u32]);
            pass.draw(0..3, 0..1);
        }
    }

    fn compile(
        &self,
        gpu: &crate::Gpu,
        format: wgpu::TextureFormat,
        samples: u32,
        shading: &Shading,
    ) -> wgpu::RenderPipeline {
        let source = if shading.heat {
            heat_source(&shading.body, format.is_srgb())
        } else if shading.complex {
            complex_source(&shading.body, format.is_srgb())
        } else {
            shader_source(&shading.body, format.is_srgb())
        };
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("shading"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shading"),
                bind_group_layouts: &[Some(&self.layout)],
                immediate_size: 0,
            });
        gpu.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shading"),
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

/// What every shading shader starts with: the uniforms, the helpers and
/// the vertex stage, which covers the viewport with one triangle.
fn common() -> String {
    format!(
        r#"
struct Uniforms {{
    color: vec4<f32>,
    origin: vec2<f32>,
    units_per_px: f32,
    sense: f32,
    fill_opacity: f32,
    line_px: f32,
    y_units_per_px: f32,
    log: f32,
    k: array<vec4<f32>, {constants}>,
}};
@group(0) @binding(0) var<uniform> u: Uniforms;

{prelude}

// Paper to world: a log axis's paper position is a power of ten.
fn world_at(pos: vec2<f32>) -> vec2<f32> {{
    var p = vec2<f32>(u.origin.x + pos.x * u.units_per_px, u.origin.y - pos.y * u.y_units_per_px);
    let flags = u32(u.log);
    if ((flags & 1u) != 0u) {{
        p.x = exp2(p.x * 3.3219281);
    }}
    if ((flags & 2u) != 0u) {{
        p.y = exp2(p.y * 3.3219281);
    }}
    return p;
}}

fn to_linear(c: vec3<f32>) -> vec3<f32> {{
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {{
    // One triangle that covers the whole viewport.
    let p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0), vec2<f32>(-1.0, 1.0), vec2<f32>(3.0, 1.0));
    return vec4<f32>(p[i], 0.0, 1.0);
}}
"#,
        prelude = graph_core::shader::PRELUDE,
        constants = MAX_CONSTANTS / 4,
    )
}

fn complex_source(body: &str, srgb: bool) -> String {
    format!(
        r#"{common}
fn complex_value(x: f32, y: f32) -> vec2<f32> {{
{body}}}

fn hue_rgb(h: f32) -> vec3<f32> {{
    let k = fract(vec3<f32>(h, h + 2.0 / 3.0, h + 1.0 / 3.0)) * 6.0;
    return clamp(abs(k - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
}}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    let p = world_at(pos.xy);
    let w = complex_value(p.x, p.y);
    if (w.x != w.x || w.y != w.y) {{
        discard; // Undefined here.
    }}
    // Scaled first, so |w| does not overflow before it reaches 1e38.
    let big = max(abs(w.x), abs(w.y));
    var m = 0.0;
    if (big > 0.0) {{
        m = big * length(w / big);
    }}
    let hue = fract(atan2(w.y, w.x) / 6.2831853 + 1.0);
    // 0 at a zero, 0.5 where |w| = 1, and 1 towards a pole.
    let level = 0.6366198 * atan(sqrt(m));
    // A faint step each time |w| doubles, faded out where the steps are
    // closer together than a few pixels, so zeros and poles don't shimmer.
    let octaves = log2(max(m, 1e-30));
    let crowd = clamp(1.5 - 0.5 * fwidth(octaves) * 8.0, 0.0, 1.0);
    let band = mix(1.0, 0.86 + 0.14 * fract(octaves), crowd);
    let lightness = (0.04 + 0.8 * level) * mix(1.0, band, 1.0 - abs(2.0 * level - 1.0));
    // HSL to RGB at full saturation.
    let chroma = 1.0 - abs(2.0 * lightness - 1.0);
    var rgb = lightness + chroma * (hue_rgb(hue) - 0.5);
    if ({linearize}) {{
        rgb = to_linear(rgb);
    }}
    return vec4<f32>(rgb, u.fill_opacity);
}}
"#,
        common = common(),
        body = body,
        linearize = if srgb { "true" } else { "false" },
    )
}

fn heat_source(body: &str, srgb: bool) -> String {
    format!(
        r#"{common}
fn relation(x: f32, y: f32) -> f32 {{
{body}}}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    let x = u.origin.x + pos.x * u.units_per_px;
    let y = u.origin.y - pos.y * u.y_units_per_px;
    let v = relation(x, y);
    if (v != v) {{
        discard; // Undefined here.
    }}
    // Blue below zero, clear at zero, red above, full from line_px on.
    let t = clamp(v / max(u.line_px, 1e-30), -1.0, 1.0);
    var rgb = select(vec3<f32>(0.17, 0.4, 0.85), vec3<f32>(0.85, 0.22, 0.2), t > 0.0);
    if ({linearize}) {{
        rgb = to_linear(rgb);
    }}
    return vec4<f32>(rgb, u.fill_opacity * pow(abs(t), 0.7));
}}
"#,
        common = common(),
        body = body,
        linearize = if srgb { "true" } else { "false" },
    )
}

fn shader_source(body: &str, srgb: bool) -> String {
    format!(
        r#"{common}
fn relation(x: f32, y: f32) -> f32 {{
{body}}}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    // Screen pixels to world coordinates; y grows upwards on the graph.
    let p = world_at(pos.xy);
    let v = relation(p.x, p.y);
    if (v != v) {{
        discard; // Undefined here: neither inside the region nor on it.
    }}
    // How fast the relation changes across one pixel turns its value into a
    // signed distance in pixels, which is what both the fill edge and the
    // boundary thickness are measured in.
    let slope = max(length(vec2<f32>(dpdx(v), dpdy(v))), 1e-30);
    let d = v / slope;
    var alpha = 0.0;
    if (u.fill_opacity > 0.0) {{
        alpha = clamp(u.sense * d + 0.5, 0.0, 1.0) * u.fill_opacity;
    }}
    if (u.line_px != 0.0) {{
        // A line of its own width, centred on the curve.
        let w = abs(u.line_px);
        var line = clamp(w * 0.5 + 0.5 - abs(d), 0.0, 1.0);
        if (u.line_px < 0.0) {{
            // Dashed: on and off in squares of the screen, so a boundary in
            // any direction is broken into dashes.
            let period = max(w * 5.0, 10.0);
            let cell = floor(pos.xy / period);
            if (((i32(cell.x) + i32(cell.y)) & 1) == 1) {{
                line = 0.0;
            }}
        }}
        alpha = max(alpha, line);
    }}
    if (alpha <= 0.0) {{
        discard;
    }}
    var rgb = u.color.rgb;
    if ({linearize}) {{
        rgb = to_linear(rgb);
    }}
    return vec4<f32>(rgb, u.color.a * alpha);
}}
"#,
        common = common(),
        body = body,
        linearize = if srgb { "true" } else { "false" },
    )
}
