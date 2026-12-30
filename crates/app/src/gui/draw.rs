//! Drawing frames, PDE simulations, recording and capture.

use super::*;

impl Running {
    pub(super) fn render(&mut self) {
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
    pub(super) fn show_sims(&mut self) {
        if self.engine.sims.is_empty()
            && self.engine.orbits.is_empty()
            && self.sim_shown.0.is_empty()
        {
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
    pub(super) fn present(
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
    pub(super) fn record_info(&mut self) {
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
    pub(super) fn record_start(&mut self, value: &serde_json::Value) {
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
    pub(super) fn record_stop(&mut self) {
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
    pub(super) fn capture(&mut self, texture: &wgpu::Texture) {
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
}
