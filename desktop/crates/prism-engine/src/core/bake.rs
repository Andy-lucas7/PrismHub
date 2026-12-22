//! Desenhos feitos uma vez na GPU e guardados numa textura: sombra borrada da Espiral, fundo da
//! sobreposição e arte de console sem capa. Nada de laço de pixels na CPU.

use super::compositor::{Compositor2D, TextureId};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    d: [f32; 4],
}

pub(crate) struct Baker {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    copy: wgpu::RenderPipeline,
    gauss: wgpu::RenderPipeline,
    fade: wgpu::RenderPipeline,
    console: wgpu::RenderPipeline,
}

/// Um lote de passes: tudo num encoder só, enviado uma vez.
struct Run<'a> {
    baker: &'a Baker,
    device: &'a wgpu::Device,
    encoder: wgpu::CommandEncoder,
}

impl Run<'_> {
    fn pass(&mut self, pipeline: &wgpu::RenderPipeline, t0: &wgpu::TextureView, t1: &wgpu::TextureView, params: Params, size: (u32, u32)) -> wgpu::TextureView {
        use wgpu::util::DeviceExt;
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("prism_bake"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("prism_bake"),
            layout: &self.baker.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(t0) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(t1) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.baker.sampler) },
            ],
        });
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("prism_bake"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        {
            let mut pass = self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("prism_bake"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        view
    }

    fn copy(&mut self, src: &wgpu::TextureView, uv: [f32; 4], brightness: f32, size: (u32, u32)) -> wgpu::TextureView {
        let p = Params { a: uv, b: [brightness, 0.0, 0.0, 0.0], ..Params::default() };
        self.pass(&self.baker.copy, src, src, p, size)
    }

    fn blur(&mut self, src: &wgpu::TextureView, sigma: f32, size: (u32, u32)) -> wgpu::TextureView {
        let h = Params { a: [1.0 / size.0 as f32, 0.0, sigma, 0.0], ..Params::default() };
        let v = Params { a: [0.0, 1.0 / size.1 as f32, sigma, 0.0], ..Params::default() };
        let mid = self.pass(&self.baker.gauss, src, src, h, size);
        self.pass(&self.baker.gauss, &mid, &mid, v, size)
    }
}

impl Baker {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("prism_bake"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/bake.wgsl").into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("prism_bake"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                texture(1),
                texture(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("prism_bake"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let make = |fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("prism_bake"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        Self {
            copy: make("fs_copy"),
            gauss: make("fs_gauss"),
            fade: make("fs_fade"),
            console: make("fs_console"),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("prism_bake"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            layout,
        }
    }

    fn run<'a>(&'a self, device: &'a wgpu::Device) -> Run<'a> {
        Run { baker: self, device, encoder: device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("prism_bake") }) }
    }

    fn finish(run: Run<'_>, view: wgpu::TextureView, size: (u32, u32), compositor: &mut Compositor2D, queue: &wgpu::Queue) -> (TextureId, u32, u32) {
        let device = run.device;
        queue.submit(std::iter::once(run.encoder.finish()));
        (compositor.bind_owned_view(device, None, view), size.0, size.1)
    }

    /// Sombra borrada de uma capa da Espiral (`uv` = recorte 520×394 da arte).
    pub(crate) fn fade(&self, src: TextureId, uv: [f32; 4], compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(TextureId, u32, u32)> {
        // O dobro da resolução do Android (sigmas 11 e 26 a 160 px de largura).
        let (full, half) = ((320, 242), (160, 121));
        let mut run = self.run(device);
        let art = run.copy(compositor.texture_view(src)?, uv, 1.0, full);
        let mid = run.blur(&art, 22.0, full);
        let small = run.copy(&art, [0.0, 0.0, 1.0, 1.0], 1.0, half);
        let heavy = run.blur(&small, 26.0, half);
        let out = run.pass(&self.fade, &mid, &heavy, Params::default(), full);
        Some(Self::finish(run, out, full, compositor, queue))
    }

    /// Fundo da sobreposição: a captura reduzida a 1/4, desfocada e com brilho 0,5.
    pub(crate) fn backdrop(&self, src: TextureId, w: u32, h: u32, compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(TextureId, u32, u32)> {
        let size = ((w / 4).max(1), (h / 4).max(1));
        let mut run = self.run(device);
        let small = run.copy(compositor.texture_view(src)?, [0.0, 0.0, 1.0, 1.0], 0.5, size);
        let out = run.blur(&small, 8.0, size);
        Some(Self::finish(run, out, size, compositor, queue))
    }

    /// Arte de console sem capa em `size`, com as duas cores (0xRRGGBB) e o logo, se houver.
    pub(crate) fn console(&self, colors: (u32, u32), size: (u32, u32), logo: Option<(TextureId, u32, u32)>, compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(TextureId, u32, u32)> {
        let rgb = |h: u32| [((h >> 16) & 0xff) as f32 / 255.0, ((h >> 8) & 0xff) as f32 / 255.0, (h & 0xff) as f32 / 255.0, 1.0];
        let (w, h) = (size.0 as f32, size.1 as f32);
        let mut p = Params { a: rgb(colors.0), b: rgb(colors.1), c: [w, h, 0.0, 0.0], d: [0.0; 4] };
        if let Some((_, lw, lh)) = logo {
            let s = (w * 0.36 / lw.max(1) as f32).min(h * 0.09 / lh.max(1) as f32);
            let (tw, th) = (lw as f32 * s, lh as f32 * s);
            let pad = w.min(h) * 0.06;
            (p.c[2], p.c[3], p.d[0], p.d[1]) = (w - tw - pad, pad, tw, th);
        }
        let mut run = self.run(device);
        // Sem logo, qualquer textura serve: o shader ignora (d.x = 0).
        let blank = self.blank(device);
        let tex = logo.and_then(|l| compositor.texture_view(l.0)).unwrap_or(&blank);
        let out = run.pass(&self.console, tex, tex, p, size);
        Some(Self::finish(run, out, size, compositor, queue))
    }

    fn blank(&self, device: &wgpu::Device) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("prism_bake_blank"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    }
}
