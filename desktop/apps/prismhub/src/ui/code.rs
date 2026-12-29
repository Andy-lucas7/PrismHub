//! Campo do código de 6 caracteres que o celular mostra: seis casas, o estado da conexão e, para
//! quem está no controle, as 31 teclas possíveis. Usado pela tela Transmitir e pela sobreposição.
//!
//! O movimento é o do `CodeSlots` (React Bits), igual ao `CodeSlots.kt` do Android: cada caractere
//! sobe com mola, o destaque desliza até a próxima casa, o código recusado treme e sai da direita
//! para a esquerda, e o aceito funde as casas num visto. Tudo anda pelo passo do quadro.

use std::time::{Duration, Instant};

use prism_stream::crypto::code_char;
use prism_ui::input::NavAction;
use prism_ui::motion::{CubicBezier, Spring};
use prism_ui::Direction;

use super::fx;
use super::paint::*;
use crate::cast::Air;

pub const LEN: usize = 6;
pub const DEL: char = '\u{8}';
const ROWS: [&str; 4] = ["23456789", "ABCDEFGH", "JKMNPQRS", "TUVWXYZ\u{8}"];
/// Os mesmos tempos do `CodeSlots.kt`.
const CASCADE: f32 = 0.03;
const HOLD: f32 = 0.18;
const SHAKE: f32 = 0.28;
const SHAKE_AT: [f32; 6] = [0.0, -9.0, 7.0, -4.5, 2.0, 0.0];
const MERGE: f32 = 0.34;
const CHECK_AT: f32 = 0.22;
/// Do aceite até o campo poder sair: a fusão e o visto. A conexão e o jogo não esperam por isto.
const ACCEPTED: f32 = 0.7;
const BLINK: f32 = 0.5;

#[derive(PartialEq)]
pub enum Out {
    Stay,
    Close,
}

/// O que está desenhado numa casa: o caractere continua aqui enquanto sai.
struct Slot {
    ch: char,
    ink: Spring,
    want: f32,
    delay: f32,
}

impl Default for Slot {
    fn default() -> Self {
        Self { ch: ' ', ink: Spring::tactile(0.0), want: 0.0, delay: 0.0 }
    }
}

impl Slot {
    fn land(&mut self, ch: char, delay: f32) {
        *self = Self { ch, want: 1.0, delay, ..Self::default() };
    }

    fn leave(&mut self, delay: f32) {
        (self.want, self.delay) = (0.0, delay);
    }

    fn step(&mut self, dt: f32) -> bool {
        if self.delay > 0.0 {
            self.delay -= dt;
            return true;
        }
        self.ink.set_target(self.want);
        self.ink.step(dt)
    }
}

pub struct CodeBox {
    code: String,
    /// Tecla em foco (linha, coluna); `None` sem o teclado na tela.
    pub key: Option<(usize, usize)>,
    slots: [Slot; LEN],
    /// Casa em destaque, em casas: desliza até a próxima a preencher.
    caret: Spring,
    /// Quando o código mudou por último, para o cursor piscar a partir daí.
    typed: Instant,
    /// Segundos desde a recusa.
    shake: Option<f32>,
    /// Segundos desde o aceite, e a mola do visto.
    accepted: Option<f32>,
    check: Spring,
    /// Código completo esperando o app conectar.
    ready: Option<String>,
}

impl Default for CodeBox {
    fn default() -> Self {
        Self {
            code: String::new(),
            key: None,
            slots: Default::default(),
            caret: Spring::tactile(0.0),
            typed: Instant::now(),
            shake: None,
            accepted: None,
            check: Spring::tactile(0.0),
            ready: None,
        }
    }
}

impl CodeBox {
    pub fn new(pad: bool) -> Self {
        Self { key: pad.then_some((1, 0)), ..Self::default() }
    }

    pub fn focus_key(&self) -> usize {
        self.key.map_or(0, |(r, c)| 1 + r * 8 + c)
    }

    /// Código que acabou de completar (uma vez).
    pub fn take(&mut self) -> Option<String> {
        self.ready.take()
    }

    /// Letra ou número digitado. Os que não existem no código (0, O, 1, I, L) são ignorados.
    pub fn push(&mut self, c: char) {
        self.put(c, 0.0);
    }

