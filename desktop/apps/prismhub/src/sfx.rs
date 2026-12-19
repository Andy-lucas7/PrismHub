//! Sons da interface: um mixer nativo no stream de áudio do SDL3 (o mesmo que o zumbido do
//! sabre usa), sem WebView nem biblioteca extra. Os temas vêm de `prism_cat::sound` (o mesmo
//! sintetizador do Android); cada som é gerado uma vez numa thread e fica na memória.
//!
//! Tocar é só empilhar uma voz (um `Arc` e um índice): custa nada na thread da interface, e o
//! callback de áudio só trabalha enquanto há voz tocando. Sem duplicar: o mesmo som reinicia em
//! vez de empilhar, um intervalo mínimo separa os sons e, em cada quadro, só o mais marcante
//! entra (`intent` e `flush`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use prism_cat::sound::{Sfx, Theme};
use prism_ui::sdl::sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use prism_ui::sdl::sdl3::AudioSubsystem;

const RATE: i32 = 44_100;
/// Vozes ao mesmo tempo (o resto é ignorado).
const MAX_VOICES: usize = 6;
/// Intervalo mínimo entre dois sons quaisquer, e entre dois "move".
const MIN_GAP: Duration = Duration::from_millis(28);
const MOVE_GAP: Duration = Duration::from_millis(55);
/// O volume salvo (0 a 1) vira ganho com folga: os sons já vêm com o nível do Android.
const GAIN: f32 = 1.5;

const ALL_SFX: [Sfx; 7] = [Sfx::Select, Sfx::Move, Sfx::Back, Sfx::Section, Sfx::Layout, Sfx::Open, Sfx::Enter];

type Bank = HashMap<(Theme, Sfx), Arc<Vec<f32>>>;

struct Voice {
    sfx: Sfx,
    data: Arc<Vec<f32>>,
    pos: usize,
    gain: f32,
}

struct Shared {
    voices: Mutex<Vec<Voice>>,
    bank: Mutex<Bank>,
    loading: Mutex<Vec<Theme>>,
    last: Mutex<Option<(Instant, Sfx)>>,
    theme: AtomicU8,
    volume: AtomicU32,
    enabled: AtomicBool,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

fn shared() -> &'static Arc<Shared> {
    SHARED.get_or_init(|| {
        Arc::new(Shared {
            voices: Mutex::new(Vec::with_capacity(MAX_VOICES)),
            bank: Mutex::new(HashMap::new()),
            loading: Mutex::new(Vec::new()),
            last: Mutex::new(None),
            theme: AtomicU8::new(theme_id(Theme::Modern)),
            volume: AtomicU32::new(0.66f32.to_bits()),
            enabled: AtomicBool::new(true),
        })
    })
}

fn theme_id(t: Theme) -> u8 {
    Theme::ALL.iter().position(|x| *x == t).unwrap_or(1) as u8
}

fn theme_of(id: u8) -> Theme {
    Theme::ALL.get(id as usize).copied().unwrap_or(Theme::Modern)
}

/// Dono do stream de áudio (largar encerra os sons).
pub struct Engine {
    _stream: AudioStreamWithCallback<Mixer>,
}

impl Engine {
    pub fn new(audio: &AudioSubsystem) -> Result<Self, String> {
        let spec = AudioSpec { freq: Some(RATE), channels: Some(1), format: Some(AudioFormat::f32_sys()) };
        let stream = audio
            .open_playback_stream(&spec, Mixer { shared: Arc::clone(shared()), buf: Vec::with_capacity(4096) })
            .map_err(|e| e.to_string())?;
        stream.resume().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream })
    }
}

struct Mixer {
    shared: Arc<Shared>,
    buf: Vec<f32>,
}

impl AudioCallback<f32> for Mixer {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        let n = requested.max(0) as usize;
        let Ok(mut voices) = self.shared.voices.lock() else { return };
        self.buf.clear();
        self.buf.resize(n, 0.0);
        if voices.is_empty() {
            // Sem voz: silêncio (o SDL chama de novo quando precisar; sem dados ele insistiria).
            drop(voices);
            let _ = stream.put_data_f32(&self.buf);
            return;
        }
        for v in voices.iter_mut() {
            let end = (v.pos + n).min(v.data.len());
            for (o, s) in self.buf.iter_mut().zip(&v.data[v.pos..end]) {
                *o += s * v.gain;
            }
            v.pos = end;
        }
        voices.retain(|v| v.pos < v.data.len());
        drop(voices);
        for s in &mut self.buf {
            *s = s.clamp(-1.0, 1.0);
        }
        let _ = stream.put_data_f32(&self.buf);
    }
}

/// Aplica as preferências (barato: chame a cada quadro).
pub fn configure(theme: Theme, volume: f32, on: bool) {
    let s = shared();
    let id = theme_id(theme);
    if s.theme.swap(id, Ordering::Relaxed) != id {
        prepare(theme);
    }
    s.volume.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    s.enabled.store(on, Ordering::Relaxed);
}

