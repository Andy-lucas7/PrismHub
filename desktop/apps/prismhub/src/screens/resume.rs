//! Card "Voltar ao jogo" no canto superior direito do hub, enquanto o jogo deixado pela
//! sobreposição continua aberto: o player do app Android (mesmas medidas e mesma entrada em
//! ilha), com play para retomar e X para fechar.
//! Fica no cabeçalho, ao lado da rede e da hora. No controle, R3 volta e L3 fecha direto (R e
//! Delete no teclado), com um segundo aperto para confirmar; o foco também chega pelas setas
//! (acima do cabeçalho) ou pela tecla H (o Guide do controle abre a sobreposição).

use std::sync::{Arc, OnceLock};
use std::time::Instant;

use prism_library::Game;
use nivra::compositor::{GradientKind, QuadInstance, TextureId};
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
    /// Fechamento pedido: vazio enquanto o jogo fecha, depois se deu certo.
    closing: Option<Arc<OnceLock<bool>>>,
    /// Onde o card e os dois botões foram desenhados (vazio = fora da tela).
    card: Option<(Rect, [Rect; 2])>,
    since: Option<Instant>,
}

/// Mola do Compose (massa 1) de 0 a 1.
fn spring(t: f32, damping: f32, stiffness: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = stiffness.sqrt();
    let wd = w * (1.0 - damping * damping).sqrt();
    1.0 - (-damping * w * t).exp() * ((wd * t).cos() + damping * w / wd * (wd * t).sin())
}

/// `CubicBezierEasing(0.4, 0, 0.2, 1)`.
fn ease(x: f32) -> f32 {
    let at = |a: f32, b: f32, t: f32| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        if at(0.4, 0.2, mid) < x { lo = mid } else { hi = mid }
    }
    at(0.0, 1.0, lo)
}

/// Entrada como a ilha de um celular: (ponto, abertura, luz que atravessa) no instante `t`.
fn island(t: f32) -> (f32, f32, f32) {
    // Quando a mola do ponto assenta; a da abertura começa aí.
    const DROP: f32 = 0.39;
    let settle = |v: f32, t: f32, end: f32| if t >= end { 1.0 } else { v };
    let drop = settle(spring(t, 0.6, 420.0), t, DROP);
    let o = t - DROP;
    let open = settle(spring(o, 0.68, 260.0), o, 0.55);
    let l = o - 0.26;
    let sweep = if l < 0.0 { 1.0 } else { ease((l / 0.9).min(1.0)) };
    (drop, open, sweep)
}

/// Quando a última luz de `island` termina de passar.
const ENTER: f32 = 1.6;

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

impl ResumeCard {
    pub fn set(&mut self, running: Running, focus: bool) {
        self.running = Some(running);
        self.focus = focus.then_some(PLAY);
        self.confirm = false;
        self.closing = None;
        // A entrada começa no primeiro quadro em que o card aparece.
        self.since = None;
    }

    /// Fecha já, sem pedir de novo ("Sair do jogo", confirmado na sobreposição): o card
    /// acompanha e avisa se não der.
    pub fn close(&mut self, running: Running) {
        let hwnd = running.hwnd;
        self.set(running, false);
        self.end(hwnd);
    }

    fn end(&mut self, hwnd: isize) {
        self.confirm = false;
        let closing = Arc::new(OnceLock::new());
        self.closing = Some(Arc::clone(&closing));
        sys::end_window(hwnd, move |ok| {
            let _ = closing.set(ok);
        });
    }

    pub fn focused(&self) -> bool {
        self.card.is_some() && self.focus.is_some()
    }

    pub fn visible(&self) -> bool {
        self.card.is_some()
    }

