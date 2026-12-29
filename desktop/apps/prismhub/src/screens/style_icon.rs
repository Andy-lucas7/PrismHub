//! Ícone de cada estilo de home: os mesmos do app Android (`HubLayoutMode.icon`, Material Rounded
//! e a Órbita do `PrismIcons`), no modo portátil, no modo tela e nas configurações. Fileira e
//! Galeria não existem no Android e usam ícones da mesma família.

use super::handheld::paint::Rect;
use super::handheld::prefs::LibraryStyle;
use nivra::compositor::{Compositor2D, TextureId};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use zeno::{Mask, Stroke, Style, Transform};

/// Lado da textura: 4 px por unidade da caixa de 24, então os mips caem exatos em 48 e 24 px.
const N: u32 = 96;

/// Caminhos do `material-icons-extended` 1.7.8 (a versão do app Android), na caixa de 24.
const VIEW_QUILT: &str = "M21 6v4.5c0 0.55 -0.45 1 -1 1h-9.67c-0.55 0 -1 -0.45 -1 -1V6c0 -0.55 0.45 -1 1 -1H20C20.55 5 21 5.45 21 6ZM14.67 18v-4.5c0 -0.55 -0.45 -1 -1 -1h-3.33c-0.55 0 -1 0.45 -1 1V18c0 0.55 0.45 1 1 1h3.33C14.22 19 14.67 18.55 14.67 18ZM15.67 13.5V18c0 0.55 0.45 1 1 1H20c0.55 0 1 -0.45 1 -1v-4.5c0 -0.55 -0.45 -1 -1 -1h-3.33C16.11 12.5 15.67 12.95 15.67 13.5ZM8.33 18V6c0 -0.55 -0.45 -1 -1 -1H4C3.45 5 3 5.45 3 6v12c0 0.55 0.45 1 1 1h3.33C7.89 19 8.33 18.55 8.33 18Z";
const VIEW_CAROUSEL: &str = "M3 7h2c0.55 0 1 0.45 1 1v8c0 0.55 -0.45 1 -1 1H3c-0.55 0 -1 -0.45 -1 -1V8C2 7.45 2.45 7 3 7ZM8 19h8c0.55 0 1 -0.45 1 -1V6c0 -0.55 -0.45 -1 -1 -1H8C7.45 5 7 5.45 7 6v12C7 18.55 7.45 19 8 19ZM19 7h2c0.55 0 1 0.45 1 1v8c0 0.55 -0.45 1 -1 1h-2c-0.55 0 -1 -0.45 -1 -1V8C18 7.45 18.45 7 19 7Z";
const GRID_VIEW: &str = "M5 11h4c1.1 0 2 -0.9 2 -2V5c0 -1.1 -0.9 -2 -2 -2H5C3.9 3 3 3.9 3 5v4C3 10.1 3.9 11 5 11ZM5 21h4c1.1 0 2 -0.9 2 -2v-4c0 -1.1 -0.9 -2 -2 -2H5c-1.1 0 -2 0.9 -2 2v4C3 20.1 3.9 21 5 21ZM13 5v4c0 1.1 0.9 2 2 2h4c1.1 0 2 -0.9 2 -2V5c0 -1.1 -0.9 -2 -2 -2h-4C13.9 3 13 3.9 13 5ZM15 21h4c1.1 0 2 -0.9 2 -2v-4c0 -1.1 -0.9 -2 -2 -2h-4c-1.1 0 -2 0.9 -2 2v4C13 20.1 13.9 21 15 21Z";
const VIEW_WEEK: &str = "M5.33 20H4c-1.1 0 -2 -0.9 -2 -2V6c0 -1.1 0.9 -2 2 -2h1.33c1.1 0 2 0.9 2 2v12C7.33 19.1 6.44 20 5.33 20ZM22 18V6c0 -1.1 -0.9 -2 -2 -2h-1.33c-1.1 0 -2 0.9 -2 2v12c0 1.1 0.9 2 2 2H20C21.11 20 22 19.1 22 18ZM14.67 18V6c0 -1.1 -0.9 -2 -2 -2h-1.33c-1.1 0 -2 0.9 -2 2v12c0 1.1 0.9 2 2 2h1.33C13.77 20 14.67 19.1 14.67 18Z";
const VIEW_DAY: &str = "M3 21h17c0.55 0 1 -0.45 1 -1v-1c0 -0.55 -0.45 -1 -1 -1H3c-0.55 0 -1 0.45 -1 1v1c0 0.55 0.45 1 1 1ZM20 8H3c-0.55 0 -1 0.45 -1 1v6c0 0.55 0.45 1 1 1h17c0.55 0 1 -0.45 1 -1V9c0 -0.55 -0.45 -1 -1 -1ZM2 4v1c0 0.55 0.45 1 1 1h17c0.55 0 1 -0.45 1 -1V4c0 -0.55 -0.45 -1 -1 -1H3c-0.55 0 -1 0.45 -1 1Z";
const VIEW_MODULE: &str = "M14.67 6v4.5c0 0.55 -0.45 1 -1 1h-3.33c-0.55 0 -1 -0.45 -1 -1V6c0 -0.55 0.45 -1 1 -1h3.33C14.22 5 14.67 5.45 14.67 6ZM16.67 11.5H20c0.55 0 1 -0.45 1 -1V6c0 -0.55 -0.45 -1 -1 -1h-3.33c-0.55 0 -1 0.45 -1 1v4.5C15.67 11.05 16.11 11.5 16.67 11.5ZM14.67 18v-4.5c0 -0.55 -0.45 -1 -1 -1h-3.33c-0.55 0 -1 0.45 -1 1V18c0 0.55 0.45 1 1 1h3.33C14.22 19 14.67 18.55 14.67 18ZM15.67 13.5V18c0 0.55 0.45 1 1 1H20c0.55 0 1 -0.45 1 -1v-4.5c0 -0.55 -0.45 -1 -1 -1h-3.33C16.11 12.5 15.67 12.95 15.67 13.5ZM7.33 12.5H4c-0.55 0 -1 0.45 -1 1V18c0 0.55 0.45 1 1 1h3.33c0.55 0 1 -0.45 1 -1v-4.5C8.33 12.95 7.89 12.5 7.33 12.5ZM8.33 10.5V6c0 -0.55 -0.45 -1 -1 -1H4C3.45 5 3 5.45 3 6v4.5c0 0.55 0.45 1 1 1h3.33C7.89 11.5 8.33 11.05 8.33 10.5Z";
/// A Órbita do `PrismIcons`: planeta, anel inclinado em -28 graus (traço 1,8) e a lua sobre ele.
const PLANET: &str = "M8.4 12A3.6 3.6 0 1 1 15.6 12A3.6 3.6 0 1 1 8.4 12Z";
const RING: &str = "M3.347 16.601A9.8 4.2 -28 1 0 20.653 7.399A9.8 4.2 -28 1 0 3.347 16.601Z";
const MOON: &str = "M18.553 7.399A2.1 2.1 0 1 1 22.753 7.399A2.1 2.1 0 1 1 18.553 7.399Z";