/// Ganho atual (0 quando os sons estão desligados): serve também à entrada.
pub fn gain() -> f32 {
    let s = shared();
    if !s.enabled.load(Ordering::Relaxed) || theme_of(s.theme.load(Ordering::Relaxed)) == Theme::Off {
        return 0.0;
    }
    f32::from_bits(s.volume.load(Ordering::Relaxed)) * GAIN
}

/// Gera os sons do tema numa thread, para o primeiro toque não atrasar.
pub fn prepare(theme: Theme) {
    if theme == Theme::Off {
        return;
    }
    let s = shared();
    {
        let mut loading = s.loading.lock().unwrap_or_else(|e| e.into_inner());
        if loading.contains(&theme) {
            return;
        }
        loading.push(theme);
    }
    let s = Arc::clone(s);
    let _ = std::thread::Builder::new().name("prism-sfx".into()).spawn(move || {
        for sfx in ALL_SFX {
            let samples = Arc::new(prism_cat::sound::sfx_samples(theme, sfx));
            if let Ok(mut b) = s.bank.lock() {
                b.insert((theme, sfx), samples);
            }
        }
    });
}

fn push(theme: Theme, sfx: Sfx, force: bool) -> bool {
    let s = shared();
    let gain = gain();
    if gain <= 0.0 && !force {
        return false;
    }
    let data = s.bank.lock().ok().and_then(|b| b.get(&(theme, sfx)).cloned());
    let Some(data) = data else {
        prepare(theme);
        return false;
    };
    let now = Instant::now();
    if let Ok(mut last) = s.last.lock() {
        if !force {
            if let Some((t, prev)) = *last {
                let gap = if sfx == Sfx::Move || prev == Sfx::Move { MOVE_GAP } else { MIN_GAP };
                if now.duration_since(t) < gap && sfx != Sfx::Enter {
                    return false;
                }
            }
        }
        *last = Some((now, sfx));
    }
    let Ok(mut voices) = s.voices.lock() else { return false };
    // O mesmo som reinicia em vez de empilhar; um "move" curto some quando algo maior toca.
    voices.retain(|v| v.sfx != sfx);
    if sfx != Sfx::Move {
        voices.retain(|v| v.sfx != Sfx::Move);
    }
    if voices.len() >= MAX_VOICES {
        voices.remove(0);
    }
    let g = if force { f32::from_bits(s.volume.load(Ordering::Relaxed)).max(0.2) * GAIN } else { gain };
    voices.push(Voice { sfx, data, pos: 0, gain: g });
    true
}

/// Toca um som no tema e volume atuais (ignora se desligado).
pub fn play(sfx: Sfx) {
    let theme = theme_of(shared().theme.load(Ordering::Relaxed));
    if theme != Theme::Off {
        push(theme, sfx, false);
    }
}

/// Amostra de um tema ao escolhê-lo nas configurações (toca mesmo se os sons estão desligados).
pub fn preview(theme: Theme) {
    if theme != Theme::Off {
        push(theme, Sfx::Select, true);
    }
}

static INTENTS: Mutex<Vec<Sfx>> = Mutex::new(Vec::new());

fn rank(s: Sfx) -> u8 {
    match s {
        Sfx::Enter => 7,
        Sfx::Open => 6,
        Sfx::Back => 5,
        Sfx::Section | Sfx::Layout => 4,
        Sfx::Select => 3,
        Sfx::Move => 1,
    }
}

/// Pede um som neste quadro. Quem reage a um botão só diz o que aconteceu; `flush` decide.
pub fn intent(s: Sfx) {
    if let Ok(mut v) = INTENTS.lock() {
        if v.len() < 16 {
            v.push(s);
        }
    }
}

fn best(v: &[Sfx]) -> Option<Sfx> {
    v.iter().copied().max_by_key(|s| rank(*s))
}

/// Toca o pedido mais marcante do quadro (só um: uma ação que também abre uma tela soa uma vez).
pub fn flush() {
    let pick = INTENTS.lock().ok().and_then(|mut v| {
        let b = best(&v);
        v.clear();
        b
    });
    if let Some(s) = pick {
        play(s);
    }
}

/// Descarta os pedidos (ex.: durante a entrada, que tem o som dela).
pub fn clear_intents() {
    if let Ok(mut v) = INTENTS.lock() {
        v.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_notable_sound_wins() {
        assert_eq!(best(&[Sfx::Move, Sfx::Select, Sfx::Open]), Some(Sfx::Open));
        assert_eq!(best(&[Sfx::Move, Sfx::Select]), Some(Sfx::Select));
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn theme_ids_round_trip() {
        for t in Theme::ALL {
            assert_eq!(theme_of(theme_id(t)), t);
        }
    }
}
