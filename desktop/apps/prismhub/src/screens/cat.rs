//! O gato no hub: a entrada (igual à do Android), o gato da splash ao abrir um jogo e o
//! tutorial na primeira vez. Tudo desenhado no palco da frente, por cima das telas.

use std::path::PathBuf;

use prism_cat::intro::{PHRASES, REVEAL_STOPS};
use prism_cat::tutorial::{Available, Button, Device, Glyphs, Response, Step, World};
use prism_cat::{title_font_px, Cat, CatAssets, CatMode, CatPlacement, HeroIntro, Tutorial};
use nivra::compositor::{GradientKind, QuadInstance, QuadKind, TextureId};
use prism_ui::input::NavAction;

mod coach;

use super::tv::paint::{Painter, R};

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
    coach: coach::Coach,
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
            coach: coach::Coach::new(),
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

    pub fn tutorial_step(&self) -> Option<Step> {
        self.tutorial.as_ref().map(Tutorial::step)
    }

    /// Abre o tutorial (F1 ou na primeira vez, quando nada mais está aberto).
    pub fn open_tutorial(&mut self, have: Available) {
        if self.assets.is_some() && self.tutorial.is_none() {
            self.tutorial = Some(Tutorial::new(have));
            self.coach = coach::Coach::new();
            self.guide = Cat::new(CatMode::Guide);
        }
    }

    /// Primeira vez: abre o tutorial assim que o hub estiver livre.
    pub fn maybe_start_tutorial(&mut self, have: Available) {
        if self.tutorial_pending && self.intro.is_none() && self.tutorial.is_none() && self.assets.is_some() {
            self.tutorial_pending = false;
            self.open_tutorial(have);
        }
    }

    pub fn tutorial_button(&mut self, b: Button, vertical: bool) -> Response {
        let Some(t) = &mut self.tutorial else { return Response::Pass };
        let out = t.button(b, vertical, &mut self.guide);
        self.close_if_done();
        out
    }

    pub fn tutorial_observe(&mut self, world: World, dt: f32) {
        if let Some(t) = &mut self.tutorial {
            t.observe(world, dt, &mut self.guide);
            self.close_if_done();
        }
    }

    /// Fim (concluído ou pulado): fecha e marca como visto.
    fn close_if_done(&mut self) {
        if !self.tutorial.as_ref().is_some_and(Tutorial::is_done) {
            return;
        }
        self.tutorial = None;
        if let Some(p) = tutorial_done_path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, b"1");
        }
    }

    /// Ação do controle/teclado durante a entrada. `true` = a camada usou a ação.
    pub fn action(&mut self, _: NavAction) -> bool {
        let Some(hero) = &mut self.intro else { return false };
        // Qualquer botão pula a animação e entra (como no toque do Android).
        if hero.enter() {
            prism_cat::sound::stop();
        }
        true
    }

    /// Analógico/dedo puxando as luzes da entrada (−1..1).
    pub fn pull(&mut self, x: f32, y: f32) {
        if let Some(h) = &mut self.intro {
            h.pull_lights(x, y);
        }
    }

    /// Clique em coordenadas do desenho. Na entrada, qualquer clique pula a animação. No
    /// tutorial, os botões do cartão e o gato; fora deles nada acontece.
    pub fn click(&mut self, x: f32, y: f32) -> bool {
        if self.intro.is_some() {
            self.action(NavAction::Confirm);
            return true;
        }
        let Some(t) = &mut self.tutorial else { return false };
        match self.coach.button_at(x, y) {
            Some(coach::Press::Next) => t.next(&mut self.guide),
            Some(coach::Press::Back) => t.back(&mut self.guide),
            Some(coach::Press::Skip) => t.skip(),
            None => {
                if self.assets.is_some() && CatAssets::hit(self.coach.cat_place(1.0), &self.guide.pose(), [x, y]) {
                    self.guide.poke();
                }
            }
        }
        self.close_if_done();
        true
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
        if self.tutorial.is_some() {
            self.coach.step(dt, &mut self.guide);
            self.guide.update(dt);
            moving = true;
        }
        (moving, out)
    }

    /// Desenha por cima do hub. `scene` = textura do hub (para o portal da entrada revelar).
    pub fn draw(&mut self, p: &mut Painter, scene: Option<TextureId>, splash_alpha: f32, anchor: Option<R>, (device, glyphs): (Device, Glyphs)) {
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

        if let Some(tut) = &self.tutorial {
            self.coach.draw(p, tut, anchor, device, glyphs);
            let mut pose = self.guide.pose();
            pose.halo_opacity = 0.0;
            pose.opacity *= self.coach.opacity();
            let place = self.coach.cat_place(p.k);
            assets.draw(p.canvas, CAT_Z + 4, place, &pose);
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

fn mask_quad(center: [f32; 2], l: &nivra::text::TextLayout, color: [f32; 4]) -> QuadInstance {
    QuadInstance::new(center, [l.quad_width * 0.5, l.quad_height * 0.5], IDENTITY, 1.0)
        .kind(QuadKind::Mask)
        .color(color)
        .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]])
}

/// Marca de "tutorial visto" em %LOCALAPPDATA%\PrismHub.
fn tutorial_done_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("PrismHub").join("tutorial.done"))
}
