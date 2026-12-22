//! Os três estilos da biblioteca portátil, em coordenadas do canvas (1280×800) mapeadas para a
//! janela. Cada card é calculado a partir da posição contínua da mola (`pos`), então a troca de
//! foco anda suave entre os estados do canvas em vez de pular.

use prism_engine::compositor::GradientKind;
use prism_library::Game;

use super::paint::{alpha, basis, lerp, Font, GlassLook, Painter, Rect, DISPLAY, IDENTITY};
use super::{cover_art, wide_art, Handheld, Hit, LibraryStyle};

/// Mapeamento do canvas (1280×800) para a janela: escala uniforme e centro.
/// Escala escolhida nas configurações (bits de f32; 1,0 = normal).
pub static UI_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub u: f32,
    pub ox: f32,
    pub oy: f32,
    pub w: f32,
    pub h: f32,
}

impl Frame {
    pub fn new(p: &Painter<'_>) -> Self {
        let (w, h) = p.size();
        let u = (w / 1280.0).min(h / 800.0).max(0.1) * f32::from_bits(UI_SCALE.load(std::sync::atomic::Ordering::Relaxed));
        Self { u, ox: (w - 1280.0 * u) * 0.5, oy: (h - 800.0 * u) * 0.5, w, h }
    }
    pub fn x(&self, x: f32) -> f32 {
        self.ox + x * self.u
    }
    pub fn y(&self, y: f32) -> f32 {
        self.oy + y * self.u
    }
    pub fn s(&self, v: f32) -> f32 {
        v * self.u
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(self.x(x), self.y(y), self.s(w), self.s(h))
    }
}

pub(super) fn draw(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], scanning: bool, _scale: f32) {
    let f = Frame::new(p);

    // Fundo: arte do jogo em foco borrada, trocando com fade quando o foco muda.
    let art = hh.focused(games).and_then(Handheld::background_art);
    if art != hh.bg_cur {
        hh.bg_prev = hh.bg_cur.take();
        hh.bg_cur = art;
        hh.bg_t.snap(0.0);
        hh.bg_t.set_target(1.0);
    }
    let full = Rect::new(-f.s(60.0), -f.s(60.0), f.w + f.s(120.0), f.h + f.s(120.0));
    let t = hh.bg_t.value.clamp(0.0, 1.0);
    if let Some(prev) = hh.bg_prev.clone() {
        if t < 0.999 {
            p.set_backdrop(Some(&prev));
            p.glass(1, full, 0.0, GlassLook::backdrop(f.u).with_opacity(0.9 * (1.0 - t)));
        }
    }
    p.set_backdrop(hh.bg_cur.as_deref());
    p.glass(2, full, 0.0, GlassLook::backdrop(f.u).with_opacity(0.9 * t));
    // Vinheta radial do canvas: rgba(0,0,0,.45) no centro → .9 nas bordas.
    p.gradient(
        4,
        Rect::new(0.0, 0.0, f.w, f.h),
        0.0,
        GradientKind::Radial,
        [0.0, 0.0, 0.0, 0.12],
        [0.0, 0.0, 0.0, 0.55],
        [0.0, 0.0],
    );

    if hh.list.is_empty() {
        let msg = if scanning { "Procurando jogos…" } else { "Nenhum jogo nesta aba" };
        p.text_centered(60, "hh.empty", msg, Font::new(DISPLAY, f.s(26.0), 600), [f.w * 0.5, f.y(380.0)], [0.9, 0.9, 0.93, 1.0]);
        return;
    }

    // Quantos px de arrasto valem um jogo (o espaçamento de cada estilo).
    hh.drag_step = f.s(match hh.style() {
        LibraryStyle::Shelf => 84.0,
        LibraryStyle::Orbit => 260.0,
        _ => 230.0,
    });
    // Troca de estilo em andamento: as capas do estilo novo sobem para a GPU antes da troca.
    let want = hh.prefs.wanted(hh.auto_handheld());
    if want != hh.style() && want.is_handheld() {
        let mut all = true;
        for k in visible(hh, 3.5) {
            let g = &games[hh.list[k]];
            let path = match want {
                LibraryStyle::Orbit | LibraryStyle::Shelf => wide_art(g),
                _ => cover_art(g),
            };
            if let Some(path) = path {
                all &= p.image_entry(&path).is_some();
            }
        }
        hh.style_warm = all;
    }
    match hh.style() {
        LibraryStyle::Shelf => shelf(hh, p, games, &f),
        LibraryStyle::Orbit => orbit(hh, p, games, &f),
        LibraryStyle::Row => spotlight(hh, p, games, &f),
        LibraryStyle::Gallery => grid(hh, p, games, &f),
        _ => carousel(hh, p, games, &f),
    }
}

