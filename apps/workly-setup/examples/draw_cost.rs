//! What a frame costs the graphics adapter, by kind of drawing, off screen.
//!
//!   cargo run --release -p workly-setup --example draw_cost
use eframe::egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use eframe::{egui, wgpu};
use std::time::Instant;

const SIZE: [u32; 2] = [920, 640];

fn block<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    view: wgpu::TextureView,
}

impl Gpu {
    fn time(&self, what: &str, mut frame: impl FnMut(&mut wgpu::CommandEncoder) -> Vec<wgpu::CommandBuffer>) {
        let mut times = Vec::new();
        for _ in 0..8 {
            let t = Instant::now();
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let mut buffers = frame(&mut encoder);
            buffers.push(encoder.finish());
            self.queue.submit(buffers);
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("{what}: {}", times.iter().map(|t| format!("{t:.1}")).collect::<Vec<_>>().join(" "));
    }

    fn pass<'e>(&self, encoder: &'e mut wgpu::CommandEncoder) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    fn egui(&self, what: &str, dithering: bool, draw: impl Fn(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        let mut renderer = Renderer::new(&self.device, wgpu::TextureFormat::Bgra8Unorm, RendererOptions { dithering, ..Default::default() });
        let screen = ScreenDescriptor { size_in_pixels: SIZE, pixels_per_point: 1.0 };
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0] as f32, SIZE[1] as f32))),
            ..Default::default()
        };
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input(), |ui| draw(ui));
            for (id, deltas) in out.textures_delta.set.drain() {
                for delta in deltas {
                    renderer.update_texture(&self.device, &self.queue, id, &delta);
                }
            }
            shapes = ctx.tessellate(out.shapes, 1.0);
        }
        let (mut meshes, mut indices) = (0, 0);
        for s in &shapes {
            if let egui::epaint::Primitive::Mesh(m) = &s.primitive {
                meshes += 1;
                indices += m.indices.len();
            }
        }
        self.time(&format!("{what} ({meshes} meshes, {} triangles)", indices / 3), |encoder| {
            let user = renderer.update_buffers(&self.device, &self.queue, encoder, &shapes, &screen);
            renderer.render(&mut self.pass(encoder).forget_lifetime(), &shapes, &screen);
            user
        });
    }

    fn shader(&self, what: &str, body: &str, layers: u32) {
        let source = format!(
            "@vertex fn v(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {{ return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0); }}\n@fragment fn f(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{ {body} }}"
        );
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(source.into()) });
        for (blend, name) in [(None, "opaque"), (Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "blended")] {
            let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: None, compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: None,
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Bgra8Unorm, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            });
            self.time(&format!("{what}, {name}, {layers} full layers"), |encoder| {
                let mut pass = self.pass(encoder);
                pass.set_pipeline(&pipeline);
                pass.draw(0..3, 0..layers);
                Vec::new()
            });
        }
    }
}

fn main() {
    let backends = if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::all() };
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = backends;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = block(instance.request_adapter(&wgpu::RequestAdapterOptions { force_fallback_adapter: cfg!(windows), ..Default::default() })).expect("an adapter");
    println!("{:?}", adapter.get_info());
    let (device, queue) = block(adapter.request_device(&Default::default())).expect("a device");
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIZE[0], height: SIZE[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let gpu = Gpu { view: texture.create_view(&Default::default()), device, queue };
    gpu.time("clear", |e| {
        drop(gpu.pass(e));
        Vec::new()
    });
    gpu.shader("flat colour", "return vec4<f32>(0.5, 0.5, 0.5, 0.5);", 1);
    gpu.shader("flat colour", "return vec4<f32>(0.5, 0.5, 0.5, 0.5);", 8);
    gpu.shader("power sum", "return vec4<f32>(pow(vec3<f32>(p.x / 1000.0), vec3<f32>(2.4)), 0.5);", 1);
    gpu.shader("dither sum", "let n = fract(52.9829189 * fract(0.06711056 * p.x + 0.00583715 * p.y)); return vec4<f32>(vec3<f32>(0.5 + n / 255.0), 0.5);", 1);
    for dithering in [true, false] {
        let d = if dithering { "dithered" } else { "plain" };
        gpu.egui(&format!("egui, one filled window, {d}"), dithering, |ui| {
            ui.painter().rect_filled(ui.ctx().content_rect(), 0.0, egui::Color32::WHITE);
        });
        gpu.egui(&format!("egui, five filled windows, {d}"), dithering, |ui| {
            for _ in 0..5 {
                ui.painter().rect_filled(ui.ctx().content_rect(), 0.0, egui::Color32::from_white_alpha(100));
            }
        });
        gpu.egui(&format!("egui, a page of buttons and text, {d}"), dithering, |ui| {
            for _ in 0..24 {
                ui.horizontal(|ui| {
                    for _ in 0..7 {
                        let _ = ui.button("Find tools");
                        ui.label("Organize pages");
                    }
                });
            }
        });
    }
}
