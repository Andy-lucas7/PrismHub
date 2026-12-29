//! Som da entrada: o mesmo sintetizador do Android (`PrismSounds`, tema Moderno, `Sfx.INTRO`),
//! portado amostra a amostra. Um "wuõõn" grave que floresce quando o gato acende (0,21 s), um
//! brilho sob as luzes (0,62 s) e um acorde suave quando a frase aparece (1,21 s), com reverb de
//! sala. Fica em sincronia com [`crate::HeroIntro`] (começam no mesmo instante; a cauda do som passa dos 2 s).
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
        attack: 0.2,
        decay: 0.5,
        cut_from: 180.0,
        cut_peak: 1100.0,
        cut_to: 450.0,
        start: 0.04,
        level: 0.75,
    },
    Pad {
        notes: &[261.63, 392.0, 523.25],
        glide_semis: 1.0,
        attack: 0.05,
        decay: 0.6,
        cut_from: 300.0,
        cut_peak: 2800.0,
        cut_to: 850.0,
        start: 0.21,
        level: 1.0,
    },
    Pad {
        notes: &[659.25, 987.77],
        glide_semis: 0.0,
        attack: 0.3,
        decay: 0.5,
        cut_from: 500.0,
        cut_peak: 2300.0,
        cut_to: 1100.0,
        start: 0.62,
        level: 0.45,
    },
    Pad {
        notes: &[523.25, 783.99, 1046.5],
        glide_semis: 0.5,
        attack: 0.05,
        decay: 0.5,
        cut_from: 600.0,
        cut_peak: 3000.0,
        cut_to: 1200.0,
        start: 1.21,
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
    let mut out = modern(2.6, 0.34, &INTRO_PADS, 0.25, 250.0, 1400.0);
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

/// Toca a intro com um ganho (volume dos sons das configurações). Gera o WAV escalado e o deixa
/// vivo até o fim do programa (ele toca de forma assíncrona). `gain <= 0` não toca.
#[cfg(windows)]
pub fn play_intro_gain(gain: f32) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    if gain <= 0.0 {
        return false;
    }
    if (gain - 1.0).abs() < 0.02 {
        return play_intro();
    }
    let scaled: Vec<f32> = intro_samples().iter().map(|s| (s * gain).clamp(-1.0, 1.0)).collect();
    let wav: &'static [u8] = Box::leak(to_wav(&scaled).into_boxed_slice());
    // SAFETY: o WAV é 'static (vazado de propósito), vivo enquanto o som toca.
    unsafe { PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT).as_bool() }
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

// ───────────────────────── Sons da interface (os 4 temas do Android) ─────────────────────────

/// Tema de som (igual ao `SoundTheme` do Android).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    Off,
    Modern,
    Notes,
    Fun,
    Retro,
}

impl Theme {
    pub const ALL: [Theme; 5] = [Theme::Off, Theme::Modern, Theme::Notes, Theme::Fun, Theme::Retro];
    pub fn label(self) -> &'static str {
        match self {
            Theme::Off => "Desligado",
            Theme::Modern => "Moderno",
            Theme::Notes => "Notas",
            Theme::Fun => "Divertido",
            Theme::Retro => "Retrô",
        }
    }
    pub fn note(self) -> &'static str {
        match self {
            Theme::Off => "Sem sons",
            Theme::Modern => "Tons macios com ar e ambiente: wuõn, zuãn",
            Theme::Notes => "Piano macio, sempre em harmonia",
            Theme::Fun => "Toques de vidro e sininhos",
            Theme::Retro => "8 bits, como os consoles antigos",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Theme::Off => "off",
            Theme::Modern => "moderno",
            Theme::Notes => "notas",
            Theme::Fun => "divertido",
            Theme::Retro => "retro",
        }
    }
}

/// Sons curtos da interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Move,
    Select,
    Back,
    Section,
    Layout,
    Open,
    Enter,
    /// O jogo passando para o celular (a onda).
    Burst,
}

fn pad1(notes: &'static [f64], glide: f64, attack: f64, decay: f64, cut: (f64, f64, f64), start: f64, level: f64) -> Pad {
    Pad { notes, glide_semis: glide, attack, decay, cut_from: cut.0, cut_peak: cut.1, cut_to: cut.2, start, level }
}