/// Faixa visível de índices em torno da posição (o resto nem é calculado).
fn visible(hh: &Handheld, radius: f32) -> std::ops::Range<usize> {
    let n = hh.list.len();
    let lo = (hh.pos.value - radius).floor().max(0.0) as usize;
    let hi = ((hh.pos.value + radius).ceil() as usize + 1).min(n);
    lo.min(n)..hi
}

/// Cards de trás escurecem em vez de ficarem transparentes: assim um não aparece através do
/// outro quando se sobrepõem. Só os últimos, já quase sumindo, perdem opacidade.
fn solid(op: f32) -> [f32; 4] {
    let a = (op * 3.0).min(1.0);
    [op, op, op, a]
}

/// Caixa de tela de um card com base `xf` (para clique; a perspectiva mexe pouco nisso).
fn card_box(center: [f32; 2], half: [f32; 2], xf: [f32; 4]) -> Rect {
    let (hx, hy) = (half[0] * xf[0].abs(), half[1] * xf[3].abs());
    Rect::new(center[0] - hx, center[1] - hy, hx * 2.0, hy * 2.0)
}

fn z_for(a: f32) -> u32 {
    150 - (a * 10.0).clamp(0.0, 49.0) as u32
}

/// Card sem arte: o nome sobre um gradiente.
fn placeholder(p: &mut Painter<'_>, z: u32, slot: &str, title: &str, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, u: f32) {
    use prism_engine::compositor::{QuadInstance, TextureId};
    let q = QuadInstance::new(center, half, xf, 1.0)
        .radius(radius)
        .color([0.16 * op, 0.17 * op, 0.23 * op, solid(op)[3]])
        .gradient(GradientKind::Linear, [0.07 * op, 0.07 * op, 0.10 * op, solid(op)[3]], [0.0, 1.0]);
    p.quad(z, TextureId::WHITE, q);
    // O nome no mesmo plano do card: posição local (antes da base) levada pela base `xf`.
    let font = Font::new(DISPLAY, 26.0 * u, 700);
    let max_w = (half[0] * 2.0 - 40.0 * u).max(40.0);
    let l = p.measure(slot, title, font, max_w);
    let local = [-half[0] + 20.0 * u + l.quad_width * 0.5, half[1] - 24.0 * u - l.height + l.quad_height * 0.5];
    let c = [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
    p.text_at_center_xf_wrapped(z, slot, title, font, max_w, c, xf, [op, op, op, op]);
}

/// A logo (ou o nome) vai por cima da imagem do card? Como no Android (`!hasLogo`, marcador gravado
/// ao baixar a capa): só quando a capa é limpa (`.clean`). Capa com logo impresso ou sem marca
/// (antiga: o Android a descarta e baixa de novo) não leva nada por cima.
pub(crate) fn logo_overlay(g: &Game) -> bool {
    // A escolha do usuário no editor ("Logo sobre a capa") vale mais que o automático.
    if let Some(v) = prism_library::art::logo_override(&g.id) {
        return v;
    }
    match g.art.cover.as_deref().filter(|c| super::is_image(c)) {
        Some(c) => prism_library::art::cover_is_clean(c),
        // Sem capa: fundo/arte procedural, e o nome entra por cima.
        None => g.art.hero.as_deref().is_some_and(super::is_image) || crate::ui::procedural::applies(g),
    }
}

/// Como no Android: escurecido embaixo e, sobre ele, a logo do jogo (ou o nome, sem logo).
#[allow(clippy::too_many_arguments)]
fn card_label(p: &mut Painter<'_>, z: u32, slot: &str, g: &Game, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, u: f32) {
    if !logo_overlay(g) {
        return;
    }
    p.gradient_xf(z, center, half, xf, radius, GradientKind::Linear, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.62 * op], [0.0, 1.0]);
    let logo = g.art.logo.as_deref().filter(|l| super::is_image(l));
    let at = |local: [f32; 2]| [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
    if let Some(l) = logo {
        let bh = half[1] * 0.22;
        let local = [0.0, half[1] - 18.0 * u - bh];
        p.image_contain_xf(z + 1, l, at(local), [half[0] * 0.78, bh], xf, [op, op, op, op]);
    } else {
        let font = Font::new(DISPLAY, 26.0 * u, 700);
        let max_w = (half[0] * 2.0 - 40.0 * u).max(40.0);
        let ll = p.measure(slot, &g.title, font, max_w);
        let local = [-half[0] + 20.0 * u + ll.quad_width * 0.5, half[1] - 24.0 * u - ll.height + ll.quad_height * 0.5];
        p.text_at_center_xf_wrapped(z + 1, slot, &g.title, font, max_w, at(local), xf, [op, op, op, op]);
    }
}

// ───────────────────────── Destaque ─────────────────────────

/// Fileira de capas planas: a em foco cresce e sobe, as outras ficam menores ao lado.
fn spotlight(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    for k in visible(hh, 6.5) {
        let g = &games[hh.list[k]];
        let d = k as f32 - hh.pos.value;
        let a = d.abs();
        let focus = (1.0 - a).clamp(0.0, 1.0);
        let w = lerp(150.0, 214.0, focus);
        let h = w * 1.5;
        let press = if a < 0.5 { hh.press.value } else { 1.0 };
        let cx = 150.0 + d * 176.0 + d.clamp(-1.0, 1.0) * 46.0;
        let cy = lerp(500.0, 440.0, focus) - (1.0 - focus) * 0.0;
        let op = (1.0 - (a - 5.0).max(0.0) * 0.5).clamp(0.0, 1.0);
        if op <= 0.01 || cx < -120.0 || cx > 1400.0 {
            continue;
        }
        let center = [f.x(cx), f.y(cy)];
        let half = [f.s(w * 0.5) * press, f.s(h * 0.5) * press];
        let xf = [1.0, 0.0, 0.0, 1.0];
        let z = z_for(a);
        let r = f.s(16.0);
        let dim = lerp(0.62, 1.0, focus) * op;
        p.shadow_xf(z, [center[0], center[1] + f.s(lerp(10.0, 30.0, focus))], half, xf, r, f.s(lerp(14.0, 40.0, focus)), [0.0, 0.0, 0.0, 0.55 * dim]);
        let drawn = cover_art(g).is_some_and(|path| p.image_cover_xf(z, &path, center, half, xf, r, [dim, dim, dim, op]));
        if !drawn {
            placeholder(p, z, &format!("hh.c.{k}"), &g.title, center, half, xf, r, dim, f.u * 0.7);
        } else {
            card_label(p, z, &format!("hh.l.{k}"), g, center, half, xf, r, dim, f.u * 0.7);
        }
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r + f.s(6.0), f.s(3.0), f.s(6.0), [1.0, 1.0, 1.0, focus]);
        }
        p.hit(z, card_box(center, half, xf), Hit::Card(k));
    }
}