    /// O card está na tela e ainda entra. Depois só a borda pulsa, devagar: meia taxa basta, e só com o
    /// hub na frente.
    pub fn moving(&self) -> bool {
        if self.card.is_none() {
            return false;
        }
        crate::ui::fx::slow_frame();
        self.since.is_some_and(|t| t.elapsed().as_secs_f32() < ENTER)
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
        } else if self.closing.as_ref().is_some_and(|c| c.get().is_none()) {
            // Já está fechando.
        } else if self.confirm {
            self.end(hwnd);
        } else {
            self.closing = None;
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
    pub fn draw(&mut self, p: &mut Painter, z: u32, anchor: (f32, f32, f32), free: bool, still: bool) {
        self.card = None;
        if self.running.as_ref().is_some_and(|r| !sys::window_alive(r.hwnd)) {
            self.running = None;
            self.focus = None;
            self.closing = None;
        }
        let (Some(run), true) = (&self.running, free) else { return };
        let (right, cy, u) = anchor;
        if u <= 0.0 {
            return;
        }
        let t = self.since.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        let (drop, open, sweep) = if still { (1.0, 1.0, 1.0) } else { island(t) };
        let pulse = if still { 0.5 } else { 0.5 - 0.5 * (t * std::f32::consts::TAU / 1.8).cos() };
        // Medidas do card do Android (284×52 dp), na altura do cabeçalho do PC.
        let s = u * 64.0 / 52.0;
        let (w, h) = (284.0 * s, 52.0 * s);
        let r = Rect::new(right - 20.0 * u - w, cy - h * 0.5, w, h);

        // A ilha: um ponto no meio que estica até o card; cápsula enquanto pequena.
        let dot = 26.0 * s;
        let (iw, ih) = (dot * drop + (w - dot) * open, dot * drop + (h - dot) * open);
        let isle = Rect::new(r.x + (w - iw) * 0.5, r.y + (h - ih) * 0.5, iw, ih);
        let radius = (ih * 0.5 + (16.0 * s - ih * 0.5) * open.min(1.0)).max(0.0);
        // O conteúdo aparece depois que abre; o que ainda está fora da ilha não aparece.
        let content = ((open - 0.45) / 0.55).clamp(0.0, 1.0) * open.min(1.0);
        let fit = |b: Rect| content * ((b.right().min(isle.right()) - b.x.max(isle.x)) / b.w).clamp(0.0, 1.0);

        // Bloom pulsando em volta, mais forte enquanto a luz passa.
        let burst = 0.45 * (1.0 - sweep);
        let glow = ((0.10 + 0.22 * pulse + burst) * drop).clamp(0.0, 1.0);
        p.shadow(z, isle, ih * 0.5, 1.8 * (10.0 + 8.0 * (1.0 - sweep)) * s, 0.0, white(glow));
        // Vidro fosco: blur do que está atrás, véu branco quase transparente e uma luz de cima.
        let look = GlassLook { blur: 22.0 * s, veil: 0.30, tint: [1.0; 3], saturation: 1.45, brightness: 1.12, ..GlassLook::default() };
        if !p.glass_plate(z + 1, isle, radius, look) {
            p.rect(z + 1, isle, radius, rgba(0.23, 0.24, 0.27, 0.9));
        }
        p.gradient(z + 2, isle, radius, white(0.18), white(0.04), [0.45, 0.89]);
        // Nasce escura e vira vidro enquanto abre.
        if open < 1.0 {
            p.rect(z + 2, isle, radius, rgba(0.0, 0.0, 0.0, (1.0 - open).clamp(0.0, 1.0)));
        }
        // A luz que atravessa: duas metades de um degradê inclinado, presas à ilha.
        if sweep < 1.0 && sweep > 0.0 {
            let k = p.k;
            let x = r.x - w * 0.4 + w * 1.8 * sweep;
            let len = (120.0f32 * 120.0 + 52.0 * 52.0).sqrt() * s;
            let (cos, sin) = (120.0 * s / len, 52.0 * s / len);
            let peak = white(0.45 * (1.0 - sweep * sweep));
            let clip = [(isle.x + isle.w * 0.5) * k, (isle.y + isle.h * 0.5) * k];
            for (side, from, to) in [(-1.0, white(0.0), peak), (1.0, peak, white(0.0))] {
                let c = [(x + side * len * 0.25 * cos) * k, (cy + side * len * 0.25 * sin) * k];
                let q = QuadInstance::new(c, [len * 0.25 * k, h * k], [cos, sin, -sin, cos], 1.0)
                    .color(from)
                    .gradient(GradientKind::Linear, to, [1.0, 0.0])
                    .clip(clip, [isle.w * 0.5 * k, isle.h * 0.5 * k], radius * k);
                p.push(z + 3, TextureId::WHITE, q);
            }
        }

        let pic = Rect::new(r.x + 8.0 * s, r.y + 8.0 * s, 36.0 * s, 36.0 * s);
        let e = fit(pic);
        p.rect(z + 4, pic, 10.0 * s, white(0.10 * e));
        let drawn = run.game.as_ref().is_some_and(|g| match crate::ui::edit::card_art(g) {
            Some((back, logo)) => {
                let ok = p.image_cover(z + 5, back, pic, 10.0 * s, 0.6 * e);
                let inner = Rect::new(pic.x + pic.w * 0.04, pic.y + pic.h * 0.12, pic.w * 0.92, pic.h * 0.76);
                p.image_contain(z + 6, logo, inner, e);
                ok
            }
            None => e > 0.0 && crate::ui::edit::draw_picture(p, z + 5, g, pic, 10.0 * s),
        });
        if !drawn {
            p.icon(z + 5, "resume.pad", ic::GAME, 19.0 * s, white(e), pic.x + pic.w * 0.5, pic.y + pic.h * 0.5);
        }
        let x = pic.right() + 8.0 * s;
        let e = fit(Rect::new(x, r.y, 120.0 * s, h));
        let (title, sub) = match self.closing.as_ref().map(|c| c.get()) {
            _ if self.confirm => ("Fechar o jogo?", format!("{} de novo", hint(NavAction::Dismiss))),
            Some(None) => ("Fechando o jogo…", ellipsize(&run.title, 22)),
            Some(Some(false)) => ("Não deu para fechar", "O Windows não deixou".to_string()),
            _ => ("Voltar ao jogo", ellipsize(&run.title, 22)),
        };
        p.text(z + 5, "resume.t", title, Txt::new(12.0 * s, 700, white(e)), x, r.y + 12.0 * s);
        p.text(z + 5, "resume.s", &sub, Txt::new(10.0 * s, 500, white(0.92 * e)), x, r.y + 28.0 * s);

        // Dois botões redondos no centro do card (alinhados à capa), a tecla num selo no canto.
        let d = 28.0 * s;
        let close = Rect::new(r.right() - 10.0 * s - d, r.y + (h - d) * 0.5, d, d);
        let play = Rect::new(close.x - 10.0 * s - d, close.y, d, d);
        for (i, (b, action)) in [(play, NavAction::Resume), (close, NavAction::Dismiss)].into_iter().enumerate() {
            let on = self.focus == Some(i) || self.hover == Some(i) || (i == CLOSE && self.confirm);
            let e = fit(b);
            // O play é branco cheio; o X é translúcido parado, branco no foco ou no mouse. Em foco
            // o botão cresce, apertado encolhe.
            let lit = crate::ui::fx::on(("resume.b", i), on);
            let solid = if i == PLAY { 1.0 } else { lit };
            let zoom = if self.pressed == Some(i) { 0.94 } else { 1.0 + 0.14 * lit };
            let g = Rect::new(b.x - b.w * (zoom - 1.0) * 0.5, b.y - b.h * (zoom - 1.0) * 0.5, b.w * zoom, b.h * zoom);
            if self.focus == Some(i) {
                crate::ui::fx::mark_focus(g);
            }
            p.rect(z + 4, g, g.w * 0.5, white((0.28 + 0.72 * solid) * e));
            let fg = crate::ui::fx::mix(TEXT, BLACK, solid);
            let (bx, by) = (b.x + d * 0.5, b.y + d * 0.5);
            if i == PLAY {
                static PLAY_PNG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
                let file = PLAY_PNG.get_or_init(|| crate::screens::status::icon_file("play.png", include_bytes!("../../assets/icons/play.png")));
                let side = 18.0 * s * zoom;
                let pen: &mut nivra::Painter = p;
                pen.image_contain(z + 5, file, Rect::new(bx - side * 0.5, by - side * 0.5, side, side), [0.5, 0.5], [fg[0], fg[1], fg[2], fg[3] * e]);
            } else {
                // Duas barras cruzadas: cheias e exatamente no centro.
                let (lw, lh) = (12.2 * s * zoom, 2.4 * s * zoom);
                let bar = Rect::new(bx - lw * 0.5, by - lh * 0.5, lw, lh);
                let fg = [fg[0], fg[1], fg[2], fg[3] * e];
                p.rect_rot(z + 5, bar, lh * 0.5, fg, std::f32::consts::FRAC_PI_4);
                p.rect_rot(z + 5, bar, lh * 0.5, fg, -std::f32::consts::FRAC_PI_4);
            }
            let slot = format!("resume.k{i}");
            let st = Txt::new(10.0 * u, 700, white(0.95 * e));
            let (tw, th) = p.measure(&slot, hint(action), st);
            let bw = (tw + 8.0 * u).max(16.0 * u);
            let badge = Rect::new(b.right() - bw * 0.5, b.bottom() - 10.0 * u, bw, 16.0 * u);
            p.rect(z + 6, badge, 5.0 * u, rgba(0.10, 0.11, 0.13, 0.92 * e));
            p.text(z + 7, &slot, hint(action), st, badge.x + (bw - tw) * 0.5, badge.y + (badge.h - th) * 0.5);
        }
        self.card = Some((r, [play, close]));
    }
}
