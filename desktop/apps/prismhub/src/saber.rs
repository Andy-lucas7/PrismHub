//! Easter egg da splash: o zumbido de "sabre" que segue o dedo (touchpad) ou o analógico.
//! Port do `SaberHum.kt` do Android: vozes suaves desafinadas (Ré3 · Lá3 · Ré4) por um
//! passa-baixa e dois formantes, então um puxão para a esquerda soa "uon", o centro "uan" e a
//! direita "uen". Mais rápido = mais alto e brilhante; para cima sobe o tom. Sintetizado em
//! tempo real no callback de áudio do SDL3.

use std::f64::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use prism_ui::sdl::sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use prism_ui::sdl::sdl3::AudioSubsystem;

const RATE: i32 = 44_100;

#[derive(Default)]
struct Targets {
    gain: AtomicU32,
    vowel: AtomicU32,
    pitch: AtomicU32,
}

impl Targets {
    fn load(a: &AtomicU32) -> f64 {
        f64::from(f32::from_bits(a.load(Ordering::Relaxed)))
    }
}

pub struct SaberHum {
    targets: Arc<Targets>,
    _stream: AudioStreamWithCallback<Voice>,
}

impl SaberHum {
    pub fn new(audio: &AudioSubsystem) -> Result<Self, String> {
        let targets = Arc::new(Targets::default());
        let spec = AudioSpec { freq: Some(RATE), channels: Some(1), format: Some(AudioFormat::f32_sys()) };
        let stream = audio
            .open_playback_stream(&spec, Voice::new(Arc::clone(&targets)))
            .map_err(|e| e.to_string())?;
        stream.resume().map_err(|e| e.to_string())?;
        Ok(Self { targets, _stream: stream })
    }

    /// `gain` 0..1, `vowel` -1..1 (esquerda → direita), `pitch` -1..1 (baixo → cima).
    /// Ganho 0 = silêncio (com cauda suave).
    pub fn update(&self, gain: f32, vowel: f32, pitch: f32) {
        let t = &self.targets;
        t.gain.store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        t.vowel.store(vowel.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        t.pitch.store(pitch.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

const NOTES: [f64; 3] = [146.83, 220.0, 293.66];
const DETUNE: [f64; 3] = [-0.08, 0.0, 0.07];

struct Voice {
    targets: Arc<Targets>,
    phases: [f64; 9],
    g: f64,
    v: f64,
    p: f64,
    lp1: f64,
    lp2: f64,
    f1: Formant,
    f2: Formant,
    t: f64,
    buf: Vec<f32>,
}

impl Voice {
    fn new(targets: Arc<Targets>) -> Self {
        let mut phases = [0.0; 9];
        for (i, p) in phases.iter_mut().enumerate() {
            *p = i as f64 * 0.13;
        }
        Self {
            targets,
            phases,
            g: 0.0,
            v: 0.0,
            p: 0.0,
            lp1: 0.0,
            lp2: 0.0,
            f1: Formant::default(),
            f2: Formant::default(),
            t: 0.0,
            buf: Vec::with_capacity(4096),
        }
    }
}

impl AudioCallback<f32> for Voice {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        let n = requested.max(0) as usize;
        self.buf.clear();
        let tg = Targets::load(&self.targets.gain);
        let tv = Targets::load(&self.targets.vowel);
        let tp = Targets::load(&self.targets.pitch);
        if tg <= 0.0 && self.g < 0.0005 {
            self.g = 0.0;
            self.buf.resize(n, 0.0);
            let _ = stream.put_data_f32(&self.buf);
            return;
        }
        let rate = f64::from(RATE);
        let mut i = 0;
        while i < n {
            // Formantes seguem a vogal uma vez por bloco (barato e suave o bastante).
            let vow = self.v;
            let (fo1, fo2) = if vow < 0.0 {
                (lerp(700.0, 450.0, -vow), lerp(1200.0, 820.0, -vow))
            } else {
                (lerp(700.0, 500.0, vow), lerp(1200.0, 1900.0, vow))
            };
            self.f1.set(fo1, 3.5);
            self.f2.set(fo2, 5.0);
            let end = (i + 256).min(n);
            while i < end {
                self.g += (tg - self.g) * if tg > self.g { 0.0016 } else { 0.00018 };
                self.v += (tv - self.v) * 0.0009;
                self.p += (tp - self.p) * 0.0009;
                let vibrato = 1.0 + 0.0045 * (2.0 * PI * 5.2 * self.t).sin();
                let mul = 2f64.powf(self.p * 4.0 / 12.0) * vibrato;
                let mut src = 0.0;
                let mut k = 0;
                for note in NOTES {
                    for d in DETUNE {
                        let hz = note * mul * 2f64.powf(d / 12.0);
                        let ph = &mut self.phases[k];
                        *ph += hz / rate;
                        *ph -= ph.floor();
                        src += (1.0 - 4.0 * (*ph - 0.5).abs()) * 0.55 + (2.0 * PI * *ph).sin() * 0.45;
                        k += 1;
                    }
                }
                src /= self.phases.len() as f64;
                let cut = 280.0 + 2300.0 * self.g;
                let a = 1.0 - (-2.0 * PI * cut / rate).exp();
                self.lp1 += a * (src - self.lp1);
                self.lp2 += a * (self.lp1 - self.lp2);
                let y = self.lp2 * 0.75 + self.f1.process(src) * 0.55 + self.f2.process(src) * 0.35 * self.g;
                self.buf.push((y * self.g * 0.9).clamp(-1.0, 1.0) as f32);
                self.t += 1.0 / rate;
                i += 1;
            }
        }
        let _ = stream.put_data_f32(&self.buf);
    }
}

fn lerp(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}

/// Passa-banda biquad (RBJ).
#[derive(Default)]
struct Formant {
    b0: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Formant {
    fn set(&mut self, hz: f64, q: f64) {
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
