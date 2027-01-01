//! Os três estilos da biblioteca portátil, em coordenadas do canvas (1280×800) mapeadas para a
//! janela. Cada card é calculado a partir da posição contínua da mola (`pos`), então a troca de
//! foco anda suave entre os estados do canvas em vez de pular.

use nivra::compositor::GradientKind;
use nivra::Need;
use prism_library::Game;
use prism_ui::motion::Ease;

use super::paint::{basis, lerp, Font, GlassLook, Painter, Rect, DISPLAY};
use crate::ui::shimmer;
use super::{case, cover_art, flip, wide_art, Handheld, Hit, LibraryStyle};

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
            p.backdrop = p.image_backdrop(&prev);
            p.glass(1, full, 0.0, GlassLook::backdrop(f.u).with_opacity(0.9 * (1.0 - t)));
        }
    }
    p.backdrop = hh.bg_cur.as_deref().and_then(|b| p.image_backdrop(b));
    p.glass(2, full, 0.0, GlassLook::backdrop(f.u).with_opacity(0.9 * t));
    // Vinheta radial do canvas: rgba(0,0,0,.45) no centro → .9 nas bordas.
    p.radial(4, Rect::new(0.0, 0.0, f.w, f.h), 0.0, [0.0, 0.0, 0.0, 0.12], [0.0, 0.0, 0.0, 0.55]);

    let msg = if scanning { "Procurando jogos…" } else { "Nenhum jogo nesta aba" };
    // Só depois da abertura: as duas somem e aparecem no mesmo lugar.
    let empty = (hh.list.is_empty() && !hh.intro).then_some(msg);
    if let Some((t, a)) = crate::ui::fx::linger("hh.empty", empty) {
        p.text_centered(60, "hh.empty", &t, Font::new(DISPLAY, f.s(26.0), 600), [f.w * 0.5, f.y(380.0)], [0.9, 0.9, 0.93, a]);
    }
    if hh.list.is_empty() {
        return;
    }

    // Quantos px de arrasto valem um jogo (o espaçamento de cada estilo).
    hh.drag_step = f.s(match hh.style() {
        LibraryStyle::Shelf => SPINE_W + SPINE_GAP,
        LibraryStyle::Orbit => 260.0,
        _ => 230.0,
    });
    // Troca de estilo em andamento: as capas do estilo novo sobem para a GPU antes da troca.
    let want = hh.prefs.wanted(hh.auto_handheld());
    if want != hh.style() && want.is_handheld() {
        let mut all = true;
        for k in visible(hh, 3.5) {
            let g = &games[hh.list[k]];
            let (path, (w, h)) = art_of(want, g);
            if let Some(path) = path {
                all &= p.image_for(&path, Need::Cover(f.s(w), f.s(h))).is_some();
            }
        }
        hh.style_warm = all;
    }
    // Outra aba: o conteúdo entra em fade e a Galeria repete a entrada das capas (o `AnimatedContent`
    // e o `staggeredEnter` do Android).
    if hh.entered.0 != hh.tab {
        let now = (!crate::ui::fx::still()).then(std::time::Instant::now);
        hh.entered = (hh.tab, now);
        hh.cascade = now;
    }
    let from = p.canvas.len();
    match hh.style() {
        LibraryStyle::Shelf => shelf(hh, p, games, &f),
        LibraryStyle::Orbit => orbit(hh, p, games, &f),
        LibraryStyle::Row => spotlight(hh, p, games, &f),
        LibraryStyle::Gallery => grid(hh, p, games, &f),
        _ => carousel(hh, p, games, &f),
    }
    if let Some(t) = hh.entered.1 {
        let x = t.elapsed().as_secs_f32() / 0.28;
        if x < 1.0 {
            p.canvas.fade_from(from, Ease::Decelerate.curve().ease(x));
            crate::ui::fx::mark_busy();
        } else {
            hh.entered.1 = None;
        }
    }
}

