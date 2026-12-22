//! Desenhos feitos uma vez na GPU e guardados numa textura: borrões, sombras de arte, imagens
//! procedurais. Nada de laço de pixels na CPU.
//!
//! A lib traz a cópia com recorte e o desfoque gaussiano; o app escreve os seus efeitos em WGSL
//! ([`BakeRun::effect`]) e os entrega ao [`ImageCache`](crate::images::ImageCache) como uma
//! [`Recipe`]: a imagem assada tem um caminho ([`baked_path`]) e é usada como qualquer arquivo.

use std::path::PathBuf;

use crate::compositor::{Compositor2D, TextureId};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Base comum dos shaders assados (parâmetros, vértices, cópia e gaussiana).
const BASE: &str = include_str!("shaders/bake.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub c: [f32; 4],
    pub d: [f32; 4],
}

/// Efeito escrito pelo app (fragment shader sobre a base `bake.wgsl`).
pub struct Effect(wgpu::RenderPipeline);

/// Prefixo dos "caminhos" que não são arquivo: a imagem é desenhada na GPU no primeiro pedido.
pub(crate) const BAKED: &str = "nivra-bake:";

/// Caminho da imagem assada pela receita `kind` com os parâmetros `args`.
pub fn baked_path(kind: &str, args: &str) -> PathBuf {
    PathBuf::from(format!("{BAKED}{kind}|{args}"))
}

/// Imagem que uma receita precisa antes de desenhar.
pub struct RecipeSource {
    pub path: PathBuf,
    /// Se a fonte não abrir: `true` = a imagem assada também falha; `false` = sai sem ela.
    pub required: bool,
}

/// Fonte pronta na GPU.
pub struct SourceImage {
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

/// Receita de uma família de imagens assadas. Registre com `ImageCache::register_recipe`.
pub trait Recipe {
    fn source(&self, args: &str) -> Option<RecipeSource>;
    /// Desenha e devolve a textura final com o tamanho. `None` = não dá para desenhar.
    fn draw(&mut self, run: &mut BakeRun<'_>, args: &str, source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))>;
}

/// Desfoque de uma captura de tela: reduz a `1/divisor`, borra e escurece.
#[derive(Clone, Copy, Debug)]
pub struct BackdropBlur {
    pub divisor: u32,
    /// Sigma da gaussiana, em px da imagem já reduzida.
    pub sigma: f32,
    pub brightness: f32,
}

pub(crate) struct Baker {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    copy: wgpu::RenderPipeline,
    gauss: wgpu::RenderPipeline,
}

/// Um lote de passes: tudo num encoder só, enviado uma vez.
pub struct BakeRun<'a> {
    baker: &'a Baker,
    device: &'a wgpu::Device,
    encoder: wgpu::CommandEncoder,
}

impl BakeRun<'_> {
    /// Compila um efeito do app: `wgsl` é colado depois da base `bake.wgsl`; `entry` é o fragment
    /// shader (`fn entry(v: V) -> @location(0) vec4<f32>`). Guarde o resultado na receita.
    pub fn effect(&self, wgsl: &str, entry: &str) -> Effect {
        let source = format!("{BASE}\n{wgsl}");
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nivra_bake_effect"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        Effect(pipeline(self.device, &self.baker.pipeline_layout, &module, entry))
    }

    /// Roda um efeito do app numa textura nova de `size`. `t0` e `t1` são as texturas do shader.
    pub fn apply(&mut self, effect: &Effect, t0: &wgpu::TextureView, t1: &wgpu::TextureView, params: Params, size: (u32, u32)) -> wgpu::TextureView {
        self.pass(&effect.0, t0, t1, params, size)
    }

    /// Textura 1×1 transparente, para o efeito que não usa `t0`/`t1`.
    pub fn blank(&self) -> wgpu::TextureView {
        self.device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("nivra_bake_blank"),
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

    fn pass(&mut self, pipeline: &wgpu::RenderPipeline, t0: &wgpu::TextureView, t1: &wgpu::TextureView, params: Params, size: (u32, u32)) -> wgpu::TextureView {
        use wgpu::util::DeviceExt;
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("nivra_bake"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nivra_bake"),
            layout: &self.baker.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(t0) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(t1) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.baker.sampler) },
            ],
        });
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("nivra_bake"),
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
                label: Some("nivra_bake"),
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

    /// Recorte `uv` de `src` numa textura de `size` (os mips fazem a redução), com brilho.
    pub fn copy(&mut self, src: &wgpu::TextureView, uv: [f32; 4], brightness: f32, size: (u32, u32)) -> wgpu::TextureView {
        let p = Params { a: uv, b: [brightness, 0.0, 0.0, 0.0], ..Params::default() };
        self.pass(&self.baker.copy, src, src, p, size)
    }

    /// Desfoque gaussiano separável; `sigma` em px de `size`.
    pub fn blur(&mut self, src: &wgpu::TextureView, sigma: f32, size: (u32, u32)) -> wgpu::TextureView {
        let h = Params { a: [1.0 / size.0 as f32, 0.0, sigma, 0.0], ..Params::default() };
        let v = Params { a: [0.0, 1.0 / size.1 as f32, sigma, 0.0], ..Params::default() };
        let mid = self.pass(&self.baker.gauss, src, src, h, size);
        self.pass(&self.baker.gauss, &mid, &mid, v, size)
    }
}

impl Baker {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nivra_bake"),
            source: wgpu::ShaderSource::Wgsl(BASE.into()),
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
            label: Some("nivra_bake"),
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
            label: Some("nivra_bake"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        Self {
            copy: pipeline(device, &pipeline_layout, &module, "fs_copy"),
            gauss: pipeline(device, &pipeline_layout, &module, "fs_gauss"),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("nivra_bake"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            layout,
            pipeline_layout,
        }
    }

    fn run<'a>(&'a self, device: &'a wgpu::Device) -> BakeRun<'a> {
        BakeRun { baker: self, device, encoder: device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("nivra_bake") }) }
    }

    fn finish(run: BakeRun<'_>, view: wgpu::TextureView, size: (u32, u32), compositor: &mut Compositor2D, queue: &wgpu::Queue) -> (TextureId, u32, u32) {
        let device = run.device;
        queue.submit(std::iter::once(run.encoder.finish()));
        (compositor.bind_owned_view(device, None, view), size.0, size.1)
    }

    /// Desenha a receita e guarda o resultado no compositor.
    pub(crate) fn bake(&self, recipe: &mut dyn Recipe, args: &str, source: Option<&SourceImage>, compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(TextureId, u32, u32)> {
        let mut run = self.run(device);
        let (view, size) = recipe.draw(&mut run, args, source)?;
        Some(Self::finish(run, view, size, compositor, queue))
    }

    /// Captura de tela reduzida, desfocada e escurecida.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn backdrop(&self, src: TextureId, w: u32, h: u32, look: BackdropBlur, compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(TextureId, u32, u32)> {
        let d = look.divisor.max(1);
        let size = ((w / d).max(1), (h / d).max(1));
        let mut run = self.run(device);
        let small = run.copy(compositor.texture_view(src)?, [0.0, 0.0, 1.0, 1.0], look.brightness, size);
        let out = run.blur(&small, look.sigma, size);
        Some(Self::finish(run, out, size, compositor, queue))
    }
}

fn pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, entry: &str) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("nivra_bake"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
