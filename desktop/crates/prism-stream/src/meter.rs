//! Registro da transmissão em `transmissao.log`, ao lado dos dados do app: uma linha por segundo com cada
//! etapa no PC (tela, conversão, codificação, envio) e outra com o que o celular recebeu e mostrou. Serve
//! para achar em que etapa os quadros somem.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Passou disto no começo de uma sessão, o arquivo recomeça.
const LIMIT: u64 = 2 << 20;

#[derive(Clone)]
pub struct Log(PathBuf);

impl Log {
    pub fn open(path: PathBuf) -> Self {
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
            let _ = std::fs::remove_file(&path);
        }
        Self(path)
    }

    pub fn line(&self, text: &str) {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let s = t.as_secs();
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.0) {
            // Hora UTC: basta para casar com o que a pessoa viu.
            let _ = writeln!(f, "{:02}:{:02}:{:02}.{:03} {text}", s / 3600 % 24, s / 60 % 60, s % 60, t.subsec_millis());
        }
    }
}

/// Onde a thread de vídeo está. Outra thread lê: uma chamada que não volta não escreve nada sozinha.
#[derive(Clone, Copy)]
pub enum Stage {
    /// Parada de propósito: pausa, jogo abrindo, tela protegida.
    Idle,
    Turn,
    OpenCapture,
    OpenEncoder,
    Capture,
    Convert,
    Encode,
    Send,
}

/// Passou disto na mesma etapa, travou.
const STUCK_MS: u64 = 2_000;

/// Etapa nos 8 bits de baixo e, acima, o milissegundo em que começou.
#[derive(Default)]
pub struct Watch(AtomicU64);

impl Watch {
    pub fn enter(&self, stage: Stage, now_ms: u64) {
        self.0.store(now_ms << 8 | stage as u64, Relaxed);
    }

    /// Como `enter`, mas quem repete a mesma etapa não zera o tempo dela.
    pub fn stay(&self, stage: Stage, now_ms: u64) {
        if self.0.load(Relaxed) & 0xff != stage as u64 {
            self.enter(stage, now_ms);
        }
    }

    /// A etapa travada e desde quando.
    pub fn stuck(&self, now_ms: u64) -> Option<(&'static str, u64)> {
        let v = self.0.load(Relaxed);
        let (stage, since) = (v & 0xff, v >> 8);
        if stage == Stage::Idle as u64 || now_ms.saturating_sub(since) < STUCK_MS {
            return None;
        }
        const NAMES: [&str; 8] = [
            "parado",
            "esperando a captura anterior",
            "abrindo a captura",
            "abrindo o codificador",
            "capturando a tela",
            "convertendo a imagem",
            "codificando",
            "esperando a rede levar o quadro",
        ];
        Some((NAMES.get(stage as usize).copied().unwrap_or("?"), since))
    }
}

/// Um segundo da thread de vídeo.
pub struct Meter {
    since: Instant,
    last: Instant,
    sent: u32,
    busy: u32,
    convert_max: Duration,
    encode_sum: Duration,
    encode_max: Duration,
    gap_max: Duration,
}

impl Default for Meter {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            since: now,
            last: now,
            sent: 0,
            busy: 0,
            convert_max: Duration::ZERO,
            encode_sum: Duration::ZERO,
            encode_max: Duration::ZERO,
            gap_max: Duration::ZERO,
        }
    }
}

impl Meter {
    /// O quadro anterior ainda não saiu: este foi perdido no envio.
    pub fn busy(&mut self) {
        self.busy += 1;
    }

    pub fn sent(&mut self, convert: Duration, encode: Duration) {
        let now = Instant::now();
        self.gap_max = self.gap_max.max(now - self.last);
        self.last = now;
        self.sent += 1;
        self.convert_max = self.convert_max.max(convert);
        self.encode_sum += encode;
        self.encode_max = self.encode_max.max(encode);
    }

    /// Escreve a linha quando fecha um segundo. `presents` são as imagens que a tela mostrou nele.
    pub fn flush(&mut self, log: &Log, presents: &mut u32, kbps: u32) {
        let t = self.since.elapsed();
        if t < Duration::from_secs(1) {
            return;
        }
        let ms = |d: Duration| d.as_secs_f32() * 1000.0;
        log.line(&format!(
            "pc tela={:.0} enviados={:.0} espera_envio={} converter_max={:.1} codificar={:.1}/{:.1} intervalo_max={:.0} kbps={kbps}",
            *presents as f32 / t.as_secs_f32(),
            self.sent as f32 / t.as_secs_f32(),
            self.busy,
            ms(self.convert_max),
            ms(self.encode_sum) / self.sent.max(1) as f32,
            ms(self.encode_max),
            ms(self.gap_max),
        ));
        *presents = 0;
        *self = Meter { last: self.last, ..Meter::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acusa_so_a_etapa_que_nao_anda() {
        let w = Watch::default();
        assert!(w.stuck(10_000).is_none());
        w.enter(Stage::Encode, 1_000);
        assert!(w.stuck(2_999).is_none());
        assert_eq!(w.stuck(3_000), Some(("codificando", 1_000)));
        w.stay(Stage::Send, 4_000);
        w.stay(Stage::Send, 9_000);
        assert_eq!(w.stuck(9_000), Some(("esperando a rede levar o quadro", 4_000)));
        w.enter(Stage::Idle, 9_000);
        assert!(w.stuck(60_000).is_none());
    }
}
