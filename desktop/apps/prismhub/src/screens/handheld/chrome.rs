//! Moldura do modo portátil: topo (marca, abas de plataforma em vidro, status), barra de ações
//! em vidro, folha do jogo, painel rápido, splash de abertura e avisos curtos.

use nivra::compositor::{QuadInstance, QuadKind};
use nivra::Need;
use prism_library::Game;

use super::library::Frame;
use super::paint::{alpha, lerp, Font, GlassLook, Painter, Rect, BODY, DISPLAY, FRONT_Z};
use super::PowerAct;
use super::{wide_art, Handheld, Hit, QuickItem};
use crate::system::radios::RadioWhich;
use crate::screens::status::{cat_mark, draw_status};
use crate::system::power::PowerMode;
use crate::system::Connection;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const MUTED: [f32; 4] = [0.77, 0.77, 0.8, 1.0];
const SOFT: [f32; 4] = [0.894, 0.894, 0.918, 1.0];

pub(super) fn draw(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], _scale: f32) {
    let f = Frame::new(p);
    header(hh, p, &f);
    if !hh.list.is_empty() {
        action_bar(hh, p, games, &f);
    }
    sheet(hh, p, games, &f);
    quick(hh, p, &f);
    splash(hh, p, &f);
    toast(hh, p, &f);
}

fn focus_ring(p: &mut Painter<'_>, z: u32, r: Rect, radius: f32, u: f32, a: f32) {
    p.stroke(z, r.outset(5.0 * u), radius + 5.0 * u, 3.0 * u, [1.0, 1.0, 1.0, a]);
}

// ───────────────────────── Topo ─────────────────────────

fn header(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame) {
    let z = 300;
    let left = f.s(28.0);
    let top = f.s(18.0);
    let cy = top + f.s(26.0);
    let grow = if hh.cat_focus { 1.0 } else { hh.lit(Hit::Menu) };
    cat_mark(p, z, [left + f.s(24.0), cy], f.s(33.0) * (1.0 + 0.18 * grow), WHITE);
    let menu = Rect::new(left - f.s(4.0), top, f.s(56.0), f.s(56.0));
    p.glass(z - 10, menu, menu.h * 0.5, GlassLook::chrome(f.u).with_opacity(0.0));
    p.hit(z + 1, menu, Hit::Menu);
    name_tip("menu", hh.cat_focus || hh.lit(Hit::Menu) > 0.5, menu, "Painel rápido");

    // Abas de plataforma num trilho de vidro; a pílula branca desliza com mola.
    let font = Font::new(DISPLAY, f.s(17.0), 600);
    let mut x = left + f.s(48.0 + 14.0) + f.s(4.0);
    let mut spans = Vec::with_capacity(hh.tabs.len());
    // A aba Favoritos entra em 1 s: a pílula cresce junto e o rótulo aparece com fade.
    let fav_e = if hh.fav_tab { let t = hh.fav_show.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) } else { 1.0 };
    let last = hh.tabs.len().saturating_sub(1);
    for (i, (label, _)) in hh.tabs.iter().enumerate() {
        let l = p.measure(&format!("hh.tab.{i}"), label, font, 0.0);
        let e = if hh.fav_tab && i == last { fav_e } else { 1.0 };
        let w = (l.width + f.s(36.0)) * e;
        spans.push((x, w));
        x += w + f.s(2.0) * e;
    }
    let rail = Rect::new(left + f.s(62.0), top + f.s(2.0), x - (left + f.s(62.0)) + f.s(2.0), f.s(52.0));
    p.glass(z - 10, rail, rail.h * 0.5, GlassLook::chrome(f.u));
    let tx = hh.tab_x.cur.min(spans.len().max(1) - 1);
    for (i, a) in hh.tab_x.parts() {
        if let Some(&(sx, w)) = spans.get(i) {
            if a > 0.01 {
                let sel = Rect::new(sx, rail.y + f.s(4.0), w, f.s(44.0));
                p.rect(z, sel, sel.h * 0.5, alpha(WHITE, a));
            }
        }
    }
    for (i, (label, _)) in hh.tabs.clone().iter().enumerate() {
        let (sx, w) = spans[i];
        let on = tx == i;
        let r = Rect::new(sx, rail.y + f.s(4.0), w, f.s(44.0));
        let ta = if hh.fav_tab && i == last { fav_e } else { 1.0 };
        p.text_centered(z + 1, &format!("hh.tab.{i}"), label, font, r.center(), alpha(if on { [0.0, 0.0, 0.0, 1.0] } else { MUTED }, ta));
        p.hit(z, r, Hit::Tab(i));
    }

    // Botão de estilo: troca Carrossel, Estante e Órbita sem abrir as configurações.
    let sb = Rect::new(rail.right() + f.s(12.0), rail.y, f.s(52.0), rail.h);
    p.glass(z - 10, sb, sb.h * 0.5, GlassLook::chrome(f.u));
    let c = sb.center();
    let ib = Rect::new(c[0] - f.s(12.0), c[1] - f.s(12.0), f.s(24.0), f.s(24.0));
    let lit = hh.lit(Hit::StyleCycle);
    if lit > 0.0 {
        p.rect(z, sb, sb.h * 0.5, alpha(WHITE, lit));
    }
    crate::screens::style_icon::draw(p, z + 1, ib, hh.style(), ink(lit, 1.0));
    p.hit(z + 1, sb, Hit::StyleCycle);
    // Enquanto o nome do estilo recém-escolhido está à vista, o do botão espera.
    let naming = crate::screens::style_icon::name_phase(hh.style()).is_some();
    name_tip("style", hh.lit(Hit::StyleCycle) > 0.5 && !naming, sb, "Trocar estilo");
    // Home PC, ao lado dele.
    let pb = Rect::new(sb.right() + f.s(12.0), sb.y, sb.w, sb.h);
    p.glass(z - 10, pb, pb.h * 0.5, GlassLook::chrome(f.u));
    let lit = hh.lit(Hit::Pc);
    if lit > 0.0 {
        p.rect(z, pb, pb.h * 0.5, alpha(WHITE, lit));
    }
    p.text_centered(z + 1, "hh.pc", "\u{E7F4}", Font::new(crate::ui::paint::icon_font(), 21.0 * f.u, 400), pb.center(), ink(lit, 1.0));
    p.hit(z + 1, pb, Hit::Pc);
    name_tip("pc", hh.lit(Hit::Pc) > 0.5, pb, "Home PC");
    // Nome do estilo ao lado do botão por 1,5 s, com fade e borrão ao entrar e sair.
    if let Some((a, b)) = crate::screens::style_icon::name_phase(hh.style()) {
        let font = Font::new(DISPLAY, 17.0 * f.u, 400).caps(0.09);
        let label = hh.style().label();
        let w = p.measure("hh.style.name", label, font, 0.0).width;
        let c = [pb.right() + f.s(16.0) + w * 0.5, sb.center()[1]];
        // Borrão de verdade: o texto entra na cena (palco de trás) e uma placa de vidro sem tinta
        // da frente borra a cena naquele retângulo, com o raio seguindo a animação (sem cópias).
        p.text_centered(FRONT_Z - 20, "hh.style.name", label, font, c, alpha(WHITE, a));
        let blur = f.s(14.0) * b;
        if blur > 0.5 {
            let pad = blur * 2.5 + f.s(8.0);
            let r = Rect::new(c[0] - w * 0.5 - pad, c[1] - f.s(14.0) - pad, w + pad * 2.0, f.s(28.0) + pad * 2.0);
            let look = GlassLook { blur, veil: 0.0, edge: 0.0, saturation: 1.0, tint: [0.0, 0.0, 0.0, 1.0], ..GlassLook::chrome(f.u) };
            p.glass(FRONT_Z + 5, r, pad, look);
        }
    }

    let width = draw_status(p, z, &hh.dev, f.w - left, cy, f.u, SOFT, hh.prefs.reduced_motion);
    hh.status_at = (f.w - left - width, cy, f.u);
}

