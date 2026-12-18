//! Os três estilos da biblioteca portátil, em coordenadas do canvas (1280×800) mapeadas para a
//! janela. Cada card é calculado a partir da posição contínua da mola (`pos`), então a troca de
//! foco anda suave entre os estados do canvas em vez de pular.

use prism_engine::compositor::GradientKind;
use prism_library::Game;

use super::paint::{alpha, basis, lerp, Font, GlassLook, Painter, Rect, DISPLAY, IDENTITY};
use super::{cover_art, wide_art, Handheld, Hit, LibraryStyle};

/// Mapeamento do canvas (1280×800) para a janela: escala uniforme e centro.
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
        let u = (w / 1280.0).min(h / 800.0).max(0.1);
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
    match hh.style() {
        LibraryStyle::Shelf => shelf(hh, p, games, &f),
        LibraryStyle::Orbit => orbit(hh, p, games, &f),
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

/// Como no Android: escurecido embaixo e, sobre ele, a logo do jogo (ou o nome, sem logo).
#[allow(clippy::too_many_arguments)]
fn card_label(p: &mut Painter<'_>, z: u32, slot: &str, g: &Game, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, u: f32) {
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
    let width = |k: usize| 64.0 + 322.0 * weight(k);
    let row_x = 640.0 - 193.0 - 74.0 * pos;
    let floor = 84.0 + 586.0;
    // Prateleira.
    p.rect(20, Rect::new(0.0, f.y(floor), f.w, f.s(2.0).max(1.0)), 0.0, [1.0, 1.0, 1.0, 0.22]);

    // Só a faixa que cabe na janela: as lombadas têm 74 px, então ±(meia tela / 74) + margem.
    let reach = (f.w / f.u * 0.5) / 74.0 + 3.0;
    let range = visible(hh, reach);
    let mut x = 0.0;
    for k in 0..range.start {
        x += width(k) + 10.0;
    }
    for k in range {
        let g = &games[hh.list[k]];
        let w = weight(k);
        let bw = width(k);
        let bh = lerp(560.0 * SPINE_H[k % 10], 560.0, w);
        let left = row_x + x;
        x += bw + 10.0;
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
            p.rect(z, rect, f.s(6.0), [0.05 * spine_op, 0.05 * spine_op, 0.06 * spine_op, spine_op]);
            if let Some(path) = wide_art(g) {
                p.image_cover_xf(z, &path, c, [rect.h * 0.5, rect.w * 0.5], basis(1.0, 1.0, -std::f32::consts::FRAC_PI_2), f.s(6.0), [spine_op; 4]);
            }
            p.gradient(z, rect, f.s(6.0), GradientKind::Linear, [1.0, 1.0, 1.0, 0.18 * spine_op], [0.0, 0.0, 0.0, 0.45 * spine_op], [1.0, 0.0]);
            let max_len = rect.h - f.s(32.0);
            if let Some(l) = g.art.logo.as_deref().filter(|l| super::is_image(l)) {
                // Logo deitada à esquerda, como o nome (lê de baixo para cima).
                let cy = rect.bottom() - f.s(16.0) - max_len * 0.5;
                p.image_contain_xf(z, l, [c[0], cy], [max_len * 0.5, (rect.w - f.s(14.0)).max(8.0) * 0.5], basis(1.0, 1.0, -std::f32::consts::FRAC_PI_2), [spine_op; 4]);
            } else {
                let font = Font::new(DISPLAY, f.s(15.0), 800).caps(0.06);
                let slot = format!("hh.s.{k}");
                let l = p.measure(&slot, &g.title, font, 0.0);
                if l.width > 0.0 {
                    let k_fit = (max_len / l.width).min(1.0);
                    let cy = rect.bottom() - f.s(16.0) - l.width * k_fit * 0.5;
                    p.text_at_center_xf(z, &slot, &g.title, font, [c[0], cy], basis(k_fit, k_fit, -std::f32::consts::FRAC_PI_2), [spine_op; 4]);
                }
            }
        }
        // Frente do livro: capa, brilho da lombada e o miolo de páginas à direita.
        if w > 0.01 {
            let front = Rect::new(rect.x, rect.y, f.s(372.0).min(rect.w), rect.h);
            let press = hh.press.value;
            let front = front.scaled(press);
            p.shadow(z, front, f.s(8.0), f.s(35.0), f.s(30.0), [0.0, 0.0, 0.0, 0.55 * w]);
            p.rect(z, front, f.s(6.0), alpha([0.09, 0.09, 0.11, 1.0], w));
            let drawn = super::cover_art(g).is_some_and(|path| p.image_cover(z, &path, front, f.s(6.0), w));
            if !drawn {
                placeholder(p, z, &format!("hh.c.{k}"), &g.title, front.center(), front.half(), IDENTITY, f.s(6.0), w, f.u);
            } else {
                card_label(p, z, &format!("hh.l.{k}"), g, front.center(), front.half(), IDENTITY, f.s(6.0), w, f.u * 0.8);
            }
            p.gradient(z, Rect::new(front.x, front.y, f.s(10.0), front.h), f.s(3.0), GradientKind::Linear, [1.0, 1.0, 1.0, 0.35 * w], [0.0, 0.0, 0.0, 0.4 * w], [1.0, 0.0]);
            let pages = Rect::new(front.right(), front.y + f.s(8.0), f.s(14.0) * w, front.h - f.s(16.0));
            p.gradient(z, pages, f.s(2.0), GradientKind::Linear, alpha([0.165, 0.165, 0.19, 1.0], w), alpha([0.047, 0.047, 0.055, 1.0], w), [1.0, 0.0]);
            if w > 0.5 {
                let ring_a = (w - 0.5) * 2.0;
                p.stroke(z + 1, rect.outset(f.s(4.0 + 1.5)), f.s(13.0), f.s(3.0), [1.0, 1.0, 1.0, ring_a]);
            }
        }
    }
}

// ───────────────────────── Órbita ─────────────────────────

fn orbit(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    // Halo de luz atrás do card em foco.
    p.gradient(30, f.rect(290.0, 80.0 + 150.0, 700.0, 420.0), f.s(210.0), GradientKind::Radial, [1.0, 1.0, 1.0, 0.14], [1.0, 1.0, 1.0, 0.0], [0.0, 0.0]);
    let (cw, ch) = (520.0, 394.0);
    for k in visible(hh, 4.5) {
        let g = &games[hh.list[k]];
        let d = k as f32 - hh.pos.value;
        let a = d.abs();
        let th = d * 0.62;
        let radius = 430.0 * 0.94f32.powf(a);
        let cx = 640.0 + radius * th.sin();
        let cy = 80.0 + 180.0 - a * 92.0 + ch * 0.5;
        let rot = -th * 0.8;
        let sc = (1.0 - a * 0.2).max(0.42);
        let op = if a <= 3.0 { (1.0 - a * 0.22).max(0.3) } else { (0.3 * (4.0 - a)).max(0.0) };
        if op <= 0.01 {
            continue;
        }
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
        p.stroke_xf(z, center, half, xf, r * sc, f.s(1.75), 0.0, [1.0, 1.0, 1.0, 0.28 * op]);
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r * sc + f.s(6.5), f.s(3.0), f.s(6.5), [1.0, 1.0, 1.0, focus]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, xf), Hit::Card(k));
    }
}
