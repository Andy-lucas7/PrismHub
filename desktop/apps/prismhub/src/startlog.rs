//! `inicio.log`, na pasta de dados: quem abriu o PrismHub e o que fez a janela aparecer. Só
//! escreve nesses momentos (poucas linhas por uso).

use std::fmt::Arguments;
use std::io::Write;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Passou disso, recomeça.
const LIMIT: u64 = 64 * 1024;

pub fn write(what: Arguments) {
    let path = prism_library::Library::default_dir().join("inicio.log");
    let old = std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT);
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(!old).write(true).truncate(old).open(path) else { return };
    // SAFETY: só lê o relógio.
    let t = unsafe { GetLocalTime() };
    let _ = writeln!(
        f,
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} [{}] {what}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds,
        std::process::id()
    );
}

/// A linha de abertura do processo: argumentos e quem o criou.
pub fn opened() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    write(format_args!("aberto {args:?} por {}", parent().as_deref().unwrap_or("processo já encerrado")));
}

/// Nome do processo pai, se ainda estiver rodando.
fn parent() -> Option<String> {
    // SAFETY: o retrato é fechado aqui; `e` tem o tamanho informado em `dwSize`.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut all = Vec::new();
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        let ppid = all.iter().find(|p| p.0 == std::process::id())?.1;
        all.into_iter().find(|p| p.0 == ppid).map(|p| p.2)
    }
}
