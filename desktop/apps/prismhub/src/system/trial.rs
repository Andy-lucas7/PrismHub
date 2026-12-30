//! Mudança que pode deixar a tela inutilizável: vale por alguns segundos e volta sozinha se
//! ninguém confirmar. Quem conta o tempo é uma thread própria, então volta mesmo com a interface
//! parada; largar o valor sem confirmar também desfaz.

use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const SECONDS: f32 = 15.0;

pub struct Trial {
    answer: Option<mpsc::Sender<bool>>,
    thread: Option<JoinHandle<()>>,
    deadline: Instant,
}

impl Trial {
    /// Chamar depois de aplicar a mudança: `keep` a grava, `undo` volta ao que era.
    pub fn start(keep: impl FnOnce() + Send + 'static, undo: impl FnOnce() + Send + 'static) -> Self {
        let wait = Duration::from_secs_f32(SECONDS);
        let (tx, rx) = mpsc::channel();
        let deadline = Instant::now() + wait;
        let thread = std::thread::Builder::new().name("prismhub-trial".into()).spawn(move || match rx.recv_timeout(wait) {
            Ok(true) => keep(),
            _ => undo(),
        });
        Self { answer: Some(tx), thread: thread.ok(), deadline }
    }

    pub fn left(&self) -> f32 {
        self.deadline.saturating_duration_since(Instant::now()).as_secs_f32()
    }

    /// Confirma ou desfaz e espera terminar (chamar fora do quadro).
    pub fn finish(mut self, keep: bool) {
        self.end(keep);
    }

    fn end(&mut self, keep: bool) {
        if let Some(tx) = self.answer.take() {
            let _ = tx.send(keep);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        self.end(false);
    }
}

#[cfg(test)]
mod tests {
    use super::Trial;
    use std::sync::{Arc, Mutex};

    fn run(end: impl FnOnce(Trial)) -> Vec<&'static str> {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (a, b) = (log.clone(), log.clone());
        end(Trial::start(move || a.lock().unwrap().push("keep"), move || b.lock().unwrap().push("undo")));
        let v = log.lock().unwrap().clone();
        v
    }

    #[test]
    fn keeps_only_when_confirmed() {
        assert_eq!(run(|t| t.finish(true)), ["keep"]);
        assert_eq!(run(|t| t.finish(false)), ["undo"]);
        assert_eq!(run(drop), ["undo"]);
    }
}
