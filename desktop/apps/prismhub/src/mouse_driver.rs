//! Instala e remove o mouse e o teclado USB virtuais a pedido das configurações: baixa o pacote, pede a
//! permissão do Windows e roda a cópia elevada, que faz o trabalho ([`prism_stream::vhid`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use prism_library::art::http;
use prism_stream::vhid;

use crate::{elevation, update};

#[derive(Clone, PartialEq)]
pub enum State {
    None,
    /// Instalado por aqui (dá para remover).
    Ours,
    /// Já estava no PC, de outro programa.
    Other,
    Downloading,
    /// Esperando a pessoa responder ao Windows.
    Asking,
    Failed(String),
}

/// `None`: ainda não se perguntou ao Windows.
static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn state() -> State {
    let known = STATE.lock().unwrap().clone();
    known.unwrap_or_else(|| {
        ask();
        State::None
    })
}

/// Lê o Windows numa thread própria: a primeira procura pelos aparelhos HID é lenta.
fn ask() {
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(|| {
        let now = read();
        {
            let mut s = STATE.lock().unwrap();
            if matches!(*s, None | Some(State::None | State::Ours | State::Other)) {
                *s = Some(now);
            }
        }
        ASKING.store(false, Ordering::Release);
        nivra::images::wake();
    });
}

/// Um pedido está andando.
pub fn busy() -> bool {
    matches!(state(), State::Downloading | State::Asking)
}

pub fn installed() -> bool {
    matches!(state(), State::Ours | State::Other)
}

/// Procura de novo, sem segurar quem chamou: outro programa pode ter instalado ou removido o driver.
pub fn refresh() {
    if !busy() {
        ask();
    }
}

fn read() -> State {
    match vhid::state() {
        "ours" => State::Ours,
        "other" => State::Other,
        _ => State::None,
    }
}

fn set(s: State) {
    *STATE.lock().unwrap() = Some(s);
}

/// O botão da linha: instala, ou remove o que foi instalado por aqui.
pub fn press() {
    // Sem a primeira leitura não se sabe se já há driver: não oferece instalar por cima.
    if STATE.lock().unwrap().is_none() {
        ask();
        return;
    }
    let remove = match state() {
        State::Downloading | State::Asking | State::Other => return,
        State::Ours => true,
        State::None | State::Failed(_) => false,
    };
    set(if remove { State::Asking } else { State::Downloading });
    std::thread::spawn(move || {
        let done = if remove { uninstall() } else { install() };
        set(match done {
            Ok(()) => read(),
            Err(why) => {
                update::notify(why.clone());
                State::Failed(why)
            }
        });
    });
}

fn install() -> Result<(), String> {
    let file = std::env::temp_dir().join("prismhub-mouse.msi");
    let bytes = http::get(vhid::URL, None).ok_or("Não deu para baixar. Confira a internet do PC")?;
    if !vhid::verified(&bytes) {
        return Err("O arquivo baixado não é o esperado. Nada foi instalado".into());
    }
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    set(State::Asking);
    let done = run(vhid::INSTALL_ARG, Some(file.clone()));
    let _ = std::fs::remove_file(file);
    done?;
    // O aparelho acabou de aparecer; a última procura deste processo pode ter sido há pouco.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !vhid::ready() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    update::notify("Mouse e teclado USB instalados");
    Ok(())
}

fn uninstall() -> Result<(), String> {
    vhid::close();
    run(vhid::REMOVE_ARG, None)?;
    update::notify("Mouse e teclado USB removidos");
    Ok(())
}

fn run(what: &str, package: Option<PathBuf>) -> Result<(), String> {
    let report = std::env::temp_dir().join("prismhub-mouse.txt");
    let _ = std::fs::remove_file(&report);
    let args: Vec<OsString> = std::iter::once(what.into()).chain(package.map(Into::into)).chain(Some(report.clone().into())).collect();
    match elevation::run_as_admin(&args) {
        Some(0) => Ok(()),
        None => Err("O Windows não recebeu a permissão".into()),
        Some(_) => Err(std::fs::read_to_string(&report).unwrap_or_else(|_| "A instalação não terminou".into())),
    }
}

/// A cópia elevada. Argumentos: o pacote (só ao instalar) e o arquivo do motivo de uma falha.
pub fn elevated(install: bool, args: &[OsString]) -> i32 {
    let (result, report) = match (install, args) {
        (true, [msi, report]) => (vhid::install(Path::new(msi)), report),
        (false, [report]) => (vhid::remove(), report),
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
