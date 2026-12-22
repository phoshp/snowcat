use crate::config::{AppConfig, SnowIntensity};
use crate::menu::ContextMenu;
use crate::renderer::{render_sprites_and_ui, FrameBuffer};
use crate::simulation::Simulation;
use bytemuck::{Pod, Zeroable};

const MAX_SNOW_COLUMNS: usize = 2048;
const MAX_FLAKES: usize = 256;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    resolution: [f32; 2],
    win_bounds: [f32; 2],
    surface_y: f32,
    scale: f32,
    time: f32,
    snow_intensity: f32,
    num_columns: u32,
    num_flakes: u32,
    _pad0: u32,
    _pad1: u32,
}

pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,

    uniform_buf: wgpu::Buffer,
    heights_buf: wgpu::Buffer,
    flakes_buf: wgpu::Buffer,

    // Sized resources (recreated when overlay dimensions change)
    width: u32,
    height: u32,
    render_tex: Option<wgpu::Texture>,
    render_view: Option<wgpu::TextureView>,
    sprite_tex: Option<wgpu::Texture>,
    bind_group: Option<wgpu::BindGroup>,
    readback_buf: Option<wgpu::Buffer>,
    padded_bytes_per_row: u32,

    // Reusable CPU staging buffers
    sprite_fb: FrameBuffer,
    heights_scratch: Vec<f32>,
    flakes_scratch: Vec<[f32; 4]>,
}

impl GpuRenderer {
    pub fn new() -> Option<Self> {
        pollster::block_on(Self::init_async())
    }

