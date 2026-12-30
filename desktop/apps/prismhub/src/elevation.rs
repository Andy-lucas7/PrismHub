//! Administrador: o Windows descarta em silêncio o mouse e o teclado que um programa comum manda para
//! um jogo elevado. O PrismHub pode reabrir elevado a pedido do celular e, elevado, continua abrindo
//! os jogos como um programa comum.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::sync::OnceLock;

use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TokenElevation, TokenPrimary, TOKEN_ADJUST_DEFAULT,
    TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{
    CreateProcessWithTokenW, GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken, WaitForSingleObject,
    CREATE_PROCESS_LOGON_FLAGS, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    STARTUPINFOW,
};
use windows::Win32::UI::Shell::{ShellExecuteExW, ShellExecuteW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL};

/// Handle do Windows fechado ao sair do escopo.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: handle válido e só deste dono.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn token(process: HANDLE, access: windows::Win32::Security::TOKEN_ACCESS_MASK) -> windows::core::Result<Owned> {
    let mut t = HANDLE::default();
    // SAFETY: `process` é um handle válido e `t` recebe o token.
    unsafe { OpenProcessToken(process, access, &mut t)? };
    Ok(Owned(t))
}

fn elevated(token: &Owned) -> bool {
    let mut e = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    let size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: o buffer tem o tamanho informado.
    let ok = unsafe { GetTokenInformation(token.0, TokenElevation, Some((&mut e as *mut TOKEN_ELEVATION).cast()), size, &mut len) };
    ok.is_ok() && e.TokenIsElevated != 0
}

/// Este processo está como administrador.
pub fn we() -> bool {
    static WE: OnceLock<bool> = OnceLock::new();
    // SAFETY: o pseudo-handle do próprio processo não precisa ser fechado.
    *WE.get_or_init(|| token(unsafe { GetCurrentProcess() }, TOKEN_QUERY).is_ok_and(|t| elevated(&t)))
}

/// O processo está acima deste: nada que mandamos chega nele.
pub fn above_us(pid: u32) -> bool {
    if we() {
        return false;
    }
    // SAFETY: só consulta.
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { return false };
    let h = Owned(h);
    match token(h.0, TOKEN_QUERY) {
        Ok(t) => elevated(&t),
        // O token de um processo elevado não se deixa ler por um comum.
        Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// Um argumento com espaço vai entre aspas (regra da linha de comando do Windows).
pub fn quote(a: &OsStr) -> OsString {
    let wide: Vec<u16> = a.encode_wide().collect();
    let plain = !wide.is_empty() && !wide.iter().any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'"' as u16);
    if plain {
        return a.to_os_string();
    }
    let mut out = vec![b'"' as u16];
    let mut slashes = 0;
    for &c in &wide {
        if c == b'\\' as u16 {
            slashes += 1;
        } else {
            if c == b'"' as u16 {
                out.extend(std::iter::repeat_n(b'\\' as u16, slashes + 1));
            }
            slashes = 0;
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n(b'\\' as u16, slashes));
    out.push(b'"' as u16);
    std::os::windows::ffi::OsStringExt::from_wide(&out)
}

pub fn command_line<'a>(args: impl IntoIterator<Item = &'a OsStr>) -> OsString {
    let mut out = OsString::new();
    for a in args {
        if !out.is_empty() {
            out.push(" ");
        }
        out.push(quote(a));
    }
    out
}

/// Abre outra cópia deste programa como administrador. Bloqueia enquanto o Windows pergunta.
/// `false`: a permissão foi recusada.
pub fn reopen_as_admin(args: &[OsString]) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(command_line(args.iter().map(OsString::as_os_str)).as_os_str());
    // SAFETY: os textos vivem até o fim da chamada.
    let r = unsafe { ShellExecuteW(HWND::default(), w!("runas"), &file, &params, PCWSTR::null(), SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Roda outra cópia deste programa como administrador e espera o código de saída. `None`: a permissão
/// foi recusada (ou ninguém respondeu à pergunta do Windows).
pub fn run_as_admin(args: &[OsString]) -> Option<u32> {
    let exe = std::env::current_exe().ok()?;
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(command_line(args.iter().map(OsString::as_os_str)).as_os_str());
    let mut run = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: os textos vivem até o fim da chamada; o handle devolvido é fechado por `Owned`.
    unsafe {
        ShellExecuteExW(&mut run).ok()?;
        let process = Owned(run.hProcess);
        let mut code = 1u32;
        if WaitForSingleObject(process.0, 180_000) == WAIT_OBJECT_0 {
            let _ = GetExitCodeProcess(process.0, &mut code);
        }
        Some(code)
    }
}

/// Roda este programa com o token do Explorer (o usuário comum) e devolve o código de saída.
/// Nunca cai para administrador: sem o Explorer, é erro.
pub fn run_as_user(args: &[OsString]) -> Result<u32, String> {
    let fail = |e: windows::core::Error| format!("não deu para abrir sem administrador: {e}");
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut line: Vec<u16> = command_line(std::iter::once(exe.as_os_str()).chain(args.iter().map(OsString::as_os_str)))
        .encode_wide()
        .chain(Some(0))
        .collect();
    let app = HSTRING::from(exe.as_os_str());
    // SAFETY: handles conferidos e fechados por `Owned`; `line` é mutável e termina em zero.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        let shell = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(fail)?);
        let shell_token = token(shell.0, TOKEN_DUPLICATE).map_err(fail)?;
        let access = TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
        let mut primary = HANDLE::default();
        DuplicateTokenEx(shell_token.0, access, None, SecurityImpersonation, TokenPrimary, &mut primary).map_err(fail)?;
        let primary = Owned(primary);
        let start = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut made = PROCESS_INFORMATION::default();
        CreateProcessWithTokenW(
            primary.0,
            CREATE_PROCESS_LOGON_FLAGS(0),
            &app,
            PWSTR(line.as_mut_ptr()),
            PROCESS_CREATION_FLAGS(0),
            None,
            PCWSTR::null(),
            &start,
            &mut made,
        )
        .map_err(fail)?;
        let (process, _thread) = (Owned(made.hProcess), Owned(made.hThread));
        // O `ShellExecute` de uma loja pode demorar; o código só importa para avisar de um erro.
        if WaitForSingleObject(process.0, 30_000) != WAIT_OBJECT_0 {
            return Ok(0);
        }
        let mut code = 0u32;
        GetExitCodeProcess(process.0, &mut code).map_err(fail)?;
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::quote;
    use std::ffi::OsStr;

    #[test]
    fn arguments_follow_windows_quoting() {
        let q = |a: &str| quote(OsStr::new(a)).into_string().unwrap();
        assert_eq!(q("-windowed"), "-windowed");
        assert_eq!(q("C:\\Meus Jogos\\a.iso"), "\"C:\\Meus Jogos\\a.iso\"");
        assert_eq!(q("C:\\Meus Jogos\\"), "\"C:\\Meus Jogos\\\\\"");
        assert_eq!(q("a\"b"), "\"a\\\"b\"");
    }
}
