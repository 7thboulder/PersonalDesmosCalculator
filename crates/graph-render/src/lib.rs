//! Draws graph-core scenes with wgpu. On Windows wgpu picks DirectX 12 (with
//! Vulkan or software fallbacks), so nothing extra needs installing.

use graph_core::text::{ATLAS_CHANNELS, ATLAS_SIZE};
use graph_core::{Scene, TextAtlas, Vertex};

mod fractal;
mod fractal3;
mod shade;
mod three;
pub use fractal::{
    Bifurcation, Escape, Formula, Fractal, FractalRenderer, Palette, Perturbed, Scale, MAX_STOPS,
};
pub use fractal3::{Fractal3, Rays};
pub use shade::{Shading, ShadingRenderer, Test, MAX_CONSTANTS};
pub use three::{Frame3, Renderer3};

const SHADER: &str = r#"
struct Uniforms {
    size: vec2<f32>,
    linearize: f32,
    _pad: f32,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@vertex
fn vs(@location(0) p: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) c: vec4<f32>) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    o.color = c;
    if (u.linearize > 0.5) {
        o.color = vec4<f32>(to_linear(c.rgb), c.a);
    }
    return o;
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    // Red is ink coverage and green the halo around it; shapes sample a
    // patch where both are 1, so they come out as their plain color.
    let t = textureSample(atlas, atlas_sampler, i.uv).rg;
    let rgb = mix(vec3<f32>(1.0), i.color.rgb, t.r);
    return vec4<f32>(rgb, i.color.a * t.g);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    size: [f32; 2],
    linearize: f32,
    _pad: f32,
}

/// The part of the render target the graph occupies, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The adapter, device and queue shared by everything that draws.
pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

pub fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
}

impl Gpu {
    /// Prefers a real GPU and falls back to a software adapter (WARP on
    /// Windows), so the app still runs on machines without working drivers.
    pub fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, String> {
        let request = |force_fallback_adapter| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter,
                compatible_surface: surface,
                ..Default::default()
            }))
        };
        let adapter = request(false)
            .or_else(|_| request(true))
            .map_err(|e| format!("no graphics adapter available: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("graph device"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("could not open graphics device: {e}"))?;
        Ok(Self {
            adapter,
            device,
            queue,
        })
    }

    /// Human-readable adapter name and backend, for diagnostics.
    pub fn describe(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }
}

/// Draws a list of colored triangles into a sub-rectangle of a target, with
/// 4x MSAA when the format supports it.
pub struct GraphRenderer {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    vertex_capacity: u64,
    atlas: wgpu::Texture,
    atlas_generation: u64,
    format: wgpu::TextureFormat,
    samples: u32,
    msaa: Option<(wgpu::TextureView, u32, u32)>,
}

