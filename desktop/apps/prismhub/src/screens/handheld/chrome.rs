//! Moldura do modo portátil: topo (marca, abas de plataforma em vidro, status), barra de ações
//! em vidro, folha do jogo, painel rápido, splash de abertura e avisos curtos.

use prism_engine::compositor::{GradientKind, QuadInstance, QuadKind};
use prism_library::Game;

use super::library::Frame;
use super::paint::{alpha, lerp, Font, GlassLook, Painter, Rect, BODY, DISPLAY};
use super::{wide_art, Handheld, Hit, QuickItem, SECTIONS};
use crate::screens::status::{cat_mark, draw_status};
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
    cat_mark(p, z, [left + f.s(24.0), cy], f.s(30.0), WHITE);
    let menu = Rect::new(left - f.s(4.0), top, f.s(56.0), f.s(56.0));
    p.glass(z - 10, menu, menu.h * 0.5, GlassLook::chrome(f.u).with_opacity(0.0));
    p.hit(z + 1, menu, Hit::Menu);
    if hh.cat_focus {
        p.stroke(z + 2, menu, menu.h * 0.5, f.s(2.5), WHITE);
    }

    // Abas de plataforma num trilho de vidro; a pílula branca desliza com mola.
    let font = Font::new(DISPLAY, f.s(17.0), 600);
    let mut x = left + f.s(48.0 + 14.0) + f.s(4.0);
    let mut spans = Vec::with_capacity(hh.tabs.len());
    for (i, (label, _)) in hh.tabs.iter().enumerate() {
        let l = p.measure(&format!("hh.tab.{i}"), label, font, 0.0);
        let w = l.width + f.s(36.0);
        spans.push((x, w));
        x += w + f.s(2.0);
    }
    let rail = Rect::new(left + f.s(62.0), top + f.s(2.0), x - (left + f.s(62.0)) + f.s(2.0), f.s(52.0));
    p.glass(z - 10, rail, rail.h * 0.5, GlassLook::chrome(f.u));
    let tx = hh.tab_x.value.clamp(0.0, (spans.len().max(1) - 1) as f32);
    let (i0, fr) = (tx.floor() as usize, tx.fract());
    if let (Some(a), b) = (spans.get(i0), spans.get(i0 + 1).or(spans.get(i0))) {
        let b = b.unwrap_or(a);
        let sel = Rect::new(lerp(a.0, b.0, fr), rail.y + f.s(4.0), lerp(a.1, b.1, fr), f.s(44.0));
        p.rect(z, sel, sel.h * 0.5, WHITE);
    }
    for (i, (label, _)) in hh.tabs.clone().iter().enumerate() {
        let (sx, w) = spans[i];
        let on = (tx - i as f32).abs() < 0.5;
        let r = Rect::new(sx, rail.y + f.s(4.0), w, f.s(44.0));
        p.text_centered(z + 1, &format!("hh.tab.{i}"), label, font, r.center(), if on { [0.0, 0.0, 0.0, 1.0] } else { MUTED });
        p.hit(z, r, Hit::Tab(i));
    }

    // Botão de estilo: troca Carrossel, Estante e Órbita sem abrir as configurações.
    let sb = Rect::new(rail.right() + f.s(12.0), rail.y, f.s(52.0), rail.h);
    p.glass(z - 10, sb, sb.h * 0.5, GlassLook::chrome(f.u));
    for (k, (dx, dy)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
        let c = sb.center();
        let _ = k;
        p.rect(z + 1, Rect::new(c[0] + dx * f.s(7.0) - f.s(5.0), c[1] + dy * f.s(7.0) - f.s(5.0), f.s(10.0), f.s(10.0)), f.s(3.0), WHITE);
    }
    p.hit(z + 1, sb, Hit::StyleCycle);

    draw_status(p, z, &hh.dev, f.w - left, cy, f.u, SOFT);
}

// ───────────────────────── Barra de ações ─────────────────────────

