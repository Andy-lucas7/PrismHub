//! Fundo da Home PC na GPU: o nítido, a cópia desfocada que os widgets usam como vidro e as
//! miniaturas da Aparência. Parado, desenha uma vez e pronto; animado, um quadro a cada ~30 ms.
//! Fora da tela, as texturas são soltas.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use nivra::compositor::{Compositor2D, TextureId};
use nivra::Need;

pub const NAMES: [&str; 8] = ["Dobras", "Gotas", "Amanhecer", "Deserto", "Aurora", "Luzes", "Mar", "Grafite"];
/// Uma imagem do usuário no lugar de um fundo gerado.
pub const PHOTO: usize = 8;
/// O papel de parede que o Windows está usando.
pub const DESKTOP: usize = 9;
/// O raio que varre as dunas custa caro: este só existe parado.
pub const DUNES: usize = 3;
const LIGHTS: usize = 5;
const SEA: usize = 6;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Um texel por célula de 15 px do Mar, com folga para telas 32:9.
const SEA_SIZE: (u32, u32) = (272, 76);
const LOW: (u32, u32) = (240, 135);
const FROST: (u32, u32) = (960, 540);
const THUMB: (u32, u32) = (264, 164);
/// Passo entre as amostras do desfoque, em texels de `LOW`.
const BLUR: f32 = 0.92;
/// Bytes por bloco de uniforme (`U` do shader, arredondado ao alinhamento de deslocamento).
const SLOT: u64 = 512;
const SLOTS: u64 = 24;

/// Este fundo tem versão animada?
pub fn moves(wall: usize) -> bool {
    wall < NAMES.len() && wall != DUNES
}

/// Um fundo a desenhar: qual, em que instante e com que opacidade.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub wall: usize,
    pub t: f32,
    pub alpha: f32,
    pub photo: Option<std::path::PathBuf>,
}

/// O que as texturas prontas mostram.
#[derive(Clone, Copy)]
pub struct Ready {
    pub sharp: TextureId,
    pub frost: TextureId,
}

struct Target {
    view: wgpu::TextureView,
    id: TextureId,
    size: (u32, u32),
}

struct Gpu {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    paint: wgpu::RenderPipeline,
    plain: [wgpu::RenderPipeline; 2],
    scenes: Option<Scenes>,
}

struct Dunes {
    view: wgpu::TextureView,
    size: (u32, u32),
    drawn: bool,
}

struct Scenes {
    sharp: Target,
    frost: Target,
    sea: wgpu::TextureView,
    low: wgpu::TextureView,
    mid: wgpu::TextureView,
    /// As dunas prontas, para o raio não varrer tudo de novo a cada quadro de uma troca de fundo.
    dunes: Option<Dunes>,
    thumbs: Option<Target>,
    wanted: Option<Vec<(Layer, Option<(wgpu::TextureView, [f32; 2])>)>>,
    want_thumbs: bool,
    /// Já desenhado nas texturas.
    drawn: Vec<Layer>,
}

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
/// Muda a cada GPU solta: shaders de uma que já caiu são descartados.
static LIFE: AtomicU64 = AtomicU64::new(0);
/// A compilação já foi pedida para esta GPU.
static ASKED: AtomicBool = AtomicBool::new(false);

fn gpu() -> std::sync::MutexGuard<'static, Option<Gpu>> {
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

