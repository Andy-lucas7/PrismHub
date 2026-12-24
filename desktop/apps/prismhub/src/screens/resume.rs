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
        let (w, h) = (400.0 * u, 56.0 * u);
        let r = Rect::new(right - 20.0 * u - w, cy - h * 0.5, w, h);
        let radius = 18.0 * u;

        // Bloom: anéis cada vez maiores e mais fracos em volta da borda.
        const RINGS: u32 = 8;
        for i in 1..=RINGS {
            let o = i as f32 * 1.3 * u;
            let fall = 1.0 - i as f32 / (RINGS + 1) as f32;
            let a = (0.03 + 0.12 * pulse) * fall * fall * e;
            let rr = Rect::new(r.x - o, r.y - o, r.w + 2.0 * o, r.h + 2.0 * o);
            p.panel(z, rr, radius + o, [0.0; 4], 1.5 * u, white(a));
        }
        // Vidro fosco: blur de verdade do que está atrás, véu branco quase transparente e uma luz
        // ampla e difusa de cima para baixo.
        let look = GlassLook { blur: 40.0 * u * e, veil: 0.10, tint: [1.0; 3], saturation: 1.35, brightness: 1.15, opacity: e, ..GlassLook::default() };
        if !p.glass_plate(z + 1, r, radius, look) {
            p.rect(z + 1, r, radius, rgba(0.22, 0.23, 0.26, 0.9 * e));
        }
        p.gradient(z + 2, r, radius, white(0.16 * e), white(0.02 * e), [0.55, 0.83]);
        p.radial(z + 2, Rect::new(r.x, r.y, r.w * 0.6, r.h), radius, white(0.09 * e), white(0.0));
        p.stroke(z + 3, r, radius, u, white((0.16 + 0.30 * pulse) * e));

        let pic = Rect::new(r.x + 8.0 * u, r.y + 8.0 * u, 40.0 * u, 40.0 * u);
        p.rect(z + 3, pic, 11.0 * u, white(0.10));
        if !run.game.as_ref().is_some_and(|g| crate::ui::edit::draw_picture(p, z + 4, g, pic, 11.0 * u)) {
            p.icon(z + 4, "resume.pad", ic::GAME, 20.0 * u, TEXT, pic.x + pic.w * 0.5, pic.y + pic.h * 0.5);
        }
        let x = pic.right() + 10.0 * u;
        p.text(z + 4, "resume.t", if self.confirm { "Fechar o jogo?" } else { "Voltar ao jogo" }, Txt::new(15.0 * u, 700, TEXT), x, r.y + 9.0 * u);
        let sub = if self.confirm { format!("{} de novo", hint(NavAction::Dismiss)) } else { ellipsize(&run.title, 20) };
        p.text(z + 4, "resume.s", &sub, Txt::new(12.0 * u, 500, white(0.75)), x, r.y + 31.0 * u);

        // Cada botão com a dica do seu botão no controle (ou tecla) ao lado.
        let d = 38.0 * u;
        let (kw, kh) = (30.0 * u, 20.0 * u);
        let close = Rect::new(r.right() - 9.0 * u - d, r.y + (r.h - d) * 0.5, d, d);
        let play = Rect::new(close.x - 8.0 * u - kw - 5.0 * u - d, close.y, d, d);
        for (i, (b, glyph, action)) in [(play, ic::PLAY, NavAction::Resume), (close, ic::CLOSE, NavAction::Dismiss)].into_iter().enumerate() {
            let on = self.focus == Some(i) || self.hover == Some(i) || (i == CLOSE && self.confirm);
            p.rect(z + 3, b, d * 0.5, white(if on { 1.0 } else { 0.16 }));
            p.icon(z + 4, &format!("resume.{i}"), glyph, 17.0 * u, if on { BLACK } else { TEXT }, b.x + d * 0.5, b.y + d * 0.5);
            let k = Rect::new(b.x - 5.0 * u - kw, r.y + (r.h - kh) * 0.5, kw, kh);
            p.panel(z + 3, k, 6.0 * u, rgba(0.0, 0.0, 0.0, 0.28 * e), u, white(0.22 * e));
            let slot = format!("resume.k{i}");
            let st = Txt::new(11.0 * u, 700, TEXT);
            let (tw, th) = p.measure(&slot, hint(action), st);
            p.text(z + 4, &slot, hint(action), st, k.x + (kw - tw) * 0.5, k.y + (kh - th) * 0.5);
        }
        self.card = Some((r, [play, close]));
    }
}