// ───────────────────────── Barra de ações ─────────────────────────

fn action_bar(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let Some(g) = hh.focused(games) else { return };
    let z = 280;
    let bar = Rect::new(f.s(20.0), f.h - f.s(16.0 + 76.0), f.w - f.s(40.0), f.s(76.0));
    p.hit(z, bar, Hit::Block);
    let cy = bar.center()[1];

    // Direita: favorito, detalhes (sem pílula por trás e sem botão Jogar: Enter ou clique no card jogam).
    let play = Rect::new(bar.right() - f.s(12.0), cy - f.s(26.0), 0.0, f.s(52.0));
    let more = Rect::new(play.x - f.s(10.0 + 52.0), cy - f.s(26.0), f.s(52.0), f.s(52.0));
    let lm = hh.lit(Hit::More);
    p.panel(z, more, more.h * 0.5, [1.0, 1.0, 1.0, lerp(0.08, 1.0, lm)], 0.0, [0.0; 4]);
    for i in -1..=1 {
        let c = more.center();
        p.rect(z + 1, Rect::new(c[0] + i as f32 * f.s(7.0) - f.s(2.2), c[1] - f.s(2.2), f.s(4.4), f.s(4.4)), f.s(2.2), ink(lm, 1.0));
    }
    p.hit(z + 1, more, Hit::More);
    name_tip("more", lm > 0.5, more, "Detalhes do jogo");
    let fav_on = hh.prefs.favorites.contains(&g.id);
    let fav = Rect::new(more.x - f.s(10.0 + 52.0), cy - f.s(26.0), f.s(52.0), f.s(52.0));
    let lf = hh.lit(Hit::Fav);
    p.panel(z, fav, fav.h * 0.5, [1.0, 1.0, 1.0, lerp(0.08, 1.0, lf)], 0.0, [0.0; 4]);
    p.hit(z + 1, fav, Hit::Fav);
    name_tip("fav", lf > 0.5, fav, if fav_on { "Tirar dos favoritos" } else { "Favoritar" });
    let star = if fav_on { lerp4([1.0, 0.843, 0.416, 1.0], ink(1.0, 1.0), lf) } else { ink(lf, 1.0) };
    if let Some(&(full, line)) = crate::ui::star::STARS.get() {
        let h = f.s(11.0) * hh.fav_pop.value;
        let tex = if fav_on { full } else { line };
        let q = QuadInstance::new(fav.center(), [h, h], [1.0, 0.0, 0.0, 1.0], 1.0).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color(star);
        p.push(z + 1, tex, q);
    }


    // Esquerda: nome e a etiqueta de plataforma · loja, com fade ao trocar de jogo.
    let left = [bar.x + f.s(26.0), fav.x - f.s(24.0)];
    for part in hh.title.show(&g.id) {
        if let Some(g) = games.iter().find(|g| g.id == part.id) {
            let opacity = std::mem::replace(&mut p.opacity, part.a);
            game_name(p, z, part.side, g, left, cy, f);
            p.opacity = opacity;
        }
    }
}

/// Nome do jogo e, à direita dele, o logo do console ou a etiqueta da loja, no espaço dado.
fn game_name(p: &mut Painter<'_>, z: u32, side: usize, g: &Game, [name_x, end]: [f32; 2], cy: f32, f: &Frame) {
    let (name, chip_slot) = (format!("hh.name.{side}"), format!("hh.chip.{side}"));
    let chip_text = if g.platform.key() == "pc" { g.source.label().to_string() } else { g.platform.label().to_string() }.to_uppercase();
    let chip_font = Font::new(BODY, f.s(11.0), 600).caps(0.14);
    let cl = p.measure(&chip_slot, &chip_text, chip_font, 0.0);
    let console_logo = if g.platform.key() == "pc" { None } else { crate::ui::consoles::logo(g.platform.key()) };
    let win_logo = console_logo.is_none() && crate::ui::consoles::is_native_unknown(g);
    let badge_w = if console_logo.is_some() { f.s(64.0) } else if win_logo { f.s(30.0) } else { cl.width + f.s(14.0) };
    let max_name = (end - name_x - badge_w - f.s(14.0 + 12.0)).max(f.s(80.0));
    let nf = Font::new(DISPLAY, f.s(24.0), 700);
    let nl = p.measure(&name, &g.title, nf, 0.0);
    let (nw, nh) = p.text_ellipsis(z, &name, &g.title, nf, max_name, [name_x, cy - nl.height * 0.5], WHITE);
    let _ = nh;
    let bx = name_x + nw.min(max_name) + f.s(12.0);
    if let Some(l) = console_logo {
        // Emulado: só o logo do console, uma vez.
        let box_h = f.s(26.0);
        if let Some(img) = p.image_for(&l, Need::Contain(badge_w, box_h)) {
            let ar = img.w as f32 / (img.h as f32).max(1.0);
            let (w, h) = ((box_h * ar).min(badge_w), box_h.min(badge_w / ar));
            p.image_cover(z, &l, Rect::new(bx, cy - h * 0.5, w, h), 0.0, 1.0);
        }
    } else if win_logo {
        // Logo do Windows 11, branco vazado.
        let (sz, gap) = (f.s(11.0), f.s(2.0));
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            p.rect(z, Rect::new(bx + dx * (sz + gap), cy - sz - gap * 0.5 + dy * (sz + gap), sz, sz), f.s(1.0), WHITE);
        }
    } else {
        let chip = Rect::new(bx, cy - cl.height * 0.5 - f.s(4.0), cl.width + f.s(14.0), cl.height + f.s(8.0));
        p.stroke(z, chip, f.s(6.0), f.s(1.0), [1.0, 1.0, 1.0, 0.3]);
        p.text(z + 1, &chip_slot, &chip_text, chip_font, [chip.x + f.s(7.0), chip.y + f.s(4.0)], [0.77, 0.77, 0.8, 1.0]);
    }
}

