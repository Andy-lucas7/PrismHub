//! Card "Voltar ao jogo" no canto superior direito do hub, enquanto o jogo deixado pela
//! sobreposição continua aberto: borda pulsando em bloom, play para retomar e X para fechar.
//! No controle e no teclado, Guide (ou H) leva o foco ao card; um segundo aperto segue para o
//! painel PrismHub.

use std::time::Instant;

use prism_library::Game;
use prism_ui::input::NavAction;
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
        let Some(f) = self.focus else {
            if a == NavAction::Home {
                self.focus = Some(PLAY);
                return true;
            }
            return false;
        };
        match a {
            NavAction::Move(Direction::Left) => (self.focus, self.confirm) = (Some(PLAY), false),
            NavAction::Move(Direction::Right) => self.focus = Some(CLOSE),
            NavAction::Confirm => self.activate(f),
            NavAction::Back if self.confirm => self.confirm = false,
            NavAction::Back | NavAction::Move(Direction::Down) => self.focus = None,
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

    /// Desenha se o programa ainda está aberto e nada cobre o hub.
    pub fn draw(&mut self, p: &mut Painter, z: u32, s: f32, free: bool) {
        self.card = None;
        if self.running.as_ref().is_some_and(|r| !sys::window_alive(r.hwnd)) {
            self.running = None;
            self.focus = None;
        }
        let (Some(run), true) = (&self.running, free) else { return };
        let t = self.since.map_or(0.0, |i| i.elapsed().as_secs_f32());
        // Entra deslizando da direita; o pulso é uma respiração de 1,8 s.
        let e = 1.0 - (1.0 - (t / 0.28).min(1.0)).powi(3);
        let pulse = 0.5 - 0.5 * (t * std::f32::consts::TAU / 1.8).cos();
        let (w, h) = (440.0 * s, 92.0 * s);
        let r = Rect::new(p.w() - w - 48.0 * s + (1.0 - e) * 60.0 * s, 118.0 * s, w, h);
        let radius = 28.0 * s;

        // Bloom: anéis cada vez maiores e mais fracos em volta da borda.
        const RINGS: u32 = 12;
        for i in 1..=RINGS {
            let o = i as f32 * 1.8 * s;
            let fall = 1.0 - i as f32 / (RINGS + 1) as f32;
            let a = (0.05 + 0.17 * pulse) * fall * fall * e;
            let rr = Rect::new(r.x - o, r.y - o, r.w + 2.0 * o, r.h + 2.0 * o);
            p.panel(z, rr, radius + o, [0.0; 4], 2.0 * s, white(a));
        }
        p.panel(z + 1, r, radius, rgba(0.055, 0.055, 0.07, 0.94 * e), 1.6 * s, white((0.35 + 0.6 * pulse) * e));

        let pic = Rect::new(r.x + 16.0 * s, r.y + 16.0 * s, 60.0 * s, 60.0 * s);
        p.rect(z + 2, pic, 16.0 * s, white(0.08));
        if !run.game.as_ref().is_some_and(|g| crate::ui::edit::draw_picture(p, z + 3, g, pic, 16.0 * s)) {
            p.icon(z + 3, "resume.pad", ic::GAME, 26.0 * s, TEXT, pic.x + pic.w * 0.5, pic.y + pic.h * 0.5);
        }
        let x = pic.right() + 14.0 * s;
        p.text(z + 3, "resume.t", if self.confirm { "Fechar o jogo?" } else { "Voltar ao jogo" }, Txt::new(19.0 * s, 700, TEXT), x, r.y + 22.0 * s);
        let sub = if self.confirm { "Aperte o X de novo".to_string() } else { ellipsize(&run.title, 22) };
        p.text(z + 3, "resume.s", &sub, Txt::new(14.0 * s, 500, TEXT2), x, r.y + 50.0 * s);

        let d = 52.0 * s;
        let close = Rect::new(r.right() - 16.0 * s - d, r.y + (r.h - d) * 0.5, d, d);
        let play = Rect::new(close.x - 10.0 * s - d, close.y, d, d);
        for (i, (b, glyph)) in [(play, ic::PLAY), (close, ic::CLOSE)].into_iter().enumerate() {
            let on = self.focus == Some(i) || self.hover == Some(i) || (i == CLOSE && self.confirm);
            p.rect(z + 2, b, d * 0.5, white(if on { 1.0 } else { 0.10 }));
            p.icon(z + 3, &format!("resume.{i}"), glyph, 20.0 * s, if on { BLACK } else { TEXT }, b.x + d * 0.5, b.y + d * 0.5);
        }
        self.card = Some((r, [play, close]));
    }
}