// ───────────────────────── Grade ─────────────────────────

pub(super) const GRID_COLS: usize = 6;
/// Linhas inteiras que cabem na Galeria.
pub(super) const GRID_ROWS_VISIBLE: usize = 2;

/// Grade de capas; rola por linha, com o foco sempre à vista.
fn grid(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let (cw, ch, gap) = (160.0, 240.0, 22.0);
    let row_h = ch + gap;
    // Teclado/controle (o jogo em foco mudou por outro caminho) soltam a grade; roda e hover a prendem.
    if hh.index != hh.grid_seen {
        hh.grid_seen = hh.index;
        hh.grid_pin = false;
        hh.grid_rehover = false;
    }
    let max_top = (hh.list.len().saturating_sub(1) / GRID_COLS).saturating_sub(GRID_ROWS_VISIBLE - 1) as f32;
    if hh.grid_pin {
        hh.grid_top = hh.grid_top.clamp(0.0, max_top);
    } else {
        hh.grid_top = (hh.index / GRID_COLS) as f32;
    }
    let target = hh.grid_top;
    // Mola simples: o deslocamento persegue a linha do foco.
    let k = 1.0 - (-hh.dt * 14.0).exp();
    hh.grid_row += (target - hh.grid_row) * k;
    let x0 = (1280.0 - (GRID_COLS as f32 * cw + (GRID_COLS as f32 - 1.0) * gap)) * 0.5;
    let n = hh.list.len();
    let first = ((hh.grid_row - 1.2).floor().max(0.0) as usize) * GRID_COLS;
    let last = (((hh.grid_row + 3.2).ceil() as usize) * GRID_COLS).min(n);
    let mut pick = None;
    hh.grid_f.go(hh.index);
    let fades = hh.grid_f.parts();
    for i in first..last {
        let g = &games[hh.list[i]];
        let (r, c) = ((i / GRID_COLS) as f32, (i % GRID_COLS) as f32);
        let focus = fades.iter().filter(|(k, _)| *k == i).map(|(_, a)| *a).fold(0.0_f32, f32::max);
        let cx = x0 + c * (cw + gap) + cw * 0.5;
        let cy = 96.0 + ch * 0.5 + (r - hh.grid_row) * row_h + 18.0;
        if cy < -ch || cy > 900.0 {
            continue;
        }
        let edge = ((cy - 60.0) / 60.0).clamp(0.0, 1.0).min(((690.0 - cy) / 100.0).clamp(0.0, 1.0));
        let press = if i == hh.index { hh.press.value } else { 1.0 };
        let sc = (1.0 + 0.06 * focus) * press;
        let center = [f.x(cx), f.y(cy)];
        let half = [f.s(cw * 0.5) * sc, f.s(ch * 0.5) * sc];
        let xf = [1.0, 0.0, 0.0, 1.0];
        let z = if focus > 0.0 { 150 } else { 120 };
        let rr = f.s(14.0);
        let dim = lerp(0.78, 1.0, focus) * edge;
        p.shadow_xf(z, [center[0], center[1] + f.s(12.0)], half, xf, rr, f.s(20.0), [0.0, 0.0, 0.0, 0.45 * dim]);
        let drawn = cover_art(g).is_some_and(|path| p.image_cover_xf(z, &path, center, half, xf, rr, [dim, dim, dim, edge]));
        if !drawn {
            placeholder(p, z, &format!("hh.c.{i}"), &g.title, center, half, xf, rr, dim, f.u * 0.55);
        } else {
            card_label(p, z, &format!("hh.l.{i}"), g, center, half, xf, rr, dim, f.u * 0.55);
        }
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, rr + f.s(5.0), f.s(3.0), f.s(5.0), [1.0, 1.0, 1.0, focus * edge]);
        }
        p.hit(z, card_box(center, half, xf), Hit::Card(i));
        if hh.grid_rehover && edge > 0.5 {
            if let Some([mx, my]) = hh.hover {
                let b = card_box(center, half, xf);
                if mx >= b.x && mx <= b.right() && my >= b.y && my <= b.bottom() && i != hh.index {
                    pick = Some(i);
                }
            }
        }
    }
    if let Some(i) = pick {
        hh.index = i;
        hh.grid_seen = i;
        hh.grid_pin = true;
    }
    if hh.grid_rehover && (hh.grid_row - target).abs() < 0.01 {
        hh.grid_rehover = false;
    }
}