    fn put(&mut self, c: char, delay: f32) {
        if self.accepted.is_some() {
            return;
        }
        if c == DEL {
            if self.code.pop().is_some() {
                self.slots[self.code.len()].leave(0.0);
                self.moved();
            }
        } else if let Some(c) = code_char(c).filter(|_| self.code.len() < LEN) {
            // Digitar no meio da saída de um código recusado: o que sobrava some já.
            if self.shake.take().is_some() {
                self.slots = Default::default();
            }
            self.slots[self.code.len()].land(c, delay);
            self.code.push(c);
            self.moved();
            if self.code.len() == LEN {
                self.ready = Some(self.code.clone());
            }
        }
    }

    fn moved(&mut self) {
        self.typed = Instant::now();
        self.caret.set_target(self.code.len().min(LEN - 1) as f32);
    }

    pub fn paste(&mut self, t: &str) {
        self.clear();
        let mut landed = 0;
        for c in t.chars() {
            let before = self.code.len();
            self.put(c, landed as f32 * CASCADE);
            landed += usize::from(self.code.len() > before);
        }
    }

    /// O código inteiro, enquanto ele está na tela.
    pub fn full(&self) -> Option<&str> {
        (self.code.len() == LEN).then_some(self.code.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.code.is_empty()
    }

    pub fn clear(&mut self) {
        if self.accepted.is_none() {
            self.drain(0.0);
        }
    }

    /// Esvazia da direita para a esquerda.
    fn drain(&mut self, hold: f32) {
        for (k, i) in (0..self.code.len()).rev().enumerate() {
            self.slots[i].leave(hold + k as f32 * CASCADE);
        }
        self.code.clear();
        self.moved();
    }

    /// O celular recusou: treme, fica vermelho e limpa.
    pub fn refuse(&mut self) {
        self.shake = Some(0.0);
        self.drain(HOLD);
    }

    /// O celular aceitou: as casas se fundem num visto e o campo trava.
    pub fn accept(&mut self) {
        self.accepted = Some(0.0);
    }

    /// O visto já foi mostrado: quem chamou `accept` pode fechar a tela.
    pub fn done(&self) -> bool {
        self.accepted.is_some_and(|t| t >= ACCEPTED)
    }

    /// Anda as animações. `true` = pedir outro quadro.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut moving = self.caret.step(dt);
        for slot in &mut self.slots {
            moving |= slot.step(dt);
        }
        if let Some(t) = &mut self.shake {
            *t += dt;
            // O vermelho dura até o último caractere sair.
            if *t >= SHAKE && !moving {
                self.shake = None;
            }
            moving = true;
        }
        if let Some(t) = &mut self.accepted {
            *t += dt;
            if *t >= CHECK_AT {
                self.check.set_target(1.0);
            }
            moving |= self.check.step(dt) | (*t < ACCEPTED + 0.1);
        }
        if fx::still() {
            moving = self.snap();
        }
        moving
    }

    /// "Reduzir movimento": tudo nasce no lugar. Os estados (recusa, aceite) ainda duram o mesmo.
    fn snap(&mut self) -> bool {
        self.caret.snap(self.caret.target);
        self.check.snap(self.check.target);
        for slot in &mut self.slots {
            slot.delay = 0.0;
            slot.ink.snap(slot.want);
        }
        if self.shake.is_some_and(|t| t >= SHAKE) {
            self.shake = None;
        }
        self.shake.is_some() || self.accepted.is_some_and(|t| t < ACCEPTED + 0.1)
    }

    pub fn nav(&mut self, a: NavAction) -> Out {
        if self.accepted.is_some() {
            return Out::Stay;
        }
        match (a, self.key) {
            (NavAction::Back | NavAction::Home, _) => return Out::Close,
            (NavAction::Options, _) => self.push(DEL),
            (NavAction::Move(_), None) => self.key = Some((1, 0)),
            (NavAction::Move(d), Some((r, c))) => {
                self.key = Some(match d {
                    Direction::Up => (r.saturating_sub(1), c),
                    Direction::Down => ((r + 1).min(ROWS.len() - 1), c),
                    Direction::Left => (r, (c + 7) % 8),
                    Direction::Right => (r, (c + 1) % 8),
                });
            }
            (NavAction::Confirm, Some((r, c))) => {
                if let Some(k) = ROWS[r].chars().nth(c) {
                    self.push(k);
                }
            }
            _ => {}
        }
        Out::Stay
    }