fn render_modern(sfx: Sfx) -> Vec<f32> {
    match sfx {
        Sfx::Burst => burst(),
        Sfx::Move => modern(0.32, 0.16, &[pad1(&[523.25, 784.0], -0.6, 0.006, 0.05, (2200.0, 2600.0, 700.0), 0.0, 0.9)], 0.0, 1000.0, 1000.0),
        Sfx::Select => modern(
            1.1,
            0.32,
            &[
                pad1(&[220.0, 329.63, 440.0], 1.0, 0.035, 0.32, (350.0, 2600.0, 900.0), 0.0, 1.0),
                pad1(&[659.25, 880.0], 0.0, 0.04, 0.28, (600.0, 3200.0, 1200.0), 0.07, 0.55),
            ],
            0.0,
            1000.0,
            1000.0,
        ),
        Sfx::Back => modern(0.6, 0.24, &[pad1(&[329.63, 493.88], -3.0, 0.02, 0.13, (2000.0, 2200.0, 400.0), 0.0, 1.0)], 0.0, 1000.0, 1000.0),
        Sfx::Section => modern(
            0.7,
            0.26,
            &[
                pad1(&[293.66, 440.0], 2.0, 0.07, 0.16, (250.0, 2000.0, 650.0), 0.0, 1.0),
                pad1(&[587.33, 880.0], 2.0, 0.09, 0.12, (400.0, 2400.0, 900.0), 0.02, 0.4),
            ],
            0.0,
            1000.0,
            1000.0,
        ),
        Sfx::Layout => modern(0.6, 0.24, &[pad1(&[392.0, 587.33], 0.7, 0.025, 0.13, (400.0, 2600.0, 800.0), 0.0, 1.0)], 0.0, 1000.0, 1000.0),
        Sfx::Enter => modern(1.4, 0.32, &[pad1(&[196.0, 293.66, 392.0], 2.0, 0.2, 0.35, (250.0, 3000.0, 1000.0), 0.0, 1.0)], 0.4, 300.0, 1800.0),
        Sfx::Open => modern(0.8, 0.3, &[pad1(&[261.63, 392.0, 523.25], 0.5, 0.06, 0.2, (300.0, 2000.0, 800.0), 0.0, 1.0)], 0.0, 1000.0, 1000.0),
    }
}

fn piano(seconds: f64, notes: &[(f64, f64)], velocity: f64, level: f64) -> Vec<f32> {
    let rate = f64::from(RATE);
    let n = (seconds * rate) as usize;
    let mut dry = vec![0.0f64; n];
    let stiffness = 0.00035;
    for &(hz, start) in notes {
        let s0 = (start * rate) as usize;
        let sustain = 1.1 * (440.0 / hz).sqrt();
        for k in 1..=9 {
            let kf = f64::from(k);
            let fk = kf * hz * (1.0 + stiffness * kf * kf).sqrt();
            if fk > 9000.0 {
                break;
            }
            let amp = kf.powf(-1.7) * (-(kf - 1.0) * (1.0 - velocity) * 0.45).exp();
            let tau = sustain / (1.0 + 0.45 * (kf - 1.0));
            for string in 0..2 {
                let f = fk * if string == 0 { 1.0 } else { 1.0006 };
                let ph0 = kf * 0.37 + f64::from(string) * 0.21;
                let end = n.min(s0 + (tau * 9.2 * rate) as usize);
                for (i, out) in dry.iter_mut().enumerate().take(end).skip(s0) {
                    let t = (i - s0) as f64 / rate;
                    let attack = (t / 0.004).min(1.0);
                    *out += (2.0 * PI * (f * t + ph0)).sin() * amp * attack * (-t / tau).exp() * 0.5;
                }
            }
        }
        // Martelo de feltro: poucos ms de ruído abafado.
        let mut rnd = Rng::new((hz * 10.0) as u64);
        let mut lp = 0.0;
        for (i, out) in dry.iter_mut().enumerate().take(n.min(s0 + (0.012 * rate) as usize)).skip(s0) {
            let t = (i - s0) as f64 / rate;
            lp += 0.15 * ((rnd.next_f64() * 2.0 - 1.0) - lp);
            *out += lp * (-t / 0.003).exp() * 0.25 * velocity;
        }
    }
    let wet = room_reverb(&dry);
    let mix: Vec<f64> = dry.iter().zip(&wet).map(|(d, w)| d + w * 0.22).collect();
    let peak = mix.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-6);
    finish(&mix, 0.9 * level / peak)
}

