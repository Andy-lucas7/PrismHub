//! O gato no hub: a entrada (igual à do Android), o gato da splash ao abrir um jogo e o
//! tutorial de 4 passos na primeira vez. Tudo desenhado no palco da frente, por cima das telas.

use std::path::PathBuf;

use prism_cat::intro::{PHRASES, REVEAL_STOPS};
use prism_cat::{title_font_px, Cat, CatAssets, CatMode, CatPlacement, HeroIntro, Tutorial, TutorialTarget};
use nivra::compositor::{GradientKind, QuadInstance, QuadKind, TextureId};
use prism_ui::input::NavAction;

use super::tv::paint::{Anchor, Painter, R};

const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
/// Camada do gato: acima de tudo (telas do hub < 2000).
pub const CAT_Z: u32 = 4000;
const TITLE_FONT: &str = "Outfit";

/// O que a camada pede ao app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CatOut {
    None,
    /// A entrada terminou: o hub está na tela.
    Entered,
}

pub struct CatLayer {
    assets: Option<CatAssets>,
    intro: Option<HeroIntro>,
    /// A entrada ainda não passou: ela nasce na primeira vez que a janela aparece.
    intro_pending: bool,
    loading: Cat,
    guide: Cat,
    /// Gato decorativo da primeira abertura.
    badge: Cat,
    badge_on: bool,
    tutorial: Option<Tutorial>,
    /// O tutorial começa quando a entrada e a primeira abertura terminam.
    tutorial_pending: bool,
    t: f32,
}

impl CatLayer {
    /// O device foi recriado.
    pub fn set_assets(&mut self, assets: Option<CatAssets>) {
        self.assets = assets;
    }

    /// A janela está à vista: começa a entrada, uma vez por execução do app.
    pub fn begin_intro(&mut self) {
        if self.assets.is_some() && std::mem::take(&mut self.intro_pending) {
            self.start_intro();
        }
    }

    pub fn new() -> Self {
        Self {
            assets: None,
            intro: None,
            intro_pending: true,
            loading: Cat::new(CatMode::Loading),
            guide: Cat::new(CatMode::Guide),
            badge: Cat::new(CatMode::Loading),
            badge_on: false,
            tutorial: None,
            tutorial_pending: !tutorial_done_path().is_some_and(|p| p.exists()),
            t: 0.0,
        }
    }

    fn start_intro(&mut self) {
        // O som é gerado numa thread (alguns ms) e toca junto com a entrada.
        let _ = std::thread::Builder::new().name("prismhub-intro-sound".into()).spawn(|| {
            let prefs = crate::screens::handheld::prefs::Prefs::load();
            if prefs.sound != prism_cat::sound::Theme::Off {
                prism_cat::sound::play_intro_gain(prefs.sound_volume * 1.5);
            }
        });
        let mut hero = HeroIntro::new();
        hero.set_phrase(next_phrase());
        self.intro = Some(hero);
    }

    /// A entrada está na tela (fica com toda a entrada).
    pub fn intro_active(&self) -> bool {
        self.intro.is_some()
    }

    pub fn tutorial_active(&self) -> bool {
        self.tutorial.is_some()
    }

    /// Abre o tutorial (F1 ou na primeira vez, quando nada mais está aberto).
    pub fn open_tutorial(&mut self) {
        if self.assets.is_some() && self.tutorial.is_none() {
            self.tutorial = Some(Tutorial::new());
            self.guide = Cat::new(CatMode::Guide);
        }
    }

    /// Primeira vez: abre o tutorial assim que o hub estiver livre.
    pub fn maybe_start_tutorial(&mut self, hub_free: bool) {
        if self.tutorial_pending && hub_free && self.intro.is_none() && self.tutorial.is_none() {
            self.tutorial_pending = false;
            self.open_tutorial();
        }
    }

