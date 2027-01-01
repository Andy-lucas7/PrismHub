//! Leituras do Windows que podem levar dezenas de ms (contadores de uso, arranjo das telas, lista de
//! janelas), feitas numa thread só delas: na thread da tela, uma por segundo virava um engasgo por
//! segundo. Quem pede recebe a resposta num quadro seguinte.

use std::sync::atomic::Ordering;
use std::sync::mpsc;

use windows::Win32::Foundation::HWND;

use super::sys;
use super::telemetry::{Depth, Probe, Stats};
use super::{monitors, tasks, win};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Stats(Depth),
    Screens,
    Tasks,
}

pub enum Reading {
    Stats(Depth, Stats),
    Screens { projecting: bool, screens: Vec<monitors::Screen> },
    Tasks(Vec<tasks::Task>),
}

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
        // As respostas vêm na ordem dos pedidos.
        self.waiting.remove(0);
        Some(got)
    }
}

fn start() -> (mpsc::Sender<Ask>, mpsc::Receiver<Reading>) {
    let (tx, asks) = mpsc::channel();
    let (out, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-sensor".into()).spawn(move || {
        let mut probe: Option<Probe> = None;
        while let Ok(what) = asks.recv() {
            let reading = match what {
                Ask::Stats(depth) => Reading::Stats(depth, probe.get_or_insert_with(Probe::new).sample(depth)),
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