    /// Altura que o conjunto ocupa numa largura `w`.
    pub fn height(s: f32, w: f32) -> f32 {
        slot(s, w).1 + 62.0 * s + 4.0 * 52.0 * s
    }

    /// Desenha as casas, o estado e o teclado. Devolve as teclas para quem chama ligar o clique.
    pub fn draw(&mut self, p: &mut Painter, z: u32, s: f32, at: (f32, f32), w: f32, air: &Air) -> Vec<(Rect, char)> {
        let (sw, sh) = slot(s, w);
        let gap = 10.0 * s;
        let (msg, bad) = air.message();
        let bad = bad || self.shake.is_some();
        let msg = if self.accepted.is_some() { "Conectado".to_string() } else { msg };
        // O tremor curto do `CodeSlots`, entre os pontos de `SHAKE_AT`.
        let off = self.shake.filter(|_| !fx::still()).map_or(0.0, |t| {
            let k = (t / SHAKE).min(1.0) * (SHAKE_AT.len() - 1) as f32;
            let i = (k as usize).min(SHAKE_AT.len() - 2);
            let f = k - i as f32;
            let f = f * f * (3.0 - 2.0 * f);
            (SHAKE_AT[i] + (SHAKE_AT[i + 1] - SHAKE_AT[i]) * f) * s
        });
        let merge = self.accepted.map_or(0.0, |t| {
            let k = if fx::still() { 1.0 } else { (t / MERGE).min(1.0) };
            CubicBezier { x1: 0.4, y1: 0.0, x2: 0.2, y2: 1.0 }.ease(k)
        });
        // Folga maior no meio: o código se lê de três em três.
        let row = LEN as f32 * sw + (LEN - 1) as f32 * gap + 14.0 * s;
        let apart = |i: f32| at.0 + off + i * (sw + gap) + 14.0 * s * (i - 2.0).clamp(0.0, 1.0);
        // Na fusão, as casas crescem até se encostarem.
        let wide = row / LEN as f32;
        let cells = 1.0 - ((merge - 0.52) / 0.48).clamp(0.0, 1.0);
        let n = self.code.len();
        for (i, cell) in self.slots.iter().enumerate() {
            let x = apart(i as f32);
            let x = x + (at.0 + off + i as f32 * wide - x) * merge;
            let r = Rect::new(x, at.1, sw + (wide - sw) * merge, sh);
            let ink = cell.ink.value.clamp(0.0, 1.0);
            let line = if bad { rgba(1.0, 0.42, 0.42, 0.9) } else { white((0.16 + 0.34 * ink) * (1.0 - merge)) };
            let fill = if bad { rgba(1.0, 0.42, 0.42, 0.12) } else { white(0.05 + 0.07 * ink) };
            if cells > 0.01 {
                p.panel(z, r, 18.0 * s, [fill[0], fill[1], fill[2], fill[3] * cells], 1.5 * s, [line[0], line[1], line[2], line[3] * cells]);
            }
            // Os caracteres afundam e somem um depois do outro.
            let lag = 0.28 * i as f32 / (LEN - 1) as f32;
            let drop = ((merge - lag) / (1.0 - lag)).clamp(0.0, 1.0);
            let alpha = ink * (1.0 - (drop / 0.6).min(1.0));
            if alpha > 0.01 {
                let color = if bad { rgba(1.0, 0.56, 0.56, alpha) } else { [TEXT[0], TEXT[1], TEXT[2], TEXT[3] * alpha] };
                let st = Txt::new(sh * 0.46, 700, color).align(Align::Center);
                let mut b = [0u8; 4];
                let c = cell.ch.encode_utf8(&mut b);
                let (_, th) = p.measure(&format!("code.{i}"), c, st);
                // Sem limitar a mola: o caractere passa um pouco do lugar e volta.
                let y = r.y + (r.h - th) * 0.5 + (1.0 - cell.ink.value) * sh * 0.2 + drop * sh * 0.36;
                p.text(z + 2, &format!("code.{i}"), c, st, r.x + r.w * 0.5, y);
            }
        }
        if merge > 0.0 {
            let r = Rect::new(at.0 + off, at.1, row, sh);
            p.panel(z + 1, r, 18.0 * s, white(0.14 * merge), 1.5 * s, white(0.5 * merge));
            let c = self.check.value;
            if c > 0.01 {
                let color = [TEXT[0], TEXT[1], TEXT[2], c.min(1.0)];
                let y = r.y + r.h * 0.5 + (1.0 - c) * 10.0 * s;
                p.icon(z + 3, "code.ok", ic::ACCEPT, sh * 0.5 * (0.85 + 0.15 * c), color, r.x + r.w * 0.5, y);
            }
        } else if !air.pairing {
            // O destaque é um só, e anda: anel na casa da vez e o cursor piscando dentro dela.
            let a = self.caret.value.clamp(0.0, (LEN - 1) as f32);
            let r = Rect::new(apart(a), at.1, sw, sh);
            if n < LEN && !bad {
                p.rect(z + 1, r, 18.0 * s, white(0.08));
                let on = fx::still() || {
                    let t = self.typed.elapsed().as_secs_f32();
                    let turn = (t / BLINK) as u32;
                    fx::frame_at(self.typed + Duration::from_secs_f32((turn + 1) as f32 * BLINK));
                    turn % 2 == 0
                };
                // Só numa casa vazia: enquanto o caractere sai dela, o cursor espera.
                if on && self.slots[n].ink.value < 0.3 {
                    let line = Rect::new(r.x + r.w * 0.5 - s, r.y + r.h * 0.28, 2.0 * s, r.h * 0.44);
                    p.rect(z + 2, line, s, white(0.9));
                }
            }
            p.focus_ring(z + 1, r, 18.0 * s);
        }
        let color = if bad { rgba(1.0, 0.6, 0.6, 1.0) } else { TEXT2 };
        p.text(z + 1, "code.msg", &msg, Txt::new(15.0 * s, 500, color).wrap(w), at.0, at.1 + sh + 14.0 * s);

        let mut keys = Vec::with_capacity(32);
        let kg = 8.0 * s;
        let kw = (w - 7.0 * kg) / 8.0;
        let y0 = at.1 + sh + 62.0 * s;
        for (ri, row) in ROWS.iter().enumerate() {
            for (ci, k) in row.chars().enumerate() {
                let r = Rect::new(at.0 + ci as f32 * (kw + kg), y0 + ri as f32 * 52.0 * s, kw, 46.0 * s);
                let label = if k == DEL { "⌫".to_string() } else { k.to_string() };
                p.pill(z + 1, &format!("code.k.{ri}.{ci}"), &label, None, r, false, self.key == Some((ri, ci)), 17.0 * s);
                keys.push((r, k));
            }
        }
        keys
    }
}