    async fn init_async() -> Option<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
            ..Default::default()
        });

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await?;

        let limits = adapter.limits();
        if limits.max_storage_buffers_per_shader_stage < 2 {
            return None;
        }

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("snowcat_wgpu_device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults().using_resolution(limits),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("snow_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("snow.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("snow_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("snow_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // Render directly into Bgra8Unorm so readback matches Win32 DIB & X11 32-bit ARGB natively!
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("snow_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pixel_nearest_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniform_buf"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let heights_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("heights_buf"),
            size: (MAX_SNOW_COLUMNS * std::mem::size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let flakes_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flakes_buf"),
            size: (MAX_FLAKES * std::mem::size_of::<[f32; 4]>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Some(Self {
            device,
            queue,
            pipeline,
            bind_group_layout,
            sampler,
            uniform_buf,
            heights_buf,
            flakes_buf,
            width: 0,
            height: 0,
            render_tex: None,
            render_view: None,
            sprite_tex: None,
            bind_group: None,
            readback_buf: None,
            padded_bytes_per_row: 0,
            sprite_fb: FrameBuffer::new(1, 1),
            heights_scratch: vec![0.0; MAX_SNOW_COLUMNS],
            flakes_scratch: vec![[0.0; 4]; MAX_FLAKES],
        })
    }

    fn ensure_size(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h && self.bind_group.is_some() {
            return;
        }
        self.width = w;
        self.height = h;

        let render_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("render_target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let render_view = render_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let sprite_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sprite_layer_tex"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sprite_view = sprite_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("snow_bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.heights_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.flakes_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sprite_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        let unpadded_bpr = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = ((unpadded_bpr + align - 1) / align) * align;

        let readback_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback_buf"),
            size: (padded_bpr as u64) * (h as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        self.render_tex = Some(render_tex);
        self.render_view = Some(render_view);
        self.sprite_tex = Some(sprite_tex);
        self.bind_group = Some(bind_group);
        self.readback_buf = Some(readback_buf);
        self.padded_bytes_per_row = padded_bpr;
    }

    pub fn render(
        &mut self,
        out_fb: &mut FrameBuffer,
        sim: &Simulation,
        cfg: &AppConfig,
        menu: &ContextMenu,
    ) {
        let s = cfg.scale.max(1) as f32;
        let px_w = (sim.overlay_w_logical as u32) * cfg.scale.max(1);
        let px_h = (sim.overlay_h_logical as u32) * cfg.scale.max(1);
        self.ensure_size(px_w, px_h);

        // 1. Draw crisp pixel-art cat, hat, particles, and menu onto sprite_fb (premultiplied BGRA)
        render_sprites_and_ui(&mut self.sprite_fb, sim, cfg, menu);

        // 2. Upload sprite layer texture
        if let Some(ref sprite_tex) = self.sprite_tex {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: sprite_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.sprite_fb.data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(px_w * 4),
                    rows_per_image: Some(px_h),
                },
                wgpu::Extent3d {
                    width: px_w,
                    height: px_h,
                    depth_or_array_layers: 1,
                },
            );
        }

        // 3. Upload snow heightmap
        let num_cols = sim.snow_columns.len().min(MAX_SNOW_COLUMNS);
        self.heights_scratch[..num_cols].copy_from_slice(&sim.snow_columns[..num_cols]);
        self.queue.write_buffer(
            &self.heights_buf,
            0,
            bytemuck::cast_slice(&self.heights_scratch[..num_cols.max(1)]),
        );

        // 4. Pack physics snowflakes & pushed snow chunks into flakes buffer
        let mut n_flakes = 0usize;
        for f in &sim.snowflakes {
            if n_flakes >= MAX_FLAKES {
                break;
            }
            self.flakes_scratch[n_flakes] = [
                f.x * s,
                f.y * s,
                (f.size as f32) * s * 0.75,
                0.85,
            ];
            n_flakes += 1;
        }
        for p in &sim.falling_snow {
            if n_flakes >= MAX_FLAKES {
                break;
            }
            self.flakes_scratch[n_flakes] = [
                p.x * s,
                p.y * s,
                (p.size as f32) * s * 0.95,
                p.alpha.clamp(0.0, 1.0),
            ];
            n_flakes += 1;
        }
        self.queue.write_buffer(
            &self.flakes_buf,
            0,
            bytemuck::cast_slice(&self.flakes_scratch[..n_flakes.max(1)]),
        );

        // 5. Upload uniforms
        let win_left_px = sim.win_left_logical * s;
        let win_right_px = (sim.win_left_logical + sim.win_width_logical as f32) * s;
        let intensity = match cfg.snow_intensity {
            SnowIntensity::Light => 0.45,
            SnowIntensity::Normal => 1.0,
            SnowIntensity::Blizzard => 1.85,
        };
        let uniforms = Uniforms {
            resolution: [px_w as f32, px_h as f32],
            win_bounds: [win_left_px, win_right_px],
            surface_y: sim.surface_y_logical * s,
            scale: s,
            time: sim.time,
            snow_intensity: intensity,
            num_columns: num_cols as u32,
            num_flakes: n_flakes as u32,
            _pad0: 0,
            _pad1: 0,
        };
        self.queue
            .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        // 6. Execute GPU render pass & copy to readback buffer
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("snow_encoder"),
            });

        if let (Some(ref view), Some(ref bg)) = (&self.render_view, &self.bind_group) {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("snow_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        if let (Some(ref tex), Some(ref rb)) = (&self.render_tex, &self.readback_buf) {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: rb,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(self.padded_bytes_per_row),
                        rows_per_image: Some(px_h),
                    },
                },
                wgpu::Extent3d {
                    width: px_w,
                    height: px_h,
                    depth_or_array_layers: 1,
                },
            );
        }

        self.queue.submit(Some(encoder.finish()));

        // 7. Read back premultiplied BGRA pixels into out_fb
        out_fb.resize_and_clear(px_w, px_h);
        if let Some(ref rb) = self.readback_buf {
            let slice = rb.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
            self.device.poll(wgpu::Maintain::Wait);
            if rx.recv().ok().and_then(|r| r.ok()).is_some() {
                let mapped = slice.get_mapped_range();
                let unpadded_bpr = (px_w * 4) as usize;
                let padded_bpr = self.padded_bytes_per_row as usize;
                for row in 0..(px_h as usize) {
                    let src_start = row * padded_bpr;
                    let dst_start = row * unpadded_bpr;
                    out_fb.data[dst_start..dst_start + unpadded_bpr]
                        .copy_from_slice(&mapped[src_start..src_start + unpadded_bpr]);
                }
                drop(mapped);
                rb.unmap();
            }
        }
    }
}
