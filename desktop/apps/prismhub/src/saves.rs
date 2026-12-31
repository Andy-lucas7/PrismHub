//! Gravação das preferências fora da thread da janela: criar e trocar um arquivo espera o antivírus e o
//! disco, e isso já custou três quadros ao fechar as configurações.

use std::path::PathBuf;
use std::sync::{mpsc, OnceLock};
use std::time::Duration;

enum Ask {
    Write { path: PathBuf, bytes: Vec<u8>, what: &'static str },
    Done(mpsc::Sender<()>),
}

fn write(path: &std::path::Path, bytes: &[u8], what: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = crate::write_whole(path, bytes) {
        eprintln!("[prismhub] {what}: não foi salvo: {e}");
    }
}

static TO: OnceLock<Option<mpsc::Sender<Ask>>> = OnceLock::new();

fn worker() -> Option<mpsc::Sender<Ask>> {
    let (tx, rx) = mpsc::channel();
    let started = std::thread::Builder::new().name("prismhub-saves".into()).spawn(move || {
        while let Ok(ask) = rx.recv() {
            match ask {
                Ask::Write { path, bytes, what } => write(&path, &bytes, what),
                Ask::Done(tx) => {
                    let _ = tx.send(());
                }
            }
        }
    });
    started.ok().map(|_| tx)
}

/// Grava `bytes` em `path` logo, na ordem dos pedidos. `what` aparece no log se falhar.
pub fn later(path: PathBuf, bytes: Vec<u8>, what: &'static str) {
    let ask = Ask::Write { path, bytes, what };
    let left = match TO.get_or_init(worker) {
        Some(tx) => tx.send(ask).err().map(|e| e.0),
        None => Some(ask),
    };
    // Sem a thread, grava aqui mesmo.
    if let Some(Ask::Write { path, bytes, what }) = left {
        write(&path, &bytes, what);
    }
}

/// Espera o que já foi pedido chegar ao disco: antes de o processo sair e de ler esses arquivos de volta.
pub fn flush() {
    let Some(Some(tx)) = TO.get() else { return };
    let (done, wait) = mpsc::channel();
    if tx.send(Ask::Done(done)).is_ok() {
        let _ = wait.recv_timeout(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn last_write_wins_after_flush() {
        let path = std::env::temp_dir().join(format!("prismhub-saves-{}", std::process::id())).join("a.txt");
        for i in 0..20 {
            super::later(path.clone(), format!("{i}").into_bytes(), "teste");
        }
        super::flush();
        assert_eq!(std::fs::read(&path).unwrap(), b"19");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
