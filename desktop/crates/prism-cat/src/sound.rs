//! Som da entrada: o mesmo sintetizador do Android (`PrismSounds`, tema Moderno, `Sfx.INTRO`),
//! portado amostra a amostra. Um "wuõõn" grave que floresce quando o gato acende (0,66 s), um
//! brilho sob as luzes (2 s) e um acorde suave quando o botão aparece (3,88 s), com reverb de
//! sala. Fica em sincronia com [`crate::HeroIntro`] (ambos 6,4 s a partir do mesmo instante).
//!
//! [`intro_wav`] gera o WAV (16 bits, mono, 44,1 kHz) uma vez e guarda. No Windows,
//! [`play_intro`] toca sem bloquear e [`stop`] corta (ao pular a entrada).

use std::f64::consts::PI;
use std::sync::OnceLock;

pub const RATE: u32 = 44_100;
/// Volume do Android para a intro.
const INTRO_VOLUME: f64 = 0.75;

struct Pad {
    notes: &'static [f64],
    glide_semis: f64,
    attack: f64,
    decay: f64,
    cut_from: f64,
    cut_peak: f64,
    cut_to: f64,
    start: f64,
    level: f64,
}

const INTRO_PADS: [Pad; 4] = [
    Pad {
        notes: &[130.81, 196.0],
        glide_semis: 0.0,
        attack: 0.55,
        decay: 1.3,
        cut_from: 180.0,
        cut_peak: 1100.0,
        cut_to: 450.0,
        start: 0.12,
        level: 0.75,
    },
    Pad {
        notes: &[261.63, 392.0, 523.25],
        glide_semis: 1.0,
        attack: 0.06,
        decay: 1.1,
        cut_from: 300.0,
        cut_peak: 2800.0,
        cut_to: 850.0,
        start: 0.66,
        level: 1.0,
    },
    Pad {
        notes: &[659.25, 987.77],
        glide_semis: 0.0,
        attack: 0.9,
        decay: 0.9,
        cut_from: 500.0,
        cut_peak: 2300.0,
        cut_to: 1100.0,
        start: 2.0,
        level: 0.45,
    },
    Pad {
        notes: &[523.25, 783.99, 1046.5],
        glide_semis: 0.5,
        attack: 0.05,
        decay: 0.7,
        cut_from: 600.0,
        cut_peak: 3000.0,
        cut_to: 1200.0,
        start: 3.88,
        level: 0.6,
    },
];

/// Gerador pseudoaleatório pequeno e determinístico (fases iniciais e o "ar").
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }
    fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Amostras da intro (−1..1), já com o volume do Android.
pub fn intro_samples() -> Vec<f32> {
    let mut out = modern(5.6, 0.34, &INTRO_PADS, 0.25, 250.0, 1400.0);
    for s in &mut out {
        *s *= INTRO_VOLUME as f32;
    }
    out
}

fn modern(
    seconds: f64,
    reverb: f64,
    pads: &[Pad],
    air: f64,
    air_from: f64,
    air_to: f64,
) -> Vec<f32> {
    let rate = f64::from(RATE);
    let n = (seconds * rate) as usize;
    let mut dry = vec![0.0f64; n];
    let detune = [-0.07, 0.0, 0.065];
    for pad in pads {
        for &note in pad.notes {
            for &d in &detune {
                let mut phase = Rng::new((note * 100.0 + d * 1000.0) as i64 as u64).next_f64();
                let (mut lp1, mut lp2) = (0.0f64, 0.0f64);
                let first = ((pad.start * rate).ceil().max(0.0)) as usize;
                for (i, out) in dry.iter_mut().enumerate().skip(first) {
                    let t = i as f64 / rate - pad.start;
                    if t < 0.0 {
                        continue;
                    }
                    let a = (t / pad.attack).min(1.0);
                    let glide = pad.glide_semis * (1.0 - (1.0 - a) * (1.0 - a));
                    let hz = note * 2f64.powf((d + glide - pad.glide_semis) / 12.0);
                    phase += hz / rate;
                    phase -= phase.floor();
                    // Triângulo + seno: só harmônicos ímpares suaves.
                    let tri = 1.0 - 4.0 * (phase - 0.5).abs();
                    let src = tri * 0.6 + (2.0 * PI * phase).sin() * 0.4;
                    // Envelope do filtro: abre no ataque, depois assenta.
                    let cut = if t < pad.attack {
                        pad.cut_from + (pad.cut_peak - pad.cut_from) * a
                    } else {
                        pad.cut_to
                            + (pad.cut_peak - pad.cut_to)
                                * (-(t - pad.attack) / (pad.decay * 0.8)).exp()
                    };
                    let g = 1.0 - (-2.0 * PI * cut / rate).exp();
                    lp1 += g * (src - lp1);
                    lp2 += g * (lp1 - lp2);
                    *out += lp2 * env_soft(t, pad.attack, pad.decay) * pad.level
                        / (pad.notes.len() as f64 * 3.0);
                }
            }
        }
    }
    if air > 0.0 {
        let mut rnd = Rng::new(29);
        let mut bp = Biquad::default();
        let mut air_lp = 0.0;
        for (i, out) in dry.iter_mut().enumerate() {
            let k = (i as f64 / n as f64).clamp(0.0, 1.0);
            bp.bandpass(air_from * (air_to / air_from).powf(k), 1.2);
            let swell = (PI * (k * 1.6).min(1.0)).sin();
            air_lp += 0.2 * (bp.process(rnd.next_f64() * 2.0 - 1.0) - air_lp);
            *out += air_lp * swell * air * 0.6;
        }
    }
    let wet = room_reverb(&dry);
    let mix: Vec<f64> = dry.iter().zip(&wet).map(|(d, w)| d + w * reverb).collect();
    let peak = mix.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-6);
    finish(&mix, 0.9 / peak)
}