fn texture(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("pc-wall"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn target(device: &wgpu::Device, c: &mut Compositor2D, old: Option<TextureId>, size: (u32, u32)) -> Target {
    let view = texture(device, size);
    let id = c.bind_view(device, old, &view);
    Target { view, id, size }
}

/// Compila os shaders fora da thread de desenho. No DX12 eles levam mais de um segundo, e a primeira
/// ida para a Home PC parava esse tempo todo. Pedir de novo não custa nada; quem entra na página antes
/// da hora também pede (`frame`), e vê o fundo liso até ficarem prontos.
pub fn warm(device: &wgpu::Device) {
    if ASKED.swap(true, Ordering::SeqCst) {
        return;
    }
    let life = LIFE.load(Ordering::SeqCst);
    let device = device.clone();
    let made = std::thread::Builder::new().name("prismhub-walls".into()).spawn(move || {
        let t = std::time::Instant::now();
        let made = Gpu::new(&device);
        eprintln!("[prismhub] fundos da Home PC compilados em {} ms", t.elapsed().as_millis());
        let mut lock = gpu();
        if LIFE.load(Ordering::SeqCst) == life {
            *lock = Some(made);
            drop(lock);
            nivra::images::wake();
        }
        // Os últimos shaders da abertura.
        crate::system::trim_heaps();
    });
    if let Err(e) = made {
        eprintln!("[prismhub] sem os fundos da Home PC: {e}");
    }
}

impl Gpu {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("pc-wall"), source: wgpu::ShaderSource::Wgsl(include_str!("walls.wgsl").into()) });
        let stage = wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pc-wall"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: stage,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: stage,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: stage, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("pc-wall"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipe = |entry: &str, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        // A cor da foto e dos fundos sai opaca: só o segundo, na troca, entra por cima com alfa.
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        };
        Self {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pc-wall"),
                size: SLOT * SLOTS,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            paint: pipe("fs_main", Some(over)),
            plain: [pipe("fs_sea", None), pipe("fs_blur", None)],
            layout,
            scenes: None,
        }
    }

    fn bind(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pc-wall"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.uniforms, offset: 0, size: wgpu::BufferSize::new(SLOT) }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }
}

/// Resolução do fundo nítido: as Luzes, lisas, saem pela metade (a ampliação não se vê); os outros,
/// na da tela, até 1440p.
fn resolution(layers: &[Layer], (w, h): (u32, u32)) -> (u32, u32) {
    let fine = layers.iter().any(|l| l.wall != LIGHTS);
    let (cw, ch) = if fine { (3440.0, 1440.0) } else { (1720.0, 720.0) };
    let k = (cw / w.max(1) as f32).min(ch / h.max(1) as f32).min(if fine { 1.0 } else { 0.5 });
    (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1))
}

/// Pede os fundos deste quadro e devolve as texturas onde eles vão estar. `None` = ainda nada
/// para mostrar (a foto está decodificando ou os shaders ainda compilam).
pub fn frame(p: &mut nivra::Painter<'_>, layers: Vec<Layer>) -> Option<Ready> {
    let screen = p.viewport;
    let mut sized = Vec::with_capacity(layers.len());
    let mut waiting = false;
    for l in layers {
        let photo = match (&l.photo, l.wall) {
            (Some(path), PHOTO) => {
                let Some(img) = p.image_for(path, Need::Cover(screen.0 as f32, screen.1 as f32)) else {
                    waiting = true;
                    continue;
                };
                let Some(view) = p.compositor.texture_view(img.id).cloned() else { continue };
                let (iw, ih) = (img.w.max(1) as f32 / screen.0.max(1) as f32, img.h.max(1) as f32 / screen.1.max(1) as f32);
                let k = iw.min(ih);
                Some((view, [k / iw, k / ih]))
            }
            (None, PHOTO) => continue,
            _ => None,
        };
        sized.push((l, photo));
    }
    let mut lock = gpu();
    let Some(g) = lock.as_mut() else {
        warm(p.device);
        return None;
    };
    let shown = |s: &Scenes| Ready { sharp: s.sharp.id, frost: s.frost.id };
    if sized.is_empty() || waiting {
        return g.scenes.as_ref().filter(|s| !s.drawn.is_empty()).map(shown);
    }
    // O primeiro cobre tudo, mesmo entrando sozinho no meio de uma troca.
    sized[0].0.alpha = 1.0;
    let list: Vec<Layer> = sized.iter().map(|(l, _)| l.clone()).collect();
    let size = resolution(&list, screen);
    let s = g.scenes.get_or_insert_with(|| Scenes {
        sharp: target(p.device, p.compositor, None, size),
        frost: target(p.device, p.compositor, None, FROST),
        sea: texture(p.device, SEA_SIZE),
        low: texture(p.device, LOW),
        mid: texture(p.device, LOW),
        dunes: None,
        thumbs: None,
        wanted: None,
        want_thumbs: false,
        drawn: Vec::new(),
    });
    if s.sharp.size != size {
        s.sharp = target(p.device, p.compositor, Some(s.sharp.id), size);
        s.drawn.clear();
    }
    if !list.iter().any(|l| l.wall == DUNES) {
        s.dunes = None;
    } else if s.dunes.as_ref().is_none_or(|d| d.size != size) {
        s.dunes = Some(Dunes { view: texture(p.device, size), size, drawn: false });
    }
    if s.drawn != list {
        s.wanted = Some(sized);
    }
    Some(shown(s))
}