    /// Ação do controle/teclado. `true` = a camada usou a ação.
    pub fn action(&mut self, a: NavAction) -> (bool, CatOut) {
        if let Some(hero) = &mut self.intro {
            // Qualquer botão pula a animação e entra (como no toque do Android).
            if hero.enter() {
                prism_cat::sound::stop();
            }
            return (true, CatOut::None);
        }
        if let Some(tut) = &mut self.tutorial {
            match a {
                NavAction::Confirm | NavAction::Move(prism_ui::Direction::Right) => tut.next(&mut self.guide),
                NavAction::Back | NavAction::Move(prism_ui::Direction::Left) => tut.back(&mut self.guide),
                _ => {}
            }
            if tut.is_done() {
                self.tutorial = None;
                if let Some(p) = tutorial_done_path() {
                    if let Some(dir) = p.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(p, b"1");
                }
            }
            return (true, CatOut::None);
        }
        (false, CatOut::None)
    }

    /// Analógico/dedo puxando as luzes da entrada (−1..1).
    pub fn pull(&mut self, x: f32, y: f32) {
        if let Some(h) = &mut self.intro {
            h.pull_lights(x, y);
        }
    }

    /// Clique em coordenadas do desenho (1920×1080 lógico). Na entrada, qualquer clique pula a
    /// animação e entra. No tutorial: "Pular"/"Voltar", "Começar"/"Próximo" e o gato têm cada
    /// um o seu clique; fora deles nada acontece.
    pub fn click(&mut self, x: f32, y: f32, design_w: f32) -> bool {
        if self.intro.is_some() {
            self.action(NavAction::Confirm);
            return true;
        }
        if self.tutorial.is_some() {
            let (_, next, back) = tut_rects(design_w);
            if next.contains(x, y) {
                self.action(NavAction::Confirm);
            } else if back.contains(x, y) {
                self.action(NavAction::Back);
            } else if self.assets.is_some() {
                let place = guide_place(1080);
                if CatAssets::hit(place, &self.guide.pose(), [x, y]) {
                    self.guide.poke();
                }
            }
            return true;
        }
        false
    }

    /// Liga/desliga o gato decorativo da primeira abertura.
    pub fn set_badge(&mut self, on: bool) {
        self.badge_on = on;
    }

    /// Desenha o gato decorativo (centro e altura em px de tela) no canvas dado.
    pub fn draw_badge(&self, canvas: &mut nivra::compositor::Canvas, z: u32, center: [f32; 2], height: f32) {
        if let Some(a) = &self.assets {
            a.draw(canvas, z, CatPlacement::centered(center, height), &self.badge.pose());
        }
    }

    /// Avança o tempo. `(movendo, saída)`.
    pub fn update(&mut self, dt: f32, splash_alpha: f32) -> (bool, CatOut) {
        self.t += dt;
        let mut out = CatOut::None;
        let mut moving = false;
        if let Some(h) = &mut self.intro {
            h.update(dt);
            moving = true;
            if h.entered() {
                self.intro = None;
                out = CatOut::Entered;
            }
        }
        if splash_alpha > 0.001 {
            self.loading.update(dt);
            moving = true;
        }
        if self.badge_on {
            self.badge.update(dt);
            moving = true;
        }
        if let Some(tut) = &self.tutorial {
            let target = tutorial_target_design(tut.target());
            let place = guide_place(1080);
            let aim = target.map(|p| place.to_units(p));
            tut.aim(&mut self.guide, aim);
            self.guide.update(dt);
            moving = true;
        }
        (moving, out)
    }

