//! Números que os widgets mostram (processador, placa de vídeo, memória, volume, discos e rede). Uma thread só,
//! que mede apenas o que está à vista e dorme quando não há nada para medir.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::overlay::telemetry::Probe;
use crate::system::{controls, device, network};

const PERIOD: Duration = Duration::from_secs(2);
/// Uma leitura feita antes de o volume mudar aqui ainda pode chegar por este tempo.
const STALE: Duration = Duration::from_millis(300);
/// O espaço livre muda devagar, e perguntar pode acordar um disco parado.
const DISKS_EVERY: Duration = Duration::from_secs(30);
/// Discos que cabem no widget.
pub const DISKS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub system: bool,
    pub volume: bool,
    pub disks: bool,
    pub net: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    pub letter: char,
    /// GB livres e no total.
    pub free: u32,
    pub total: u32,
}

/// Em % inteiras: a mesma leitura não pede quadro novo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub cpu: u8,
    pub gpu: Option<u8>,
    pub memory: u8,
    pub volume: Option<u8>,
    pub disks: [Option<Drive>; DISKS],
    /// Bytes por segundo recebidos e enviados.
    pub net: Option<(u32, u32)>,
}

/// Bytes por segundo, em KB inteiros para o ruído de fundo não pedir quadro. Contador que voltou
/// (placa trocada) vale zero.
fn rate(old: u64, new: u64, secs: f64) -> u32 {
    let kb = (new.saturating_sub(old) as f64 / secs / 1024.0).round();
    (kb * 1024.0).min(f64::from(u32::MAX)) as u32
}

pub struct Live {
    tx: mpsc::Sender<Want>,
    rx: mpsc::Receiver<Now>,
    want: Want,
    pub now: Now,
    /// Quando o próprio hub mudou o volume.
    set_at: Option<Instant>,
}

fn percent(v: f32) -> u8 {
    v.round().clamp(0.0, 100.0) as u8
}

impl Live {
    pub fn start() -> Self {
        let (tx, inbox) = mpsc::channel::<Want>();
        let (out, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-widgets".into()).spawn(move || {
            crate::ui::dialogs::com_init();
            let mut want = Want::default();
            let mut probe = None;
            let mut now = Now::default();
            let mut disks_at: Option<Instant> = None;
            // Última leitura dos contadores da rede: a velocidade é a diferença.
            let mut bytes: Option<(Instant, (u64, u64))> = None;
            loop {
                let next = if want == Want::default() { inbox.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) } else { inbox.recv_timeout(PERIOD) };
                match next {
                    Ok(w) => want = w,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
                if want.system {
                    let p = probe.get_or_insert_with(|| {
                        // O uso é a diferença entre duas leituras: a primeira só marca o começo.
                        let mut p = Probe::new();
                        p.usage();
                        std::thread::sleep(Duration::from_millis(250));
                        p
                    });
                    let s = p.usage();
                    now.cpu = percent(s.cpu);
                    now.gpu = s.gpu.map(percent);
                    now.memory = percent(100.0 * s.ram_used / s.ram_total.max(0.1));
                } else {
                    probe = None;
                }
                if want.volume {
                    now.volume = controls::volume().map(|v| percent(v * 100.0));
                }
                if want.disks && disks_at.is_none_or(|t| t.elapsed() >= DISKS_EVERY) {
                    let all = device::disks();
                    now.disks = std::array::from_fn(|i| {
                        all.get(i).map(|d| Drive { letter: d.letter.chars().next().unwrap_or('?'), free: d.free_gb.round() as u32, total: d.total_gb.round() as u32 })
                    });
                    disks_at = Some(Instant::now());
                }
                if want.net {
                    let (at, read) = (Instant::now(), network::traffic());
                    // Pedido novo no meio do período: um intervalo curto demais mede errado.
                    match bytes {
                        Some((then, old)) if at.duration_since(then) >= Duration::from_millis(500) => {
                            let s = at.duration_since(then).as_secs_f64();
                            now.net = Some((rate(old.0, read.0, s), rate(old.1, read.1, s)));
                            bytes = Some((at, read));
                        }
                        Some(_) => {}
                        None => bytes = Some((at, read)),
                    }
                } else {
                    bytes = None;
                    now.net = None;
                }
                if out.send(now).is_err() {
                    return;
                }
            }
        });
        Self { tx, rx, want: Want::default(), now: Now::default(), set_at: None }
    }

    pub fn want(&mut self, w: Want) {
        if self.want != w {
            self.want = w;
            let _ = self.tx.send(w);
        }
    }

    /// O volume que o hub acabou de pôr (0 a 1).
    pub fn volume_is(&mut self, v: f32) {
        self.now.volume = Some(percent(v * 100.0));
        self.set_at = Some(Instant::now());
    }

    /// `true` = algum número mudou.
    pub fn poll(&mut self) -> bool {
        let Some(mut n) = self.rx.try_iter().last() else { return false };
        if self.set_at.is_some_and(|t| t.elapsed() < STALE) {
            n.volume = self.now.volume;
        }
        let changed = n != self.now;
        self.now = n;
        changed
    }
}
