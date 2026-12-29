//! Abre um jogo pela forma que o leitor encontrou (protocolo da loja, exe, pacote Xbox, emulador).

use prism_library::{Game, Launch};
#[cfg(windows)]
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;

pub fn launch(game: &Game) -> Result<(), String> {
    #[cfg(windows)]
    if crate::elevation::we() {
        return delegate(request(&game.launch));
    }
    match &game.launch {
        Launch::Uri(uri) => shell_open(uri),
        Launch::Appx { aumid } => shell_open(&format!("shell:AppsFolder\\{aumid}")),
        Launch::Exe { path, args, cwd } => run(path, args, cwd.as_deref().or(path.parent())),
        Launch::Emulator { exe, args, .. } => run(exe, args, exe.parent()),
    }
}

/// Primeiro argumento da cópia sem administrador que abre algo em nome do PrismHub elevado.
pub const OPEN_ARG: &str = "--abrir";

#[cfg(windows)]
fn request(launch: &Launch) -> Vec<OsString> {
    let exe = |path: &Path, args: &[String], dir: Option<&Path>| {
        let mut v: Vec<OsString> = vec!["exe".into(), dir.map(Into::into).unwrap_or_default(), path.into()];
        v.extend(args.iter().map(OsString::from));
        v
    };
    match launch {
        Launch::Uri(uri) => vec!["uri".into(), uri.into()],
        Launch::Appx { aumid } => vec!["uri".into(), format!("shell:AppsFolder\\{aumid}").into()],
        Launch::Exe { path, args, cwd } => exe(path, args, cwd.as_deref().or(path.parent())),
        Launch::Emulator { exe: path, args, .. } => exe(path, args, path.parent()),
    }
}

#[cfg(windows)]
fn error_file() -> std::path::PathBuf {
    prism_library::Library::default_dir().join("erro-ao-abrir.txt")
}

#[cfg(windows)]
fn delegate(request: Vec<OsString>) -> Result<(), String> {
    let _ = std::fs::remove_file(error_file());
    let mut args = vec![OsString::from(OPEN_ARG)];
    args.extend(request);
    match crate::elevation::run_as_user(&args)? {
        0 => Ok(()),
        _ => Err(std::fs::read_to_string(error_file()).unwrap_or_else(|_| "o Windows não abriu".into())),
    }
}

/// Lado sem administrador de `delegate`: abre o que foi pedido e devolve o código de saída.
#[cfg(windows)]
pub fn open_requested(args: &[OsString]) -> i32 {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    // SAFETY: a thread principal deste processo curto só faz o pedido; o `ShellExecute` usa COM.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let done = match args {
        [kind, target] if kind == "uri" => shell_open(&target.to_string_lossy()),
        [kind, dir, path, rest @ ..] if kind == "exe" => {
            let rest: Vec<String> = rest.iter().map(|a| a.to_string_lossy().into_owned()).collect();
            run(Path::new(path), &rest, Some(Path::new(dir)))
        }
        _ => Err("pedido de abertura inválido".into()),
    };
    match done {
        Ok(()) => 0,
        Err(why) => {
            let _ = crate::write_whole(&error_file(), why.as_bytes());
            1
        }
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

#[cfg(windows)]
fn shell_run(path: &Path, args: &[String], dir: Option<&Path>) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(path.as_os_str());
    let params = HSTRING::from(crate::elevation::command_line(args.iter().map(OsStr::new)).as_os_str());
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
    if crate::elevation::we() {
        return delegate(vec!["uri".into(), target.into()]);
    }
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