/// A arte que o card de cada estilo mostra e o tamanho em que ela aparece, no canvas.
fn art_of(style: LibraryStyle, g: &Game) -> (Option<std::path::PathBuf>, (f32, f32)) {
    match style {
        LibraryStyle::Orbit => (wide_art(g), ORBIT_CARD),
        LibraryStyle::Shelf => (wide_art(g), (FOCUS_H, SPINE_W)),
        LibraryStyle::Row => (cover_art(g), ROW_FOCUS),
        LibraryStyle::Gallery => (cover_art(g), GRID_CARD),
        _ => (cover_art(g), CAROUSEL_CARD),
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
pub(super) fn placeholder(p: &mut Painter<'_>, z: u32, slot: &str, g: &Game, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, u: f32) {
    use nivra::compositor::{QuadInstance, TextureId};
    let q = QuadInstance::new(center, half, xf, 1.0)
        .radius(radius)
        .color([0.16 * op, 0.17 * op, 0.23 * op, solid(op)[3]])
        .gradient(GradientKind::Linear, [0.07 * op, 0.07 * op, 0.10 * op, solid(op)[3]], [0.0, 1.0]);
    p.push(z, TextureId::WHITE, q);
    // Sem arte, o ícone do jogo pequeno no meio, como no Android (esticado no card inteiro ele borra).
    if let Some(icon) = g.art.icon.as_deref().filter(|i| cover_art(g).is_none() && super::is_image(i)) {
        let side = (half[0].min(half[1]) * 0.5).min(64.0 * u);
        let up = 14.0 * u;
        let c = [center[0] - xf[2] * up, center[1] - xf[3] * up];
        p.image_cover_xf(z, icon, c, [side, side], xf, side * 0.44, solid(op));
    }
    let title = g.title.as_str();
    // O nome no mesmo plano do card: posição local (antes da base) levada pela base `xf`.
    let font = Font::new(DISPLAY, 26.0 * u, 700);
    let max_w = (half[0] * 2.0 - 40.0 * u).max(40.0);
    let l = p.measure(slot, title, font, max_w);
    let local = [-half[0] + 20.0 * u + l.width * 0.5, half[1] - 24.0 * u - l.height * 0.5];
    let c = [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
    p.text_xf(z, slot, title, font, max_w, c, xf, [op, op, op, op]);
}

/// Capa ainda sendo baixada: o card avisa por cima do que já mostra, com fade ao entrar e sair.
#[allow(clippy::too_many_arguments)]
pub(super) fn fetching(p: &mut Painter<'_>, z: u32, k: usize, g: &Game, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, u: f32, compact: bool) {
    let wait = g.art.cover.is_none() && shimmer::is_fetching(&g.id);
    let level = crate::ui::fx::on(("capa", &g.id), wait);
    if level > 0.01 {
        let card = shimmer::Card { center, half, xf, radius, opacity: op * level, u, compact };
        shimmer::cover(p, z + 1, &format!("hh.busca.{k}"), &card);
    }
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
pub(super) fn card_label(p: &mut Painter<'_>, z: u32, slot: &str, g: &Game, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, u: f32) {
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
        let local = [-half[0] + 20.0 * u + ll.width * 0.5, half[1] - 24.0 * u - ll.height * 0.5];
        p.text_xf(z + 1, slot, &g.title, font, max_w, at(local), xf, [op, op, op, op]);
    }
}

/// A arte de um card que cresce ao ganhar o foco, carregada já no tamanho `full` (do canvas) que ela
/// tem em foco: não fica borrada por um instante no meio da animação.
fn card_art(p: &mut Painter<'_>, z: u32, art: &std::path::Path, f: &Frame, full: (f32, f32), center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, tint: [f32; 4]) -> bool {
    p.image_for(art, Need::Cover(f.s(full.0), f.s(full.1)));
    p.image_cover_xf(z, art, center, half, xf, radius, tint)
}

/// Tamanho do card de cada estilo em foco, no canvas.
const ROW_FOCUS: (f32, f32) = (214.0, 321.0);
const GRID_CARD: (f32, f32) = (160.0, 240.0);
const CAROUSEL_CARD: (f32, f32) = (380.0, 540.0);
const ORBIT_CARD: (f32, f32) = (520.0, 394.0);

// ───────────────────────── Destaque ─────────────────────────

/// Fileira de capas planas: a em foco cresce e sobe, as outras ficam menores ao lado.
fn spotlight(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    for k in visible(hh, 6.5) {
        let g = &games[hh.list[k]];
        let d = k as f32 - hh.pos.value;
        let a = d.abs();
        let focus = (1.0 - a).clamp(0.0, 1.0);
        let w = lerp(150.0, ROW_FOCUS.0, focus);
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
        let flat = [1.0, 0.0, 0.0, 1.0];
        let z = z_for(a);
        let r = f.s(16.0);
        let dim = lerp(0.62, 1.0, focus) * op;
        let lean = hh.card.tilt(focus);
        let Some(plane) = turned(hh, k, center, 1.0, 0.0, lean, f) else {
            p.hit(z, card_box(center, half, flat), Hit::Card(k));
            continue;
        };
        let xf = plane.xf;
        plane.begin(p);
        p.shadow_xf(z, [center[0], center[1] + f.s(lerp(10.0, 30.0, focus))], half, xf, r, f.s(lerp(14.0, 40.0, focus)), [0.0, 0.0, 0.0, 0.55 * dim]);
        if plane.back {
            flip::back(p, z, g, ROW_FOCUS, center, half, xf, r, dim, lean, &hh.card);
        } else {
            let drawn = cover_art(g).is_some_and(|path| card_art(p, z, &path, f, ROW_FOCUS, center, half, xf, r, [dim, dim, dim, op]));
            if !drawn {
                placeholder(p, z, &format!("hh.c.{k}"), g, center, half, xf, r, dim, f.u * 0.7);
            } else {
                card_label(p, z, &format!("hh.l.{k}"), g, center, half, xf, r, dim, f.u * 0.7);
            }
            fetching(p, z, k, g, center, half, xf, r, op, f.u, true);
            if hh.card.wants_back(k) {
                flip::prefetch(p, g, ROW_FOCUS, half, r);
            }
        }
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r + f.s(6.0), f.s(3.0), f.s(6.0), [1.0, 1.0, 1.0, focus]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, flat), Hit::Card(k));
    }
}

// ───────────────────────── Grade ─────────────────────────

pub(super) const GRID_COLS: usize = 6;
/// Linhas inteiras que cabem na Galeria.
pub(super) const GRID_ROWS_VISIBLE: usize = 2;

/// Grade de capas; rola por linha, com o foco sempre à vista.
fn grid(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let ((cw, ch), gap) = (GRID_CARD, 22.0);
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
    // Entrada: cada capa sobe 12 px, cresce de 0,96 e acende 35 ms depois da anterior (até a sétima).
    let entering = hh.cascade.map(|t| t.elapsed().as_secs_f32());
    if entering.is_some_and(|t| t > 6.0 * 0.035 + 0.28) || crate::ui::fx::still() {
        hh.cascade = None;
    } else if entering.is_some() {
        crate::ui::fx::mark_busy();
    }
    let top = (hh.grid_top as usize) * GRID_COLS;
    let opacity = p.opacity;
    for i in first..last {
        let enter = match hh.cascade.and(entering) {
            Some(t) => Ease::Decelerate.curve().ease(((t - i.saturating_sub(top).min(6) as f32 * 0.035) / 0.28).clamp(0.0, 1.0)),
            None => 1.0,
        };
        p.opacity = opacity * enter;
        let g = &games[hh.list[i]];
        let (r, c) = ((i / GRID_COLS) as f32, (i % GRID_COLS) as f32);
        let focus = fades.iter().filter(|(k, _)| *k == i).map(|(_, a)| *a).fold(0.0_f32, f32::max);
        let cx = x0 + c * (cw + gap) + cw * 0.5;
        let cy = 96.0 + ch * 0.5 + (r - hh.grid_row) * row_h + 18.0 + (1.0 - enter) * 12.0;
        if cy < -ch || cy > 900.0 {
            continue;
        }
        let edge = ((cy - 60.0) / 60.0).clamp(0.0, 1.0).min(((690.0 - cy) / 100.0).clamp(0.0, 1.0));
        let press = if i == hh.index { hh.press.value } else { 1.0 };
        let sc = (1.0 + 0.06 * focus) * press * lerp(0.96, 1.0, enter);
        let center = [f.x(cx), f.y(cy)];
        let half = [f.s(cw * 0.5) * sc, f.s(ch * 0.5) * sc];
        let flat = [1.0, 0.0, 0.0, 1.0];
        let z = if focus > 0.0 { 150 } else { 120 };
        let rr = f.s(14.0);
        let dim = lerp(0.78, 1.0, focus) * edge;
        let lean = hh.card.tilt(focus);
        let Some(plane) = turned(hh, i, center, 1.0, 0.0, lean, f) else {
            p.hit(z, card_box(center, half, flat), Hit::Card(i));
            continue;
        };
        let xf = plane.xf;
        plane.begin(p);
        p.shadow_xf(z, [center[0], center[1] + f.s(12.0)], half, xf, rr, f.s(20.0), [0.0, 0.0, 0.0, 0.45 * dim]);
        if plane.back {
            flip::back(p, z, g, GRID_CARD, center, half, xf, rr, dim, lean, &hh.card);
        } else {
            let drawn = cover_art(g).is_some_and(|path| p.image_cover_xf(z, &path, center, half, xf, rr, [dim, dim, dim, edge]));
            if !drawn {
                placeholder(p, z, &format!("hh.c.{i}"), g, center, half, xf, rr, dim, f.u * 0.55);
            } else {
                card_label(p, z, &format!("hh.l.{i}"), g, center, half, xf, rr, dim, f.u * 0.55);
            }
            fetching(p, z, i, g, center, half, xf, rr, edge, f.u, true);
            if hh.card.wants_back(i) {
                flip::prefetch(p, g, GRID_CARD, half, rr);
            }
        }
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, rr + f.s(5.0), f.s(3.0), f.s(5.0), [1.0, 1.0, 1.0, focus * edge]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, flat), Hit::Card(i));
        if hh.grid_rehover && edge > 0.5 {
            if let Some([mx, my]) = hh.hover {
                let b = card_box(center, half, flat);
                if mx >= b.x && mx <= b.right() && my >= b.y && my <= b.bottom() && i != hh.index {
                    pick = Some(i);
                }
            }
        }
    }
    p.opacity = opacity;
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
    let (cw, ch) = CAROUSEL_CARD;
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
        let z = z_for(a);
        let focus = (1.0 - a * 2.0).clamp(0.0, 1.0);
        let r = f.s(24.0);
        // rotateY de verdade: cosseno na base e perspectiva no shader (câmera a 1200 px do canvas).
        let flat = basis(sc * rot.cos() * press, sc * press, 0.0);
        let lean = hh.card.tilt(focus);
        let Some(plane) = turned(hh, k, center, sc * press, rot, lean, f) else {
            p.hit(z, card_box(center, half, flat), Hit::Card(k));
            continue;
        };
        let xf = plane.xf;
        plane.begin(p);
        p.shadow_xf(z, [center[0], center[1] + f.s(lerp(20.0, 40.0, focus))], half, xf, r, f.s(lerp(20.0, 45.0, focus)), [0.0, 0.0, 0.0, lerp(0.5, 0.6, focus) * op]);
        if plane.back {
            flip::back(p, z, g, CAROUSEL_CARD, center, half, xf, r, op, lean, &hh.card);
        } else {
            let drawn = cover_art(g).is_some_and(|path| card_art(p, z, &path, f, CAROUSEL_CARD, center, half, xf, r, solid(op)));
            if !drawn {
                placeholder(p, z, &format!("hh.c.{k}"), g, center, half, xf, r, op, f.u);
            } else {
                card_label(p, z, &format!("hh.l.{k}"), g, center, half, xf, r, op, f.u);
            }
            fetching(p, z, k, g, center, half, xf, r, op, f.u, false);
            if hh.card.wants_back(k) {
                flip::prefetch(p, g, CAROUSEL_CARD, half, r);
            }
        }
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r * sc + f.s(6.5), f.s(3.0), f.s(5.0 + 1.5), [1.0, 1.0, 1.0, focus]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, flat), Hit::Card(k));
    }
}