impl GraphRenderer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let samples = if gpu
            .adapter
            .get_texture_format_features(format)
            .flags
            .sample_count_supported(4)
        {
            4
        } else {
            1
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("graph shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("graph uniforms"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("graph layout"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("graph pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("graph uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("text atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("text atlas"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let atlas_view = atlas.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("graph bindings"),
            layout: &bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let vertex_capacity = 1 << 16;
        let vertices = Self::vertex_buffer(device, vertex_capacity);
        Self {
            pipeline,
            uniforms,
            bind_group,
            vertices,
            vertex_capacity,
            atlas,
            atlas_generation: 0,
            format,
            samples,
            msaa: None,
        }
    }

    pub fn sample_count(&self) -> u32 {
        self.samples
    }

    fn vertex_buffer(device: &wgpu::Device, count: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("graph vertices"),
            size: count * std::mem::size_of::<Vertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Clears the whole target to white and draws `vertices` (in graph-area
    /// pixels) into `area`, uploading the text atlas first if it changed.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        area: Area,
        vertices: &[Vertex],
        text: &TextAtlas,
    ) {
        self.draw_parts(gpu, target, target_size, area, vertices, text, Middle::None);
    }

    /// Draws a 3D frame: the box and its surfaces with depth, then
    /// `overlay` (the box's numbers, in graph-area pixels) on top.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_3d(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        area: Area,
        frame: &Frame3,
        overlay: &[Vertex],
        text: &TextAtlas,
        renderer: &mut Renderer3,
    ) {
        self.draw_parts(
            gpu,
            target,
            target_size,
            area,
            overlay,
            text,
            Middle::Three(frame, renderer),
        );
    }

    /// A 3D renderer that draws into the same targets as this one.
    pub fn renderer_3d(&self, gpu: &Gpu) -> Renderer3 {
        Renderer3::new(gpu, self.format, self.samples)
    }

    /// Draws one frame: the scene's background, then each fractal and
    /// shaded region on top of it, then the rest of the scene.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_scene(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        area: Area,
        scene: &Scene,
        text: &TextAtlas,
        shadings: &[Shading],
        fractals: &[Fractal],
        shader: &mut ShadingRenderer,
    ) {
        self.draw_parts(
            gpu,
            target,
            target_size,
            area,
            &scene.vertices,
            text,
            Middle::Shade(
                scene.grid_after,
                scene.shade_after,
                shadings,
                fractals,
                shader,
            ),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_parts(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        area: Area,
        vertices: &[Vertex],
        text: &TextAtlas,
        middle: Middle,
    ) {
        let (device, queue) = (&gpu.device, &gpu.queue);
        if text.generation != self.atlas_generation {
            self.atlas_generation = text.generation;
            queue.write_texture(
                self.atlas.as_image_copy(),
                &text.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ATLAS_SIZE * ATLAS_CHANNELS as u32),
                    rows_per_image: Some(ATLAS_SIZE),
                },
                wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    depth_or_array_layers: 1,
                },
            );
        }
        let count = vertices.len() as u64;
        if count > self.vertex_capacity {
            self.vertex_capacity = count.next_power_of_two();
            self.vertices = Self::vertex_buffer(device, self.vertex_capacity);
        }
        queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(vertices));
        let uniforms = Uniforms {
            size: [area.width.max(1) as f32, area.height.max(1) as f32],
            linearize: if self.format.is_srgb() { 1.0 } else { 0.0 },
            _pad: 0.0,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));

        let (w, h) = target_size;
        if self.samples > 1 && !matches!(self.msaa, Some((_, mw, mh)) if mw == w && mh == h) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("graph msaa"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.samples,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.msaa = Some((texture.create_view(&Default::default()), w, h));
        }
        let (view, resolve_target) = match &self.msaa {
            Some((msaa, _, _)) if self.samples > 1 => (msaa, Some(target)),
            _ => (target, None),
        };

        let ax = area.x.min(w);
        let ay = area.y.min(h);
        let aw = area.width.min(w - ax);
        let ah = area.height.min(h - ay);
        if aw == 0 || ah == 0 {
            return;
        }
        let linearize = self.format.is_srgb();
        let (grid_after, shade_after) = match &middle {
            Middle::Shade(grid, at, ..) => {
                let at = (*at).min(vertices.len());
                ((*grid).min(at), at)
            }
            Middle::Three(..) => (0, 0),
            Middle::None => (vertices.len(), vertices.len()),
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        // Several passes over the same attachment: only the first clears,
        // so colorings land on the grid under the axes, and shading
        // between the scene's background and its foreground.
        let mut first = true;
        macro_rules! begin_pass {
            () => {{
                let load = if first {
                    wgpu::LoadOp::Clear(wgpu::Color::WHITE)
                } else {
                    wgpu::LoadOp::Load
                };
                first = false;
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("graph pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                rp.set_viewport(
                    ax as f32,
                    ay as f32,
                    area.width as f32,
                    area.height as f32,
                    0.0,
                    1.0,
                );
                rp.set_scissor_rect(ax, ay, aw, ah);
                rp
            }};
        }
        let stride = std::mem::size_of::<Vertex>() as u64;
        macro_rules! draw_scene_part {
            ($range:expr) => {{
                let range: std::ops::Range<u32> = $range;
                if !range.is_empty() {
                    let mut rp = begin_pass!();
                    rp.set_pipeline(&self.pipeline);
                    rp.set_bind_group(0, &self.bind_group, &[]);
                    rp.set_vertex_buffer(0, self.vertices.slice(..count * stride));
                    rp.draw(range, 0..1);
                }
            }};
        }
        match middle {
            Middle::Shade(_, _, shadings, fractals, shader)
                if !shadings.is_empty() || !fractals.is_empty() =>
            {
                shader.prepare(gpu, self.format, self.samples, shadings);
                shader
                    .fractals(gpu)
                    .prepare(gpu, self.format, self.samples, target_size, fractals);
                draw_scene_part!(0..grid_after as u32);
                // Fractals and complex colorings lie on the grid, under the axes.
                if !fractals.is_empty() || shadings.iter().any(|s| s.complex) {
                    let mut rp = begin_pass!();
                    shader.fractals(gpu).draw(&mut rp);
                    shader.draw(&mut rp, shadings, true);
                }
                draw_scene_part!(grid_after as u32..shade_after as u32);
                if shadings.iter().any(|s| !s.complex) {
                    let mut rp = begin_pass!();
                    shader.draw(&mut rp, shadings, false);
                }
            }
            Middle::Three(frame, renderer) => {
                draw_scene_part!(0..shade_after as u32);
                renderer.prepare(gpu, frame, target_size, area, linearize);
                // Its own pass, the only one with a depth buffer.
                let load = if first {
                    wgpu::LoadOp::Clear(wgpu::Color::WHITE)
                } else {
                    wgpu::LoadOp::Load
                };
                first = false;
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("3d pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: renderer.depth_view(),
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                rp.set_viewport(
                    ax as f32,
                    ay as f32,
                    area.width as f32,
                    area.height as f32,
                    0.0,
                    1.0,
                );
                rp.set_scissor_rect(ax, ay, aw, ah);
                renderer.draw(&mut rp, frame);
            }
            _ => draw_scene_part!(0..shade_after as u32),
        }
        draw_scene_part!(shade_after as u32..count as u32);
        if first {
            // Nothing to draw at all; the target is still cleared.
            let _ = begin_pass!();
        }
        let _ = first;
        queue.submit(Some(encoder.finish()));
    }
}