    /// Desenha por cima do hub. `scene` = textura do hub (para o portal da entrada revelar).
    pub fn draw(&mut self, p: &mut Painter, scene: Option<TextureId>, splash_alpha: f32) {
        let Some(assets) = self.assets.as_ref() else { return };
        let vp = p.viewport;
        let (vw, vh) = (vp.0 as f32, vp.1 as f32);

        if let Some(hero) = &self.intro {
            let font_px = title_font_px(vp.1);
            let title = p.text_px("cat.title", "PrismHub", TITLE_FONT, font_px, 200, -0.012);
            let tsize = title.map_or([font_px * 4.0, font_px], |(_, l)| [l.width, l.height]);
            let frame = hero.frame(vp, tsize);
            // Fundo preto da entrada; o portal abre um círculo com o hub por baixo.
            let full = QuadInstance::new([vw * 0.5, vh * 0.5], [vw * 0.5, vh * 0.5], IDENTITY, 1.0).color([0.0, 0.0, 0.0, 1.0]);
            p.push(CAT_Z, TextureId::WHITE, full);
            let fade = frame.portal.map_or(1.0, |r| (1.0 - r / (vw.hypot(vh) * 0.5)).clamp(0.0, 1.0));
            if let (Some(r), Some(scene)) = (frame.portal, scene) {
                let c = frame.portal_center;
                let uv = [(c[0] - r) / vw, (c[1] - r) / vh, (c[0] + r) / vw, (c[1] + r) / vh];
                let q = QuadInstance::new(c, [r, r], IDENTITY, 1.0).kind(QuadKind::Texture).uv(uv).radius(r).color([1.0; 4]);
                p.push(CAT_Z + 1, scene, q);
            }
            if fade > 0.01 {
                hero.draw(p.canvas, assets, CAT_Z + 2, vp, &frame);
                let tl = frame.title;
                if let Some((id, l)) = title {
                    if tl.opacity > 0.0 {
                        let (qw, qh) = (l.quad_width * tl.scale, l.quad_height * tl.scale);
                        let c = [tl.left + qw * 0.5, tl.top + qh * 0.5];
                        let mid = (tl.reveal_x[0] + tl.reveal_x[1]) * 0.5;
                        let tint = if mid > l.width * 1.05 { REVEAL_STOPS[0].1 } else { REVEAL_STOPS[2].1 };
                        let a = tl.opacity * fade;
                        let q = QuadInstance::new(c, [qw * 0.5, qh * 0.5], IDENTITY, 1.0)
                            .kind(QuadKind::Mask)
                            .color([1.0, 1.0, 1.0, a])
                            .gradient(GradientKind::Linear, [tint[0], tint[1], tint[2], a], [1.0, 0.0])
                            .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]]);
                        p.push(CAT_Z + 8, id, q);
                    }
                }
                let tg = frame.tagline;
                if tg.opacity > 0.0 {
                    let (quote, who) = PHRASES[tg.phrase];
                    let a = tg.opacity * fade;
                    if let Some((id, l)) = p.text_px("cat.quote", &format!("\u{201C}{quote}\u{201D}"), TITLE_FONT, font_px * 0.3, 300, 0.0) {
                        p.push(CAT_Z + 8, id, mask_quad(tg.center, &l, [1.0, 1.0, 1.0, 0.9 * a]));
                    }
                    if let Some((id, l)) = p.text_px("cat.who", &format!("\u{2014} {who}"), "Inter", font_px * 0.2, 500, 0.16) {
                        p.push(CAT_Z + 8, id, mask_quad([tg.center[0], tg.center[1] + font_px * 0.5], &l, [1.0, 1.0, 1.0, 0.6 * a]));
                    }
                }
                if frame.skip_hint_opacity > 0.0 {
                    let s = vh / 1080.0;
                    if let Some((id, l)) = p.text_px("cat.skip", "Qualquer botão pula", "Inter", 14.0 * s, 500, 0.0) {
                        p.push(CAT_Z + 8, id, mask_quad([vw * 0.5, vh - 48.0 * s], &l, [1.0, 1.0, 1.0, 0.5 * frame.skip_hint_opacity * fade]));
                    }
                }
            }
            return;
        }

        // Gato da splash (ao abrir um jogo): acima do nome, junto da grade de luzes.
        if splash_alpha > 0.001 {
            let k = p.k;
            let place = CatPlacement::loading([p.w * 0.5 * k, 330.0 * k], vp.1);
            let mut pose = self.loading.pose();
            pose.opacity *= splash_alpha;
            assets.draw(p.canvas, CAT_Z, place, &pose);
        }

        // Tutorial: cartão de vidro escuro embaixo, o gato guia ao lado e o destaque.
        if let Some(tut) = &self.tutorial {
            let k = p.k;
            let (card, next, back) = tut_rects(p.w);
            let full = R::new(0.0, 0.0, p.w, p.h);
            p.rect(CAT_Z, full, 0.0, [0.0, 0.0, 0.0, 0.45]);
            if let Some(t) = tutorial_target_rect(tut.target(), p.w) {
                p.stroke(CAT_Z + 1, t, 22.0, 3.0, [1.0, 1.0, 1.0, 0.95]);
            }
            p.rect(CAT_Z + 1, card, 28.0, [0.07, 0.07, 0.086, 0.94]);
            p.stroke(CAT_Z + 2, card, 28.0, 1.0, [1.0, 1.0, 1.0, 0.14]);
            p.text(CAT_Z + 2, "cat.tut.count", &tut.counter(), "Inter", 15.0, 600, card.x + 36.0, card.y + 30.0, Anchor::Start, [1.0, 1.0, 1.0, 0.55], 0.0);
            p.text(CAT_Z + 2, "cat.tut.text", tut.text(), TITLE_FONT, 26.0, 500, card.x + 36.0, card.y + 62.0, Anchor::Start, [1.0; 4], card.w - 72.0);
            // Botões: voltar/pular (contorno) e próximo (branco).
            p.rect(CAT_Z + 2, next, 26.0, [1.0; 4]);
            p.text(CAT_Z + 3, "cat.tut.next", tut.next_label(), TITLE_FONT, 19.0, 700, next.x + next.w * 0.5, next.y + 14.0, Anchor::Center, [0.0, 0.0, 0.0, 1.0], 0.0);
            p.stroke(CAT_Z + 2, back, 26.0, 1.0, [1.0, 1.0, 1.0, 0.4]);
            p.text(CAT_Z + 3, "cat.tut.back", tut.back_label(), TITLE_FONT, 19.0, 600, back.x + back.w * 0.5, back.y + 14.0, Anchor::Center, [1.0; 4], 0.0);
            let place = guide_place_px(k);
            let mut pose = self.guide.pose();
            pose.halo_opacity = 0.0;
            assets.draw(p.canvas, CAT_Z + 3, place, &pose);
        }
    }
}