// ───────────────────────── Estante ─────────────────────────

/// Alturas das lombadas (o canvas repete este padrão a cada 10 jogos).
const SPINE_H: [f32; 10] = [0.86, 0.82, 0.9, 0.84, 0.88, 0.81, 0.89, 0.83, 0.87, 0.85];
/// Medidas do canvas: espessura da caixa, vão da estante, lugar da caixa em foco e a altura dela.
const SPINE_W: f32 = 64.0;
const SPINE_GAP: f32 = 18.0;
const FOCUS_W: f32 = 417.0;
const FOCUS_H: f32 = 540.0;

fn shelf(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let pos = hh.pos.value;
    let weight = |k: usize| (1.0 - (k as f32 - pos).abs()).max(0.0);
    let width = |k: usize| SPINE_W + (FOCUS_W - SPINE_W) * weight(k);
    let row_x = 640.0 - 208.0 - (SPINE_W + SPINE_GAP) * pos;
    let floor = 84.0 + 586.0;

    // Só a faixa que cabe na janela: ±(meia tela / passo) + margem.
    let reach = (f.w / f.u * 0.5) / (SPINE_W + SPINE_GAP) + 3.0;
    let range = visible(hh, reach);
    let mut x = 0.0;
    for k in 0..range.start {
        x += width(k) + SPINE_GAP;
    }
    let mut boxes = Vec::with_capacity(range.len());
    for k in range {
        let w = weight(k);
        let bw = width(k);
        let left = row_x + x;
        x += bw + SPINE_GAP;
        let rect = f.rect(left, floor, bw, 0.0);
        if rect.right() >= -f.s(80.0) && rect.x <= f.w + f.s(80.0) {
            boxes.push((k, w, rect.center()[0]));
        }
    }
    // Do mais distante do meio para o mais próximo (quem está no meio fica na frente), e a caixa
    // que sai da prateleira por último.
    let mid = f.w * 0.5;
    boxes.sort_by(|a, b| a.1.total_cmp(&b.1).then((b.2 - mid).abs().total_cmp(&(a.2 - mid).abs())));

    for (rank, &(k, w, cx)) in boxes.iter().enumerate() {
        let g = &games[hh.list[k]];
        // Sai da estante: a caixa se aproxima (cresce um pouco, sobe) enquanto gira.
        let swing = (std::f32::consts::PI * w.clamp(0.0, 1.0)).sin();
        let flip = hh.flip_of(k);
        let lift = swing + (std::f32::consts::PI * flip.clamp(0.0, 1.0)).sin();
        let press = if w > 0.5 { hh.press.value } else { 1.0 };
        let grow = (1.0 + 0.06 * lift) * press;
        let height = lerp(560.0 * SPINE_H[k % 10], FOCUS_H - case::DEPTH_Y, w);
        let size = [f.s((FOCUS_H - case::DEPTH_Y) * (2.0 / 3.0)) * grow, f.s(height) * grow, f.s(SPINE_W) * grow];
        let bottom = f.y(floor) - f.s(12.0) * lift;
        let z = 60 + 2 * rank as u32;
        // Em foco, o conjunto frente + lombada fica centrado no lugar.
        let (dx, dy) = (f.s(case::DEPTH_X) * w, f.s(case::DEPTH_Y) * w);
        let pose = case::Pose {
            center: [cx + dx * 0.5, bottom - dy - size[1] * 0.5],
            size,
            open: w,
            flip,
            tilt: hh.card.tilt(w),
            vanish: [mid, f.y(floor - FOCUS_H * 0.5)],
            u: f.u,
        };
        if k == hh.index {
            // A ficha (sinopse) chega antes de a caixa ser virada.
            let _ = prism_library::info::get(g, true);
        }
        let area = case::draw(p, z, k, g, &pose);
        p.hit(z, area, Hit::Card(k));
    }
}