// ───────────────────────── Carrossel ─────────────────────────

fn carousel(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let (cw, ch) = (380.0, 540.0);
    for k in visible(hh, 4.5) {
        let g = &games[hh.list[k]];
        let d = k as f32 - hh.pos.value;
        let a = d.abs();
        let sg = if d < 0.0 { -1.0 } else { 1.0 };
        let step = if a <= 1.0 { 230.0 * a } else { 230.0 + (a - 1.0) * 120.0 };
        let rot = -sg * 32f32.to_radians() * a.min(1.0);
        let sc = if a <= 1.0 { 1.0 - 0.26 * a } else { (0.74 - (a - 1.0) * 0.1).max(0.5) };
        let op = if a <= 3.0 { (1.0 - 0.2 * a).max(0.35) } else { (0.35 * (4.0 - a)).max(0.0) };
        if op <= 0.01 {
            continue;
        }
        let press = if a < 0.5 { hh.press.value } else { 1.0 };
        let center = [f.x(640.0 + sg * step), f.y(84.0 + 30.0 + 270.0)];
        let half = [f.s(cw * 0.5), f.s(ch * 0.5)];
        // rotateY de verdade: cosseno na base e perspectiva no shader (câmera a 1200 px do canvas).
        let xf = basis(sc * rot.cos() * press, sc * press, 0.0);
        p.begin_card(center, xf, sc * press, rot, f.s(1200.0));
        let z = z_for(a);
        let focus = (1.0 - a * 2.0).clamp(0.0, 1.0);
        let r = f.s(24.0);
        p.shadow_xf(z, [center[0], center[1] + f.s(lerp(20.0, 40.0, focus))], half, xf, r, f.s(lerp(20.0, 45.0, focus)), [0.0, 0.0, 0.0, lerp(0.5, 0.6, focus) * op]);
        let drawn = cover_art(g).is_some_and(|path| p.image_cover_xf(z, &path, center, half, xf, r, solid(op)));
        if !drawn {
            placeholder(p, z, &format!("hh.c.{k}"), &g.title, center, half, xf, r, op, f.u);
        } else {
            card_label(p, z, &format!("hh.l.{k}"), g, center, half, xf, r, op, f.u);
        }
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r * sc + f.s(6.5), f.s(3.0), f.s(5.0 + 1.5), [1.0, 1.0, 1.0, focus]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, xf), Hit::Card(k));
    }
}