/// Folha com as miniaturas dos oito fundos: a textura e o recorte de cada uma.
pub fn thumbs(p: &mut nivra::Painter<'_>) -> Option<(TextureId, [[f32; 4]; 8])> {
    let mut lock = gpu();
    let s = lock.as_mut()?.scenes.as_mut()?;
    if s.thumbs.is_none() {
        s.thumbs = Some(target(p.device, p.compositor, None, (THUMB.0 * 4, THUMB.1 * 2)));
        s.want_thumbs = true;
    }
    let uv = std::array::from_fn(|i| {
        let (c, r) = ((i % 4) as f32 / 4.0, (i / 4) as f32 / 2.0);
        [c, r, c + 0.25, r + 0.5]
    });
    s.thumbs.as_ref().map(|t| (t.id, uv))
}

/// A página saiu da tela: devolve a memória de vídeo, guarda só os shaders prontos.
pub fn close(c: &mut Compositor2D) {
    if let Some(s) = gpu().as_mut().and_then(|g| g.scenes.take()) {
        for id in [Some(s.sharp.id), Some(s.frost.id), s.thumbs.map(|t| t.id)].into_iter().flatten() {
            c.release_texture(id);
        }
    }
}

/// Solta tudo junto com a GPU.
pub fn release() {
    let mut lock = gpu();
    LIFE.fetch_add(1, Ordering::SeqCst);
    ASKED.store(false, Ordering::SeqCst);
    *lock = None;
}

fn block(size: (u32, u32), l: &Layer, low: bool, alpha: f32, pair: [f32; 2]) -> [f32; 128] {
    let mut u = [0.0f32; 128];
    u[..8].copy_from_slice(&[size.0 as f32, size.1 as f32, l.t, l.wall as f32, f32::from(u8::from(low)), alpha, pair[0], pair[1]]);
    if l.wall == LIGHTS {
        for (i, a) in prism_cat::ambient_lights(l.t % prism_cat::AMBIENT_SECS).iter().enumerate() {
            u[8 + i * 4..12 + i * 4].copy_from_slice(&[a.pos[0], a.pos[1], a.sigma[0], a.sigma[1]]);
            u[44 + i * 4..48 + i * 4].copy_from_slice(&[a.color[0], a.color[1], a.color[2], a.strength]);
            u[80 + i * 4..84 + i * 4].copy_from_slice(&[a.angle.cos(), a.angle.sin(), 0.0, 0.0]);
        }
    }
    u
}

/// Cada fundo começa num instante bonito dele.
pub fn start(wall: usize) -> f32 {
    wall as f32 * 9.0
}

