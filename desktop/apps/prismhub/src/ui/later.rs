//! Contas pesadas (ler e decodificar arquivos) que o desenho pede e não pode esperar: a primeira
//! pergunta vai para uma thread, a tela segue sem a resposta e é redesenhada quando ela chega.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

type Job = Box<dyn FnOnce() + Send>;

/// Uma thread só para todas as contas: elas não disputam a CPU com o quadro.
fn send(job: Job) -> bool {
    static QUEUE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let _ = std::thread::Builder::new().name("prismhub-later".into()).spawn(move || {
            for job in rx {
                // Um arquivo ruim custa a resposta dele, não a thread.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_ok() {
                    nivra::images::wake();
                }
            }
        });
        Mutex::new(tx)
    });
    queue.lock().unwrap_or_else(|e| e.into_inner()).send(job).is_ok()
}

/// Respostas guardadas por chave. `None` na resposta também é resposta: não pergunta de novo.
pub struct Later<K, T>(Mutex<Option<HashMap<K, Option<T>>>>);

impl<K: Eq + Hash + Clone + Send + 'static, T: Clone + Send + 'static> Later<K, T> {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// A resposta, se já houver. Na primeira vez manda `make` para a outra thread.
    pub fn get<Q>(&'static self, key: &Q, make: impl FnOnce(&K) -> Option<T> + Send + 'static) -> Option<T>
    where
        K: std::borrow::Borrow<Q>,
        Q: Eq + Hash + ToOwned<Owned = K> + ?Sized,
    {
        let mut slots = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let map = slots.get_or_insert_with(HashMap::new);
        if let Some(v) = map.get(key) {
            return v.clone();
        }
        let key = key.to_owned();
        map.insert(key.clone(), None);
        drop(slots);
        send(Box::new(move || {
            let v = make(&key);
            if let Some(map) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                map.insert(key, v);
            }
        }));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::Later;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn responde_depois_e_pergunta_uma_vez_so() {
        static L: Later<String, u32> = Later::new();
        static ASKED: AtomicU32 = AtomicU32::new(0);
        let ask = |k: &str| {
            L.get(k, |k| {
                ASKED.fetch_add(1, Ordering::Relaxed);
                k.parse().ok()
            })
        };
        assert_eq!(ask("7"), None, "não pode esperar a conta");
        let t = std::time::Instant::now();
        while ask("7").is_none() && t.elapsed().as_secs() < 5 {
            std::thread::yield_now();
        }
        assert_eq!(ask("7"), Some(7));
        ask("x");
        ask("x");
        // A fila é uma só: respondida a seguinte, a anterior já foi feita.
        while ask("8").is_none() && t.elapsed().as_secs() < 5 {
            std::thread::yield_now();
        }
        assert_eq!(ask("x"), None);
        assert_eq!(ASKED.load(Ordering::Relaxed), 3);
    }
}