/// Ataque em cosseno ("w") e soltura exponencial.
fn env_soft(t: f64, attack: f64, decay: f64) -> f64 {
    if t < 0.0 {
        0.0
    } else if t < attack {
        0.5 - 0.5 * (PI * t / attack).cos()
    } else {
        (-(t - attack) / decay).exp()
    }
}

/// Sala pequena de Schroeder: 4 combs amortecidos em paralelo, 2 all-passes em série.
fn room_reverb(x: &[f64]) -> Vec<f64> {
    let combs = [1116usize, 1188, 1277, 1356];
    let mut out = vec![0.0f64; x.len()];
    for len in combs {
        let mut buf = vec![0.0f64; len];
        let (mut idx, mut damp) = (0usize, 0.0f64);
        for (i, xi) in x.iter().enumerate() {
            let y = buf[idx];
            damp = y * 0.6 + damp * 0.4;
            buf[idx] = xi + damp * 0.78;
            idx = (idx + 1) % len;
            out[i] += y / combs.len() as f64;
        }
    }
    for len in [556usize, 441] {
        let mut buf = vec![0.0f64; len];
        let mut idx = 0usize;
        for o in out.iter_mut() {
            let b = buf[idx];
            let y = -*o + b;
            buf[idx] = *o + b * 0.5;
            idx = (idx + 1) % len;
            *o = y;
        }
    }
    out
}

/// Passa-banda RBJ com centro móvel a cada amostra.
#[derive(Default)]
struct Biquad {
    b0: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn bandpass(&mut self, hz: f64, q: f64) {
        let w = 2.0 * PI * hz / f64::from(RATE);
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        self.b0 = alpha / a0;
        self.b2 = -alpha / a0;
        self.a1 = -2.0 * w.cos() / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Ganho com entrada (2 ms) e saída (4 ms) sem clique.
fn finish(x: &[f64], gain: f64) -> Vec<f32> {
    let rate = f64::from(RATE);
    let (fade_in, fade_out) = (rate * 0.002, rate * 0.004);
    let n = x.len();
    x.iter()
        .enumerate()
        .map(|(i, v)| {
            let fade = (i as f64 / fade_in).min(1.0) * ((n - i) as f64 / fade_out).min(1.0);
            (v * gain * fade) as f32
        })
        .collect()
}

/// WAV PCM 16 bits mono (o mesmo formato que o Android grava).
pub fn to_wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0 * 0.9) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

static INTRO_WAV: OnceLock<Vec<u8>> = OnceLock::new();

/// WAV da intro, gerado na primeira chamada (chame cedo, numa thread, para não atrasar).
pub fn intro_wav() -> &'static [u8] {
    INTRO_WAV.get_or_init(|| to_wav(&intro_samples()))
}

/// Toca a intro sem bloquear (Windows). Começa junto com `HeroIntro::new()`.
#[cfg(windows)]
pub fn play_intro() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let wav = intro_wav();
    // SAFETY: com SND_MEMORY o primeiro argumento aponta para o WAV inteiro na memória; ele é
    // estático (OnceLock), então vive enquanto o som toca de forma assíncrona.
    unsafe {
        PlaySoundW(
            PCWSTR(wav.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
        .as_bool()
    }
}

/// Corta o som (ao pular a entrada ou entrar no hub).
#[cfg(windows)]
pub fn stop() {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_PURGE};
    // SAFETY: nome nulo com SND_PURGE apenas para o som atual.
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_PURGE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intro_is_5_6_seconds_peak_normalised() {
        let s = intro_samples();
        assert_eq!(s.len(), (5.6 * f64::from(RATE)) as usize);
        let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.9 * INTRO_VOLUME as f32).abs() < 0.02, "{peak}");
        // Silêncio antes do primeiro pad (0,12 s), som depois.
        let rms = |a: usize, b: usize| {
            (s[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt()
        };
        assert!(rms(0, 4000) < 0.01);
        assert!(rms(44_100, 88_200) > 0.05);
        let wav = to_wav(&s);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + s.len() * 2);
    }
}