/// Desenha o que o quadro pediu. Chamar antes de apresentar.
pub fn flush(device: &wgpu::Device, queue: &wgpu::Queue) {
    let mut lock = gpu();
    let Some(g) = lock.as_mut() else { return };
    let Some(s) = g.scenes.as_mut() else { return };
    let (wanted, thumbs) = (s.wanted.take(), std::mem::take(&mut s.want_thumbs));
    if wanted.is_none() && !thumbs {
        return;
    }
    let mut blocks: Vec<f32> = Vec::with_capacity((SLOT * SLOTS / 4) as usize);
    let mut slot = |b: [f32; 128]| {
        blocks.extend_from_slice(&b);
        (blocks.len() as u32 / 128 - 1) * SLOT as u32
    };
    let Some(g) = lock.as_ref() else { return };
    let Some(s) = g.scenes.as_ref() else { return };
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pc-wall") });
    let mut pass = |view: &wgpu::TextureView, pipe: &wgpu::RenderPipeline, bind: &wgpu::BindGroup, at: u32, first: bool, port: Option<[f32; 4]>| {
        let load = if first { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load };
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("pc-wall"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rp.set_pipeline(pipe);
        rp.set_bind_group(0, bind, &[at]);
        if let Some([x, y, w, h]) = port {
            rp.set_viewport(x, y, w, h, 0.0, 1.0);
        }
        rp.draw(0..3, 0..1);
    };
    let sea = g.bind(device, &s.sea);
    if thumbs {
        if let Some(t) = &s.thumbs {
            for wall in 0..NAMES.len() {
                let l = Layer { wall, t: start(wall), alpha: 1.0, photo: None };
                if wall == SEA {
                    let at = slot(block(THUMB, &l, false, 1.0, [0.0; 2]));
                    pass(&s.sea, &g.plain[0], &g.bind(device, &s.low), at, true, None);
                }
                let (x, y) = (((wall % 4) as u32 * THUMB.0) as f32, ((wall / 4) as u32 * THUMB.1) as f32);
                let at = slot(block(THUMB, &l, false, 1.0, [x, y]));
                pass(&t.view, &g.paint, &sea, at, wall == 0, Some([x, y, THUMB.0 as f32, THUMB.1 as f32]));
            }
        }
    }
    if let Some(list) = &wanted {
        for (i, (l, photo)) in list.iter().enumerate() {
            if l.wall == SEA {
                let at = slot(block(s.sharp.size, l, false, 1.0, [0.0; 2]));
                pass(&s.sea, &g.plain[0], &g.bind(device, &s.low), at, true, None);
            }
            let dunes = s.dunes.as_ref().filter(|_| l.wall == DUNES);
            if let Some(d) = dunes.filter(|d| !d.drawn) {
                let at = slot(block(d.size, l, false, 1.0, [0.0; 2]));
                pass(&d.view, &g.paint, &sea, at, true, None);
            }
            // Daqui em diante elas são uma imagem que cobre a tela, como a foto.
            let as_photo = Layer { wall: PHOTO, ..l.clone() };
            let l = if dunes.is_some() { &as_photo } else { l };
            let own = photo.as_ref().map(|(view, _)| view).or(dunes.map(|d| &d.view)).map(|v| g.bind(device, v));
            let (bind, pair) = (own.as_ref().unwrap_or(&sea), photo.as_ref().map_or([1.0; 2], |p| p.1));
            let pair = if l.wall == PHOTO { pair } else { [0.0; 2] };
            let at = slot(block(s.sharp.size, l, false, l.alpha, pair));
            pass(&s.sharp.view, &g.paint, bind, at, i == 0, None);
            let at = slot(block(LOW, l, true, l.alpha, pair));
            pass(&s.low, &g.paint, bind, at, i == 0, None);
        }
        let l = &list[0].0;
        // ~62 px de desfoque a 1080p: o desenho do fundo vira só cor, como num vidro grosso.
        // Em duas voltas, para as amostras ficarem juntas e a borda não se repetir.
        let (across, down) = ([BLUR / LOW.0 as f32, 0.0], [0.0, BLUR / LOW.1 as f32]);
        let (low, mid) = (g.bind(device, &s.low), g.bind(device, &s.mid));
        let at = slot(block(LOW, l, false, 1.0, across));
        pass(&s.mid, &g.plain[1], &low, at, true, None);
        let down_at = slot(block(LOW, l, false, 1.0, down));
        pass(&s.low, &g.plain[1], &mid, down_at, true, None);
        pass(&s.mid, &g.plain[1], &low, at, true, None);
        let at = slot(block(FROST, l, true, 1.0, down));
        pass(&s.frost.view, &g.plain[1], &mid, at, true, None);
    }
    let bytes: Vec<u8> = blocks.iter().flat_map(|v| v.to_le_bytes()).collect();
    debug_assert!(bytes.len() as u64 <= SLOT * SLOTS);
    queue.write_buffer(&g.uniforms, 0, &bytes);
    queue.submit([enc.finish()]);
    if let (Some(list), Some(s)) = (wanted, lock.as_mut().and_then(|g| g.scenes.as_mut())) {
        s.drawn = list.into_iter().map(|(l, _)| l).collect();
        if let Some(d) = &mut s.dunes {
            d.drawn = true;
        }
    }
}