/// What a frame draws between the scene's background and its foreground.
enum Middle<'a, 'b> {
    None,
    /// Complex colorings and fractals after the first count of the scene's
    /// vertices, and shaded regions after the second.
    Shade(
        usize,
        usize,
        &'a [Shading],
        &'a [Fractal],
        &'b mut ShadingRenderer,
    ),
    Three(&'a Frame3<'a>, &'b mut Renderer3),
}

/// Renders a scene without a window and returns tightly packed RGBA8 pixels.
/// Used by the `--render-png` self-test and by CI.
pub fn render_offscreen(
    gpu: &Gpu,
    width: u32,
    height: u32,
    scene: &Scene,
    text: &TextAtlas,
    shadings: &[Shading],
    fractals: &[Fractal],
) -> Vec<u8> {
    offscreen(gpu, width, height, |renderer, view, area| {
        let mut shader = ShadingRenderer::new(gpu);
        renderer.draw_scene(
            gpu,
            view,
            (width, height),
            area,
            scene,
            text,
            shadings,
            fractals,
            &mut shader,
        );
    })
}

/// As `render_offscreen`, for a 3D frame with `overlay` drawn over it.
pub fn render_offscreen_3d(
    gpu: &Gpu,
    width: u32,
    height: u32,
    frame: &Frame3,
    overlay: &[Vertex],
    text: &TextAtlas,
) -> Vec<u8> {
    offscreen(gpu, width, height, |renderer, view, area| {
        let mut three = renderer.renderer_3d(gpu);
        renderer.draw_3d(
            gpu,
            view,
            (width, height),
            area,
            frame,
            overlay,
            text,
            &mut three,
        );
    })
}

fn offscreen(
    gpu: &Gpu,
    width: u32,
    height: u32,
    draw: impl FnOnce(&mut GraphRenderer, &wgpu::TextureView, Area),
) -> Vec<u8> {
    let mut target = Offscreen::new(gpu, width, height);
    let area = target.area();
    draw(&mut target.renderer, &target.view, area);
    target.read(gpu)
}

/// An offscreen picture to draw into again and again, as an animation's
/// frames are: the renderers, the texture and the buffer it is read back
/// through are made once.
pub struct Offscreen {
    pub width: u32,
    pub height: u32,
    renderer: GraphRenderer,
    shader: Option<ShadingRenderer>,
    three: Option<Renderer3>,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    padded_row: u32,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Offscreen {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let renderer = GraphRenderer::new(gpu, format);
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let padded_row = (width * 4).div_ceil(256) * 256;
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen readback"),
            size: (padded_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Offscreen {
            width,
            height,
            renderer,
            shader: None,
            three: None,
            texture,
            view,
            readback,
            padded_row,
        }
    }

    fn area(&self) -> Area {
        Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    /// Draws a 2D scene and returns its pixels, RGBA, top row first.
    pub fn draw_2d(
        &mut self,
        gpu: &Gpu,
        scene: &Scene,
        text: &TextAtlas,
        shadings: &[Shading],
        fractals: &[Fractal],
    ) -> Vec<u8> {
        let area = self.area();
        let shader = self.shader.get_or_insert_with(|| ShadingRenderer::new(gpu));
        self.renderer.draw_scene(
            gpu,
            &self.view,
            (self.width, self.height),
            area,
            scene,
            text,
            shadings,
            fractals,
            shader,
        );
        self.read(gpu)
    }

    /// As `draw_2d`, for a 3D frame with `overlay` drawn over it.
    pub fn draw_3d(
        &mut self,
        gpu: &Gpu,
        frame: &Frame3,
        overlay: &[Vertex],
        text: &TextAtlas,
    ) -> Vec<u8> {
        let area = self.area();
        let renderer = &mut self.renderer;
        let three = self.three.get_or_insert_with(|| renderer.renderer_3d(gpu));
        renderer.draw_3d(
            gpu,
            &self.view,
            (self.width, self.height),
            area,
            frame,
            overlay,
            text,
            three,
        );
        self.read(gpu)
    }

    fn read(&self, gpu: &Gpu) -> Vec<u8> {
        let (width, height, padded_row) = (self.width, self.height, self.padded_row);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(encoder.finish()));
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback buffer"));
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("wait for GPU");
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        {
            let data = slice.get_mapped_range().expect("read mapped buffer");
            for row in data.chunks(padded_row as usize) {
                pixels.extend_from_slice(&row[..(width * 4) as usize]);
            }
        }
        self.readback.unmap();
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_core::scene::DESMOS_COLORS;
    use graph_core::{build_scene, Curve, Plot, Viewport};

    #[test]
    fn shaded_inequality_fills_its_side() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        let (w, h) = (200, 200);
        let vp = Viewport::new(w as f64, h as f64);
        let mut text = graph_core::TextAtlas::empty();
        let scene = build_scene(&vp, 1.0, &Plot::default(), &mut text);
        // y > 0, in blue at Desmos's shading opacity.
        let shading = Shading {
            body: "    return y - u.k[0][1];\n".into(),
            constants: vec![7.0, 0.0],
            test: Some(Test::Greater),
            color: [0.176, 0.439, 0.702, 1.0],
            fill_opacity: 0.4,
            line_px: 2.5,
            origin: [
                vp.to_world(0.0, 0.0)[0] as f32,
                vp.to_world(0.0, 0.0)[1] as f32,
            ],
            units_per_px: vp.units_per_px as f32,
            y_units_per_px: vp.y_units_per_px() as f32,
            log: [false; 2],
            complex: false,
            heat: false,
        };
        let px = render_offscreen(&gpu, w, h, &scene, &text, &[shading], &[]);
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        // Away from the axes and grid lines, which have colours of their own.
        let above = at(37, 43);
        let below = at(37, 157);
        assert!(above[2] > above[0] + 20, "shaded above: {above:?}");
        assert!(below[2] <= below[0], "nothing shaded below: {below:?}");
    }

    /// The Mandelbrot set over a `size`-pixel square view of `width`
    /// units around `center`, drawn by the GPU, as whether each pixel came
    /// out in the set's solid colour; and the same worked out directly in
    /// f64 on the CPU.
    fn mandelbrot_both_ways(
        gpu: &Gpu,
        center: [f64; 2],
        width: f64,
        size: u32,
        iterations: u32,
        power: u32,
    ) -> (Vec<bool>, Vec<bool>) {
        let pow = |z: [f64; 2]| {
            let mut w = [1.0, 0.0];
            for _ in 0..power {
                w = [w[0] * z[0] - w[1] * z[1], w[0] * z[1] + w[1] * z[0]];
            }
            w
        };
        let upp = width / size as f64;
        let origin = [
            center[0] - size as f64 / 2.0 * upp,
            center[1] + size as f64 / 2.0 * upp,
        ];
        let mut orbits = vec![[0.0f32, 0.0]];
        let mut z = [0.0f64, 0.0];
        for _ in 0..iterations {
            let w = pow(z);
            z = [w[0] + center[0], w[1] + center[1]];
            orbits.push([z[0] as f32, z[1] as f32]);
            if z[0] * z[0] + z[1] * z[1] > 4096.0 {
                break;
            }
        }
        let blue = [0.176, 0.439, 0.702, 1.0];
        let fractal = Fractal::Escape(Escape {
            orbits,
            start_len: 0,
            julia: false,
            reference_px: [size as f32 / 2.0; 2],
            units_per_px: upp as f32,
            iterations,
            color: blue,
            power,
            palette: None,
            // One sample, to match the CPU pixel for pixel.
            aa: 1,
        });
        let mut text = graph_core::TextAtlas::empty();
        let mut vp = Viewport::new(size as f64, size as f64);
        vp.center = center;
        vp.units_per_px = upp;
        let scene = build_scene(&vp, 1.0, &Plot::default(), &mut text);
        let px = render_offscreen(gpu, size, size, &scene, &text, &[], &[fractal]);
        let solid = [45, 112, 179];
        let gpu_inside: Vec<bool> = px
            .chunks(4)
            .map(|p| (0..3).all(|i| (p[i] as i32 - solid[i]).abs() <= 2))
            .collect();
        let cpu_inside: Vec<bool> = (0..size * size)
            .map(|i| {
                let c = [
                    origin[0] + ((i % size) as f64 + 0.5) * upp,
                    origin[1] - ((i / size) as f64 + 0.5) * upp,
                ];
                let mut z = [0.0f64, 0.0];
                (0..iterations).all(|_| {
                    let w = pow(z);
                    z = [w[0] + c[0], w[1] + c[1]];
                    z[0] * z[0] + z[1] * z[1] <= 4096.0
                })
            })
            .collect();
        (gpu_inside, cpu_inside)
    }

    #[test]
    fn mandelbrot_matches_f64_at_any_depth() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        let agree = |(a, b): (Vec<bool>, Vec<bool>)| {
            let same = a.iter().zip(&b).filter(|(x, y)| x == y).count();
            (
                same as f64 / a.len() as f64,
                b.iter().filter(|x| **x).count(),
            )
        };
        // The whole set: the middle of the cardioid is in it, the corners
        // are not.
        let (gpu_inside, cpu_inside) = mandelbrot_both_ways(&gpu, [-0.5, 0.0], 3.0, 64, 200, 2);
        assert!(cpu_inside[25 * 64 + 40] && gpu_inside[25 * 64 + 40] && !gpu_inside[0]);
        let (share, _) = agree((gpu_inside, cpu_inside));
        // (Less where the axes cross it.)
        assert!(share > 0.95, "agrees on {share}");
        // 300 billion times closer, where f32 alone can't tell pixels apart.
        let deep = [-0.7436438870371587, 0.13182590420531197];
        let (share, inside) = agree(mandelbrot_both_ways(&gpu, deep, 1e-11, 48, 3000, 2));
        assert!(inside > 50, "the view has some of the set in it: {inside}");
        assert!(share > 0.98, "agrees on {share}");
    }