// ───────────────────────── Folha do jogo ─────────────────────────

fn sheet(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let t = hh.sheet_t.value;
    if t <= 0.005 {
        return;
    }
    let Some(g) = hh.focused(games) else { return };
    let z = 400;
    let from = f.rect(390.0, 200.0, 500.0, 420.0);
    let to = Rect::new(f.s(16.0), f.s(16.0), f.w - f.s(32.0), f.h - f.s(32.0));
    let r = Rect::lerp(from, to, t.clamp(0.0, 1.05));
    let radius = f.s(lerp(24.0, 30.0, t.clamp(0.0, 1.0)));
    let op = t.clamp(0.0, 1.0);
    p.shadow(z, r, radius, f.s(60.0), f.s(40.0), [0.0, 0.0, 0.0, 0.8 * op]);
    p.panel(z, r, radius, alpha([0.0235, 0.0235, 0.027, 1.0], op), f.s(1.0), [1.0, 1.0, 1.0, 0.16 * op]);
    if hh.sheet {
        p.hit(z, Rect::new(0.0, 0.0, f.w, f.h), Hit::Block);
    }
    let hero = Rect::new(r.x, r.y, r.w, f.s(440.0).min(r.h));
    if let Some(path) = wide_art(g) {
        // Carrega já no tamanho da folha aberta: ela não perde nitidez enquanto cresce.
        let small = p.image_for(&path, Need::Cover(to.w, f.s(440.0))).is_some_and(|i| i.w < 800 || (i.w as f32 / i.h.max(1) as f32) < 1.3);
        if small {
            // Só o ícone do exe: base escura com o ícone em tamanho moderado, sem esticar.
            p.rect(z, hero, radius, alpha([0.035, 0.035, 0.045, 1.0], op));
            let side = hero.h * 0.5;
            p.image_cover(z, &path, Rect::new(hero.center()[0] - side * 0.5, hero.y + hero.h * 0.2, side, side), side * 0.18, op);
        } else {
            p.image_cover(z, &path, hero, radius, op);
        }
    }
    p.gradient(z, Rect::new(hero.x, hero.y, hero.w, hero.h + f.s(2.0)), radius, alpha([0.0235, 0.0235, 0.027, 1.0], op), [0.0235, 0.0235, 0.027, 0.0], [0.0, -1.0]);

    let inner = ((t - 0.45) / 0.55).clamp(0.0, 1.0);
    if inner <= 0.01 {
        return;
    }
    let zi = z + 2;
    let o = |x: f32, y: f32| [r.x + f.s(x), r.y + f.s(y)];

    // Recolher (B).
    let back = Rect::new(r.x + f.s(24.0), r.y + f.s(22.0), f.s(140.0), f.s(44.0));
    let lb = hh.lit(Hit::SheetBack);
    p.panel(zi, back, back.h * 0.5, lerp4([0.11, 0.11, 0.133, 0.6 * inner], alpha(WHITE, inner), lb), 0.0, [0.0; 4]);
    let b = Rect::new(back.x + f.s(8.0), back.y + f.s(8.0), f.s(28.0), f.s(28.0));
    p.stroke(zi + 1, b, f.s(14.0), f.s(1.5), ink(lb, inner));
    p.text_centered(zi + 1, "hh.sh.b", prism_ui::input::hint(prism_ui::input::NavAction::Back), Font::new(BODY, f.s(13.0), 700), b.center(), ink(lb, inner));
    p.hit(zi, back, Hit::SheetBack);
    let bf = Font::new(BODY, f.s(15.0), 500);
    let bh = p.measure("hh.sh.back", "Recolher", bf, 0.0).height;
    p.text(zi + 1, "hh.sh.back", "Recolher", bf, [b.right() + f.s(8.0), back.center()[1] - bh * 0.5], ink(lb, inner));

    // Logo do jogo (ou o nome).
    let logo_box = Rect::new(r.x + f.s(40.0), r.y + f.s(250.0), f.s(420.0), f.s(110.0));
    let has_logo = g.art.logo.as_ref().filter(|l| super::is_image(l)).is_some_and(|l| p.image_contain(zi, l, logo_box, [0.0, 1.0], [1.0, 1.0, 1.0, inner]).is_some());
    if !has_logo {
        let tf = Font::new(DISPLAY, f.s(48.0), 800);
        let l = p.measure("hh.sh.title", &g.title, tf, f.s(700.0));
        p.text_wrapped(zi, "hh.sh.title", &g.title, tf, f.s(700.0), [logo_box.x, logo_box.bottom() - l.height], alpha(WHITE, inner));
    }

    // Jogar.
    let play = Rect::new(o(40.0, 390.0)[0], o(40.0, 390.0)[1], f.s(160.0), f.s(52.0));
    let lp = crate::ui::fx::on("hh.sh.play.f", hh.sheet_panel.is_none() && hh.sheet_focus == 0);
    let play_s = play.scaled(if hh.sheet_focus == 0 { hh.press.value } else { 1.0 }).scaled(1.0 + 0.06 * lp);
    p.rect(zi, play_s, play.h * 0.5, alpha(WHITE, inner));
    p.text_centered(zi + 1, "hh.sh.play", "▶  Jogar", Font::new(DISPLAY, f.s(19.0), 700), play_s.center(), [0.0, 0.0, 0.0, inner]);
    // Favorito e editar ao lado do Jogar.
    let favr = Rect::new(play.right() + f.s(10.0), play.y, f.s(52.0), f.s(52.0));
    let edit = Rect::new(favr.right() + f.s(10.0), play.y, f.s(52.0), f.s(52.0));
    let side = |i: usize, h: Hit| crate::ui::fx::on(("hh.sh.f", i), hh.sheet_panel.is_none() && hh.sheet_focus.min(2) == i).max(hh.lit(h));
    let (lf, le) = (side(1, Hit::Fav), side(2, Hit::Edit));
    for (r, l) in [(favr, lf), (edit, le)] {
        p.panel(zi, r, r.h * 0.5, lerp4([0.11, 0.11, 0.133, 0.55 * inner], alpha(WHITE, inner), l), 0.0, [0.0; 4]);
    }
    let fav_on = hh.prefs.favorites.contains(&g.id);
    if let Some(&(full, line)) = crate::ui::star::STARS.get() {
        let c = if fav_on { lerp4([1.0, 0.843, 0.416, 1.0], ink(1.0, 1.0), lf) } else { ink(lf, 1.0) };
        let h = f.s(11.0);
        let q = QuadInstance::new(favr.center(), [h, h], [1.0, 0.0, 0.0, 1.0], 1.0).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color([c[0], c[1], c[2], inner]);
        p.push(zi + 1, if fav_on { full } else { line }, q);
    }
    if let Some(&t) = crate::ui::star::PENCIL.get() {
        let h = f.s(11.0);
        let q = QuadInstance::new(edit.center(), [h, h], [1.0, 0.0, 0.0, 1.0], 1.0).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color(ink(le, inner));
        p.push(zi + 1, t, q);
    }
    p.hit(zi, play, Hit::SheetPlay);
    p.hit(zi, favr, Hit::Fav);
    p.hit(zi, edit, Hit::Edit);

    // Sobre o jogo, à direita do logo e dos botões.
    let x = r.x + f.s(490.0);
    let cw = (r.right() - f.s(40.0) - x).min(f.s(520.0));
    let (text, rows) = crate::screens::tv::sections::about(g);
    if cw >= f.s(300.0) && (!text.is_empty() || !rows.is_empty()) {
        let x = r.right() - f.s(40.0) - cw;
        // De baixo para cima, encostado nos painéis.
        let tf = Font::new(BODY, f.s(14.0), 400);
        let th = if text.is_empty() { 0.0 } else { p.measure("hh.ab.t", &text, tf, cw - f.s(32.0)).height + f.s(12.0) };
        let ch = f.s(28.0) + th + rows.len() as f32 * f.s(24.0);
        let mut y = (r.y + f.s(466.0) - ch).max(r.y + f.s(16.0));
        p.rect(zi, Rect::new(x, y, cw, ch), f.s(18.0), [0.02, 0.02, 0.024, 0.66 * inner]);
        y += f.s(14.0);
        if !text.is_empty() {
            p.text_wrapped(zi + 1, "hh.ab.t", &text, tf, cw - f.s(32.0), [x + f.s(16.0), y], [0.84, 0.84, 0.87, inner]);
            y += th;
        }
        for (k, (label, value)) in rows.iter().enumerate() {
            p.text(zi + 1, &format!("hh.ab.k{k}"), label, Font::new(BODY, f.s(12.0), 600), [x + f.s(16.0), y + f.s(2.0)], [0.66, 0.66, 0.7, inner]);
            p.text_ellipsis(zi + 1, &format!("hh.ab.v{k}"), value, Font::new(BODY, f.s(14.0), 500), cw - f.s(152.0), [x + f.s(136.0), y], alpha(WHITE, inner));
            y += f.s(24.0);
        }
    }

    // Painéis: só o que serve num hub.
    let top = f.s(480.0);
    let grid = Rect::new(r.x + f.s(40.0), r.y + top, r.w - f.s(80.0), (r.bottom() - f.s(24.0) - (r.y + top)).clamp(f.s(80.0), f.s(190.0)));
    let panels = crate::screens::tv::sections::details(g);
    // Como na página do modo tela: um painel sozinho não estica pela tela inteira.
    let cols = panels.len().max(4) as f32;
    let gap = f.s(14.0);
    let pw = (grid.w - gap * (cols - 1.0)) / cols;
    for (i, panel) in panels.iter().enumerate() {
        let (k, v, note) = (&panel.cap, &panel.value, &panel.note);
        let pr = Rect::new(grid.x + i as f32 * (pw + gap), grid.y, pw, grid.h);
        let lit = crate::ui::fx::on(("hh.sh.pf", i), hh.sheet_panel == Some(i)).max(hh.lit(Hit::Panel(i)));
        p.panel(zi, pr, f.s(18.0), [1.0, 1.0, 1.0, lerp(0.06, 1.0, lit) * inner], 0.0, [0.0; 4]);
        if panel.open.is_some() {
            p.hit(zi, pr, Hit::Panel(i));
        }
        p.text(zi + 1, &format!("hh.sh.pk.{i}"), &k.to_uppercase(), Font::new(BODY, f.s(11.0), 600).caps(0.14), [pr.x + f.s(20.0), pr.y + f.s(20.0)], lerp4([0.706, 0.706, 0.737, inner], [0.25, 0.25, 0.28, inner], lit));
        let vf = Font::new(DISPLAY, f.s(if v.chars().count() > 10 { 24.0 } else { 34.0 }), 700);
        let vl = p.measure(&format!("hh.sh.pv.{i}"), v, vf, pr.w - f.s(40.0));
        p.text_wrapped(zi + 1, &format!("hh.sh.pv.{i}"), v, vf, pr.w - f.s(40.0), [pr.x + f.s(20.0), pr.center()[1] - vl.height * 0.5], ink(lit, inner));
        if !note.is_empty() {
            p.text_ellipsis(zi + 1, &format!("hh.sh.pn.{i}"), note, Font::new(BODY, f.s(13.0), 400), pr.w - f.s(40.0), [pr.x + f.s(20.0), pr.bottom() - f.s(36.0)], [0.77, 0.77, 0.8, inner]);
        }
    }
}