fn render_notes(sfx: Sfx) -> Vec<f32> {
    match sfx {
        Sfx::Burst => burst(),
        Sfx::Move => piano(0.7, &[(784.0, 0.0)], 0.35, 0.75),
        Sfx::Select => piano(1.6, &[(523.25, 0.0), (659.25, 0.045), (783.99, 0.09), (1046.5, 0.135)], 0.6, 1.0),
        Sfx::Back => piano(1.0, &[(783.99, 0.0), (659.25, 0.09)], 0.45, 1.0),
        Sfx::Section => piano(1.3, &[(440.0, 0.0), (523.25, 0.03), (659.25, 0.06)], 0.5, 1.0),
        Sfx::Layout => piano(1.0, &[(659.25, 0.0), (880.0, 0.07)], 0.45, 1.0),
        Sfx::Open => piano(1.2, &[(523.25, 0.0), (783.99, 0.0)], 0.45, 1.0),
        Sfx::Enter => piano(1.8, &[(523.25, 0.0), (659.25, 0.03), (783.99, 0.06), (1046.5, 0.09), (1318.5, 0.12)], 0.55, 1.0),
    }
}

fn buffer(seconds: f64, mut f: impl FnMut(f64) -> f64) -> Vec<f32> {
    let rate = f64::from(RATE);
    let n = (seconds * rate) as usize;
    (0..n)
        .map(|i| {
            let fade = (i as f64 / (rate * 0.002)).min(1.0) * ((n - i) as f64 / (rate * 0.004)).min(1.0);
            (f(i as f64 / rate) * fade) as f32
        })
        .collect()
}

fn env(t: f64, attack: f64, decay: f64) -> f64 {
    if t < 0.0 {
        0.0
    } else if t < attack {
        t / attack
    } else {
        (-(t - attack) / decay).exp()
    }
}

fn tone(t: f64, hz: f64) -> f64 {
    if t < 0.0 {
        0.0
    } else {
        (2.0 * PI * hz * t).sin()
    }
}

fn bell(t: f64, hz: f64) -> f64 {
    if t < 0.0 {
        0.0
    } else {
        (2.0 * PI * hz * t).sin() * 0.75 + (2.0 * PI * hz * 2.0 * t).sin() * 0.18 + (2.0 * PI * hz * 3.01 * t).sin() * 0.07
    }
}

fn chiptune(notes: &[(f64, f64)], volume: f64) -> Vec<f32> {
    let total: f64 = notes.iter().map(|n| n.1).sum::<f64>() + 0.02;
    let mut starts = Vec::with_capacity(notes.len());
    let mut acc = 0.0;
    for n in notes {
        starts.push(acc);
        acc += n.1;
    }
    buffer(total, |t| {
        let idx = starts.iter().rposition(|&s| s <= t).unwrap_or(0).min(notes.len() - 1);
        let (hz, len) = notes[idx];
        let local = t - starts[idx];
        if local > len || hz <= 0.0 {
            0.0
        } else {
            let ph = (t * hz) % 1.0;
            let square = if ph < 0.25 { 1.0 } else { -1.0 };
            let step_env = ((1.0 - local / len * 0.6) * 8.0).floor() / 8.0;
            square * step_env * volume
        }
    })
}

fn render_retro(sfx: Sfx) -> Vec<f32> {
    match sfx {
        Sfx::Burst => burst(),
        Sfx::Move => chiptune(&[(1760.0, 0.03)], 0.5),
        Sfx::Select => chiptune(&[(1046.5, 0.05), (1318.5, 0.05), (1568.0, 0.05), (2093.0, 0.12)], 0.6),
        Sfx::Back => chiptune(&[(784.0, 0.05), (523.25, 0.08)], 0.6),
        Sfx::Section => {
            let v: Vec<(f64, f64)> = (0..8).map(|i| (523.25 * 2f64.powf(f64::from(i) / 8.0), 0.018)).collect();
            chiptune(&v, 0.6)
        }
        Sfx::Layout => chiptune(&[(659.25, 0.045), (987.77, 0.07)], 0.6),
        Sfx::Open => chiptune(&[(783.99, 0.04), (1046.5, 0.04), (1318.5, 0.08)], 0.6),
        Sfx::Enter => {
            let v: Vec<(f64, f64)> = (0..12).map(|i| (392.0 * 2f64.powf(f64::from(i) / 6.0), 0.03)).collect();
            chiptune(&v, 0.6)
        }
    }
}

