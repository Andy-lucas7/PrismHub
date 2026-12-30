//! O pedido do celular para instalar ou remover o monitor virtual: baixa o pacote, pede a permissão do
//! Windows e roda a cópia elevada, que faz o trabalho (`prism_stream::vdriver`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

use prism_library::art::http;
use prism_stream::session::DriverAsk;
use prism_stream::vdriver;

use crate::elevation;

/// Passo ("downloading", "waiting", "done", "refused", "failed") e o motivo da falha.
pub type Step = (&'static str, String);

/// Onde a cópia elevada deixa o motivo de uma falha.
fn report_file() -> PathBuf {
    std::env::temp_dir().join("prismhub-tela.txt")
}

fn package() -> Result<PathBuf, String> {
    let file = std::env::temp_dir().join("prismhub-tela.zip");
    let bytes = http::get(vdriver::URL, None).ok_or("Não deu para baixar o driver. Confira a internet do PC.")?;
    if !vdriver::verified(&bytes) {
        return Err("O arquivo baixado não é o esperado. Nada foi instalado.".into());
    }
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

pub fn start(ask: DriverAsk, wake: Arc<dyn Fn() + Send + Sync>) -> mpsc::Receiver<Step> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let say = |s: &'static str, why: String| {
            let _ = tx.send((s, why));
            wake();
        };
        let mut args: Vec<OsString> = vec![vdriver::REMOVE_ARG.into()];
        if let DriverAsk::Install(modes) = ask {
            say("downloading", String::new());
            match package() {
                Ok(zip) => {
                    let modes: Vec<String> = modes.iter().map(|(w, h)| format!("{w}x{h}")).collect();
                    args = vec![vdriver::INSTALL_ARG.into(), zip.into(), modes.join(",").into()];
                }
                Err(e) => return say("failed", e),
            }
        }
        let report = report_file();
        let _ = std::fs::remove_file(&report);
        args.push(report.clone().into());
        say("waiting", String::new());
        match elevation::run_as_admin(&args) {
            None => say("refused", String::new()),
            Some(0) => say("done", String::new()),
            Some(_) => say("failed", std::fs::read_to_string(&report).unwrap_or_else(|_| "A instalação não terminou.".into())),
        }
    });
    rx
}

fn parse_modes(list: &OsString) -> Vec<(u32, u32)> {
    let mode = |m: &str| m.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    list.to_str().unwrap_or_default().split(',').filter_map(mode).collect()
}

/// A cópia elevada. Argumentos: o pacote e as resoluções (só ao instalar) e o arquivo do motivo.
pub fn elevated(install: bool, args: &[OsString]) -> i32 {
    let (result, report) = match (install, args) {
        (true, [zip, modes, report]) => (vdriver::install(Path::new(zip), &parse_modes(modes)), report),
        (false, [report]) => (vdriver::remove(), report),
        _ => return 2,
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            let _ = std::fs::write(report, e);
            1
        }
    }
}