// ───────────────────────── Painel PrismHub ─────────────────────────

fn quick(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame) {
    let t = hh.quick_t.value;
    if t <= 0.005 {
        return;
    }
    let z = 500;
    let op = t.clamp(0.0, 1.0);
    p.rect(z - 5, Rect::new(0.0, 0.0, f.w, f.h), 0.0, [0.0, 0.0, 0.0, 0.45 * op]);
    let panel = Rect::new(lerp(-f.s(440.0), f.s(16.0), t), f.s(16.0), f.s(400.0), f.h - f.s(32.0));
    if hh.quick {
        p.hit(z - 5, Rect::new(0.0, 0.0, f.w, f.h), Hit::QuickScrim);
        p.hit(z, panel, Hit::Block);
    }
    p.glass(z, panel, f.s(30.0), GlassLook::deep(f.u).with_opacity(op));
    let zi = z + 3;
    let pad = f.s(26.0);
    let x0 = panel.x + pad;
    let inner_w = panel.w - pad * 2.0;
    let mut y = panel.y + pad;

    // Cabeçalho.
    cat_mark(p, zi, [x0 + f.s(17.0), y + f.s(17.0)], f.s(34.0), WHITE);
    p.text(zi, "hh.q.title", "PrismHub", Font::new(DISPLAY, f.s(22.0), 700), [x0 + f.s(46.0), y + f.s(3.0)], WHITE);
    if let Some(mode) = hh.dev.power_mode {
        let r = Rect::new(panel.right() - pad - f.s(40.0), y - f.s(3.0), f.s(40.0), f.s(40.0));
        power_button(hh, p, f, r, mode, zi, op);
    }
    y += f.s(34.0 + 18.0);

    let items = hh.quick_items();
    let focus = items.get(hh.quick_focus).copied();
    let net = hh.dev.network.clone();

    // Blocos 2×2.
    let tile_w = (inner_w - f.s(10.0)) * 0.5;
    for (i, item) in items.iter().take(4).enumerate() {
        let (label, state, on) = match item {
            QuickItem::Wifi => match hh.radios.wifi {
                // Com rádio Wi-Fi o bloco liga/desliga ele de verdade.
                Some(on) => (
                    "Wi-Fi".to_string(),
                    match (on, net.connection) {
                        (false, _) => "Desligado".to_string(),
                        (true, Connection::Wifi { .. }) => net.describe(),
                        (true, _) => "Ligado".to_string(),
                    },
                    on,
                ),
                None => (
                    match net.connection {
                        Connection::Ethernet => "Rede",
                        Connection::Mobile => "Dados móveis",
                        _ => "Wi-Fi",
                    }
                    .to_string(),
                    net.describe(),
                    net.connection != Connection::None,
                ),
            },
            QuickItem::Bluetooth => match hh.radios.bluetooth {
                Some(on) => ("Bluetooth".into(), if on { "Ligado".into() } else { "Desligado".into() }, on),
                None => ("Bluetooth".into(), "Ajustes do Windows".into(), false),
            },
            QuickItem::Settings => ("Configurações".into(), "Do PrismHub".into(), false),
            QuickItem::Stream => match &hh.casting {
                Some(phone) => ("Parar transmissão".into(), phone.clone(), true),
                None => ("Transmitir".into(), "Para o celular".into(), false),
            },
            _ => continue,
        };
        let r = Rect::new(x0 + (i % 2) as f32 * (tile_w + f.s(10.0)), y + (i / 2) as f32 * f.s(82.0), tile_w, f.s(72.0));
        p.hit(zi, r, Hit::Quick(*item));
        let r = if focus == Some(*item) { r.scaled(hh.press.value) } else { r };
        let (bg, fg) = if on { (WHITE, [0.0, 0.0, 0.0, 1.0]) } else { ([1.0, 1.0, 1.0, 0.06], WHITE) };
        // Wi-Fi e Bluetooth são chaves (anel); os outros são botões (brancos no foco).
        let toggle = matches!(item, QuickItem::Wifi | QuickItem::Bluetooth);
        let lit = if toggle { 0.0 } else { crate::ui::fx::on(("hh.q", i), focus == Some(*item)).max(hh.lit(Hit::Quick(*item))) };
        let r = if on { r.scaled(1.0 + 0.04 * lit) } else { r };
        let (bg, fg) = if on { (bg, fg) } else { (lerp4(bg, WHITE, lit), lerp4(fg, ink(1.0, 1.0), lit)) };
        p.panel(zi, r, f.s(20.0), alpha(bg, op), f.s(1.0), [1.0, 1.0, 1.0, 0.16 * op]);
        p.text(zi + 1, &format!("hh.q.t{i}"), &label, Font::new(DISPLAY, f.s(17.0), 700), [r.x + f.s(16.0), r.y + f.s(14.0)], alpha(fg, op));
        // Wi-Fi e Bluetooth têm a seta que abre a lista (também no X, botão direito e toque longo).
        let side = if matches!(item, QuickItem::Wifi | QuickItem::Bluetooth) { f.s(52.0) } else { f.s(32.0) };
        if let QuickItem::Wifi | QuickItem::Bluetooth = item {
            let which = if *item == QuickItem::Wifi { RadioWhich::Wifi } else { RadioWhich::Bluetooth };
            let hit = Hit::QuickNet(which);
            // Só o ">" no meio da altura do bloco; a área de toque é a faixa direita inteira.
            let b = Rect::new(r.right() - f.s(44.0), r.y, f.s(44.0), r.h);
            p.hit(zi + 3, b, hit);
            let over = hh.hover.is_some_and(|[x, y]| x >= b.x && x <= b.right() && y >= b.y && y <= b.bottom());
            let h = crate::ui::fx::on(("hh.net", i), over);
            let mid = [b.x + b.w * 0.5, b.y + b.h * 0.5];
            // Sob o mouse vira botão, sem borda: branco, ou preto no bloco que já é branco.
            let (chip, ink_on) = if on { ([0.0, 0.0, 0.0, 1.0], WHITE) } else { (WHITE, ink(1.0, 1.0)) };
            if h > 0.0 {
                let d = f.s(32.0);
                p.rect(zi + 1, Rect::new(mid[0] - d * 0.5, mid[1] - d * 0.5, d, d), d * 0.5, alpha(chip, h * op));
            }
            icon(p, zi + 2, &format!("hh.q.n{i}"), "\u{E76C}", f.s(14.0), mid, alpha(lerp4(fg, ink_on, h), op));
        }
        p.text_ellipsis(zi + 1, &format!("hh.q.s{i}"), &state, Font::new(BODY, f.s(13.0), 400), r.w - side, [r.x + f.s(16.0), r.y + f.s(40.0)], alpha(fg, 0.75 * op));
        if toggle {
            fade_focus(p, ("hh.q", i), zi + 2, r, f.s(20.0), f.u, op, focus == Some(*item));
        } else if focus == Some(*item) {
            crate::ui::fx::mark_focus(r);
        }
    }
    y += f.s(82.0 * 2.0 + 2.0);

    let add = Rect::new(x0, y, inner_w, f.s(52.0));
    p.hit(zi, add, Hit::Quick(QuickItem::Add));
    let on = focus == Some(QuickItem::Add);
    let add_r = if on { add.scaled(hh.press.value) } else { add };
    let lit = crate::ui::fx::on(("hh.q", 9usize), on).max(hh.lit(Hit::Quick(QuickItem::Add)));
    p.panel(zi, add_r, f.s(20.0), [1.0, 1.0, 1.0, lerp(0.1, 1.0, lit) * op], f.s(1.0), [1.0, 1.0, 1.0, 0.16 * op]);
    p.text_centered(zi + 1, "hh.q.add", "+  Adicionar jogos", Font::new(DISPLAY, f.s(16.0), 700), add_r.center(), ink(lit, op));
    y += f.s(52.0 + 14.0);

    // Volume e brilho: o `ValueSlider` do Android (barra grossa que enche até o dedo).
    let mut bars = [Rect::new(0.0, 0.0, 0.0, 0.0); 2];
    for item in items.iter().filter(|x| x.is_slider()) {
        let (label, v) = match item {
            QuickItem::Volume => ("Volume", hh.volume.unwrap_or(0.0)),
            _ => ("Brilho", hh.brightness.unwrap_or(0) as f32 / 100.0),
        };
        let row = Rect::new(x0, y, inner_w, f.s(76.0));
        let lf = Font::new(BODY, f.s(15.0), 500);
        p.text(zi, &format!("hh.q.{label}"), label, lf, [row.x, row.y], alpha(SOFT, op));
        let pct = format!("{}%", (v * 100.0).round() as i32);
        let vf = Font::new(DISPLAY, f.s(16.0), 600);
        let l = p.measure(&format!("hh.q.{label}.v"), &pct, vf, 0.0);
        p.text(zi, &format!("hh.q.{label}.v"), &pct, vf, [row.right() - l.width, row.y - f.s(1.0)], alpha(WHITE, op));

        let bar = Rect::new(row.x, row.y + f.s(28.0), row.w, f.s(48.0));
        let h = bar.h;
        // O valor nasce no centro da ponta arredondada: por isso a área útil desconta a altura.
        p.hit(zi, Rect::new(bar.x, row.y, bar.w, row.h), Hit::QuickSlider(*item, bar.x + h * 0.5, bar.w - h));
        // Mouse exatamente em cima da barra (ou arrastando): o ícone cresce e a roda vale.
        let over = hh.hover.is_some_and(|[x, y]| x >= bar.x && x <= bar.right() && y >= bar.y && y <= bar.y + bar.h) || hh.dragged_slider() == Some(*item);
        let volume = *item == QuickItem::Volume;
        bars[usize::from(!volume)] = bar;
        let icon = if volume { crate::ui::knob::Icon::Sound } else { crate::ui::knob::Icon::Sun };
        crate::ui::knob::slider(p, zi, &format!("hh.q.{label}"), bar, hh.slider_fill(*item, v), over, icon, op);
        let on = focus == Some(*item);
        let ring = crate::ui::fx::on(("hh.q.sl", label), on);
        if on {
            crate::ui::fx::mark_focus(bar);
        }
        if ring > 0.0 {
            let gap = f.s(3.0);
            p.stroke(zi + 4, bar.outset(gap), h * 0.5 + gap, f.s(1.5), alpha(WHITE, op * ring));
        }
        y += f.s(88.0);
    }
    hh.quick_bars.set(bars);

    // Conexão (dados reais no lugar da lista de aparelhos do canvas).
    p.text(zi, "hh.q.conn", "CONEXÃO", Font::new(BODY, f.s(11.0), 600).caps(0.14), [x0, y + f.s(6.0)], [0.604, 0.604, 0.635, op]);
    y += f.s(26.0);
    let mut rows = Vec::with_capacity(2);
    // O nome da rede já está no bloco do Wi-Fi; só repete aqui quando o bloco mostra outra coisa
    // (cabo ligado com o rádio Wi-Fi ligado ou desligado).
    if hh.radios.wifi.is_some() && !(hh.radios.wifi == Some(true) && matches!(net.connection, Connection::Wifi { .. })) {
        rows.push(("Rede", net.describe()));
    }
    rows.push(("Internet", if net.internet { "Conectado".to_string() } else { "Sem acesso".to_string() }));
    let last = rows.len() - 1;
    for (i, (k, v)) in rows.iter().enumerate() {
        let rf = Font::new(BODY, f.s(15.0), 400);
        p.text(zi, &format!("hh.q.rk{i}"), k, rf, [x0, y + f.s(10.0)], alpha(WHITE, op));
        let l = p.measure(&format!("hh.q.rv{i}"), v, rf, 0.0);
        p.text(zi, &format!("hh.q.rv{i}"), v, rf, [x0 + inner_w - l.width.min(inner_w * 0.6), y + f.s(10.0)], [0.706, 0.706, 0.737, op]);
        if i != last {
            p.rect(zi, Rect::new(x0, y + f.s(40.0), inner_w, f.s(1.0)), 0.0, [1.0, 1.0, 1.0, 0.08 * op]);
        }
        y += f.s(42.0);
    }

    footer(hh, p, f, panel, zi, x0, pad, op, focus);
    confirm_popup(hh, p, f);
}

