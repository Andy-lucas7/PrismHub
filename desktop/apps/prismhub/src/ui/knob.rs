//! Deslizador de brilho e de som: barra alta que enche até o dedo, com o ícone no lugar da pega.
//! O ícone cresce com o mouse em cima e, quando o valor muda, se anima: os raios do sol encolhem
//! e voltam um a um; as ondas do som saem em sequência. No máximo uma vez a cada 3 s.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use nivra::{Font, Painter, Rect};

use super::paint::icon_font;

/// Duração da animação e o descanso entre uma e outra (s).
const PLAY: f32 = 1.1;
const REST: f32 = 3.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Sun,
    Sound,
}

#[derive(Clone, Copy)]
struct State {
    last: f32,
    since: Option<Instant>,
}

thread_local! {
    static STATES: RefCell<HashMap<u64, State>> = RefCell::new(HashMap::new());
}

/// Segundos da animação em curso; `None` = parado.
fn playing(key: u64, value: f32) -> Option<f32> {
    STATES.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.entry(key).or_insert(State { last: value, since: None });
        if (st.last - value).abs() > 0.001 {
            st.last = value;
            if st.since.is_none_or(|t| t.elapsed().as_secs_f32() >= REST) {
                st.since = Some(Instant::now());
            }
        }
        st.since.map(|t| t.elapsed().as_secs_f32()).filter(|t| *t < PLAY)
    })
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Comprimento (0..1) do raio `i` aos `t` segundos: todos encolhem juntos e voltam em sequência.
fn ray(t: f32, i: usize) -> f32 {
    if t < 0.18 {
        1.0 - ease(t / 0.18)
    } else {
        ease((t - 0.18 - i as f32 * 0.085) / 0.24)
    }
}

/// Opacidade da onda `i` (0 = a de dentro): somem juntas e reaparecem de dentro para fora.
fn wave(t: f32, i: usize) -> f32 {
    if t < 0.15 {
        1.0 - ease(t / 0.15)
    } else {
        ease((t - 0.15 - i as f32 * 0.22) / 0.4)
    }
}

/// Ícone da fonte do Windows centrado em `at`.
fn glyph(p: &mut Painter, z: u32, slot: &str, g: char, size: f32, color: [f32; 4], (cx, cy): (f32, f32)) {
    let mut buf = [0u8; 4];
    let pad = super::paint::nivra_text_pad(size);
    p.text_centered(z, slot, g.encode_utf8(&mut buf), Font::new(icon_font(), size, 400), [cx - pad, cy - pad], color);
}

fn sun(p: &mut Painter, z: u32, (cx, cy): (f32, f32), d: f32, t: Option<f32>, color: [f32; 4]) {
    let core = d * 0.40;
    p.rect(z, Rect::new(cx - core * 0.5, cy - core * 0.5, core, core), core * 0.5, color);
    let (len, thick, from) = (d * 0.17, d * 0.095, d * 0.31);
    for i in 0..8 {
        let k = t.map_or(1.0, |t| ray(t, i));
        if k <= 0.01 {
            continue;
        }
        // Começa no alto e segue o relógio.
        let a = (i as f32 * 45.0 - 90.0).to_radians();
        let l = (len * k).max(thick * k);
        let r = from + l * 0.5;
        let (x, y) = (cx + a.cos() * r, cy + a.sin() * r);
        p.rect_rot(z, Rect::new(x - l * 0.5, y - thick * 0.5, l, thick), thick * 0.5, color, a);
    }
}

fn sound(p: &mut Painter, z: u32, slot: &str, (cx, cy): (f32, f32), size: f32, value: f32, t: Option<f32>, color: [f32; 4]) {
    if value <= 0.001 {
        glyph(p, z, &format!("{slot}.m"), '\u{E74F}', size, color, (cx, cy));
        return;
    }
    // Volume0 é só o alto-falante; cada glifo seguinte acrescenta uma onda no mesmo desenho.
    glyph(p, z, &format!("{slot}.0"), '\u{E992}', size, color, (cx, cy));
    for (i, g) in ['\u{E993}', '\u{E994}', '\u{E995}'].into_iter().enumerate() {
        let a = t.map_or(1.0, |t| wave(t, i));
        if a > 0.01 {
            glyph(p, z + 1, &format!("{slot}.{i}"), g, size, [color[0], color[1], color[2], color[3] * a], (cx, cy));
        }
    }
}

/// Desenha a barra em `r`. `slot` identifica o deslizador, `hover` é o mouse em cima.
pub fn slider(p: &mut Painter, z: u32, slot: &str, r: Rect, value: f32, hover: bool, icon: Icon, opacity: f32) {
    let v = value.clamp(0.0, 1.0);
    let end = r.h + (r.w - r.h) * v;
    let white = |a: f32| [1.0, 1.0, 1.0, a * opacity];
    p.rect(z, r, r.h * 0.5, white(0.12));
    p.rect(z + 1, Rect::new(r.x, r.y, end, r.h), r.h * 0.5, white(1.0));
    let grow = super::fx::on(("knob.hover", slot), hover);
    let t = playing(super::fx::key(slot), v);
    if t.is_some() {
        super::fx::mark_busy();
    }
    // Em passos de meio px: o ícone é rasterizado por tamanho.
    let size = (r.h * 0.45 * (1.0 + 0.24 * grow) * 2.0).round() / 2.0;
    let at = (r.x + end - r.h * 0.5, r.y + r.h * 0.5);
    // Cinza cheio, não preto translúcido: as ondas do som são desenhadas umas sobre as outras.
    let ink = [0.29, 0.29, 0.30, opacity];
    match icon {
        Icon::Sun => sun(p, z + 2, at, size * 1.15, t, ink),
        Icon::Sound => sound(p, z + 2, slot, at, size, v, t, ink),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_and_waves_start_and_end_whole() {
        for i in 0..8 {
            assert_eq!(ray(0.0, i), 1.0);
            assert_eq!(ray(PLAY, i), 1.0);
        }
        assert_eq!(ray(0.18, 7), 0.0);
        for i in 0..3 {
            assert_eq!(wave(0.0, i), 1.0);
            assert_eq!(wave(PLAY, i), 1.0);
        }
    }

    #[test]
    fn plays_once_per_rest() {
        assert!(playing(1, 0.5).is_none());
        assert!(playing(1, 0.6).is_some());
        let started = STATES.with(|s| s.borrow()[&1].since);
        playing(1, 0.2);
        assert_eq!(STATES.with(|s| s.borrow()[&1].since), started);
    }
}
