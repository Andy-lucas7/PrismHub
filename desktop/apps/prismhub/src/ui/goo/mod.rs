//! Carregamento de um jogo abrindo (`field.rs`), ligado à tela: o fluido é desenhado numa textura
//! própria antes do quadro e entra nele como uma imagem; o gato nítido vai por cima.

mod field;

use std::sync::{LazyLock, Mutex};

use nivra::compositor::{Compositor2D, QuadKind, TextureId};
use nivra::{Painter, Rect};

use crate::screens::tv::MARK;

/// Largura máxima do desenho: cobre a área inteira numa tela 4K.
const MAX_WIDTH: f32 = 1536.0;
/// Quadros sem carregamento até soltar a textura.
const IDLE_FRAMES: u32 = 120;

static FLUID: LazyLock<field::Fluid> = LazyLock::new(|| field::Fluid::new(&[&prism_cat::shape::BODY, &prism_cat::shape::EAR]));

struct Gpu {
    renderer: field::Renderer,
    view: wgpu::TextureView,
    /// Tamanho da textura: 1 px enquanto não há carregamento na tela.
    size: [u32; 2],
    idle: u32,
    id: TextureId,
    /// Cena pedida pelo quadro que está sendo montado.
    wanted: Option<([u32; 2], f32, field::Scene)>,
}

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);

pub fn init(c: &mut Compositor2D, device: &wgpu::Device) {
    let view = target(device, [1, 1]);
    let id = c.bind_view(device, None, &view);
    *GPU.lock().unwrap_or_else(|e| e.into_inner()) = Some(Gpu { renderer: field::Renderer::new(device), view, size: [1, 1], idle: 0, id, wanted: None });
}

fn target(device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("goo"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

impl Gpu {
    /// Troca a textura por uma de `size`. O id não muda.
    fn resize(&mut self, c: &mut Compositor2D, device: &wgpu::Device, size: [u32; 2]) {
        if self.size != size {
            self.view = target(device, size);
            self.size = size;
            c.bind_view(device, Some(self.id), &self.view);
        }
    }
}

/// Solta a textura e fica com o shader: o próximo carregamento a cria de novo.
pub fn rest(c: &mut Compositor2D, device: &wgpu::Device) {
    if let Some(gpu) = GPU.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        gpu.wanted = None;
        gpu.resize(c, device, [1, 1]);
    }
}

/// Solta a textura junto com a GPU: com o hub dormindo, nada dela fica na memória de vídeo.
pub fn release() {
    *GPU.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Desenha o que o quadro pediu. Chamar antes de apresentar.
pub fn flush(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) {
    let mut gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(gpu) = gpu.as_mut() else { return };
    if let Some((size, unit, scene)) = gpu.wanted.take() {
        gpu.idle = 0;
        gpu.renderer.render(device, queue, &gpu.view, size, unit, &scene);
    } else if gpu.size != [1, 1] {
        gpu.idle += 1;
        if gpu.idle > IDLE_FRAMES {
            gpu.resize(c, device, [1, 1]);
        }
    }
}

/// Desenha o carregamento centrado em `center` (nas unidades do pincel), com o gato de altura
/// `height`. `t` conta desde que o gato aparece.
pub fn draw(p: &mut Painter<'_>, z: u32, center: [f32; 2], height: f32, t: f32, opacity: f32, pull: [f32; 2]) {
    let k = p.k;
    let c = [center[0] * k, center[1] * k];
    let mut unit = height * k / 100.0;
    unit = unit.min(MAX_WIDTH / field::AREA[0]);
    let scene = FLUID.scene(t, [pull[0] * k / unit, pull[1] * k / unit]);
    let cat_scale = scene.cat_scale;
    if !scene.prims.is_empty() {
        let mut gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(gpu) = gpu.as_mut() {
            let size = [(field::AREA[0] * unit).round() as u32, (field::AREA[1] * unit).round() as u32].map(|v| v.max(1));
            gpu.resize(p.compositor, p.device, size);
            let (w, h) = (size[0] as f32 / k, size[1] as f32 / k);
            let q = p
                .shape(Rect::new(center[0] - w * 0.5, center[1] - h * 0.5, w, h))
                .kind(QuadKind::Texture)
                .uv([0.0, 0.0, 1.0, 1.0])
                .color([1.0, 1.0, 1.0, opacity]);
            p.push(z, gpu.id, q);
            gpu.wanted = Some((size, unit, scene));
        }
    }
    if cat_scale > 0.01 {
        if let Some(a) = MARK.get() {
            let pose = crate::ui::mark::pose(opacity * (cat_scale * 2.0).min(1.0));
            let place = prism_cat::CatPlacement::centered(c, unit * 100.0 * (0.1 + 0.9 * cat_scale));
            a.draw(p.canvas_at(z), z + 1, place, &pose);
        }
    }
}