// ───────────────────────── Estante ─────────────────────────

/// Alturas das lombadas (o canvas repete este padrão a cada 10 jogos).
const SPINE_H: [f32; 10] = [0.86, 0.82, 0.9, 0.84, 0.88, 0.81, 0.89, 0.83, 0.87, 0.85];

fn shelf(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let pos = hh.pos.value;
    let weight = |k: usize| (1.0 - (k as f32 - pos).abs()).max(0.0);
    let width = |k: usize| 64.0 + 353.0 * weight(k);
    let row_x = 640.0 - 208.0 - 82.0 * pos;
    let floor = 84.0 + 586.0;
    // Prateleira.

    // Só a faixa que cabe na janela: as lombadas têm 74 px, então ±(meia tela / 74) + margem.
    let reach = (f.w / f.u * 0.5) / 82.0 + 3.0;
    let range = visible(hh, reach);
    let mut x = 0.0;
    for k in 0..range.start {
        x += width(k) + 18.0;
    }
    for k in range {
        let g = &games[hh.list[k]];
        let w = weight(k);
        let bw = width(k);
        let bh = lerp(560.0 * SPINE_H[k % 10], 560.0, w);
        let left = row_x + x;
        x += bw + 18.0;
        let rect = f.rect(left, floor - bh, bw, bh);
        if rect.right() < -f.s(50.0) || rect.x > f.w + f.s(50.0) {
            continue;
        }
        let z = 60;
        p.hit(z, rect, Hit::Card(k));
        // Lombada: a arte larga deitada, brilho à esquerda e sombra à direita, nome na vertical.
        let spine_op = 1.0 - w;
        if spine_op > 0.01 {
            let c = rect.center();
            p.rect(z, rect, f.s(6.0), [0.05, 0.05, 0.06, spine_op]);
            if let Some(path) = wide_art(g) {
                p.image_cover_xf(z, &path, c, [rect.h * 0.5, rect.w * 0.5], basis(1.0, 1.0, -std::f32::consts::FRAC_PI_2), f.s(6.0), [1.0, 1.0, 1.0, spine_op]);
            }
            p.gradient(z, rect, f.s(6.0), GradientKind::Linear, [1.0, 1.0, 1.0, 0.18 * spine_op], [0.0, 0.0, 0.0, 0.45 * spine_op], [1.0, 0.0]);
            let max_len = rect.h - f.s(32.0);
            if let Some(l) = g.art.logo.as_deref().filter(|l| super::is_image(l)) {
                // Logo deitada à esquerda, como o nome (lê de baixo para cima).
                let cy = rect.bottom() - f.s(16.0) - max_len * 0.5;
                p.image_contain_xf(z, l, [c[0], cy], [max_len * 0.5, (rect.w - f.s(14.0)).max(8.0) * 0.5], basis(1.0, 1.0, -std::f32::consts::FRAC_PI_2), [1.0, 1.0, 1.0, spine_op]);
            } else {
                let font = Font::new(DISPLAY, f.s(15.0), 800).caps(0.06);
                let slot = format!("hh.s.{k}");
                let l = p.measure(&slot, &g.title, font, 0.0);
                if l.width > 0.0 {
                    let k_fit = (max_len / l.width).min(1.0);
                    let cy = rect.bottom() - f.s(16.0) - l.width * k_fit * 0.5;
                    p.text_at_center_xf(z, &slot, &g.title, font, [c[0], cy], basis(k_fit, k_fit, -std::f32::consts::FRAC_PI_2), [1.0, 1.0, 1.0, spine_op]);
                }
            }
        }
        // Jogo em foco: uma caixa de jogo em 3D, virada de leve (frente para a direita e para cima,
        // o fundo puxado para a esquerda e para baixo): a frente lisa e, ao lado, a lombada.
        if w > 0.01 {
            let rect = rect.scaled(hh.press.value);
            // Sai da estante: na passagem para o foco a caixa se aproxima (cresce um pouco, sobe e
            // projeta mais sombra) e assenta no tamanho de sempre ao chegar.
            let swing = (std::f32::consts::PI * w.clamp(0.0, 1.0)).sin();
            let grow = 1.0 + 0.07 * swing;
            let rect = Rect::new(
                rect.center()[0] - rect.w * grow * 0.5,
                rect.bottom() - rect.h * grow - f.s(12.0) * swing,
                rect.w * grow,
                rect.h * grow,
            );
            // Projeção oblíqua: a frente (lisa, retangular) sobe e vai para a direita; o fundo fica
            // à esquerda e embaixo. A lombada é o paralelogramo que liga os dois.
            let depth = f.s(64.0);
            let dx = (f.s(58.0) * w).min(rect.w * 0.5);
            let dy = f.s(22.0) * w;
            let fh = rect.h - dy;
            // A frente tem o formato da capa de grade (2:3), e a lombada acompanha a altura dela.
            let fw = (fh * (2.0 / 3.0)).min(rect.w - dx);
            p.shadow(z, Rect::new(rect.x, rect.y + f.s(30.0) * swing, rect.w, rect.h), f.s(8.0), f.s(35.0 + 25.0 * swing), f.s(30.0 + 20.0 * swing), [0.0, 0.0, 0.0, (0.55 + 0.15 * swing) * w]);

            // Cor base do jogo (da capa): o corpo da caixa entre a lombada e a capa.
            let base = super::cover_art(g).and_then(|c| prism_library::art::base_color(&c)).unwrap_or([0.12, 0.12, 0.16]);
            let shade = |k: f32| alpha([base[0] * k, base[1] * k, base[2] * k, 1.0], w);
            let f_left = rect.right() - fw;
            // Fundo (face de trás), por baixo de tudo.
            p.rect(z, Rect::new(f_left - dx, rect.y + dy, fw, fh), f.s(6.0), shade(0.8));
            // Face de baixo: liga a base da frente à base do fundo.
            p.rect_xf(z, [f_left + fw * 0.5 - dx * 0.5, rect.y + fh + dy * 0.5], [fw * 0.5, dy * 0.5], [1.0, 0.0, -dx / dy.max(0.01), 1.0], 0.0, shade(0.9));
            let (sa, sb) = (dx / depth, -dy / depth);
            let s_center = [rect.right() - fw - dx * 0.5, rect.y + fh * 0.5 + dy * 0.5];
            let s_half = [depth * 0.5, fh * 0.5];
            let s_xf = [sa, sb, 0.0, 1.0];
            let rr = f.s(8.0);
            p.rect_xf(z, s_center, s_half, s_xf, rr, shade(0.7));
            let rot_xf = [0.0, -1.0, sa, sb];
            if let Some(path) = wide_art(g) {
                p.image_cover_xf(z, &path, s_center, [fh * 0.5, depth * 0.5], rot_xf, rr, [1.0, 1.0, 1.0, w]);
            }
            p.gradient_xf(z, s_center, s_half, s_xf, rr, GradientKind::Linear, [0.0, 0.0, 0.0, 0.55 * w], [0.0, 0.0, 0.0, 0.15 * w], [1.0, 0.0]);
            // Ícone do console no alto (nada para jogo do Windows, loja ou o que for).
            let mut top = fh * 0.5;
            if g.platform.key() != "pc" {
                if let Some(ic) = crate::ui::consoles::logo(g.platform.key()) {
                    let ih = f.s(22.0);
                    let at = [s_center[0], s_center[1] - fh * 0.5 + f.s(16.0) + ih * 0.5];
                    p.image_contain_xf(z + 1, &ic, at, [depth * 0.4, ih * 0.5], s_xf, [1.0, 1.0, 1.0, w]);
                    top = fh * 0.5 - f.s(16.0) - ih - f.s(8.0);
                }
            }
            // Nome ou logo deitado, lendo de baixo para cima, no espaço que sobra.
            let bottom = fh * 0.5 - f.s(16.0);
            let max_len = (top + bottom).max(10.0) - f.s(16.0);
            let mid = (top - bottom) * 0.5;
            let l_center = [s_center[0], s_center[1] + mid];
            if let Some(l) = g.art.logo.as_deref().filter(|l| super::is_image(l)) {
                p.image_contain_xf(z + 1, l, l_center, [max_len * 0.5, (depth - f.s(14.0)).max(8.0) * 0.5], rot_xf, [1.0, 1.0, 1.0, w]);
            } else {
                let font = Font::new(DISPLAY, f.s(22.0), 800).caps(0.04);
                let slot = format!("hh.s.{k}");
                let l = p.measure(&slot, &g.title, font, 0.0);
                if l.width > 0.0 {
                    let kf = (max_len / l.width).min(1.0);
                    p.text_at_center_xf(z + 1, &slot, &g.title, font, l_center, [rot_xf[0] * kf, rot_xf[1] * kf, rot_xf[2] * kf, rot_xf[3] * kf], [1.0, 1.0, 1.0, w]);
                }
            }

            // Frente: lisa e quadrada, bordas de leve arredondadas.
            let f_center = [rect.right() - fw * 0.5, rect.y + fh * 0.5];
            let f_half = [fw * 0.5, fh * 0.5];
            let f_xf = IDENTITY;
            let fr = f.s(5.0);
            // A capa gira para a frente: começa de lado (borda direita mais longe) e abre até ficar reta.
            p.begin_card(f_center, f_xf, 1.0, 0.85 * (1.0 - w).clamp(0.0, 1.0), f.s(1100.0));
            p.rect_xf(z, f_center, f_half, f_xf, fr, alpha([0.09, 0.09, 0.11, 1.0], w));
            let drawn = super::cover_art(g).is_some_and(|path| p.image_cover_xf(z, &path, f_center, f_half, f_xf, fr, [1.0, 1.0, 1.0, w]));
            if !drawn {
                placeholder(p, z, &format!("hh.c.{k}"), &g.title, f_center, f_half, f_xf, fr, w, f.u);
            } else {
                card_label(p, z, &format!("hh.l.{k}"), g, f_center, f_half, f_xf, fr, w, f.u * 0.8);
            }
            // Fio claro no topo e à direita da frente (no lugar do anel, que escondia a lombada).
            p.stroke_xf(z + 1, f_center, f_half, f_xf, fr, f.s(1.5), 0.0, [1.0, 1.0, 1.0, 0.5 * w]);
            p.end_card();
        }
    }
}

