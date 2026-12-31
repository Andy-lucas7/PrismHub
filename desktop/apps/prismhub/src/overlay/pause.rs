//! O jogo parado enquanto a sobreposição está na frente. O Windows não tem como tirar o controle de
//! um programa que o lê direto (XInput e HID não olham o foco), e as saídas para isso são driver ou
//! injeção no jogo. Parado, ele não lê nada, venha o controle de onde vier.
//!
//! A pausa pertence a um objeto do Windows 11 (`NtCreateProcessStateChange`): quando o último handle
//! dele fecha, o próprio Windows solta o jogo. Se o hub cair, o jogo volta sozinho. O Windows 10 não
//! tem esse objeto, e lá o jogo não é pausado: uma queda do hub o deixaria congelado.

use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;

use windows::core::{s, w};
use windows::Win32::Foundation::{CloseHandle, HANDLE, NTSTATUS};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_INFORMATION, PROCESS_SUSPEND_RESUME};

type Create = unsafe extern "system" fn(*mut HANDLE, u32, *const c_void, HANDLE, u32) -> NTSTATUS;
type Change = unsafe extern "system" fn(HANDLE, HANDLE, u32, *const c_void, usize, u64) -> NTSTATUS;

const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const SUSPEND: u32 = 0;

fn fns() -> Option<(Create, Change)> {
    static FNS: OnceLock<Option<(Create, Change)>> = OnceLock::new();
    // SAFETY: as assinaturas são as das duas funções da ntdll, que nunca é descarregada.
    *FNS.get_or_init(|| unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll")).ok()?;
        let create = GetProcAddress(ntdll, s!("NtCreateProcessStateChange"))?;
        let change = GetProcAddress(ntdll, s!("NtChangeProcessState"))?;
        Some((
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(create),
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Change>(change),
        ))
    })
}

/// Este Windows sabe pausar com segurança (11 em diante).
pub fn available() -> bool {
    fns().is_some()
}

/// Um processo parado; soltar este valor o faz andar de novo.
pub struct Paused(HANDLE);

impl Paused {
    /// `None` se o Windows recusou (jogo protegido por anti-cheat ou aberto como administrador).
    pub fn new(pid: u32) -> Option<Self> {
        let (create, change) = fns()?;
        // SAFETY: handles locais, fechados aqui ou pelo `Drop`; os ponteiros opcionais vão nulos.
        unsafe {
            let process = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_SUSPEND_RESUME, false, pid).ok()?;
            let mut state = HANDLE::default();
            let mut paused = None;
            if create(&mut state, MAXIMUM_ALLOWED, std::ptr::null(), process, 0).is_ok() {
                // Se a mudança falhar, o `Drop` fecha o objeto.
                let hold = Self(state);
                paused = change(state, process, SUSPEND, std::ptr::null(), 0, 0).is_ok().then_some(hold);
            }
            let _ = CloseHandle(process);
            paused
        }
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        // SAFETY: handle válido e só deste dono. Fechá-lo desfaz a pausa.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// O que os anti-cheats e as proteções de jogo online deixam na pasta do jogo.
const ONLINE: [&str; 9] = [
    "easyanticheat",
    "easyanticheat_eos",
    "start_protected_game.exe",
    "battleye",
    "anticheatexpert",
    "gameguard",
    "hoyokprotect.sys",
    "mhyprot2.sys",
    "mhyprot3.sys",
];

/// O jogo é online com proteção: parado por muito tempo, o servidor o derruba. Olha a pasta do exe e
/// as três acima (Unreal guarda o exe em `Jogo\Binaries\Win64`), sem sair da pasta do jogo.
pub fn online(exe: &Path) -> bool {
    exe.ancestors()
        .skip(1)
        .take(4)
        .take_while(|d| d.parent().is_some() && !d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("common")))
        .any(|d| ONLINE.iter().any(|n| d.join(n).exists()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_pela_pasta_do_jogo() {
        let root = std::env::temp_dir().join(format!("prismhub-online-{}", std::process::id()));
        let (a, b) = (root.join("common/A/Jogo/Binaries/Win64"), root.join("common/B"));
        for d in [&a, &b, &root.join("common/A/EasyAntiCheat"), &root.join("common/BattlEye")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let (on, off) = (online(&a.join("jogo.exe")), online(&b.join("jogo.exe")));
        let _ = std::fs::remove_dir_all(&root);
        assert!(on);
        // O vizinho em `common` não conta.
        assert!(!off);
    }

    /// Um processo filho escreve sem parar: pausado não sai nada, solto volta a sair.
    #[test]
    fn pausa_e_volta() {
        use std::io::Read;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::Duration;
        if !available() {
            eprintln!("sem NtCreateProcessStateChange neste Windows: nada a testar");
            return;
        }
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "for /l %i in (1,0,2) do @echo x"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let (seen, mut out) = (Arc::clone(&count), child.stdout.take().unwrap());
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = out.read(&mut buf) {
                if n == 0 {
                    break;
                }
                seen.fetch_add(n, Ordering::Relaxed);
            }
        });
        let moved = || {
            std::thread::sleep(Duration::from_millis(200));
            let before = count.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(300));
            count.load(Ordering::Relaxed) != before
        };
        let running = moved();
        let hold = Paused::new(child.id());
        let held = hold.is_some();
        let while_held = moved();
        drop(hold);
        let after = moved();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!((running, held, while_held, after), (true, true, false, true));
    }
}
