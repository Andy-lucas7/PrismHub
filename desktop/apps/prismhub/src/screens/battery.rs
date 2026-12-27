//! A pílula de bateria do Android (`BatteryPill.kt`): cápsula cinza enchida por duas ondas brancas
//! até o nível, com o número no meio (preto sobre a onda, cinza escuro sobre a pílula). Carregando
//! a onda é verde-água com um halo que pulsa; com 15% ou menos, vermelha. A onda anda a ~30 fps
//! só com o hub na frente; parada com "reduzir movimento" ou economia de bateria.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use nivra::compositor::{QuadInstance, QuadKind, TextureId};
use nivra::text::TextAlignment;

use super::handheld::paint::{rgba, Font, Painter, Rect, BODY, IDENTITY};

/// Um tique do temporizador de entrada (~15,6 ms) a menos que dois: sai ~30 fps, como no Android.
const FRAME: Duration = Duration::from_millis(30);

thread_local! {
    /// Quando a onda foi desenhada, se ela está andando.
    static DRAWN: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Relógio da fase.
    static START: Instant = Instant::now();
}

/// Está na hora do próximo quadro da onda? Vale uma vez por desenho: se a pílula sair da tela,
/// ninguém pede mais quadros.
pub fn take_frame_due() -> bool {
    DRAWN.with(|d| {
        let due = d.get().is_some_and(|t| t.elapsed() >= FRAME);
        if due {
            d.set(None);
        }
        due
    })
}

/// Desenha a pílula em `r` (40×20 na escala `k`).
#[allow(clippy::too_many_arguments)]
pub fn pill(p: &mut Painter<'_>, z: u32, r: Rect, percent: u8, charging: bool, still: bool, k: f32, opacity: f32) {
    let now = Instant::now();
    let phase = if still {
        0.0
    } else {
        DRAWN.with(|d| d.set(Some(now)));
        let secs = now.duration_since(START.with(|s| *s)).as_secs_f64();
        let speed = if charging { 3.2 } else { 1.6 }; // rad/s
        ((secs * speed) % f64::from(TAU * 8.0)) as f32
    };

    // Carregando ganha de bateria baixa; a cor troca suave.
    let charge = crate::ui::fx::on("batt.charge", charging);
    let low = crate::ui::fx::on("batt.low", !charging && percent <= 15);
    let white = [1.0, 1.0, 1.0, 1.0];
    let mint = rgba(0x2E, 0xF2, 0xC0, 1.0);
    let wave = crate::ui::fx::mix(crate::ui::fx::mix(white, rgba(0xFF, 0x3B, 0x47, 1.0), low), mint, charge);
    let gray = rgba(0x8E, 0x8E, 0x93, 1.0);
    let fade = |c: [f32; 4]| [c[0], c[1], c[2], c[3] * opacity];

    let radius = r.h * 0.5;
    if charge > 0.01 {
        let pulse = 0.4 + 0.1 * (phase * 0.9).sin();
        let grow = 2.0 * k;
        p.shadow(z, r.outset(grow), radius + grow, 5.0 * k, 0.0, [mint[0], mint[1], mint[2], charge * pulse * opacity]);
    }
    p.rect(z, r, radius, fade(gray));

    // Recorte na cápsula, nas unidades da GPU.
    let cap = p.shape(r).center_half;
    let px = cap[2] / (r.w * 0.5);
    let clipped = |q: QuadInstance| q.clip([cap[0], cap[1]], [cap[2], cap[3]], radius * px);

    let amp = r.h * 0.07;
    let top = (r.h * (1.0 - f32::from(percent.min(100)) / 100.0)).clamp(-amp, r.h);
    let crest = |x: f32, shift: f32, a: f32, cycles: f32| r.y + top + a * (x / r.w * TAU * cycles + shift).sin();
    let front = |x: f32| crest(x, phase, amp, 0.9);
    let back = |x: f32| crest(x, phase * 1.3 + 1.7, amp * 1.25, 1.2);

    // O compositor não tem caminhos: cada onda é uma fileira de colunas de 1 px da tela. A de trás
    // já vai misturada com o cinza (opaca), para as colunas poderem se sobrepor sem emendas.
    let columns = (cap[2] * 2.0).ceil().max(1.0) as usize;
    let step = r.w / columns as f32;
    let behind = fade(crate::ui::fx::mix(gray, wave, 0.6));
    let column = |p: &mut Painter<'_>, z: u32, x: f32, y: f32, color: [f32; 4]| {
        let h = r.bottom() + 1.0 - y;
        if h > 0.0 {
            let q = clipped(p.shape(Rect::new(x, y, step * 1.5, h))).color(color);
            p.push(z, TextureId::WHITE, q);
        }
    };
    for i in 0..columns {
        let x = i as f32 * step;
        column(p, z + 1, r.x + x, back(x + step * 0.5), behind);
    }
    for i in 0..columns {
        let x = i as f32 * step;
        column(p, z + 2, r.x + x, front(x + step * 0.5), fade(wave));
    }

    // Número: cinza escuro inteiro e, por cima, preto só na parte coberta pela onda da frente.
    let font = Font::new(BODY, 11.0 * k, 700);
    let layout = p.layout("st.batt", &percent.to_string(), font, 0.0, TextAlignment::Start);
    let Some(tex) = p.text_texture("st.batt", &layout) else { return };
    let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
    let center = [cap[0].round() - half[0].fract(), cap[1].round() - half[1].fract()];
    let glyphs = |color: [f32; 4]| {
        QuadInstance::new(center, half, IDENTITY, 1.0).kind(QuadKind::Mask).color(color).uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]])
    };
    p.push(z + 3, tex, glyphs(fade(rgba(0x3A, 0x3A, 0x3A, 1.0))));
    let (left, right) = (center[0] - half[0], center[0] + half[0]);
    let slice: f32 = 2.0;
    let mut x = left;
    while x < right {
        let w = slice.min(right - x);
        let y = front((x + w * 0.5) / px - r.x) * px;
        let bottom = cap[1] + cap[3];
        if y < bottom {
            let q = glyphs(fade([0.0, 0.0, 0.0, 1.0])).clip([x + w * 0.5, (y + bottom) * 0.5], [w * 0.5, (bottom - y) * 0.5], 0.0);
            p.push(z + 4, tex, q);
        }
        x += w;
    }
}
