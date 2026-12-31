//! A pergunta de permissão do Windows sem o escurecimento. Escurecida, ela fica numa área que nenhum
//! programa comum pode capturar, e na transmissão a imagem para até alguém responder. Sem escurecer, ela
//! é uma janela como as outras: aparece no celular, e outros programas também a alcançam. Por isso é
//! escolha da pessoa, desligada de início.

use std::ffi::OsString;
use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_LOCAL_MACHINE, REG_DWORD, RRF_RT_REG_DWORD};

use crate::{elevation, update};

pub const ARG: &str = "--pergunta";
const KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System");
const VALUE: PCWSTR = w!("PromptOnSecureDesktop");

/// O que o Windows está usando; `None`: ainda não se leu.
static VISIBLE: Mutex<Option<bool>> = Mutex::new(None);

/// A pergunta abre sem escurecer a tela.
pub fn visible() -> bool {
    *VISIBLE.lock().unwrap().get_or_insert_with(read)
}

fn read() -> bool {
    let (mut v, mut len) = (1u32, 4u32);
    // SAFETY: o buffer tem os 4 bytes informados.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, KEY, VALUE, RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut len)) };
    r == ERROR_SUCCESS && v == 0
}

/// Pede ao Windows para trocar. A própria troca passa pela pergunta de permissão.
pub fn set_visible(on: bool) {
    std::thread::spawn(move || {
        let done = elevation::run_as_admin(&[ARG.into(), if on { "0" } else { "1" }.into()]);
        *VISIBLE.lock().unwrap() = Some(read());
        update::notify(match done {
            Some(0) if on => "A pergunta do Windows abre sem escurecer a tela",
            Some(0) => "A pergunta do Windows voltou a escurecer a tela",
            None => "O Windows não recebeu a permissão",
            Some(_) => "O Windows não aceitou a mudança",
        });
    });
}

/// A cópia elevada: grava 0 (sem escurecer) ou 1 (o normal).
pub fn elevated(args: &[OsString]) -> i32 {
    let v: u32 = match args {
        [a] if a == "0" => 0,
        [a] if a == "1" => 1,
        _ => return 2,
    };
    // SAFETY: o buffer tem os 4 bytes informados.
    let r = unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, KEY, VALUE, REG_DWORD.0, Some((&v as *const u32).cast()), 4) };
    i32::from(r != ERROR_SUCCESS)
}