/// A frase desta abertura; a próxima abertura mostra a seguinte.
fn next_phrase() -> usize {
    let Some(path) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("PrismHub").join("intro.phrase")) else { return 0 };
    let i = std::fs::read_to_string(&path).ok().and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(0) % PHRASES.len();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, ((i + 1) % PHRASES.len()).to_string());
    i
}

/// Cartão do tutorial e seus dois botões (design 1920×1080).
fn tut_rects(w: f32) -> (R, R, R) {
    let card = R::new(w * 0.5 - 380.0, 760.0, 760.0, 220.0);
    let next = R::new(card.x + card.w - 36.0 - 170.0, card.y + card.h - 36.0 - 52.0, 170.0, 52.0);
    let back = R::new(next.x - 16.0 - 150.0, next.y, 150.0, 52.0);
    (card, next, back)
}

fn mask_quad(center: [f32; 2], l: &nivra::text::TextLayout, color: [f32; 4]) -> QuadInstance {
    QuadInstance::new(center, [l.quad_width * 0.5, l.quad_height * 0.5], IDENTITY, 1.0)
        .kind(QuadKind::Mask)
        .color(color)
        .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]])
}

/// Gato guia à esquerda do cartão (design 1920×1080).
fn guide_place(vh: u32) -> CatPlacement {
    CatPlacement::guide([400.0, 850.0], vh)
}

fn guide_place_px(k: f32) -> CatPlacement {
    CatPlacement::centered([400.0 * k, 850.0 * k], 250.0 * k)
}

/// Onde fica cada coisa do modo tela (design 1920×1080), para o destaque do tutorial.
fn tutorial_target_rect(t: TutorialTarget, w: f32) -> Option<R> {
    match t {
        TutorialTarget::None => None,
        TutorialTarget::GameRow => Some(R::new(80.0, 138.0, w - 160.0, 160.0)),
        TutorialTarget::PlatformTabs => Some(R::new(150.0, 44.0, 520.0, 64.0)),
        TutorialTarget::PlayButtons => Some(R::new(84.0, 848.0, 380.0, 92.0)),
        TutorialTarget::QuickMenu => Some(R::new(72.0, 40.0, 72.0, 72.0)),
    }
}

fn tutorial_target_design(t: TutorialTarget) -> Option<[f32; 2]> {
    tutorial_target_rect(t, 1920.0).map(|r| [r.x + r.w * 0.5, r.y + r.h * 0.5])
}

/// Marca de "tutorial visto" em %LOCALAPPDATA%\PrismHub.
fn tutorial_done_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("PrismHub").join("tutorial.done"))
}