fn action_bar(hh: &mut Handheld, p: &mut Painter<'_>, games: &[Game], f: &Frame) {
    let Some(g) = hh.focused(games) else { return };
    let z = 280;
    let bar = Rect::new(f.s(20.0), f.h - f.s(16.0 + 76.0), f.w - f.s(40.0), f.s(76.0));
    p.hit(z, bar, Hit::Block);
    p.glass(z - 10, bar, bar.h * 0.5, GlassLook::chrome(f.u));
    let cy = bar.center()[1];

    // Direita: favorito, detalhes, Jogar.
    let play = Rect::new(bar.right() - f.s(12.0) - f.s(150.0), cy - f.s(26.0), f.s(150.0), f.s(52.0));
    let play = play.scaled(if hh.sheet_t.value < 0.05 { hh.press.value.max(0.94) } else { 1.0 });
    p.rect(z, play, play.h * 0.5, WHITE);
    p.text_centered(z + 1, "hh.play", "▶  Jogar", Font::new(DISPLAY, f.s(19.0), 700), play.center(), [0.0, 0.0, 0.0, 1.0]);
    let more = Rect::new(play.x - f.s(10.0 + 52.0), cy - f.s(26.0), f.s(52.0), f.s(52.0));
    p.panel(z, more, more.h * 0.5, [1.0, 1.0, 1.0, 0.08], f.s(1.0), [1.0, 1.0, 1.0, 0.22]);
    for i in -1..=1 {
        let c = more.center();
        p.rect(z + 1, Rect::new(c[0] + i as f32 * f.s(7.0) - f.s(2.2), c[1] - f.s(2.2), f.s(4.4), f.s(4.4)), f.s(2.2), WHITE);
    }
    p.hit(z + 1, play, Hit::Play);
    p.hit(z + 1, more, Hit::More);
    let fav_on = hh.prefs.favorites.contains(&g.id);
    let fav = Rect::new(more.x - f.s(10.0 + 52.0), cy - f.s(26.0), f.s(52.0), f.s(52.0));
    p.panel(z, fav, fav.h * 0.5, [1.0, 1.0, 1.0, 0.08], f.s(1.0), [1.0, 1.0, 1.0, 0.22]);
    p.hit(z + 1, fav, Hit::Fav);
    let star = if fav_on { [1.0, 0.843, 0.416, 1.0] } else { WHITE };
    if let Some(&(full, line)) = crate::ui::star::STARS.get() {
        let h = f.s(11.0) * hh.fav_pop.value;
        let tex = if fav_on { full } else { line };
        let c = [star[0] * star[3], star[1] * star[3], star[2] * star[3], star[3]];
        let q = QuadInstance::new(fav.center(), [h, h], [1.0, 0.0, 0.0, 1.0], 1.0).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color(c);
        p.quad(z + 1, tex, q);
    }

    // Editar o visual do jogo (capa, logo e ícone).
    let edit = Rect::new(fav.x - f.s(10.0 + 52.0), cy - f.s(26.0), f.s(52.0), f.s(52.0));
    p.panel(z, edit, edit.h * 0.5, [1.0, 1.0, 1.0, 0.08], f.s(1.0), [1.0, 1.0, 1.0, 0.22]);
    p.hit(z + 1, edit, Hit::Edit);
    if let Some(&t) = crate::ui::star::PENCIL.get() {
        let h = f.s(11.0);
        let q = QuadInstance::new(edit.center(), [h, h], [1.0, 0.0, 0.0, 1.0], 1.0).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color([1.0; 4]);
        p.quad(z + 1, t, q);
    }

    // Esquerda: nome e a etiqueta de plataforma · loja.
    let name_x = bar.x + f.s(26.0);
    let chip_text = if g.platform.key() == "pc" { g.source.label().to_string() } else { g.platform.label().to_string() }.to_uppercase();
    let chip_font = Font::new(BODY, f.s(11.0), 600).caps(0.14);
    let cl = p.measure("hh.chip", &chip_text, chip_font, 0.0);
    let console_logo = if g.platform.key() == "pc" { None } else { crate::ui::consoles::logo(g.platform.key()) };
    let store_icon: Option<std::path::PathBuf> = None; // loja: só o nome na caixa com borda
    let win_logo = console_logo.is_none() && crate::ui::consoles::is_native_unknown(g);
    let badge_w = if console_logo.is_some() { f.s(64.0) } else if store_icon.is_some() || win_logo { f.s(30.0) } else { cl.width + f.s(14.0) };
    let max_name = (edit.x - name_x - f.s(24.0) - badge_w - f.s(14.0 + 12.0)).max(f.s(80.0));
    let nf = Font::new(DISPLAY, f.s(24.0), 700);
    let nl = p.measure("hh.name", &g.title, nf, 0.0);
    let (nw, nh) = p.text_ellipsis(z, "hh.name", &g.title, nf, max_name, [name_x, cy - nl.height * 0.5], WHITE);
    let _ = nh;
    let bx = name_x + nw.min(max_name) + f.s(12.0);
    if let Some(l) = console_logo {
        // Emulado: só o logo do console, uma vez.
        if let Some(img) = p.image_entry(&l) {
            let box_h = f.s(26.0);
            let ar = img.w as f32 / (img.h as f32).max(1.0);
            let (w, h) = ((box_h * ar).min(badge_w), box_h.min(badge_w / ar));
            p.image_cover(z, &l, Rect::new(bx, cy - h * 0.5, w, h), 0.0, 1.0);
        }
    } else if let Some(ic) = store_icon {
        if let Some(img) = p.image_entry(&ic) {
            let box_h = f.s(26.0);
            let ar = img.w as f32 / (img.h as f32).max(1.0);
            let (w, h) = ((box_h * ar).min(f.s(30.0)), box_h.min(f.s(30.0) / ar));
            p.image_cover(z, &ic, Rect::new(bx, cy - h * 0.5, w, h), 0.0, 1.0);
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
        p.text(z + 1, "hh.chip", &chip_text, chip_font, [chip.x + f.s(7.0), chip.y + f.s(4.0)], [0.77, 0.77, 0.8, 1.0]);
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
        let small = p.image_entry(&path).is_some_and(|i| i.w < 800 || (i.w as f32 / i.h.max(1) as f32) < 1.3);
        if small {
            // Só o ícone do exe: base escura com o ícone em tamanho moderado, sem esticar.
            p.rect(z, hero, radius, alpha([0.035, 0.035, 0.045, 1.0], op));
            let side = hero.h * 0.5;
            p.image_cover(z, &path, Rect::new(hero.center()[0] - side * 0.5, hero.y + hero.h * 0.2, side, side), side * 0.18, op);
        } else {
            p.image_cover(z, &path, hero, radius, op);
        }
    }
    p.gradient(z, Rect::new(hero.x, hero.y, hero.w, hero.h + f.s(2.0)), radius, GradientKind::Linear, alpha([0.0235, 0.0235, 0.027, 1.0], op), [0.0235, 0.0235, 0.027, 0.0], [0.0, -1.0]);

    let inner = ((t - 0.45) / 0.55).clamp(0.0, 1.0);
    if inner <= 0.01 {
        return;
    }
    let zi = z + 2;
    let o = |x: f32, y: f32| [r.x + f.s(x), r.y + f.s(y)];

    // Recolher (B).
    let back = Rect::new(r.x + f.s(24.0), r.y + f.s(22.0), f.s(140.0), f.s(44.0));
    p.panel(zi, back, back.h * 0.5, [0.11, 0.11, 0.133, 0.6 * inner], f.s(1.0), [1.0, 1.0, 1.0, 0.14 * inner]);
    let b = Rect::new(back.x + f.s(8.0), back.y + f.s(8.0), f.s(28.0), f.s(28.0));
    p.stroke(zi + 1, b, f.s(14.0), f.s(1.5), alpha(WHITE, inner));
    p.text_centered(zi + 1, "hh.sh.b", "B", Font::new(BODY, f.s(13.0), 700), b.center(), alpha(WHITE, inner));
    p.hit(zi, back, Hit::SheetBack);
    p.text(zi + 1, "hh.sh.back", "Recolher", Font::new(BODY, f.s(15.0), 500), [b.right() + f.s(8.0), back.center()[1] - f.s(10.0)], alpha(WHITE, inner));

    // Logo do jogo (ou o nome).
    let logo_box = Rect::new(r.x + f.s(40.0), r.y + f.s(250.0), f.s(420.0), f.s(110.0));
    let has_logo = g.art.logo.as_ref().filter(|l| super::is_image(l)).is_some_and(|l| p.image_contain_left_bottom(zi, l, logo_box, inner).is_some());
    if !has_logo {
        let tf = Font::new(DISPLAY, f.s(48.0), 800);
        let l = p.measure("hh.sh.title", &g.title, tf, f.s(700.0));
        p.text_wrapped(zi, "hh.sh.title", &g.title, tf, f.s(700.0), [logo_box.x, logo_box.bottom() - l.height], alpha(WHITE, inner));
    }

    // Jogar + loja.
    let play = Rect::new(o(40.0, 390.0)[0], o(40.0, 390.0)[1], f.s(160.0), f.s(52.0));
    let play_s = play.scaled(if hh.sheet_focus == 0 { hh.press.value } else { 1.0 });
    p.rect(zi, play_s, play.h * 0.5, alpha(WHITE, inner));
    p.text_centered(zi + 1, "hh.sh.play", "▶  Jogar", Font::new(DISPLAY, f.s(19.0), 700), play_s.center(), [0.0, 0.0, 0.0, inner]);
    let store_label = g.source.label().to_string();
    let sf = Font::new(DISPLAY, f.s(17.0), 600);
    let sl = p.measure("hh.sh.store", &store_label, sf, 0.0);
    let store = Rect::new(play.right() + f.s(10.0), play.y, sl.width + f.s(40.0), f.s(52.0));
    p.panel(zi, store, store.h * 0.5, [0.11, 0.11, 0.133, 0.55 * inner], f.s(1.0), [1.0, 1.0, 1.0, 0.14 * inner]);
    p.text_centered(zi + 1, "hh.sh.store", &store_label, sf, store.center(), alpha(WHITE, inner));
    p.hit(zi, play, Hit::SheetPlay);
    p.hit(zi, store, Hit::SheetStore);
    let focused = if hh.sheet_focus == 0 { play } else { store };
    focus_ring(p, zi + 2, focused, focused.h * 0.5, f.u, inner);

    // Seções.
    let secf = Font::new(DISPLAY, f.s(18.0), 600);
    let mut sx = r.x + f.s(40.0);
    let sy = r.y + f.s(466.0);
    for (i, s) in SECTIONS.iter().enumerate() {
        let on = i == hh.section;
        let (w, h) = p.text(zi, &format!("hh.sh.sec.{i}"), s, secf, [sx, sy + f.s(10.0)], alpha(if on { WHITE } else { [0.557, 0.557, 0.588, 1.0] }, inner));
        if on {
            p.rect(zi, Rect::new(sx, sy + f.s(10.0) + h + f.s(8.0), w, f.s(2.0)), 0.0, alpha(WHITE, inner));
        }
        p.hit(zi, Rect::new(sx - f.s(10.0), sy, w + f.s(20.0), h + f.s(28.0)), Hit::Section(i));
        sx += w + f.s(28.0);
    }

    // Painéis: só dados que a biblioteca conhece de verdade.
    let grid = Rect::new(r.x + f.s(40.0), r.y + f.s(534.0), r.w - f.s(80.0), (r.bottom() - f.s(24.0) - (r.y + f.s(534.0))).clamp(f.s(80.0), f.s(190.0)));
    let panels: Vec<(String, String, String)> = if hh.section == 0 {
        let size = g.size.map(|b| format!("{:.1} GB", b as f64 / 1e9)).unwrap_or_else(|| "—".into());
        let folder = g.install_dir.as_ref().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        vec![
            ("Plataforma".into(), g.platform.label().into(), g.source.label().into()),
            ("Tamanho".into(), size, folder),
            ("Engine".into(), g.engine.clone().unwrap_or_else(|| "—".into()), g.signals.first().cloned().unwrap_or_default()),
            (
                "Também em".into(),
                if g.also_in.is_empty() { "Só aqui".into() } else { format!("{} lojas", g.also_in.len()) },
                if hh.prefs.favorites.contains(&g.id) { "Favorito".into() } else { String::new() },
            ),
        ]
    } else {
        vec![(SECTIONS[hh.section].into(), "Em breve".into(), "Ainda não lemos isso deste jogo.".into())]
    };
    let cols = panels.len().max(1) as f32;
    let gap = f.s(14.0);
    let pw = (grid.w - gap * (cols - 1.0)) / cols;
    for (i, (k, v, note)) in panels.iter().enumerate() {
        let pr = Rect::new(grid.x + i as f32 * (pw + gap), grid.y, pw, grid.h);
        p.panel(zi, pr, f.s(18.0), [1.0, 1.0, 1.0, 0.06 * inner], f.s(1.0), [1.0, 1.0, 1.0, 0.14 * inner]);
        p.text(zi + 1, &format!("hh.sh.pk.{i}"), &k.to_uppercase(), Font::new(BODY, f.s(11.0), 600).caps(0.14), [pr.x + f.s(20.0), pr.y + f.s(20.0)], [0.706, 0.706, 0.737, inner]);
        let vf = Font::new(DISPLAY, f.s(if v.chars().count() > 10 { 24.0 } else { 34.0 }), 700);
        let vl = p.measure(&format!("hh.sh.pv.{i}"), v, vf, pr.w - f.s(40.0));
        p.text_wrapped(zi + 1, &format!("hh.sh.pv.{i}"), v, vf, pr.w - f.s(40.0), [pr.x + f.s(20.0), pr.center()[1] - vl.height * 0.5], alpha(WHITE, inner));
        if !note.is_empty() {
            p.text_ellipsis(zi + 1, &format!("hh.sh.pn.{i}"), note, Font::new(BODY, f.s(13.0), 400), pr.w - f.s(40.0), [pr.x + f.s(20.0), pr.bottom() - f.s(36.0)], [0.77, 0.77, 0.8, inner]);
        }
    }
}

// ───────────────────────── Painel rápido ─────────────────────────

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
    p.text(zi, "hh.q.title", "Painel rápido", Font::new(DISPLAY, f.s(22.0), 700), [x0 + f.s(46.0), y + f.s(3.0)], WHITE);
    if let Some(b) = hh.dev.battery {
        let txt = if b.charging {
            format!("{}% · carregando", b.percent)
        } else if b.plugged {
            format!("{}% · na tomada", b.percent)
        } else {
            match b.minutes_left {
                Some(m) => format!("{}% · {} h {:02} min", b.percent, m / 60, m % 60),
                None => format!("{}%", b.percent),
            }
        };
        let bf = Font::new(BODY, f.s(14.0), 500);
        let l = p.measure("hh.q.batt", &txt, bf, 0.0);
        p.text(zi, "hh.q.batt", &txt, bf, [panel.right() - pad - l.width, y + f.s(9.0)], MUTED);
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
            QuickItem::Power => ("Desempenho".into(), hh.dev.power_mode.map(|m| m.label()).unwrap_or("—").into(), true),
            QuickItem::Settings => ("Configurações".into(), "Do PrismHub".into(), false),
            QuickItem::NightLight => ("Luz noturna".into(), "Ajustes do Windows".into(), false),
            _ => continue,
        };
        let r = Rect::new(x0 + (i % 2) as f32 * (tile_w + f.s(10.0)), y + (i / 2) as f32 * f.s(82.0), tile_w, f.s(72.0));
        p.hit(zi, r, Hit::Quick(*item));
        let r = if focus == Some(*item) { r.scaled(hh.press.value) } else { r };
        let (bg, fg) = if on { (WHITE, [0.0, 0.0, 0.0, 1.0]) } else { ([1.0, 1.0, 1.0, 0.06], WHITE) };
        p.panel(zi, r, f.s(20.0), alpha(bg, op), f.s(1.0), [1.0, 1.0, 1.0, 0.16 * op]);
        p.text(zi + 1, &format!("hh.q.t{i}"), &label, Font::new(DISPLAY, f.s(17.0), 700), [r.x + f.s(16.0), r.y + f.s(14.0)], alpha(fg, op));
        p.text_ellipsis(zi + 1, &format!("hh.q.s{i}"), &state, Font::new(BODY, f.s(13.0), 400), r.w - f.s(32.0), [r.x + f.s(16.0), r.y + f.s(40.0)], alpha(fg, 0.75 * op));
        if focus == Some(*item) {
            focus_ring(p, zi + 2, r, f.s(20.0), f.u, op);
        }
    }
    y += f.s(82.0 * 2.0 + 8.0);

    // Volume e brilho.
    for item in items.iter().filter(|x| x.is_slider()) {
        let (label, v) = match item {
            QuickItem::Volume => ("Volume", hh.volume.unwrap_or(0.0)),
            _ => ("Brilho", hh.brightness.unwrap_or(0) as f32 / 100.0),
        };
        let row = Rect::new(x0, y, inner_w, f.s(58.0));
        let lf = Font::new(BODY, f.s(15.0), 500);
        p.text(zi, &format!("hh.q.{label}"), label, lf, [row.x, row.y], SOFT);
        let pct = format!("{}%", (v * 100.0).round() as i32);
        let l = p.measure(&format!("hh.q.{label}.v"), &pct, lf, 0.0);
        p.text(zi, &format!("hh.q.{label}.v"), &pct, lf, [row.right() - l.width, row.y], SOFT);
        let track = Rect::new(row.x, row.y + f.s(36.0), row.w, f.s(6.0));
        p.hit(zi, Rect::new(track.x, row.y, track.w, row.h), Hit::QuickSlider(*item, track.x, track.w));
        p.rect(zi, track, f.s(3.0), [1.0, 1.0, 1.0, 0.18 * op]);
        p.rect(zi, Rect::new(track.x, track.y, track.w * v.clamp(0.0, 1.0), track.h), f.s(3.0), alpha(WHITE, op));
        let knob = Rect::new(track.x + track.w * v.clamp(0.0, 1.0) - f.s(10.0), track.center()[1] - f.s(10.0), f.s(20.0), f.s(20.0));
        p.rect(zi + 1, knob, f.s(10.0), alpha(WHITE, op));
        if focus == Some(*item) {
            focus_ring(p, zi + 2, row.outset(f.s(4.0)), f.s(14.0), f.u, op);
        }
        y += f.s(66.0);
    }

    // Conexão (dados reais no lugar da lista de aparelhos do canvas).
    p.text(zi, "hh.q.conn", "CONEXÃO", Font::new(BODY, f.s(11.0), 600).caps(0.14), [x0, y + f.s(6.0)], [0.604, 0.604, 0.635, op]);
    y += f.s(26.0);
    let rows = [
        ("Rede", net.describe()),
        ("Internet", if net.internet { "Conectado".to_string() } else { "Sem acesso".to_string() }),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let rf = Font::new(BODY, f.s(15.0), 400);
        p.text(zi, &format!("hh.q.rk{i}"), k, rf, [x0, y + f.s(10.0)], alpha(WHITE, op));
        let l = p.measure(&format!("hh.q.rv{i}"), v, rf, 0.0);
        p.text(zi, &format!("hh.q.rv{i}"), v, rf, [x0 + inner_w - l.width.min(inner_w * 0.6), y + f.s(10.0)], [0.706, 0.706, 0.737, op]);
        if i == 0 {
            p.rect(zi, Rect::new(x0, y + f.s(40.0), inner_w, f.s(1.0)), 0.0, [1.0, 1.0, 1.0, 0.08 * op]);
        }
        y += f.s(42.0);
    }

    // Suspender / Desktop / Desligar, presos embaixo.
    let bw = (inner_w - f.s(20.0)) / 3.0;
    let by = panel.bottom() - pad - f.s(52.0);
    let armed = hh.shutdown_armed.is_some();
    for (i, (item, label)) in [(QuickItem::Suspend, "Suspender"), (QuickItem::Desktop, "Desktop"), (QuickItem::Shutdown, if armed { "Confirmar" } else { "Desligar" })]
        .iter()
        .enumerate()
    {
        let r = Rect::new(x0 + i as f32 * (bw + f.s(10.0)), by, bw, f.s(52.0));
        p.hit(zi, r, Hit::Quick(*item));
        let r = if focus == Some(*item) { r.scaled(hh.press.value) } else { r };
        let danger = *item == QuickItem::Shutdown && armed;
        let fill = if danger { [1.0, 0.35, 0.32, 0.85 * op] } else { [1.0, 1.0, 1.0, 0.06 * op] };
        pill_rect(p, zi, &format!("hh.q.b{i}"), r, f.s(16.0), label, Font::new(BODY, f.s(15.0), 600), fill, alpha(WHITE, op), [1.0, 1.0, 1.0, 0.16 * op]);
        if focus == Some(*item) {
            focus_ring(p, zi + 2, r, f.s(16.0), f.u, op);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pill_rect(p: &mut Painter<'_>, z: u32, slot: &str, r: Rect, radius: f32, label: &str, font: Font, fill: [f32; 4], fg: [f32; 4], border: [f32; 4]) {
    p.panel(z, r, radius, fill, 1.0, border);
    p.text_centered(z + 1, slot, label, font, r.center(), fg);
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
    cat_mark(p, z + 1, [c[0], c[1] - f.s(90.0)], f.s(120.0), alpha(WHITE, t));
    // Grade de 3×3 pulsando como o canvas (2,43 s, fases embaralhadas).
    const PHASE: [f32; 9] = [0.0, 1.35, 0.54, 1.89, 1.08, 2.16, 0.27, 1.62, 0.81];
    let cell = f.s(44.0) / 100.0;
    let origin = [c[0] - f.s(22.0), c[1] + f.s(10.0)];
    for (i, ph) in PHASE.iter().enumerate() {
        let k = ((hh.clock + ph) % 2.43) / 2.43;
        let a = if k < 0.4 { lerp(0.1, 1.0, k / 0.4) } else { lerp(1.0, 0.1, (k - 0.4) / 0.6) };
        let (cx, cy) = ((i % 3) as f32, (i / 3) as f32);
        let r = Rect::new(origin[0] + (11.0 + cx * 30.0) * cell, origin[1] + (11.0 + cy * 30.0) * cell, 18.0 * cell, 18.0 * cell);
        p.rect(z + 1, r, 6.0 * cell, alpha(WHITE, a * t));
    }
    if let Some((name, _)) = &hh.launching {
        let text = format!("Abrindo {name}");
        p.text_centered(z + 1, "hh.splash", &text, Font::new(DISPLAY, f.s(22.0), 600), [c[0], c[1] + f.s(96.0)], alpha(SOFT, t));
    }
}

fn toast(hh: &mut Handheld, p: &mut Painter<'_>, f: &Frame) {
    let Some((text, at)) = &hh.toast else { return };
    let age = at.elapsed().as_secs_f32();
    let a = (age / 0.18).min(1.0) * ((2.6 - age) / 0.3).clamp(0.0, 1.0);
    let font = Font::new(BODY, f.s(15.0), 500);
    let text = text.clone();
    let l = p.measure("hh.toast", &text, font, 0.0);
    let r = Rect::new(f.w * 0.5 - l.width * 0.5 - f.s(20.0), f.h - f.s(16.0 + 76.0 + 20.0 + 44.0), l.width + f.s(40.0), f.s(44.0));
    p.glass(950, r, r.h * 0.5, GlassLook::deep(f.u).with_opacity(a));
    p.text_centered(953, "hh.toast", &text, font, r.center(), alpha(WHITE, a));
}
