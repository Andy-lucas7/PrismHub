//! Card "Voltar ao jogo" no canto superior direito do hub, enquanto o jogo deixado pela
//! sobreposição continua aberto: borda pulsando em bloom, play para retomar e X para fechar.
//! Fica no cabeçalho, ao lado da rede e da hora. No controle, R3 volta e L3 fecha direto (R e
//! Delete no teclado); o foco também chega pelas setas (acima do cabeçalho) ou por Guide/H.

use std::time::Instant;

use prism_library::Game;
use nivra::GlassLook;
use prism_ui::input::{hint, NavAction};
use prism_ui::Direction;

use crate::overlay::sys;
use crate::ui::paint::*;

/// O programa que ficou aberto atrás do hub.
pub struct Running {
    pub hwnd: isize,
    pub title: String,
    pub game: Option<Game>,
}

const PLAY: usize = 0;
const CLOSE: usize = 1;

#[derive(Default)]
pub struct ResumeCard {
    running: Option<Running>,
    /// Botão em foco (teclado/controle).
    focus: Option<usize>,
    hover: Option<usize>,
    pressed: Option<usize>,
    /// O X pede um segundo aperto, como o "Sair do jogo".
    confirm: bool,
    /// Onde o card e os dois botões foram desenhados (vazio = fora da tela).
    card: Option<(Rect, [Rect; 2])>,
    since: Option<Instant>,
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

impl ResumeCard {
    pub fn set(&mut self, running: Running, focus: bool) {
        self.running = Some(running);
        self.focus = focus.then_some(PLAY);
        self.confirm = false;
        self.since = Some(Instant::now());
    }

    pub fn focused(&self) -> bool {
        self.card.is_some() && self.focus.is_some()
    }

    /// O card está na tela (a borda pulsa: pede quadros).
    pub fn visible(&self) -> bool {
        self.card.is_some()
    }

    pub fn take_focus(&mut self) {
        self.focus = Some(PLAY);
    }

    fn activate(&mut self, button: usize) {
        let Some(hwnd) = self.running.as_ref().map(|r| r.hwnd) else { return };
        if button == PLAY {
            self.confirm = false;
            self.focus = None;
            sys::focus_window(hwnd);
        } else if self.confirm {
            self.confirm = false;
            sys::close_window(hwnd);
        } else {
            self.confirm = true;
        }
    }

    /// `true` = a ação era do card.
    pub fn nav(&mut self, a: NavAction) -> bool {
        if self.card.is_none() {
            return false;
        }
        // Botões próprios: valem com ou sem foco.
        match a {
            NavAction::Resume => {
                self.activate(PLAY);
                return true;
            }
            NavAction::Dismiss => {
                self.activate(CLOSE);
                return true;
            }
            _ => {}
        }
        let Some(f) = self.focus else {
            if a == NavAction::Home {
                self.focus = Some(PLAY);
                return true;
            }
            self.confirm = false;
            return false;
        };
        match a {
            NavAction::Move(Direction::Left) if f == CLOSE => (self.focus, self.confirm) = (Some(PLAY), false),
            NavAction::Move(Direction::Left) => (self.focus, self.confirm) = (None, false),
            NavAction::Move(Direction::Right) => self.focus = Some(CLOSE),
            NavAction::Confirm => self.activate(f),
            NavAction::Back if self.confirm => self.confirm = false,
            NavAction::Back | NavAction::Move(Direction::Down) => (self.focus, self.confirm) = (None, false),
            NavAction::Home => {
                self.focus = None;
                return false;
            }
            _ => {}
        }
        true
    }

    /// Mouse/toque apertado. `true` = caiu no card (o hub por baixo não vê).
    pub fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        let Some((card, buttons)) = self.card else { return false };
        self.pressed = buttons.iter().position(|r| inside(*r, x, y));
        inside(card, x, y)
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        let Some((card, buttons)) = self.card else { return false };
        self.hover = buttons.iter().position(|r| inside(*r, x, y));
        inside(card, x, y)
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        let Some((card, buttons)) = self.card else { return false };
        if let Some(i) = self.pressed.take() {
            if inside(buttons[i], x, y) {
                self.activate(i);
            }
            return true;
        }
        inside(card, x, y)
    }

