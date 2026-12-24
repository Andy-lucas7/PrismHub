//! Campo do código de 6 caracteres que o celular mostra: seis casas, o estado da conexão e, para
//! quem está no controle, as 31 teclas possíveis. Usado pela tela Transmitir e pela sobreposição.

use std::time::Instant;

use prism_stream::crypto::code_char;
use prism_ui::input::NavAction;
use prism_ui::Direction;

use super::fx;
use super::paint::*;
use crate::cast::Air;

pub const LEN: usize = 6;
pub const DEL: char = '\u{8}';
const ROWS: [&str; 4] = ["23456789", "ABCDEFGH", "JKMNPQRS", "TUVWXYZ\u{8}"];
const SHAKE: f32 = 0.42;

#[derive(PartialEq)]
pub enum Out {
    Stay,
    Close,
}

#[derive(Default)]
pub struct CodeBox {
    code: String,
    /// Tecla em foco (linha, coluna); `None` sem o teclado na tela.
    pub key: Option<(usize, usize)>,
    shake: Option<Instant>,
    /// Código completo esperando o app conectar.
    ready: Option<String>,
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
        if c == DEL {
            self.code.pop();
        } else if let Some(c) = code_char(c).filter(|_| self.code.len() < LEN) {
            self.code.push(c);
            if self.code.len() == LEN {
                self.ready = Some(self.code.clone());
            }
        }
    }

    pub fn paste(&mut self, t: &str) {
        self.code.clear();
        t.chars().for_each(|c| self.push(c));
    }

    /// O código inteiro, enquanto ele está na tela.
    pub fn full(&self) -> Option<&str> {
        (self.code.len() == LEN).then_some(self.code.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.code.is_empty()
    }

    pub fn clear(&mut self) {
        self.code.clear();
    }

    /// O celular recusou: treme e limpa.
    pub fn refuse(&mut self) {
        self.shake = Some(Instant::now());
        self.code.clear();
    }

    pub fn busy(&self) -> bool {
        self.shake.is_some_and(|t| t.elapsed().as_secs_f32() < SHAKE)
    }

    pub fn nav(&mut self, a: NavAction) -> Out {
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
        // Tremor amortecido, cinco idas e voltas.
        let off = self.shake.map_or(0.0, |t| {
            let k = t.elapsed().as_secs_f32() / SHAKE;
            if k >= 1.0 { 0.0 } else { (k * std::f32::consts::TAU * 5.0).sin() * (1.0 - k) * 14.0 * s }
        });
        let n = self.code.len();
        for i in 0..LEN {
            // Folga maior no meio: o código se lê de três em três.
            let x = at.0 + off + i as f32 * (sw + gap) + if i >= 3 { 14.0 * s } else { 0.0 };
            let r = Rect::new(x, at.1, sw, sh);
            let on = fx::on(("code.slot", i), i < n);
            let line = if bad { rgba(1.0, 0.42, 0.42, 0.9) } else { white(0.16 + 0.34 * on) };
            p.panel(z, r, 18.0 * s, white(0.05 + 0.07 * on), 1.5 * s, line);
            if i == n && !air.pairing {
                p.focus_ring(z + 1, r, 18.0 * s);
            }
            if let Some(c) = self.code.chars().nth(i) {
                let st = Txt::new(sh * 0.46, 700, TEXT).align(Align::Center);
                let mut b = [0u8; 4];
                let c = c.encode_utf8(&mut b);
                let (_, th) = p.measure(&format!("code.{i}"), c, st);
                p.text(z + 2, &format!("code.{i}"), c, st, r.x + r.w * 0.5, r.y + (r.h - th) * 0.5);
            }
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

    #[test]
    fn keys_cover_the_alphabet() {
        let all: String = ROWS.concat();
        assert_eq!(all.chars().count(), 32);
        assert!(all.chars().filter(|c| *c != DEL).all(|c| code_char(c) == Some(c)));
    }
}