// ───────────────────────── Órbita ─────────────────────────

fn orbit(hh: &Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    // Halo de luz atrás do card em foco.
    p.radial(30, f.rect(290.0, 80.0 + 150.0, 700.0, 420.0), f.s(210.0), [1.0, 1.0, 1.0, 0.14], [1.0, 1.0, 1.0, 0.0]);
    let (cw, ch) = ORBIT_CARD;
    // Um anel inclinado de verdade: a fileira dá a volta, a frente passa embaixo e o fundo por cima.
    for (k, d, step, seen) in ring(hh.list.len(), hh.pos.value) {
        let g = &games[hh.list[k]];
        let a = d.abs();
        let (side, depth) = (d * step).sin_cos();
        let near = (depth + 1.0) * 0.5;
        let cx = 640.0 + 450.0 * side;
        let cy = 345.0 + 115.0 * depth - 30.0 * side;
        let rot = -side * 0.55;
        let sc = 0.34 + 0.66 * near;
        let op = (0.3 + 0.7 * near) * seen;
        let press = if a < 0.5 { hh.press.value } else { 1.0 };
        let center = [f.x(cx), f.y(cy)];
        let half = [f.s(cw * 0.5), f.s(ch * 0.5)];
        let z = 101 + (near * 49.0) as u32;
        let focus = (1.0 - a * 2.0).clamp(0.0, 1.0);
        let r = f.s(22.0);
        let flat = basis(sc * rot.cos() * press, sc * press, 0.0);
        let lean = hh.card.tilt(focus);
        let Some(plane) = turned(hh, k, center, sc * press, rot, lean, f) else {
            p.hit(z, card_box(center, half, flat), Hit::Card(k));
            continue;
        };
        let xf = plane.xf;
        plane.begin(p);
        if focus > 0.01 {
            p.shadow_xf(z, [center[0], center[1] + f.s(40.0)], half, xf, r, f.s(45.0), [0.0, 0.0, 0.0, 0.6 * focus]);
        }
        if plane.back {
            flip::back(p, z, g, ORBIT_CARD, center, half, xf, r, op, lean, &hh.card);
            if focus > 0.01 {
                p.stroke_xf(z, center, half, xf, r * sc + f.s(6.5), f.s(3.0), f.s(6.5), [1.0, 1.0, 1.0, focus]);
            }
            p.end_card();
            p.hit(z, card_box(center, half, flat), Hit::Card(k));
            continue;
        }
        if hh.card.wants_back(k) {
            flip::prefetch(p, g, ORBIT_CARD, half, r);
        }
        let drawn = wide_art(g).is_some_and(|path| card_art(p, z, &path, f, ORBIT_CARD, center, half, xf, r, solid(op)));
        if !drawn {
            placeholder(p, z, &format!("hh.c.{k}"), g, center, half, xf, r, op, f.u);
        }
        // Escurecido no canto de baixo à esquerda e borda clara de 1,75 px.
        p.gradient_xf(z, center, half, xf, r, GradientKind::Linear, [0.0, 0.0, 0.0, 0.55 * op], [0.0, 0.0, 0.0, 0.0], [0.34, -0.94]);
        // Como no Android: sombra suave embaixo (mais forte à esquerda) e a logo do jogo no canto, ou o nome.
        if let Some(fade) = wide_art(g).map(|a| crate::ui::baked::fade_path(&a)) {
            p.image_cover_xf(z, &fade, center, half, xf, r, [op, op, op, op]);
        }
        p.gradient_xf(z, center, half, xf, r, GradientKind::Linear, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.3 * op], [0.0, 1.0]);
        let logo = g.art.logo.as_deref().filter(|l| super::is_image(l));
        if !logo.is_some_and(|l| p.image_contain_lb_xf(z + 1, l, center, half, xf, [cw * 0.52, ch * 0.18], [f.s(20.0), f.s(18.0)], [op, op, op, op])) {
            let font = Font::new(DISPLAY, 24.0 * f.u, 700);
            let max_w = cw * 0.8;
            let slot = format!("hh.o.{k}");
            let ll = p.measure(&slot, &g.title, font, max_w);
            let local = [-half[0] + f.s(20.0) + ll.width * 0.5, half[1] - f.s(18.0) - ll.height * 0.5];
            let c = [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
            p.text_xf(z + 1, &slot, &g.title, font, max_w, c, xf, [op, op, op, op]);
        }
        fetching(p, z, k, g, center, half, xf, r, op, f.u, false);
        p.stroke_xf(z, center, half, xf, r * sc, f.s(1.75), 0.0, [1.0, 1.0, 1.0, 0.28 * op]);
        if focus > 0.01 {
            p.stroke_xf(z, center, half, xf, r * sc + f.s(6.5), f.s(3.0), f.s(6.5), [1.0, 1.0, 1.0, focus]);
        }
        p.end_card();
        p.hit(z, card_box(center, half, flat), Hit::Card(k));
    }
}

