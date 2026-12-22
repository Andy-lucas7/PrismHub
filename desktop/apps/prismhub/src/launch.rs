//! Abre um jogo pela forma que o leitor encontrou (protocolo da loja, exe, pacote Xbox, emulador).

use prism_library::{Game, Launch};
use std::path::Path;
use std::process::Command;

pub fn launch(game: &Game) -> Result<(), String> {
    match &game.launch {
        Launch::Uri(uri) => shell_open(uri),
        Launch::Appx { aumid } => shell_open(&format!("shell:AppsFolder\\{aumid}")),
        Launch::Exe { path, args, cwd } => run(path, args, cwd.as_deref().or(path.parent())),
        Launch::Emulator { exe, args, .. } => run(exe, args, exe.parent()),
    }
}

/// Abre o programa direto. Atalho (`.lnk`), script (`.bat`) e jogo que pede administrador não abrem
/// assim (erros 193 e 740 do Windows): esses vão pelo Explorer, que resolve o atalho e mostra o UAC.
fn run(path: &Path, args: &[String], dir: Option<&Path>) -> Result<(), String> {
    let mut cmd = Command::new(path);
    cmd.args(args);
    if let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
        cmd.current_dir(d);
    }
    match cmd.spawn() {
        Ok(_) => Ok(()),
        #[cfg(windows)]
        Err(e) if matches!(e.raw_os_error(), Some(193 | 740)) => shell_run(path, args, dir),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Um argumento com espaço vai entre aspas (regra da linha de comando do Windows).
#[cfg(windows)]
fn quote(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

#[cfg(windows)]
fn shell_run(path: &Path, args: &[String], dir: Option<&Path>) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(path.as_os_str());
    let params = HSTRING::from(args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "));
    let dir = HSTRING::from(dir.map(|d| d.as_os_str().to_os_string()).unwrap_or_default());
    let r = unsafe { ShellExecuteW(HWND::default(), w!("open"), &file, &params, &dir, SW_SHOWNORMAL) };
    match r.0 as isize {
        n if n > 32 => Ok(()),
        5 => Err("a permissão de administrador foi recusada".into()),
        n => Err(format!("{}: o Windows não abriu (código {n})", path.display())),
    }
}

#[cfg(windows)]
pub fn shell_open(target: &str) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let target = HSTRING::from(target);
    // ShellExecute devolve > 32 em caso de sucesso.
    let r = unsafe { ShellExecuteW(HWND::default(), w!("open"), &target, None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecute falhou ({}) para {target}", r.0 as isize))
    }
}

#[cfg(not(windows))]
pub fn shell_open(target: &str) -> Result<(), String> {
    Command::new("xdg-open").arg(target).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::quote;

    #[test]
    fn arguments_follow_windows_quoting() {
        assert_eq!(quote("-windowed"), "-windowed");
        assert_eq!(quote("C:\\Meus Jogos\\a.iso"), "\"C:\\Meus Jogos\\a.iso\"");
        assert_eq!(quote("C:\\Meus Jogos\\"), "\"C:\\Meus Jogos\\\\\"");
        assert_eq!(quote("a\"b"), "\"a\\\"b\"");
    }
}