/// Modo de energia: botão redondo só com o velocímetro do modo atual; apertar passa ao próximo.
fn power_button(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame, r: Rect, mode: PowerMode, z: u32, op: f32) {
    let on = hh.quick_items().get(hh.quick_focus) == Some(&QuickItem::Power);
    let hit = Hit::Quick(QuickItem::Power);
    p.hit(z, r, hit);
    let lit = crate::ui::fx::on("hh.q.mode", on).max(hh.lit(hit));
    let r = if on {
        crate::ui::fx::mark_focus(r);
        r.scaled(hh.press.value)
    } else {
        r
    };
    p.panel(z, r, r.h * 0.5, alpha(lerp4([1.0, 1.0, 1.0, 0.07], WHITE, lit), op), f.s(1.0), [1.0, 1.0, 1.0, 0.16 * op]);
    let glyph = match mode {
        PowerMode::Efficiency => ICON_SPEED_LOW,
        PowerMode::Balanced => ICON_SPEED_MID,
        PowerMode::Performance => ICON_SPEED_HIGH,
    };
    icon(p, z + 1, "hh.q.ic.mode", glyph, f.s(19.0), r.center(), ink(lit, op));
    name_tip("power-mode", lit > 0.5, r, "Modo de energia");
}

fn name_tip(id: &str, hot: bool, r: Rect, label: &'static str) {
    crate::ui::tip::offer(("hh", id), hot, [r.x, r.y, r.w, r.h], label);
}

