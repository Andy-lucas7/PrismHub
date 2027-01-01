//! Carregamento de um jogo abrindo (`field.rs`), ligado à tela: o fluido é desenhado numa textura
//! própria antes do quadro e entra nele como uma imagem; o gato nítido vai por cima.

mod field;

use std::sync::{LazyLock, Mutex};

use nivra::compositor::{Compositor2D, QuadKind, TextureId};
use nivra::{Painter, Rect};

use crate::screens::tv::MARK;

/// Lado da textura: cobre a área inteira numa tela 4K.
const TEXTURE: [u32; 2] = [1536, 960];

static FLUID: LazyLock<field::Fluid> = LazyLock::new(|| field::Fluid::new(&[&prism_cat::shape::BODY, &prism_cat::shape::EAR]));

struct Gpu {
    renderer: field::Renderer,
    view: wgpu::TextureView,
    id: TextureId,
    /// Cena pedida pelo quadro que está sendo montado.
    wanted: Option<([u32; 2], f32, field::Scene)>,
}

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);

pub fn init(c: &mut Compositor2D, device: &wgpu::Device) {
    let view = target(device, TEXTURE);
    let id = c.bind_view(device, None, &view);
    *GPU.lock().unwrap_or_else(|e| e.into_inner()) = Some(Gpu { renderer: field::Renderer::new(device), view, id, wanted: None });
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

/// Dormindo com o device guardado, a textura cheia dá lugar a uma de 1 px (`awake` = volta a cheia).
/// O shader fica pronto e o id não muda.
pub fn resize(c: &mut Compositor2D, device: &wgpu::Device, awake: bool) {
    if let Some(gpu) = GPU.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        gpu.view = target(device, if awake { TEXTURE } else { [1, 1] });
        gpu.wanted = None;
        c.bind_view(device, Some(gpu.id), &gpu.view);
    }
}

/// Solta a textura junto com a GPU: com o hub dormindo, nada dela fica na memória de vídeo.
pub fn release() {
    *GPU.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Desenha o que o quadro pediu. Chamar antes de apresentar.
pub fn flush(device: &wgpu::Device, queue: &wgpu::Queue) {
    let mut gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(gpu) = gpu.as_mut() else { return };
    if let Some((size, unit, scene)) = gpu.wanted.take() {
        gpu.renderer.render(device, queue, &gpu.view, size, unit, &scene);
    }
}

/// Desenha o carregamento centrado em `center` (nas unidades do pincel), com o gato de altura
/// `height`. `t` conta desde que o gato aparece.
pub fn draw(p: &mut Painter<'_>, z: u32, center: [f32; 2], height: f32, t: f32, opacity: f32, pull: [f32; 2]) {
    let k = p.k;
    let c = [center[0] * k, center[1] * k];
    let mut unit = height * k / 100.0;
    unit = unit.min(TEXTURE[0] as f32 / field::AREA[0]);
    let scene = FLUID.scene(t, [pull[0] * k / unit, pull[1] * k / unit]);
    let cat_scale = scene.cat_scale;
    if !scene.prims.is_empty() {
        let mut gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(gpu) = gpu.as_mut() {
            let size = [(field::AREA[0] * unit).round() as u32, (field::AREA[1] * unit).round() as u32];
            let (w, h) = (size[0] as f32 / k, size[1] as f32 / k);
            let q = p
                .shape(Rect::new(center[0] - w * 0.5, center[1] - h * 0.5, w, h))
                .kind(QuadKind::Texture)
                .uv([0.0, 0.0, size[0] as f32 / TEXTURE[0] as f32, size[1] as f32 / TEXTURE[1] as f32])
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