// ───────────────────────── Órbita ─────────────────────────

fn orbit(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    // Halo de luz atrás do card em foco.
    p.gradient(30, f.rect(290.0, 80.0 + 150.0, 700.0, 420.0), f.s(210.0), GradientKind::Radial, [1.0, 1.0, 1.0, 0.14], [1.0, 1.0, 1.0, 0.0], [0.0, 0.0]);
    let (cw, ch) = (520.0, 394.0);
    // Espiral como no Android (OrbitViewport): o raio fecha e a fila sobe conforme as capas dão a
    // volta; o lado direito vem de cima e o esquerdo desce, as de trás ficam menores e mais claras.
    let rise = ch * 0.2;
    for k in visible(hh, 5.0) {
        let g = &games[hh.list[k]];
        let d = k as f32 - hh.pos.value;
        let a = d.abs();
        let th = d * 0.62;
        let depth = th.cos();
        let near = (depth + 1.0) * 0.5;
        let radius = 430.0 * (1.0 - (a * 0.06).min(0.5));
        let cx = 640.0 + radius * th.sin();
        let cy = 80.0 + 180.0 + ch * 0.5 + rise * 0.6 - d * rise * 0.45 - (1.0 - depth) * rise * 0.9;
        let rot = -th * 0.55;
        let sc = (0.42 + 0.58 * near) * (1.0 - a * 0.025);
        let op = (0.25 + 0.75 * near).clamp(0.0, 1.0);
        let press = if a < 0.5 { hh.press.value } else { 1.0 };
        let center = [f.x(cx), f.y(cy)];
        let half = [f.s(cw * 0.5), f.s(ch * 0.5)];
        let xf = basis(sc * rot.cos().abs() * press, sc * press, 0.0);
        p.begin_card(center, xf, sc * press, rot, f.s(1400.0));
        let z = z_for(a);
        let focus = (1.0 - a * 2.0).clamp(0.0, 1.0);
        let r = f.s(22.0);
        if focus > 0.01 {
            p.shadow_xf(z, [center[0], center[1] + f.s(40.0)], half, xf, r, f.s(45.0), [0.0, 0.0, 0.0, 0.6 * focus]);
        }
        let drawn = wide_art(g).is_some_and(|path| p.image_cover_xf(z, &path, center, half, xf, r, solid(op)));
        if !drawn {
            placeholder(p, z, &format!("hh.c.{k}"), &g.title, center, half, xf, r, op, f.u);
        }
        // Escurecido no canto de baixo à esquerda e borda clara de 1,75 px.
        p.gradient_xf(z, center, half, xf, r, GradientKind::Linear, [0.0, 0.0, 0.0, 0.55 * op], [0.0, 0.0, 0.0, 0.0], [0.34, -0.94]);
        // Como no Android: sombra suave embaixo (mais forte à esquerda) e a logo do jogo no canto, ou o nome.
        if let Some(fade) = wide_art(g).and_then(|a| orbit_fade(&a)).filter(|f| !f.as_os_str().is_empty()) {
            p.image_cover_xf(z, &fade, center, half, xf, r, [op, op, op, op]);
        }
        p.gradient_xf(z, center, half, xf, r, GradientKind::Linear, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.3 * op], [0.0, 1.0]);
        let logo = g.art.logo.as_deref().filter(|l| super::is_image(l));
        if !logo.is_some_and(|l| p.image_contain_lb_xf(z + 1, l, center, half, xf, [cw * 0.52, ch * 0.18], [f.s(20.0), f.s(18.0)], [op, op, op, op])) {
            let font = Font::new(DISPLAY, 24.0 * f.u, 700);
            let max_w = cw * 0.8;
            let slot = format!("hh.o.{k}");
            let ll = p.measure(&slot, &g.title, font, max_w);
            let local = [-half[0] + f.s(20.0) + ll.quad_width * 0.5, half[1] - f.s(18.0) - ll.height + ll.quad_height * 0.5];
            let c = [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
            p.text_at_center_xf_wrapped(z + 1, &slot, &g.title, font, max_w, c, xf, [op, op, op, op]);
        }
        p.stroke_xf(z, center, half, xf, r * sc, f.s(1.75), 0.0, [1.0, 1.0, 1.0, 0.28 * op]);
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r * sc + f.s(6.5), f.s(3.0), f.s(6.5), [1.0, 1.0, 1.0, focus]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, xf), Hit::Card(k));
    }
}