/// Anel de foco que nunca pula: apaga no item atual e acende no próximo.
fn fade_focus(p: &mut Painter<'_>, id: impl std::hash::Hash, z: u32, r: Rect, radius: f32, u: f32, op: f32, on: bool) {
    let k = crate::ui::fx::on(id, on);
    if on {
        crate::ui::fx::mark_focus(r);
    }
    if k > 0.0 {
        focus_ring(p, z, r, radius, u, op * k);
    }
}

const ICON_SPEED_LOW: &str = "\u{EC48}";
const ICON_SPEED_MID: &str = "\u{EC49}";
const ICON_SPEED_HIGH: &str = "\u{EC4A}";
const ICON_POWER: &str = "\u{E7E8}";
const ICON_CLOSE: &str = "\u{E711}";
const ICON_UP: &str = "\u{E70E}";
const ICON_SLEEP: &str = "\u{E708}";
const ICON_HIBERNATE: &str = "\u{E823}";
const ICON_LOCK: &str = "\u{E72E}";
const ICON_RESTART: &str = "\u{E777}";

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t), lerp(a[3], b[3], t)]
}

/// Cor do conteúdo de um botão: branco parado, preto quando o botão acende.
fn ink(lit: f32, a: f32) -> [f32; 4] {
    let v = 1.0 - lit;
    [v, v, v, a]
}

fn icon(p: &mut Painter<'_>, z: u32, slot: &str, glyph: &str, size: f32, center: [f32; 2], color: [f32; 4]) {
    p.text_centered(z, slot, glyph, Font::new(crate::ui::paint::icon_font(), size, 400), center, color);
}

