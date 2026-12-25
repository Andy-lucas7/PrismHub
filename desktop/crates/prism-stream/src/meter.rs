//! Registro da transmissão em `transmissao.log`, ao lado dos dados do app: uma linha por segundo com cada
//! etapa no PC (tela, conversão, codificação, envio) e outra com o que o celular recebeu e mostrou. Serve
//! para achar em que etapa os quadros somem.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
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