    #[test]
    fn multibrot_matches_f64_deep_in() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        let agree = |(a, b): (Vec<bool>, Vec<bool>)| {
            let same = a.iter().zip(&b).filter(|(x, y)| x == y).count();
            (
                same as f64 / a.len() as f64,
                b.iter().filter(|x| **x).count(),
            )
        };
        let (share, _) = agree(mandelbrot_both_ways(&gpu, [0.0, 0.0], 3.0, 64, 200, 3));
        assert!(share > 0.95, "z^3 + c agrees on {share}");
        // On the edge of z^3 + c's set, far past f32 alone.
        let edge = [-0.3105409628967554, 0.6785443831050268];
        let (share, inside) = agree(mandelbrot_both_ways(&gpu, edge, 1e-9, 48, 2000, 3));
        assert!(
            inside > 20 && inside < 48 * 48 - 20,
            "the view is on the edge: {inside}"
        );
        assert!(share > 0.97, "deep z^3 + c agrees on {share}");
    }

    /// A formula fractal (here z^2 + c, in f32) colours points that never
    /// escape in its interior colour, and the rest from its gradient.
    #[test]
    fn formula_fractal_uses_its_palette() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        let size = 64u32;
        let upp = 3.0 / size as f64;
        let fractal = Fractal::Formula(Formula {
            step: "    return vec2<f32>(x * x - y * y + z, 2.0 * x * y + e0);\n".into(),
            start: "    return vec2<f32>(0.0, 0.0);\n".into(),
            constants: Vec::new(),
            center: [-0.5, 0.0],
            reference_px: [size as f32 / 2.0; 2],
            units_per_px: upp as f32,
            iterations: 200,
            bailout: 16.0,
            converge: false,
            palette: Palette {
                stops: vec![([0.0, 1.0, 0.0], 0.0), ([0.0, 0.0, 1.0], 1.0)],
                interior: [1.0, 0.0, 0.0, 1.0],
                cycle: 0.0,
                offset: 0.0,
                scale: Scale::Linear,
                smooth: true,
                by_root: false,
            },
            opacity: 1.0,
            aa: 2,
        });
        let mut text = graph_core::TextAtlas::empty();
        let mut vp = Viewport::new(size as f64, size as f64);
        vp.center = [-0.5, 0.0];
        vp.units_per_px = upp;
        let scene = build_scene(&vp, 1.0, &Plot::default(), &mut text);
        let px = render_offscreen(&gpu, size, size, &scene, &text, &[], &[fractal]);
        let at = |x: u32, y: u32| &px[((y * size + x) * 4) as usize..][..3];
        // The middle of the cardioid (c = -0.2 + 0.1i) never escapes: red.
        let inside = at(40, 30);
        assert!(
            inside[0] > 240 && inside[1] < 15 && inside[2] < 15,
            "{inside:?}"
        );
        // A corner escapes at once: near the gradient's start, green.
        let corner = at(1, 1);
        assert!(corner[1] > 200 && corner[0] < 15, "{corner:?}");
    }

    #[test]
    fn complex_function_colors_by_angle() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        let (w, h) = (200, 200);
        let vp = Viewport::new(w as f64, h as f64);
        let mut text = graph_core::TextAtlas::empty();
        let scene = build_scene(&vp, 1.0, &Plot::default(), &mut text);
        // w = z: red along the positive real axis, cyan along the negative.
        let shading = Shading {
            body: "    return vec2<f32>(x, y);\n".into(),
            constants: Vec::new(),
            test: None,
            color: [0.0; 4],
            fill_opacity: 1.0,
            line_px: 0.0,
            origin: [
                vp.to_world(0.0, 0.0)[0] as f32,
                vp.to_world(0.0, 0.0)[1] as f32,
            ],
            units_per_px: vp.units_per_px as f32,
            y_units_per_px: vp.y_units_per_px() as f32,
            log: [false; 2],
            complex: true,
            heat: false,
        };
        let px = render_offscreen(&gpu, w, h, &scene, &text, &[shading], &[]);
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        let right = at(170, 97);
        let left = at(30, 97);
        assert!(
            right[0] > right[1] + 60 && right[0] > right[2] + 60,
            "red: {right:?}"
        );
        assert!(
            left[1] > left[0] + 60 && left[2] > left[0] + 60,
            "cyan: {left:?}"
        );
    }

    #[test]
    fn mandelbulb_is_ray_marched_inside_the_box() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        use graph_core::three::View3;
        let (w, h) = (200, 180);
        let mut view = View3::new(w as f64, h as f64);
        view.half = [1.3; 3];
        let (axes, focal, eye) = view.camera();
        // A bulb draws from its own code; the formula is never called.
        let unused = "    return vec3<f32>(x, y, z);\n".to_string();
        let bulb = Fractal3 {
            step: unused.clone(),
            start: unused,
            constants: Vec::new(),
            bulb: Some((8.0, None)),
            iterations: 12,
            bailout: 256.0,
            trap: true,
            palette: Palette {
                stops: vec![([1.0, 0.0, 0.0], 0.0), ([1.0, 0.0, 0.0], 1.0)],
                interior: [0.0, 0.0, 0.0, 1.0],
                cycle: 20.0,
                offset: 0.0,
                scale: Scale::Linear,
                smooth: true,
                by_root: false,
            },
            opacity: 1.0,
            aa: 2,
        };
        let frame = Frame3 {
            matrix: view.matrix(),
            toward: view.toward().map(|v| v as f32),
            grid: [1e6, 1e6, 5e5, 5e5],
            reach: 1.0,
            depth: view.depth_terms().map(|v| v as f32),
            surfaces: &[],
            surfaces_key: 1,
            lines: &[],
            marks: &[],
            marks_key: 0,
            fractals: std::slice::from_ref(&bulb),
            rays: Some(Rays {
                matrix: view.matrix(),
                axes: axes.map(|a| a.map(|v| v as f32)),
                focal: focal as f32,
                eye: eye as f32,
                center: view.center,
                half: view.half,
                reach: 1.0,
            }),
        };
        let text = graph_core::TextAtlas::empty();
        let px = render_offscreen_3d(&gpu, w, h, &frame, &[], &text);
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        assert_eq!(at(2, 2), &[255, 255, 255, 255], "paper outside the box");
        let c = at(w / 2, h / 2);
        assert!(
            c[0] > c[1] + 30 && c[0] > c[2] + 30,
            "the bulb is red, lit: {c:?}"
        );
    }

    #[test]
    fn surface_fills_the_middle_of_the_box() {
        let Ok(gpu) = Gpu::new(&new_instance(), None) else {
            return;
        };
        use graph_core::three::{box_lines, surface_mesh, View3};
        let (w, h) = (240, 200);
        let view = View3::new(w as f64, h as f64);
        // z = 2, a flat sheet a little above the middle, in blue.
        let blue = [0.176, 0.439, 0.702, 1.0];
        let mesh = surface_mesh(&view, &|_, _| 2.0, blue, 8);
        let lines = box_lines(&view, 1.0, &Default::default());
        let frame = Frame3 {
            matrix: view.matrix(),
            toward: view.toward().map(|v| v as f32),
            grid: [0.5, 0.5, 0.0, 0.0],
            reach: 1.0,
            depth: view.depth_terms().map(|v| v as f32),
            surfaces: &[&mesh],
            surfaces_key: 1,
            lines: &lines,
            marks: &[],
            marks_key: 0,
            fractals: &[],
            rays: None,
        };
        let text = graph_core::TextAtlas::empty();
        let px = render_offscreen_3d(&gpu, w, h, &frame, &[], &text);
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        assert_eq!(at(2, 2), &[255, 255, 255, 255], "paper outside the box");
        let [cx, cy] = view.project(view.to_box([3.0, 3.0, 2.0]));
        let c = at(cx as u32, cy as u32);
        assert!(c[2] > c[0] + 40, "the sheet is blue where it is: {c:?}");
        // Below the box nothing is drawn.
        let [bx, by] = view.project([0.0, 0.0, -1.0]);
        let below = at(bx as u32, by as u32 + 12);
        assert!(below[0] > 200, "white under the box: {below:?}");
    }

    #[test]
    fn offscreen_sine_has_red_curve_on_white() {
        let gpu = match Gpu::new(&new_instance(), None) {
            Ok(gpu) => gpu,
            Err(e) => {
                eprintln!("skipping: {e}");
                return;
            }
        };
        let (w, h) = (400, 240);
        let vp = Viewport::new(w as f64, h as f64);
        let curve = Curve::new(&f64::sin, DESMOS_COLORS[0]);
        let mut text = graph_core::TextAtlas::system();
        let plot = Plot {
            curves: &[curve],
            ..Plot::default()
        };
        let scene = build_scene(&vp, 1.0, &plot, &mut text);
        let px = render_offscreen(&gpu, w, h, &scene, &text, &[], &[]);
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        // Corner is white paper.
        assert_eq!(at(3, 3), &[255, 255, 255, 255]);
        // sin(pi/2) = 1 at x = pi/2: column 231, row 120 - 20 = 100.
        let red = at(231, 100);
        assert!(red[0] > 150 && red[1] < 120 && red[2] < 120, "got {red:?}");
        if text.has_font() {
            // The "5" under x = 5 (column 300) is drawn in dark ink.
            let dark = (124..142).any(|y| (292..308).any(|x| at(x, y)[0] < 80));
            assert!(dark, "no axis number under x = 5");
        }
    }
}