fn chimes(seconds: f64, notes: &[(f64, f64)]) -> Vec<f32> {
    buffer(seconds, |t| notes.iter().map(|&(hz, at)| env(t - at, 0.003, 0.18) * bell(t - at, hz)).sum::<f64>() * 0.45)
}

fn render_fun(sfx: Sfx) -> Vec<f32> {
    match sfx {
        Sfx::Burst => burst(),
        Sfx::Move => buffer(0.045, |t| env(t, 0.0015, 0.009) * (tone(t, 2093.0) * 0.7 + tone(t, 3136.0) * 0.3)),
        Sfx::Select => buffer(0.42, |t| env(t, 0.003, 0.09) * bell(t, 1318.5) * 0.8 + env(t - 0.075, 0.003, 0.14) * bell(t - 0.075, 1975.5)),
        Sfx::Back => buffer(0.16, |t| env(t, 0.002, 0.045) * tone(t, 1046.5 - 320.0 * (t / 0.16))),
        Sfx::Section => {
            let mut rnd = Rng::new(7);
            let mut lp = 0.0;
            buffer(0.22, |t| {
                let cutoff = 0.01 + 0.04 * (t / 0.22);
                lp += cutoff * ((rnd.next_f64() * 2.0 - 1.0) - lp);
                let swell = (PI * (t / 0.22).clamp(0.0, 1.0)).sin();
                lp * swell * 0.8 + env(t - 0.05, 0.004, 0.07) * tone(t, 1567.98) * 0.4
            })
        }
        Sfx::Layout => buffer(0.14, |t| env(t, 0.002, 0.035) * tone(t, 660.0 + 900.0 * (t / 0.14)) * 0.9),
        Sfx::Open => buffer(0.26, |t| env(t, 0.004, 0.06) * tone(t, 880.0) * 0.6 + env(t - 0.05, 0.004, 0.08) * tone(t - 0.05, 1318.5) * 0.6),
        Sfx::Enter => chimes(1.0, &[(1318.5, 0.0), (1568.0, 0.05), (2093.0, 0.1), (2637.0, 0.15), (3136.0, 0.2)]),
    }
}

/// O som da passagem do jogo para o celular: um fôlego enquanto a luz junta (0,28 s), depois um baque
/// grave, um brilho e ar que somem com a onda. O mesmo em todos os temas, igual ao do Android.
fn burst() -> Vec<f32> {
    let rate = f64::from(RATE);
    let n = (1.6 * rate) as usize;
    let hit = 0.28;
    let mut dry = vec![0.0f64; n];
    let mut seed = 0x2545_F491u64;
    let (mut air, mut rise, mut low) = (0.0f64, 0.0f64, 0.0f64);
    for (i, out) in dry.iter_mut().enumerate() {
        let t = i as f64 / rate;
        seed = (seed * 1_103_515_245 + 12_345) & 0x7FFF_FFFF;
        let noise = seed as f64 / 1_073_741_823.5 - 1.0;
        let u = t - hit;
        *out = if u < 0.0 {
            let k = t / hit;
            rise += (220.0 + 440.0 * k * k) / rate;
            air += (0.02 + 0.22 * k) * (noise - air);
            k * k * ((2.0 * PI * rise).sin() * 0.22 + air * 0.35)
        } else {
            low += (52.0 + 110.0 * (-u / 0.06).exp()) / rate;
            let mut v = (2.0 * PI * low).sin() * (-u / 0.22).exp() * 0.9;
            for (k, hz) in [880.0, 1318.5, 1760.0, 2637.0].into_iter().enumerate() {
                let w = u - k as f64 * 0.035;
                if w > 0.0 {
                    v += ((2.0 * PI * hz * w).sin() + (2.0 * PI * hz * 1.003 * w).sin())
                        * (w / 0.004).min(1.0)
                        * (-w / 0.42).exp()
                        * 0.07
                        / (1.0 + 0.4 * k as f64);
                }
            }
            air += (0.02 + 0.33 * (-u / 0.25).exp()) * (noise - air);
            v + air * (-u / 0.3).exp() * 0.45
        };
    }
    let wet = room_reverb(&dry);
    let mix: Vec<f64> = dry.iter().zip(&wet).map(|(d, w)| d + w * 0.3).collect();
    let peak = mix.iter().fold(1e-6f64, |m, v| m.max(v.abs()));
    finish(&mix, 0.9 / peak)
}