/// Rodapé: botão redondo de fechar o hub e o de desligar (ambos esticam ao passar o mouse),
/// a seta '^' que pisca e o menu de energia que cresce para cima.
fn footer(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame, panel: Rect, zi: u32, x0: f32, pad: f32, op: f32, focus: Option<QuickItem>) {
    let bh = f.s(52.0);
    let by = panel.bottom() - pad - bh;
    let label = Font::new(BODY, f.s(15.0), 600);
    let lw_close = p.measure("hh.q.fl.close", "Fechar o hub", label, 0.0).width;
    let lw_pwr = p.measure("hh.q.fl.pwr", "Desligar", label, 0.0).width;
    let ct = hh.close_t.value.clamp(0.0, 1.0).max(crate::ui::fx::on("hh.q.close", focus == Some(QuickItem::Close)));
    let pt = hh.pwr_t.value.clamp(0.0, 1.0);
    let gap = f.s(10.0);
    let close_r = Rect::new(x0, by, bh + (lw_close + f.s(24.0)) * ct, bh);
    let pwr_r = Rect::new(close_r.right() + gap, by, bh + (lw_pwr + f.s(24.0)) * pt, bh);
    hh.foot.set([close_r, pwr_r]);
    let half = bh * 0.5;
    let text_a = |t: f32| ((t - 0.55) / 0.45).clamp(0.0, 1.0);

    // Fechar o hub: vermelho ao passar o mouse.
    p.hit(zi, close_r, Hit::Quick(QuickItem::Close));
    let red = [1.0, 0.31, 0.29, 0.92];
    p.panel(zi, close_r, half, alpha(lerp4([1.0, 1.0, 1.0, 0.07], red, ct), op), 0.0, [0.0; 4]);
    icon(p, zi + 1, "hh.q.ic.close", ICON_CLOSE, f.s(18.0), [close_r.x + half, close_r.center()[1]], alpha(WHITE, op));
    p.text_centered(zi + 1, "hh.q.fl.close", "Fechar o hub", label, [close_r.x + bh - f.s(2.0) + lw_close * 0.5, close_r.center()[1]], alpha(WHITE, op * text_a(ct)));

    // Desligar: o menu de energia é o próprio botão esticado para cima.
    let open = hh.power_t.value.clamp(0.0, 1.0);
    let rows = [
        (QuickItem::Suspend, "Suspender", ICON_SLEEP),
        (QuickItem::Hibernate, "Hibernar", ICON_HIBERNATE),
        (QuickItem::Lock, "Bloquear", ICON_LOCK),
        (QuickItem::Restart, "Reiniciar", ICON_RESTART),
    ];
    let (rw, rh, rg, m) = (f.s(176.0), f.s(44.0), f.s(4.0), f.s(8.0));
    let extra = m + (rh + rg) * 4.0;
    let big = Rect::new(pwr_r.x, by - extra * open, lerp(pwr_r.w, rw + m * 2.0, open).max(pwr_r.w), bh + extra * open);
    hh.power_zone.set(Rect::new(big.x, big.y - f.s(6.0), big.w, big.h + f.s(6.0)));
    p.hit(zi, pwr_r, Hit::Quick(QuickItem::Shutdown));
    if open > 0.01 {
        p.hit(zi + 6, Rect::new(big.x, big.y, big.w, big.h - bh), Hit::Block);
    }
    let radius = lerp(half, f.s(26.0), open);
    let lw = crate::ui::fx::on("hh.q.power", focus == Some(QuickItem::Shutdown)).max(hh.lit(Hit::Quick(QuickItem::Shutdown))) * (1.0 - open);
    p.panel(zi, big, radius, alpha(lerp4(lerp4([1.0, 1.0, 1.0, 0.07], [1.0, 1.0, 1.0, 0.17], pt.max(open)), WHITE, lw), op), 0.0, [0.0; 4]);
    icon(p, zi + 1, "hh.q.ic.pwr", ICON_POWER, f.s(20.0), [pwr_r.x + half, pwr_r.center()[1]], ink(lw, op));
    p.text_centered(zi + 1, "hh.q.fl.pwr", "Desligar", label, [pwr_r.x + bh - f.s(2.0) + lw_pwr * 0.5, pwr_r.center()[1]], ink(lw, op * text_a(pt.max(open))));
    if open > 0.01 {
        let a = op * open * open;
        for (k, (item, name, glyph)) in rows.iter().enumerate() {
            let r = Rect::new(big.x + m, big.y + m + k as f32 * (rh + rg), rw, rh);
            p.hit(zi + 7, r, Hit::Quick(*item));
            let lit = crate::ui::fx::on(("hh.q.pw", k), focus == Some(*item)).max(hh.lit(Hit::Quick(*item)));
            if lit > 0.0 {
                p.rect(zi + 7, r, f.s(16.0), alpha(WHITE, lit * a));
            }
            icon(p, zi + 8, &format!("hh.q.pi{k}"), glyph, f.s(18.0), [r.x + f.s(24.0), r.center()[1]], ink(lit, a));
            let slot = format!("hh.q.pn{k}");
            let h = p.measure(&slot, name, label, 0.0).height;
            p.text(zi + 8, &slot, name, label, [r.x + f.s(50.0), r.center()[1] - h * 0.5], ink(lit, a));
        }
    }
    // Seta '^' piscando em fade (some quando o botão abre).
    if open < 0.99 {
        let pulse = 0.5 + 0.5 * (hh.clock.elapsed().as_secs_f64() * 2.6).sin() as f32;
        let a = op * (1.0 - open) * (0.22 + 0.78 * pulse);
        if !hh.power_open {
            p.hit(zi, Rect::new(pwr_r.x, by - f.s(34.0), bh, f.s(32.0)), Hit::PowerExpand);
        }
        icon(p, zi + 1, "hh.q.ic.up", ICON_UP, f.s(16.0), [pwr_r.x + half, by - f.s(17.0)], alpha(WHITE, a));
    }
}