static ICONS: OnceLock<[TextureId; LibraryStyle::ALL.len()]> = OnceLock::new();

fn layers(style: LibraryStyle) -> &'static [(&'static str, Option<f32>)] {
    match style {
        LibraryStyle::Spotlight => &[(VIEW_QUILT, None)],
        LibraryStyle::Grid => &[(GRID_VIEW, None)],
        LibraryStyle::Carousel => &[(VIEW_CAROUSEL, None)],
        LibraryStyle::Shelf => &[(VIEW_WEEK, None)],
        LibraryStyle::Orbit => &[(PLANET, None), (RING, Some(1.8)), (MOON, None)],
        LibraryStyle::Row => &[(VIEW_DAY, None)],
        LibraryStyle::Gallery => &[(VIEW_MODULE, None)],
    }
}

/// Branco pré-multiplicado com a cobertura do desenho.
fn bake(style: LibraryStyle) -> Vec<u8> {
    let mut alpha = vec![0u8; (N * N) as usize];
    for &(path, stroke) in layers(style) {
        let fill = Style::default();
        let (mask, _) = Mask::new(path)
            .size(N, N)
            .style(stroke.map_or(fill, |w| Stroke::new(w).into()))
            .transform(Some(Transform::scale(N as f32 / 24.0, N as f32 / 24.0)))
            .render();
        for (a, m) in alpha.iter_mut().zip(mask) {
            *a = (*a).max(m);
        }
    }
    alpha.into_iter().flat_map(|a| [a; 4]).collect()
}

/// Sobe as texturas uma vez, junto das outras texturas fixas da interface.
pub fn init(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) {
    let ids: Vec<TextureId> = LibraryStyle::ALL
        .into_iter()
        .filter_map(|s| c.create_texture_rgba_mipped(device, queue, N, N, &bake(s)))
        .collect();
    if let Ok(ids) = ids.try_into() {
        let _ = ICONS.set(ids);
    }
}

/// Desenha o ícone do estilo dentro de `box_` (quadrada, centralizada).
pub fn draw(p: &mut nivra::Painter<'_>, z: u32, box_: Rect, style: LibraryStyle, color: [f32; 4]) {
    let Some(ids) = ICONS.get() else { return };
    let Some(i) = LibraryStyle::ALL.iter().position(|&s| s == style) else { return };
    let side = box_.w.min(box_.h);
    let r = Rect::new(box_.x + (box_.w - side) * 0.5, box_.y + (box_.h - side) * 0.5, side, side);
    p.texture(z, ids[i], r, [0.0, 0.0, 1.0, 1.0], 0.0, color);
}

static NAME: Mutex<Option<(LibraryStyle, Option<Instant>)>> = Mutex::new(None);
/// Espera da transição entre estilos, depois entra, fica e sai.
const WAIT: f32 = 0.65;
const IN: f32 = 0.3;
const HOLD: f32 = 1.5;
const OUT: f32 = 0.35;

/// Nome do estilo ao lado do botão por 1,5 s, depois da transição entre estilos: (opacidade,
/// espalhamento do borrão, 0 = nítido). Entra e sai com fade e borrão. `None` quando não há nada a mostrar.
pub fn name_phase(style: LibraryStyle) -> Option<(f32, f32)> {
    let mut g = NAME.lock().ok()?;
    match g.as_mut() {
        None => *g = Some((style, None)),
        Some((last, at)) => {
            if *last != style {
                *last = style;
                *at = Some(Instant::now());
            }
        }
    }
    let t = g.as_ref()?.1?.elapsed().as_secs_f32() - WAIT;
    if t < 0.0 || t >= IN + HOLD + OUT {
        return None;
    }
    let k = if t < IN { t / IN } else if t < IN + HOLD { 1.0 } else { 1.0 - (t - IN - HOLD) / OUT };
    let e = k.clamp(0.0, 1.0);
    let e = e * e * (3.0 - 2.0 * e);
    Some((e, 1.0 - e))
}

/// O nome do estilo está esperando ou animando? Pede quadros, para a animação não depender do mouse.
pub fn name_active() -> bool {
    NAME.lock().ok().and_then(|g| g.as_ref().and_then(|(_, at)| *at)).is_some_and(|at| at.elapsed() < Duration::from_secs_f32(WAIT + IN + HOLD + OUT + 0.1))
}