/// Amostras de um som da interface, já com o volume do Android.
pub fn sfx_samples(theme: Theme, sfx: Sfx) -> Vec<f32> {
    let mut out = match theme {
        Theme::Off => return Vec::new(),
        _ if sfx == Sfx::Burst => burst(),
        Theme::Modern => render_modern(sfx),
        Theme::Notes => render_notes(sfx),
        Theme::Fun => render_fun(sfx),
        Theme::Retro => render_retro(sfx),
    };
    let volume = match sfx {
        Sfx::Move => {
            if theme == Theme::Modern {
                0.5
            } else {
                0.32
            }
        }
        Sfx::Select | Sfx::Enter => 0.6,
        Sfx::Burst => 0.8,
        _ => 0.45,
    };
    for s in &mut out {
        *s *= volume;
    }
    out
}

static SFX_CACHE: std::sync::Mutex<Option<std::collections::HashMap<(Theme, Sfx), &'static [u8]>>> = std::sync::Mutex::new(None);

fn sfx_wav(theme: Theme, sfx: Sfx) -> Option<&'static [u8]> {
    if theme == Theme::Off {
        return None;
    }
    if let Some(w) = SFX_CACHE.lock().ok()?.as_ref().and_then(|m| m.get(&(theme, sfx)).copied()) {
        return Some(w);
    }
    // Gera fora do lock; o WAV vive até o fim do programa (o som toca de forma assíncrona).
    let wav: &'static [u8] = Box::leak(to_wav(&sfx_samples(theme, sfx)).into_boxed_slice());
    SFX_CACHE.lock().ok()?.get_or_insert_with(Default::default).insert((theme, sfx), wav);
    Some(wav)
}

/// Gera todos os sons do tema numa thread, para o primeiro toque não atrasar.
pub fn prepare(theme: Theme) {
    if theme == Theme::Off {
        return;
    }
    let _ = std::thread::Builder::new().name("prism-sfx".into()).spawn(move || {
        for sfx in [Sfx::Select, Sfx::Move, Sfx::Back, Sfx::Section, Sfx::Layout, Sfx::Open, Sfx::Enter] {
            let _ = sfx_wav(theme, sfx);
        }
    });
}

/// Toca um som da interface sem bloquear. Só toca se já estiver gerado (nunca atrasa o desenho).
#[cfg(windows)]
pub fn play(theme: Theme, sfx: Sfx) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let ready = SFX_CACHE.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&(theme, sfx)).copied()));
    let Some(wav) = ready else {
        prepare(theme);
        return;
    };
    // SAFETY: o WAV é 'static (vazado de propósito), vivo enquanto o som toca.
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(windows))]
pub fn play(_theme: Theme, _sfx: Sfx) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_renders_every_sound() {
        for theme in [Theme::Modern, Theme::Notes, Theme::Fun, Theme::Retro] {
            for sfx in [Sfx::Move, Sfx::Select, Sfx::Back, Sfx::Section, Sfx::Layout, Sfx::Open, Sfx::Enter, Sfx::Burst] {
                let s = sfx_samples(theme, sfx);
                assert!(s.len() > 500, "{theme:?} {sfx:?} curto: {}", s.len());
                assert!(s.iter().all(|v| v.is_finite()), "{theme:?} {sfx:?} tem NaN");
                let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.05 && peak <= 1.0, "{theme:?} {sfx:?} pico {peak}");
            }
        }
    }

    #[test]
    fn intro_is_2_6_seconds_peak_normalised() {
        let s = intro_samples();
        assert_eq!(s.len(), (2.6 * f64::from(RATE)) as usize);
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
