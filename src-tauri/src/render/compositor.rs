use thiserror::Error;

use crate::render::cursor_atlas::build_cursor_atlas_rgba;
use crate::render::uniforms::CompositorUniforms;

#[derive(Debug, Error)]
pub enum CompositorError {
    #[error("Failed to acquire a compatible wgpu GPU or fallback adapter")]
    NoAdapter,
    #[error("Failed to create wgpu device: {0}")]
    DeviceCreation(String),
    #[error("Invalid dimensions: {0}x{1}")]
    InvalidDimensions(u32, u32),
    #[error("Source RGBA buffer length mismatch: expected {expected} bytes, got {actual}")]
    SourceBufferMismatch { expected: usize, actual: usize },
    #[error("GPU readback buffer mapping failed: {0}")]
    ReadbackFailed(String),
}

/// Computes `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT` (256-byte) aligned row pitch for RGBA8 textures.
#[inline]
pub fn align_rgba_bytes_per_row(width: u32) -> u32 {
    let unpadded = width.saturating_mul(4);
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unpadded.div_ceil(align) * align
}

/// Un-pads 256-byte-aligned GPU readback rows into a tightly-packed `width * height * 4` RGBA buffer.
/// Essential for non-256-aligned widths such as `1080x1920` (9:16 vertical) to prevent diagonal shear.
pub fn unpad_readback_rows(
    padded: &[u8],
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
    out_rgba: &mut Vec<u8>,
) {
    let row_bytes = (width as usize) * 4;
    let padded_stride = padded_bytes_per_row as usize;
    let total_bytes = row_bytes * (height as usize);
    out_rgba.clear();
    out_rgba.resize(total_bytes, 0);

    if padded_stride == row_bytes {
        out_rgba.copy_from_slice(&padded[..total_bytes]);
        return;
    }

    for y in 0..(height as usize) {
        let src_start = y * padded_stride;
        let dst_start = y * row_bytes;
        out_rgba[dst_start..dst_start + row_bytes]
            .copy_from_slice(&padded[src_start..src_start + row_bytes]);
    }
}

struct CachedSourceSlot {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// Zero-allocation-per-frame headless `wgpu` compositor for 60fps offline export
/// and deterministic visual verification.
pub struct HeadlessCompositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
    backend_name: String,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    _cursor_atlas_tex: wgpu::Texture,
    cursor_atlas_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    output_width: u32,
    output_height: u32,
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,
    readback_buffer: wgpu::Buffer,
    padded_bytes_per_row: u32,
    source_slot: Option<CachedSourceSlot>,
}