/// Borrão progressivo da Espiral (como no Android): a própria arte borrada, visível só embaixo e
/// mais forte à esquerda. Gerada uma vez por arte numa thread e guardada em disco; `None` até ficar pronta.
fn orbit_fade(src: &std::path::Path) -> Option<std::path::PathBuf> {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;
    static CACHE: Mutex<Option<HashMap<PathBuf, Option<PathBuf>>>> = Mutex::new(None);
    let mut guard = CACHE.lock().ok()?;
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(v) = map.get(src) {
        return v.clone();
    }
    // Marca como em andamento (None) e gera fora do quadro.
    map.insert(src.to_path_buf(), None);
    let src = src.to_path_buf();
    let _ = std::thread::Builder::new().name("prismhub-orbit-fade".into()).spawn(move || {
        // Uma arte por vez: abrir a Espiral pedia várias de uma vez e disputava a CPU com a tela.
        static ONE: Mutex<()> = Mutex::new(());
        let _turn = ONE.lock();
        let out = (|| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            src.hash(&mut h);
            std::fs::metadata(&src).ok()?.modified().ok().hash(&mut h);
            let dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?.join("PrismHub").join("orbitfade3");
            std::fs::create_dir_all(&dir).ok()?;
            let file = dir.join(format!("{:016x}.png", h.finish()));
            if !file.is_file() {
                let (w, hh) = (160u32, 121u32);
                let img = image::open(&src).ok()?.resize_to_fill(w, hh, image::imageops::FilterType::Triangle);
                // Como no Android: 1) a arte com borrão de 10 dp aparece de 42% a 78% da altura;
                // 2) a arte muito borrada cobre o fundo (62% a 100%), mais forte à esquerda.
                let base = img.to_rgba8();
                let mid = image::imageops::blur(&base, 11.0);
                let heavy = image::imageops::blur(&base, 26.0);
                let mut rgba = mid.clone();
                for (x, y, px) in rgba.enumerate_pixels_mut() {
                    let fy = y as f32 / hh as f32;
                    let fx = x as f32 / w as f32;
                    // Só o canto de baixo à esquerda: o borrão some para a direita e para cima.
                    let corner = (1.0 - fx / 0.62).clamp(0.0, 1.0);
                    let a1 = ((fy - 0.45) / 0.33).clamp(0.0, 1.0) * corner;
                    let a2 = ((fy - 0.6) / 0.4).clamp(0.0, 1.0) * corner;
                    let hv = heavy.get_pixel(x, y);
                    let m = mid.get_pixel(x, y);
                    let out_a = a2 + a1 * (1.0 - a2);
                    for c in 0..3 {
                        let top = f32::from(hv[c]) * a2;
                        let under = f32::from(m[c]) * a1 * (1.0 - a2);
                        px[c] = if out_a > 0.001 { ((top + under) / out_a).clamp(0.0, 255.0) as u8 } else { m[c] };
                    }
                    px[3] = (out_a * 255.0) as u8;
                }
                rgba.save_with_format(&file, image::ImageFormat::Png).ok()?;
            }
            Some(file)
        })();
        if let Ok(mut g) = CACHE.lock() {
            if let Some(m) = g.as_mut() {
                m.insert(src, out.or(Some(PathBuf::new())));
            }
        }
        prism_engine::images::wake();
    });
    None
}
