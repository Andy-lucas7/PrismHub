//! Ações de sistema usadas pelo painel rápido e pelas configurações: volume, brilho, abrir
//! páginas do Windows, iniciar com o Windows, suspender, hibernar, bloquear e reiniciar.

use std::process::Command;
use std::sync::mpsc;

use windows::core::w;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: windows::core::PCWSTR = w!("PrismHub");

/// Volume mestre (0.0..=1.0) do dispositivo de saída padrão.
fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

pub fn volume() -> Option<f32> {
    endpoint().and_then(|v| unsafe { v.GetMasterVolumeLevelScalar() }.ok())
}

pub fn set_volume(level: f32) -> bool {
    endpoint().is_some_and(|v| unsafe { v.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()) }.is_ok())
}

/// Brilho da tela integrada (notebook/portátil), via WMI. Monitores externos não respondem.
/// Roda numa thread: o PowerShell leva ~0,5 s para subir.
pub struct Brightness {
    tx: mpsc::Sender<u8>,
}

impl Brightness {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<u8>();
        let _ = std::thread::Builder::new().name("prismhub-brightness".into()).spawn(move || {
            while let Ok(mut v) = rx.recv() {
                // Só o último valor importa (o slider manda vários seguidos).
                while let Ok(next) = rx.try_recv() {
                    v = next;
                }
                let script = format!(
                    "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue | Select-Object -First 1 | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={v}}}) | Out-Null"
                );
                let _ = hidden(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script])).status();
            }
        });
        Self { tx }
    }

    pub fn set(&self, percent: u8) {
        let _ = self.tx.send(percent.min(100));
    }
}

/// Brilho atual da tela integrada, se houver (bloqueia ~0,5 s; chamar fora do quadro).
pub fn read_brightness() -> Option<u8> {
    let out = hidden(Command::new("powershell").args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness",
    ]))
    .output()
    .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

fn hidden(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

/// Abre uma página do app Configurações do Windows (`ms-settings:bluetooth`, ...).
pub fn open_windows_settings(page: &str) {
    let _ = Command::new("explorer").arg(format!("ms-settings:{page}")).spawn();
}

/// O PrismHub abre junto com o Windows?
pub fn autostart_enabled() -> bool {
    let mut size = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ, None, None, Some(&mut size)) }.is_ok()
}

pub fn set_autostart(on: bool) -> bool {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return false };
            let cmd: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(std::iter::once(0)).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, REG_SZ.0, Some(cmd.as_ptr().cast()), (cmd.len() * 2) as u32)
                .is_ok()
        } else {
            let rc = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE);
            rc.is_ok() || !autostart_enabled()
        }
    }
}

/// Suspende o aparelho (como o botão de energia).
pub fn suspend() {
    unsafe {
        let _ = SetSuspendState(false, false, false);
    }
}

/// Desliga o PC (o Windows ainda avisa os apps abertos).
pub fn shutdown() {
    let _ = hidden(Command::new("shutdown").args(["/s", "/t", "0"])).spawn();
}


/// Hiberna o PC (salva tudo em disco e desliga).
pub fn hibernate() {
    let _ = hidden(Command::new("shutdown").args(["/h"])).spawn();
}

/// Reinicia o PC (o Windows ainda avisa os apps abertos).
pub fn restart() {
    let _ = hidden(Command::new("shutdown").args(["/r", "/t", "0"])).spawn();
}

/// Bloqueia a sessão: volta para a tela de bloqueio do Windows.
pub fn lock() {
    let _ = hidden(Command::new("rundll32.exe").args(["user32.dll,LockWorkStation"])).spawn();
}