impl HeadlessCompositor {
    /// Initializes headless `wgpu` pipeline and pre-allocates offscreen render target,
    /// cursor atlas, uniform buffer, and 256-byte-aligned readback staging buffer.
    pub fn new(output_width: u32, output_height: u32) -> Result<Self, CompositorError> {
        if output_width == 0 || output_height == 0 {
            return Err(CompositorError::InvalidDimensions(
                output_width,
                output_height,
            ));
        }

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });

        let adapter = pollster::block_on(async {
            if let Some(hw) = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                })
                .await
            {
                return Some(hw);
            }
            // Graceful software fallback (e.g., WARP / Lavapipe in headless CI)
            instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: true,
                    compatible_surface: None,
                })
                .await
        })
        .ok_or(CompositorError::NoAdapter)?;

        let info = adapter.get_info();
        let adapter_name = info.name.clone();
        let backend_name = format!("{:?}", info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("silq-headless-compositor-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| CompositorError::DeviceCreation(e.to_string()))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("silq-composite-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/composite.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("silq-composite-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<CompositorUniforms>() as u64,
                        ),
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("silq-composite-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // Rgba8Unorm + explicit shader IEC 61966-2-1 transfer guarantees exact WebGL2 parity
        let target_format = wgpu::TextureFormat::Rgba8Unorm;

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("silq-composite-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("silq-composite-uniforms"),
            size: std::mem::size_of::<CompositorUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Build & upload supersampled vector cursor atlas once
        let atlas = build_cursor_atlas_rgba();
        let cursor_atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("silq-cursor-atlas"),
            size: wgpu::Extent3d {
                width: atlas.width,
                height: atlas.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &cursor_atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.rgba_premul_linear,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width * 4),
                rows_per_image: Some(atlas.height),
            },
            wgpu::Extent3d {
                width: atlas.width,
                height: atlas.height,
                depth_or_array_layers: 1,
            },
        );
        let cursor_atlas_view =
            cursor_atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("silq-linear-clamp-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let (output_texture, output_view, readback_buffer, padded_bytes_per_row) =
            create_output_resources(&device, output_width, output_height, target_format);

        Ok(Self {
            device,
            queue,
            adapter_name,
            backend_name,
            pipeline,
            bind_group_layout,
            uniform_buffer,
            _cursor_atlas_tex: cursor_atlas_tex,
            cursor_atlas_view,
            sampler,
            output_width,
            output_height,
            output_texture,
            output_view,
            readback_buffer,
            padded_bytes_per_row,
            source_slot: None,
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn backend_name(&self) -> &str {
        &self.backend_name
    }

    pub fn output_dimensions(&self) -> (u32, u32) {
        (self.output_width, self.output_height)
    }

    pub fn padded_bytes_per_row(&self) -> u32 {
        self.padded_bytes_per_row
    }

    fn ensure_source_slot(&mut self, source_width: u32, source_height: u32) {
        let needs_alloc = match &self.source_slot {
            Some(slot) => slot.width != source_width || slot.height != source_height,
            None => true,
        };
        if !needs_alloc {
            return;
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("silq-source-video-tex"),
            size: wgpu::Extent3d {
                width: source_width,
                height: source_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("silq-composite-bind-group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.cursor_atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        self.source_slot = Some(CachedSourceSlot {
            width: source_width,
            height: source_height,
            texture,
            bind_group,
        });
    }

    /// Renders a single composited frame into `out_rgba` (tightly packed `output_width * output_height * 4`)
    /// reusing all GPU textures, bind groups, uniform buffers, and staging readback buffers.
    pub fn render_rgba_frame(
        &mut self,
        source_rgba: &[u8],
        source_width: u32,
        source_height: u32,
        uniforms: &CompositorUniforms,
        out_rgba: &mut Vec<u8>,
    ) -> Result<(), CompositorError> {
        if source_width == 0 || source_height == 0 {
            return Err(CompositorError::InvalidDimensions(
                source_width,
                source_height,
            ));
        }

        let expected = (source_width as usize) * (source_height as usize) * 4;
        if source_rgba.len() != expected {
            return Err(CompositorError::SourceBufferMismatch {
                expected,
                actual: source_rgba.len(),
            });
        }

        self.ensure_source_slot(source_width, source_height);
        let slot = self.source_slot.as_ref().expect("source slot initialized");

        // Upload frame pixels + uniforms (zero allocations)
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &slot.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            source_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(source_width * 4),
                rows_per_image: Some(source_height),
            },
            wgpu::Extent3d {
                width: source_width,
                height: source_height,
                depth_or_array_layers: 1,
            },
        );
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("silq-composite-encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("silq-composite-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.output_view,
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &slot.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.output_height),
                },
            },
            wgpu::Extent3d {
                width: self.output_width,
                height: self.output_height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(Some(encoder.finish()));

        // Map staging buffer and un-pad 256-byte-aligned rows cleanly
        let slice = self.readback_buffer.slice(..);
        let (tx, rx) = crossbeam_channel::bounded(1);
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);

        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                return Err(CompositorError::ReadbackFailed(format!("{e:?}")));
            }
            Err(e) => {
                return Err(CompositorError::ReadbackFailed(e.to_string()));
            }
        }

        {
            let mapped = slice.get_mapped_range();
            unpad_readback_rows(
                &mapped,
                self.output_width,
                self.output_height,
                self.padded_bytes_per_row,
                out_rgba,
            );
        }
        self.readback_buffer.unmap();

        Ok(())
    }
}

fn create_output_resources(
    device: &wgpu::Device,
    output_width: u32,
    output_height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::Buffer, u32) {
    let output_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("silq-composite-output-tex"),
        size: wgpu::Extent3d {
            width: output_width,
            height: output_height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let padded_bytes_per_row = align_rgba_bytes_per_row(output_width);
    let readback_size = (padded_bytes_per_row as u64) * (output_height as u64);
    let readback_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("silq-composite-readback-buf"),
        size: readback_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    (
        output_texture,
        output_view,
        readback_buffer,
        padded_bytes_per_row,
    )
}