/// Pergunta "tem certeza?" no centro: tudo atrás (o painel também) fica borrado.
fn confirm_popup(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame) {
    let t = hh.confirm_t.value.clamp(0.0, 1.0);
    if t <= 0.005 {
        return;
    }
    let act = hh.confirm_act;
    let z = 700;
    let full = Rect::new(0.0, 0.0, f.w, f.h);
    // Um vidro quase invisível um pouco maior que a tela faz o de baixo ser "vidro dentro de
    // vidro": ele borra o que já foi desenhado (o painel inclusive), não só a arte de fundo.
    let ghost = GlassLook { blur: 0.0, veil: 0.0, edge: 0.0, opacity: 0.02, ..GlassLook::backdrop(1.0) };
    p.glass(z - 2, Rect::new(-6.0, -6.0, f.w + 12.0, f.h + 12.0), 1.0, ghost);
    let wash = GlassLook { blur: 30.0 * f.u, veil: 0.38, tint: [0.03, 0.03, 0.05, 1.0], saturation: 1.0, edge: 0.0, ..GlassLook::backdrop(1.0) };
    p.glass(z, full, 1.0, wash.with_opacity(t));
    if hh.confirm {
        p.hit(z + 5, full, Hit::ConfirmScrim);
    }

    let pw = f.s(460.0);
    let pad = f.s(30.0);
    let ph = f.s(318.0);
    let rise = (1.0 - t) * f.s(14.0);
    let box_r = Rect::new((f.w - pw) * 0.5, (f.h - ph) * 0.5 + rise, pw, ph);
    if hh.confirm {
        p.hit(z + 11, box_r, Hit::Block);
    }
    p.shadow(z + 9, Rect::new(box_r.x, box_r.y + f.s(18.0), box_r.w, box_r.h), f.s(32.0), f.s(54.0), 0.0, [0.0, 0.0, 0.0, 0.5 * t]);
    p.glass(z + 10, box_r, f.s(32.0), GlassLook::deep(f.u).with_opacity(t));
    let zi = z + 12;
    let cx = box_r.center()[0];
    let ic = Rect::new(cx - f.s(30.0), box_r.y + pad, f.s(60.0), f.s(60.0));
    p.panel(zi, ic, f.s(30.0), [1.0, 1.0, 1.0, 0.1 * t], 0.0, [0.0; 4]);
    let glyph = match act {
        PowerAct::Shutdown => ICON_POWER,
        PowerAct::Suspend => ICON_SLEEP,
        PowerAct::Hibernate => ICON_HIBERNATE,
        PowerAct::Restart => ICON_RESTART,
        PowerAct::WifiOff => "\u{E701}",
    };
    icon(p, zi + 1, "hh.cf.ic", glyph, f.s(26.0), ic.center(), alpha(WHITE, t));
    let ty = ic.bottom() + f.s(18.0);
    p.text_centered(zi, &format!("hh.cf.t.{act:?}"), act.title(), Font::new(DISPLAY, f.s(25.0), 700), [cx, ty + f.s(15.0)], alpha(WHITE, t));
    p.text_wrapped(zi, &format!("hh.cf.b.{act:?}"), act.body(), Font::new(BODY, f.s(15.0), 400), pw - pad * 2.0, [box_r.x + pad, ty + f.s(46.0)], alpha(MUTED, t));

    // Cancelar e a ação; a ação já vem marcada para só confirmar.
    let bh = f.s(52.0);
    let bw = (pw - pad * 2.0 - f.s(12.0)) * 0.5;
    let by = box_r.bottom() - pad - bh;
    let cancel = Rect::new(box_r.x + pad, by, bw, bh);
    let go = Rect::new(cancel.right() + f.s(12.0), by, bw, bh);
    if hh.confirm {
        p.hit(zi + 3, cancel, Hit::ConfirmNo);
        p.hit(zi + 3, go, Hit::ConfirmYes);
    }
    // Os dois são botões: o escolhido fica branco; a ação também cresce um pouco.
    let pick = |i: usize| crate::ui::fx::on(("hh.cf", i), hh.confirm && hh.confirm_sel == i);
    let ln = pick(0).max(hh.lit(Hit::ConfirmNo));
    let ly = pick(1).max(hh.lit(Hit::ConfirmYes));
    p.panel(zi + 1, cancel, bh * 0.5, [1.0, 1.0, 1.0, lerp(0.1, 0.96, ln) * t], 0.0, [0.0; 4]);
    p.text_centered(zi + 2, "hh.cf.no", "Cancelar", Font::new(DISPLAY, f.s(17.0), 700), cancel.center(), ink(ln, t));
    let go = go.scaled(1.0 + 0.06 * ly);
    p.panel(zi + 1, go, bh * 0.5, [1.0, 1.0, 1.0, lerp(0.1, 0.96, ly) * t], 0.0, [0.0; 4]);
    p.text_centered(zi + 2, &format!("hh.cf.go.{act:?}"), act.button(), Font::new(DISPLAY, f.s(17.0), 700), go.center(), ink(ly, t));
}

/// Sem o portátil na tela (Destaque, Grade...): só o painel PrismHub e os avisos por cima.
pub(super) fn draw_overlay(hh: &mut Handheld, p: &mut Painter<'_>) {
    let f = Frame::new(p);
    quick(hh, p, &f);
    toast(hh, p, &f);
}

// ───────────────────────── Splash e avisos ─────────────────────────

fn splash(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame) {
    let t = hh.splash_t.value.clamp(0.0, 1.0);
    if t <= 0.005 {
        return;
    }
    let z = 900;
    p.rect(z, Rect::new(0.0, 0.0, f.w, f.h), 0.0, [0.0, 0.0, 0.0, t]);
    let c = [f.w * 0.5, f.h * 0.5];
    // O gato só entra com a tela já escura.
    let since = hh.launching.as_ref().map_or(0.0, |(_, at)| at.elapsed().as_secs_f32()) - 0.2;
    crate::ui::goo::draw(p, z + 1, [c[0], c[1] - f.s(40.0)], f.s(120.0), since, t * (since / 0.2).clamp(0.0, 1.0), [0.0, 0.0]);
    if let Some((name, _)) = &hh.launching {
        let text = format!("Abrindo {name}");
        p.text_centered(z + 1, "hh.splash", &text, Font::new(DISPLAY, f.s(22.0), 600), [c[0], c[1] + f.s(96.0)], alpha(SOFT, t));
    }
}

/// Segundos do aviso: até quando ele surge e a partir de quando some.
pub(super) const TOAST_IN: f32 = 0.18;
pub(super) const TOAST_OUT: f32 = 2.3;

fn toast(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame) {
    let Some((text, at)) = &hh.toast else { return };
    let age = at.elapsed().as_secs_f32();
    let a = (age / TOAST_IN).min(1.0) * ((2.6 - age) / (2.6 - TOAST_OUT)).clamp(0.0, 1.0);
    let font = Font::new(BODY, f.s(15.0), 500);
    let text = text.clone();
    let l = p.measure("hh.toast", &text, font, 0.0);
    let r = Rect::new(f.w * 0.5 - l.width * 0.5 - f.s(20.0), f.h - f.s(16.0 + 76.0 + 20.0 + 44.0), l.width + f.s(40.0), f.s(44.0));
    p.glass(950, r, r.h * 0.5, GlassLook::deep(f.u).with_opacity(a));
    p.text_centered(953, "hh.toast", &text, font, r.center(), alpha(WHITE, a));
}