    /// Desenha se o programa ainda está aberto e nada cobre o hub. `anchor` = onde começam a
    /// rede e a hora no cabeçalho (x, centro y, unidade), em px.
    pub fn draw(&mut self, p: &mut Painter, z: u32, anchor: (f32, f32, f32), free: bool) {
        self.card = None;
        if self.running.as_ref().is_some_and(|r| !sys::window_alive(r.hwnd)) {
            self.running = None;
            self.focus = None;
        }
        let (Some(run), true) = (&self.running, free) else { return };
        let (right, cy, u) = anchor;
        if u <= 0.0 {
            return;
        }
        let t = self.since.map_or(0.0, |i| i.elapsed().as_secs_f32());
        // Entra com fade; o pulso é uma respiração de 1,8 s.
        let e = 1.0 - (1.0 - (t / 0.28).min(1.0)).powi(3);
        let pulse = 0.5 - 0.5 * (t * std::f32::consts::TAU / 1.8).cos();
        let (w, h) = (380.0 * u, 64.0 * u);
        let r = Rect::new(right - 20.0 * u - w, cy - h * 0.5, w, h);
        let radius = 20.0 * u;

        // Bloom suave pulsando em volta (sem contorno).
        p.shadow(z, r, radius, 22.0 * u, 0.0, white((0.10 + 0.22 * pulse) * e));
        // Vidro fosco: blur do que está atrás (raio médio, para as formas continuarem legíveis),
        // véu branco quase transparente e uma luz leve de cima para baixo.
        let look = GlassLook { blur: 22.0 * u * e, veil: 0.30, tint: [1.0; 3], saturation: 1.45, brightness: 1.12, opacity: e, ..GlassLook::default() };
        if !p.glass_plate(z + 1, r, radius, look) {
            p.rect(z + 1, r, radius, rgba(0.22, 0.23, 0.26, 0.9 * e));
        }
        p.gradient(z + 2, r, radius, white(0.18 * e), white(0.04 * e), [0.45, 0.89]);

        let pic = Rect::new(r.x + 10.0 * u, r.y + 10.0 * u, 44.0 * u, 44.0 * u);
        p.rect(z + 3, pic, 12.0 * u, white(0.10));
        let drawn = run.game.as_ref().is_some_and(|g| match crate::ui::edit::card_art(g) {
            Some((back, logo)) => {
                let ok = p.image_cover(z + 4, back, pic, 12.0 * u, 0.6 * e);
                let inner = Rect::new(pic.x + pic.w * 0.04, pic.y + pic.h * 0.12, pic.w * 0.92, pic.h * 0.76);
                p.image_contain(z + 5, logo, inner, e);
                ok
            }
            None => crate::ui::edit::draw_picture(p, z + 4, g, pic, 12.0 * u),
        });
        if !drawn {
            p.icon(z + 4, "resume.pad", ic::GAME, 22.0 * u, TEXT, pic.x + pic.w * 0.5, pic.y + pic.h * 0.5);
        }
        let x = pic.right() + 12.0 * u;
        p.text(z + 4, "resume.t", if self.confirm { "Fechar o jogo?" } else { "Voltar ao jogo" }, Txt::new(16.0 * u, 700, TEXT), x, r.y + 12.0 * u);
        let sub = if self.confirm { format!("{} de novo", hint(NavAction::Dismiss)) } else { ellipsize(&run.title, 20) };
        p.text(z + 4, "resume.s", &sub, Txt::new(12.0 * u, 500, white(0.92)), x, r.y + 36.0 * u);

        // Dois botões redondos no centro do card (alinhados à capa), a tecla num selo no canto.
        let d = 34.0 * u;
        let close = Rect::new(r.right() - 16.0 * u - d, r.y + (h - d) * 0.5, d, d);
        let play = Rect::new(close.x - 20.0 * u - d, close.y, d, d);
        for (i, (b, action)) in [(play, NavAction::Resume), (close, NavAction::Dismiss)].into_iter().enumerate() {
            let on = self.focus == Some(i) || self.hover == Some(i) || (i == CLOSE && self.confirm);
            // Apertável: translúcido parado, branco no foco ou no mouse.
            let lit = crate::ui::fx::on(("resume.b", i), on);
            if self.focus == Some(i) {
                crate::ui::fx::mark_focus(b);
            }
            p.rect(z + 3, b, d * 0.5, white((0.28 + 0.72 * lit) * e));
            let fg = crate::ui::fx::mix(TEXT, BLACK, lit);
            let (bx, by) = (b.x + d * 0.5, b.y + d * 0.5);
            if i == PLAY {
                static PLAY_PNG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
                let file = PLAY_PNG.get_or_init(|| crate::screens::status::icon_file("play.png", include_bytes!("../../assets/icons/play.png")));
                let side = 20.0 * u;
                let pen: &mut nivra::Painter = p;
                pen.image_contain(z + 4, file, Rect::new(bx - side * 0.5, by - side * 0.5, side, side), [0.5, 0.5], [fg[0], fg[1], fg[2], fg[3] * e]);
            } else {
                // Duas barras cruzadas: cheias e exatamente no centro.
                let bar = Rect::new(bx - 7.5 * u, by - 1.5 * u, 15.0 * u, 3.0 * u);
                p.rect_rot(z + 4, bar, 1.5 * u, fg, std::f32::consts::FRAC_PI_4);
                p.rect_rot(z + 4, bar, 1.5 * u, fg, -std::f32::consts::FRAC_PI_4);
            }
            let slot = format!("resume.k{i}");
            let st = Txt::new(10.0 * u, 700, white(0.95 * e));
            let (tw, th) = p.measure(&slot, hint(action), st);
            let bw = (tw + 8.0 * u).max(16.0 * u);
            let badge = Rect::new(b.right() - bw * 0.5, b.bottom() - 10.0 * u, bw, 16.0 * u);
            p.rect(z + 5, badge, 5.0 * u, rgba(0.10, 0.11, 0.13, 0.92 * e));
            p.text(z + 6, &slot, hint(action), st, badge.x + (bw - tw) * 0.5, badge.y + (badge.h - th) * 0.5);
        }
        self.card = Some((r, [play, close]));
    }
}