fn slot(s: f32, w: f32) -> (f32, f32) {
    let sw = (w - 5.0 * 10.0 * s - 14.0 * s) / LEN as f32;
    (sw, sw * 1.18)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_once_and_ignores_ambiguous_letters() {
        let mut b = CodeBox::new(false);
        b.paste(" k7m-2qx9 ");
        assert_eq!(b.take().as_deref(), Some("K7M2QX"));
        assert_eq!(b.take(), None);
        b.clear();
        "0o1il".chars().for_each(|c| b.push(c));
        assert_eq!(b.code, "");
    }

    fn run(b: &mut CodeBox) {
        for _ in 0..600 {
            if !b.step(1.0 / 60.0) {
                return;
            }
        }
        panic!("a animação não assenta");
    }

    #[test]
    fn refused_code_drains_and_settles() {
        let mut b = CodeBox::new(false);
        b.paste("K7M2QX");
        run(&mut b);
        assert!(b.slots.iter().all(|s| s.ink.value == 1.0));
        b.refuse();
        assert!(b.is_empty());
        // O da direita sai primeiro.
        for _ in 0..14 {
            b.step(1.0 / 60.0);
        }
        assert!(b.slots[5].ink.value < b.slots[0].ink.value);
        run(&mut b);
        assert!(b.shake.is_none() && b.slots.iter().all(|s| s.ink.value == 0.0));
    }

    #[test]
    fn accepted_code_locks_and_finishes() {
        let mut b = CodeBox::new(false);
        b.paste("K7M2QX");
        b.accept();
        b.push(DEL);
        assert_eq!(b.full(), Some("K7M2QX"));
        assert!(!b.done());
        run(&mut b);
        assert!(b.done());
        assert_eq!(b.check.value, 1.0);
    }

    #[test]
    fn keys_cover_the_alphabet() {
        let all: String = ROWS.concat();
        assert_eq!(all.chars().count(), 32);
        assert!(all.chars().filter(|c| *c != DEL).all(|c| code_char(c) == Some(c)));
    }
}
