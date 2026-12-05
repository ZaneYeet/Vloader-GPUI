use std::sync::{Arc, Mutex, OnceLock};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LiquidGlassUniforms {
    resolution: [f32; 2],
    pointer_uv: [f32; 2],
    corner_radius: f32,
    dispersion: f32,
    has_ambient: f32,
    opacity: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpatialGlassUniforms {
    resolution: [f32; 2],
    pointer_uv: [f32; 2],
    time: f32,
    energy: f32,
    collapse: f32,
    dispersion: f32,
    has_ambient: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PerspectiveUniforms {
    mvp: [[f32; 4]; 4],
    cylinder_theta: f32,
    progress_reveal: f32,
    grayscale_base: f32,
    has_tex: f32,
}

enum PipelineKind {
    Liquid,
    Spatial,
    Persp,
}

struct CachedTarget {
    w: u32,
    h: u32,
    aligned_row: u32,
    out_tex: wgpu::Texture,
    out_view: wgpu::TextureView,
    readback: wgpu::Buffer,
}

struct GpuBackend {
    device: wgpu::Device,
    queue: wgpu::Queue,
    liquid_pipeline: wgpu::RenderPipeline,
    spatial_pipeline: wgpu::RenderPipeline,
    persp_pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    fallback_tex: wgpu::TextureView,
    cached_target: Option<CachedTarget>,
}

pub struct WgpuGlassEngine {
    adapter_name: String,
    is_hardware: bool,
    backend: Option<GpuBackend>,
}

impl WgpuGlassEngine {
    pub fn global() -> &'static Arc<Mutex<WgpuGlassEngine>> {
        static ENGINE: OnceLock<Arc<Mutex<WgpuGlassEngine>>> = OnceLock::new();
        ENGINE.get_or_init(|| Arc::new(Mutex::new(Self::init_sync())))
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn is_hardware(&self) -> bool {
        self.is_hardware
    }

    fn init_sync() -> Self {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let Ok(rt) = rt else {
            return Self::software_fallback("CPU Software Fallback".into());
        };
        rt.block_on(Self::init_async())
    }

    async fn init_async() -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter_res = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await;

        let Ok(adapter) = adapter_res else {
            return Self::software_fallback("CPU Software Fallback".into());
        };

        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);
        let is_hardware = info.device_type != wgpu::DeviceType::Cpu;

        let Ok((device, queue)) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("vloader-glass-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
        else {
            return Self::software_fallback("CPU Software Fallback".into());
        };

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let make_pipeline = |label: &str, src: &str| {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        let liquid_pipeline =
            make_pipeline("liquid-glass", include_str!("shaders/liquid_glass.wgsl"));
        let spatial_pipeline =
            make_pipeline("spatial-glass", include_str!("shaders/spatial_glass.wgsl"));
        let persp_pipeline =
            make_pipeline("perspective-quad", include_str!("shaders/perspective_quad.wgsl"));

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let fallback_tex_obj = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fallback-1x1"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            fallback_tex_obj.as_image_copy(),
            &[18, 18, 18, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let fallback_tex = fallback_tex_obj.create_view(&Default::default());

        Self {
            adapter_name,
            is_hardware,
            backend: Some(GpuBackend {
                device,
                queue,
                liquid_pipeline,
                spatial_pipeline,
                persp_pipeline,
                bgl,
                sampler,
                fallback_tex,
                cached_target: None,
            }),
        }
    }

    fn software_fallback(name: String) -> Self {
        Self {
            adapter_name: name,
            is_hardware: false,
            backend: None,
        }
    }

    pub fn render_liquid_glass(
        &mut self,
        width: u32,
        height: u32,
        corner_radius: f32,
        dispersion: f32,
        pointer_uv: [f32; 2],
        opacity: f32,
        ambient_bgra: Option<(u32, u32, &[u8])>,
    ) -> Option<Arc<RenderImage>> {
        let w = width.clamp(8, 1024);
        let h = height.clamp(8, 1024);
        if self.backend.is_some() {
            let uniforms = LiquidGlassUniforms {
                resolution: [w as f32, h as f32],
                pointer_uv,
                corner_radius,
                dispersion,
                has_ambient: if ambient_bgra.is_some() { 1.0 } else { 0.0 },
                opacity,
            };
            if let Some(bgra) = self.run_pass(
                PipelineKind::Liquid,
                w,
                h,
                bytemuck::bytes_of(&uniforms),
                ambient_bgra,
            ) {
                return bgra_to_render_image(w, h, bgra);
            }
        }
        // CPU fallback
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let alpha = (opacity.clamp(0.0, 1.0) * 200.0) as u8;
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let rim = if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                    58
                } else {
                    18
                };
                bgra[idx] = rim;
                bgra[idx + 1] = rim;
                bgra[idx + 2] = rim;
                bgra[idx + 3] = alpha;
            }
        }
        bgra_to_render_image(w, h, bgra)
    }

    pub fn render_spatial_sculpture(
        &mut self,
        width: u32,
        height: u32,
        time: f32,
        pointer_uv: [f32; 2],
        energy: f32,
        collapse: f32,
        dispersion: f32,
        ambient_bgra: Option<(u32, u32, &[u8])>,
    ) -> Option<Arc<RenderImage>> {
        let w = width.clamp(16, 768);
        let h = height.clamp(16, 768);
        if self.backend.is_some() {
            let uniforms = SpatialGlassUniforms {
                resolution: [w as f32, h as f32],
                pointer_uv,
                time,
                energy,
                collapse,
                dispersion,
                has_ambient: if ambient_bgra.is_some() { 1.0 } else { 0.0 },
                _pad0: 0.0,
                _pad1: 0.0,
                _pad2: 0.0,
            };
            if let Some(bgra) = self.run_pass(
                PipelineKind::Spatial,
                w,
                h,
                bytemuck::bytes_of(&uniforms),
                ambient_bgra,
            ) {
                return bgra_to_render_image(w, h, bgra);
            }
        }
        // Minimal CPU fallback radial orb
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let r = (w.min(h) as f32 * 0.34) * (1.0 - collapse * 0.92);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= r.max(2.0) {
                    let f = (d / r.max(2.0)).powi(3);
                    let lum = (28.0 + f * 180.0) as u8;
                    let idx = ((y * w + x) * 4) as usize;
                    bgra[idx] = lum;
                    bgra[idx + 1] = lum;
                    bgra[idx + 2] = lum;
                    bgra[idx + 3] = 210;
                }
            }
        }
        bgra_to_render_image(w, h, bgra)
    }

    pub fn render_ambient_backdrop(
        &self,
        width: u32,
        height: u32,
        ambient_bgra: (u32, u32, &[u8]),
    ) -> Option<Arc<RenderImage>> {
        let w = width.clamp(32, 640);
        let h = height.clamp(32, 360);
        let (sw, sh, src) = ambient_bgra;
        if sw == 0 || sh == 0 || src.len() < (sw * sh * 4) as usize {
            return None;
        }

        // 1) Magnify 1.32x from center so edges never show hard borders
        let mut mag = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            let v = (y as f32 / (h - 1).max(1) as f32 - 0.5) / 1.32 + 0.5;
            let sy = ((v * (sh - 1) as f32).clamp(0.0, (sh - 1) as f32)) as u32;
            for x in 0..w {
                let u = (x as f32 / (w - 1).max(1) as f32 - 0.5) / 1.32 + 0.5;
                let sx = ((u * (sw - 1) as f32).clamp(0.0, (sw - 1) as f32)) as u32;
                let si = ((sy * sw + sx) * 4) as usize;
                let di = ((y * w + x) * 4) as usize;
                mag[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }

        // 2) True separable 2-pass Gaussian blur (radius 14) + smooth vertical fade to #000000
        let weights: [f32; 15] = [
            0.095, 0.092, 0.084, 0.073, 0.060, 0.047, 0.035, 0.025, 0.017, 0.011, 0.007, 0.004,
            0.002, 0.001, 0.0005,
        ];
        let mut horiz = vec![0.0f32; (w * h * 3) as usize];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut acc = [0.0f32; 3];
                let mut wsum = 0.0f32;
                for k in -14i32..=14 {
                    let sx = (x + k * 2).clamp(0, w as i32 - 1) as usize;
                    let wt = weights[k.unsigned_abs() as usize];
                    let si = (y as usize * w as usize + sx) * 4;
                    acc[0] += mag[si] as f32 * wt;
                    acc[1] += mag[si + 1] as f32 * wt;
                    acc[2] += mag[si + 2] as f32 * wt;
                    wsum += wt;
                }
                let di = (y as usize * w as usize + x as usize) * 3;
                horiz[di] = acc[0] / wsum;
                horiz[di + 1] = acc[1] / wsum;
                horiz[di + 2] = acc[2] / wsum;
            }
        }

        let mut out = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as i32 {
            let vy = y as f32 / (h - 1).max(1) as f32;
            // Smooth radial + vertical fade so there is zero hard cutoff
            let v_fade = (1.0 - (vy * 0.95).powf(1.8)).clamp(0.0, 1.0);
            for x in 0..w as i32 {
                let mut acc = [0.0f32; 3];
                let mut wsum = 0.0f32;
                for k in -14i32..=14 {
                    let sy = (y + k * 2).clamp(0, h as i32 - 1) as usize;
                    let wt = weights[k.unsigned_abs() as usize];
                    let si = (sy * w as usize + x as usize) * 3;
                    acc[0] += horiz[si] * wt;
                    acc[1] += horiz[si + 1] * wt;
                    acc[2] += horiz[si + 2] * wt;
                    wsum += wt;
                }
                let di = (y as usize * w as usize + x as usize) * 4;
                let alpha = (v_fade * 0.48 * 255.0).round().clamp(0.0, 255.0) as u8;
                out[di] = (acc[0] / wsum).clamp(0.0, 255.0) as u8;
                out[di + 1] = (acc[1] / wsum).clamp(0.0, 255.0) as u8;
                out[di + 2] = (acc[2] / wsum).clamp(0.0, 255.0) as u8;
                out[di + 3] = alpha;
            }
        }
        bgra_to_render_image(w, h, out)
    }

    pub fn render_perspective_card(
        &mut self,
        width: u32,
        height: u32,
        rot_x_deg: f32,
        rot_y_deg: f32,
        z_offset: f32,
        cylinder_theta: f32,
        progress_reveal: f32,
        grayscale_base: bool,
        tex_bgra: Option<(u32, u32, &[u8])>,
    ) -> Option<Arc<RenderImage>> {
        let w = width.clamp(16, 640);
        let h = height.clamp(16, 360);
        if self.backend.is_some() {
            let proj = Mat4::perspective_rh(45.0_f32.to_radians(), w as f32 / h as f32, 0.1, 20.0);
            let view = Mat4::from_translation(Vec3::new(0.0, 0.0, -2.4 + z_offset));
            let model = Mat4::from_rotation_y(rot_y_deg.to_radians())
                * Mat4::from_rotation_x(rot_x_deg.to_radians())
                * Mat4::from_scale(Vec3::new(w as f32 / h as f32, 1.0, 1.0));
            let mvp = proj * view * model;

            let uniforms = PerspectiveUniforms {
                mvp: mvp.to_cols_array_2d(),
                cylinder_theta,
                progress_reveal,
                grayscale_base: if grayscale_base { 1.0 } else { 0.0 },
                has_tex: if tex_bgra.is_some() { 1.0 } else { 0.0 },
            };
            if let Some(bgra) = self.run_pass(
                PipelineKind::Persp,
                w,
                h,
                bytemuck::bytes_of(&uniforms),
                tex_bgra,
            ) {
                return bgra_to_render_image(w, h, bgra);
            }
        }
        None
    }

    fn run_pass(
        &mut self,
        kind: PipelineKind,
        w: u32,
        h: u32,
        uniform_bytes: &[u8],
        input_bgra: Option<(u32, u32, &[u8])>,
    ) -> Option<Vec<u8>> {
        let b = self.backend.as_mut()?;
        let pipeline = match kind {
            PipelineKind::Liquid => &b.liquid_pipeline,
            PipelineKind::Spatial => &b.spatial_pipeline,
            PipelineKind::Persp => &b.persp_pipeline,
        };
        let ubuf = b.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("u"),
            contents: uniform_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let owned_view: Option<wgpu::TextureView> = input_bgra.map(|(tw, th, bytes)| {
            let tex = b.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("in-tex"),
                size: wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            b.queue.write_texture(
                tex.as_image_copy(),
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(tw * 4),
                    rows_per_image: Some(th),
                },
                wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
            );
            tex.create_view(&Default::default())
        });

        let tex_view = owned_view.as_ref().unwrap_or(&b.fallback_tex);
        let bg = b.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout: &b.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(tex_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&b.sampler),
                },
            ],
        });

        let aligned_row = ((w * 4 + 255) / 256) * 256;
        let need_realloc = b
            .cached_target
            .as_ref()
            .map(|c| c.w != w || c.h != h)
            .unwrap_or(true);
        if need_realloc {
            let out_tex = b.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("out-tex"),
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
            let out_view = out_tex.create_view(&Default::default());
            let readback = b.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size: (aligned_row * h) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            b.cached_target = Some(CachedTarget {
                w,
                h,
                aligned_row,
                out_tex,
                out_view,
                readback,
            });
        }
        let target = b.cached_target.as_ref()?;

        let mut enc = b
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass-rp"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.out_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_pipeline(pipeline);
            rp.set_bind_group(0, &bg, &[]);
            rp.draw(0..3, 0..1);
        }

        enc.copy_texture_to_buffer(
            target.out_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &target.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.aligned_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        b.queue.submit(Some(enc.finish()));

        let slice = target.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = b.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        if rx.recv().ok()?.is_err() {
            return None;
        }

        let data = slice.get_mapped_range().ok()?;
        let mut unpadded = vec![0u8; (w * h * 4) as usize];
        for row in 0..h as usize {
            let src_start = row * target.aligned_row as usize;
            let dst_start = row * (w as usize * 4);
            unpadded[dst_start..dst_start + (w as usize * 4)]
                .copy_from_slice(&data[src_start..src_start + (w as usize * 4)]);
        }
        drop(data);
        target.readback.unmap();
        Some(unpadded)
    }
}

pub fn bgra_to_render_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let img = RgbaImage::from_raw(width, height, bgra)?;
    let frame = Frame::new(img);
    Some(Arc::new(RenderImage::new([frame])))
}

pub fn rgba_to_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    out
}
