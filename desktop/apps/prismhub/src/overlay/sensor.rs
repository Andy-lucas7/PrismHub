//! Leituras do Windows que podem levar dezenas de ms (contadores de uso, arranjo das telas, lista de
//! janelas), feitas numa thread só delas: na thread da tela, uma por segundo virava um engasgo por
//! segundo. Quem pede recebe a resposta num quadro seguinte.

use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;

use super::sys;
use super::telemetry::{Probe, Stats};
use super::{monitors, tasks, win};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// `true` = com tudo o que o painel de desempenho mostra.
    Stats(bool),
    Screens,
    Tasks,
}

pub enum Reading {
    Stats(Stats),
    Screens { projecting: bool, screens: Vec<monitors::Screen> },
    Tasks(Vec<tasks::Task>),
}

/// Depois disto sem amostras, a próxima mediria o tempo todo em que ninguém olhava.
const STALE: Duration = Duration::from_secs(3);
const FRESH: Duration = Duration::from_millis(120);

/// A thread nasce no primeiro pedido e morre com quem pede.
#[derive(Default)]
pub struct Sensor {
    link: Option<(mpsc::Sender<Ask>, mpsc::Receiver<Reading>)>,
    waiting: Vec<Ask>,
}

impl Sensor {
    /// Pede uma leitura; o mesmo pedido ainda sem resposta não entra de novo na fila.
    pub fn ask(&mut self, what: Ask) {
        if self.waiting.contains(&what) {
            return;
        }
        let (tx, _) = self.link.get_or_insert_with(start);
        if tx.send(what).is_ok() {
            self.waiting.push(what);
        } else {
            self.link = None;
            self.waiting.clear();
        }
    }

    pub fn take(&mut self) -> Option<Reading> {
        let got = self.link.as_ref()?.1.try_recv().ok()?;
        let answers = |w: &Ask| matches!((w, &got), (Ask::Stats(_), Reading::Stats(_)) | (Ask::Screens, Reading::Screens { .. }) | (Ask::Tasks, Reading::Tasks(_)));
        // As respostas vêm na ordem dos pedidos.
        if let Some(i) = self.waiting.iter().position(answers) {
            self.waiting.remove(i);
        }
        Some(got)
    }
}

fn start() -> (mpsc::Sender<Ask>, mpsc::Receiver<Reading>) {
    let (tx, asks) = mpsc::channel();
    let (out, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-sensor".into()).spawn(move || {
        let mut probe: Option<(Probe, Instant)> = None;
        while let Ok(what) = asks.recv() {
            let reading = match what {
                Ask::Stats(full) => Reading::Stats(stats(&mut probe, full)),
                Ask::Screens => Reading::Screens { projecting: sys::projecting(), screens: monitors::list() },
                Ask::Tasks => Reading::Tasks(tasks::list()),
            };
            if out.send(reading).is_err() {
                return;
            }
            // Sem janela (0), o Windows entenderia "todas".
            let ov = win::HWND_OVERLAY.load(Ordering::Relaxed);
            if ov != 0 {
                win::invalidate(HWND(ov as _));
            }
        }
    });
    (tx, rx)
}

/// Uso desde a última amostra; sem uma recente, mede agora um intervalo curto.
fn stats(probe: &mut Option<(Probe, Instant)>, full: bool) -> Stats {
    let (p, last) = probe.get_or_insert_with(|| (Probe::new(), Instant::now() - STALE));
    if last.elapsed() >= STALE {
        p.sample(full);
        std::thread::sleep(FRESH);
    }
    *last = Instant::now();
    p.sample(full)
}