/// Cartas à vista no anel da Órbita quando há mais jogos do que lugares.
const RING: usize = 11;

/// Os jogos do anel: (posição na fileira, distância do foco com a volta, ângulo entre vizinhos,
/// quanto aparece). Com mais jogos que lugares, a troca acontece no fundo, em fade.
fn ring(n: usize, pos: f32) -> impl Iterator<Item = (usize, f32, f32, f32)> {
    let seats = n.clamp(1, RING);
    let step = std::f32::consts::TAU / seats as f32;
    let edge = seats as f32 * 0.5;
    (0..n).filter_map(move |k| {
        let len = n as f32;
        let d = (k as f32 - pos + len * 0.5).rem_euclid(len) - len * 0.5;
        let seen = if n > RING { ((edge - d.abs()) * 2.0).clamp(0.0, 1.0) } else { 1.0 };
        (seen > 0.01).then_some((k, d, step, seen))
    })
}

/// O plano da carta `k` com o balanço `lean` e o giro dela.
fn turned(hh: &Handheld, k: usize, center: [f32; 2], sc: f32, yaw: f32, lean: [f32; 2], f: &Frame) -> Option<flip::Plane> {
    let angle = hh.card.angle(k);
    // No meio do giro a carta se aproxima um pouco.
    let lift = 1.0 + 0.07 * angle.sin().abs();
    flip::Plane::new(center, sc * lift, yaw + lean[0], angle + lean[1], f.s(1200.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_orbita_da_a_volta() {
        // Poucos jogos: todos no anel, o último logo à esquerda do primeiro.
        let few: Vec<_> = ring(5, 0.0).collect();
        assert_eq!(few.len(), 5);
        assert!(few.iter().any(|&(k, d, ..)| k == 4 && (d + 1.0).abs() < 1e-4));
        // Muitos: onze lugares parados, cinco de cada lado.
        let many: Vec<_> = ring(40, 0.0).collect();
        assert_eq!(many.len(), RING);
        assert!(many.iter().any(|&(k, d, ..)| k == 35 && (d + 5.0).abs() < 1e-4));
    }
}
