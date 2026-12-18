//! Abre um jogo pela forma que o leitor encontrou (protocolo da loja, exe, pacote Xbox, emulador).

use prism_library::{Game, Launch};
use std::process::Command;

pub fn launch(game: &Game) -> Result<(), String> {
    match &game.launch {
        Launch::Uri(uri) => shell_open(uri),
        Launch::Appx { aumid } => shell_open(&format!("shell:AppsFolder\\{aumid}")),
        Launch::Exe { path, args, cwd } => {
            let mut cmd = Command::new(path);
            cmd.args(args);
            match cwd.as_ref().or(path.parent().map(|p| p.to_path_buf()).as_ref()) {
                Some(dir) => {
                    cmd.current_dir(dir);
                }
                None => {}
            }
            cmd.spawn().map(|_| ()).map_err(|e| format!("{}: {e}", path.display()))
        }
        Launch::Emulator { exe, args, .. } => {
            let mut cmd = Command::new(exe);
            cmd.args(args);
            if let Some(dir) = exe.parent() {
                cmd.current_dir(dir);
            }
            cmd.spawn().map(|_| ()).map_err(|e| format!("{}: {e}", exe.display()))
        }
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
