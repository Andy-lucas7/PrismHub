//! Números que os widgets mostram (processador, placa de vídeo, memória e volume). Uma thread só,
//! que mede apenas o que está à vista e dorme quando não há nada para medir.

use std::sync::mpsc;
use std::time::Duration;

use crate::overlay::sys::Probe;
use crate::system::controls;

const PERIOD: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub system: bool,
    pub volume: bool,
}

/// Em % inteiras: a mesma leitura não pede quadro novo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub cpu: u8,
    pub gpu: Option<u8>,
    pub memory: u8,
    pub volume: Option<u8>,
}

pub struct Live {
    tx: mpsc::Sender<Want>,
    rx: mpsc::Receiver<Now>,
    want: Want,
    pub now: Now,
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
                        p.sample();
                        std::thread::sleep(Duration::from_millis(250));
                        p
                    });
                    let s = p.sample();
                    now.cpu = percent(s.cpu);
                    now.gpu = s.gpu.map(percent);
                    now.memory = percent(100.0 * s.ram_used / s.ram_total.max(0.1));
                } else {
                    probe = None;
                }
                if want.volume {
                    now.volume = controls::volume().map(|v| percent(v * 100.0));
                }
                if out.send(now).is_err() {
                    return;
                }
            }
        });
        Self { tx, rx, want: Want::default(), now: Now::default() }
    }

    pub fn want(&mut self, w: Want) {
        if self.want != w {
            self.want = w;
            let _ = self.tx.send(w);
        }
    }

    /// `true` = algum número mudou.
    pub fn poll(&mut self) -> bool {
        let Some(n) = self.rx.try_iter().last() else { return false };
        let changed = n != self.now;
        self.now = n;
        changed
    }
}
