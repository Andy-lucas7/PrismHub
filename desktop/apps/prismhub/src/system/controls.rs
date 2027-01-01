//! Ações de sistema usadas pelo painel rápido e pelas configurações: volume, brilho, abrir
//! páginas do Windows, iniciar com o Windows, suspender, hibernar, bloquear e reiniciar.

use std::process::Command;
use std::sync::mpsc;

use windows::core::w;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eCapture, eConsole, eRender, EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: windows::core::PCWSTR = w!("PrismHub");
/// Argumento da entrada do Windows: abre sem janela, só com o ícone na bandeja.
pub const MINIMIZED_ARG: &str = "--minimizado";

/// Controle de volume do aparelho padrão (saída ou microfone).
fn endpoint(flow: EDataFlow) -> Option<IAudioEndpointVolume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

type Endpoint = std::cell::RefCell<Option<IAudioEndpointVolume>>;

thread_local! {
    /// Achar o dispositivo custa várias chamadas COM; arrastar o deslizador escreve a cada
    /// movimento do mouse, então a escrita reaproveita o que a última leitura abriu. Só o microfone:
    /// a saída é procurada a cada escrita.
    static INPUT: Endpoint = const { std::cell::RefCell::new(None) };
}

/// Lê o nível (0 a 1). Reabre o dispositivo: o padrão pode ter mudado desde a última vez.
fn read_level(cell: &Endpoint, flow: EDataFlow) -> Option<f32> {
    let v = endpoint(flow);
    let level = v.as_ref().and_then(|v| unsafe { v.GetMasterVolumeLevelScalar() }.ok());
    *cell.borrow_mut() = v;
    level
}

fn write_level(cell: &Endpoint, flow: EDataFlow, level: f32) -> bool {
    let level = level.clamp(0.0, 1.0);
    let write = |v: &IAudioEndpointVolume| unsafe { v.SetMasterVolumeLevelScalar(level, std::ptr::null()) }.is_ok();
    let mut c = cell.borrow_mut();
    if c.as_ref().is_some_and(write) {
        return true;
    }
    *c = endpoint(flow);
    c.as_ref().is_some_and(write)
}

/// Volume que se ouve na saída padrão (0 no mudo). Espera o Windows: só fora da thread da janela.
pub fn volume() -> Option<f32> {
    let v = endpoint(eRender)?;
    unsafe {
        if v.GetMute().is_ok_and(|m| m.as_bool()) {
            return Some(0.0);
        }
        v.GetMasterVolumeLevelScalar().ok()
    }
}

/// A saída é procurada a cada escrita: quem trocou de aparelho (fone, TV, controle) deixaria o antigo
/// aceitando o volume sem som nenhum mudar. Subir o volume também tira do mudo, como no Windows.
fn set_volume(level: f32) -> bool {
    let Some(v) = endpoint(eRender) else { return false };
    let level = level.clamp(0.0, 1.0);
    unsafe {
        if level > 0.0 {
            let _ = v.SetMute(false, std::ptr::null());
        }
        v.SetMasterVolumeLevelScalar(level, std::ptr::null()).is_ok()
    }
}

enum Ask {
    Read(mpsc::Sender<Option<f32>>),
    Output(f32),
    Mic(f32),
    Muted(mpsc::Sender<Option<bool>>),
}

/// O último volume lido ou posto pelo hub.
static LAST: std::sync::Mutex<Option<f32>> = std::sync::Mutex::new(None);

fn remember(v: Option<f32>) {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// Pedidos da thread da janela: achar o aparelho de som custa milissegundos de COM, que ela não pode
/// gastar no meio de um quadro.
fn ask(a: Ask) {
    static TO: std::sync::OnceLock<mpsc::Sender<Ask>> = std::sync::OnceLock::new();
    let tx = TO.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Ask>();
        let _ = std::thread::Builder::new().name("prismhub-audio".into()).spawn(move || {
            while let Ok(first) = rx.recv() {
                // Arrastando a barra chegam muitos: só o último de cada um importa.
                let (mut output, mut mic, mut reads) = (None, None, Vec::new());
                for a in std::iter::once(first).chain(rx.try_iter()) {
                    match a {
                        Ask::Read(to) => reads.push(to),
                        Ask::Output(v) => output = Some(v),
                        Ask::Mic(v) => mic = Some(v),
                        Ask::Muted(to) => {
                            let _ = to.send(crate::overlay::sys::mic_muted());
                        }
                    }
                }
                if let Some(v) = output {
                    set_volume(v);
                }
                if let Some(v) = mic {
                    set_mic_level(v);
                }
                if !reads.is_empty() {
                    let v = volume();
                    remember(v);
                    for to in reads {
                        let _ = to.send(v);
                    }
                }
            }
        });
        tx
    });
    let _ = tx.send(a);
}

/// Onde chega se os microfones estão mudos (`None` = não há microfone). Para a thread da janela.
pub fn mic_muted_later() -> mpsc::Receiver<Option<bool>> {
    let (tx, rx) = mpsc::channel();
    ask(Ask::Muted(tx));
    rx
}

/// O último volume conhecido, já, e onde chega o de agora. Para a thread da janela.
pub fn volume_later() -> (Option<f32>, mpsc::Receiver<Option<f32>>) {
    let (tx, rx) = mpsc::channel();
    ask(Ask::Read(tx));
    (*LAST.lock().unwrap_or_else(|e| e.into_inner()), rx)
}

/// Muda o volume sem esperar o Windows. Para a thread da janela.
pub fn volume_to(level: f32) {
    remember(Some(level));
    ask(Ask::Output(level));
}

/// Como [`volume_to`], para o microfone.
pub fn mic_to(level: f32) {
    ask(Ask::Mic(level));
}

/// Volume do microfone padrão.
pub fn mic_level() -> Option<f32> {
    INPUT.with(|c| read_level(c, eCapture))
}

fn set_mic_level(level: f32) -> bool {
    !super::test_copy() && INPUT.with(|c| write_level(c, eCapture, level))
}

/// Brilho da tela integrada (WMI) e dos monitores externos (DDC/CI).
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
                ddc::set_all(v);
                if !WMI_OK.load(std::sync::atomic::Ordering::Relaxed) {
                    continue;
                }
                let _ = hidden(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script])).status();
            }
        });
        Self { tx }
    }

    pub fn set(&self, percent: u8) {
        let _ = self.tx.send(percent.min(100));
    }
}

/// A tela integrada respondeu pelo WMI? (Sem isso, o PowerShell nem é chamado ao ajustar.)
static WMI_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Brilho atual: tela integrada (WMI) ou, sem ela, monitor externo por DDC/CI como o Twinkle Tray.
/// Bloqueia ~0,5 s; chamar fora do quadro. `None` = nada respondeu (o controle some do painel).
pub fn read_brightness() -> Option<u8> {
    let wmi = hidden(Command::new("powershell").args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness",
    ]))
    .output()
    .ok()
    .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u8>().ok());
    WMI_OK.store(wmi.is_some(), std::sync::atomic::Ordering::Relaxed);
    wmi.or_else(ddc::read)
}

/// Brilho de monitores externos pelo DDC/CI (dxva2), sem passar pelo Windows.
mod ddc {
    use windows::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness,
        PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<HMONITOR>);
        v.push(h);
        BOOL(1)
    }

    /// Roda `f` em cada monitor físico (alças válidas só dentro da chamada).
    fn each(mut f: impl FnMut(&PHYSICAL_MONITOR)) {
        let mut mons: Vec<HMONITOR> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(HDC::default(), None, Some(collect), LPARAM(&mut mons as *mut _ as isize));
            for h in mons {
                let mut n = 0u32;
                if GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).is_err() || n == 0 {
                    continue;
                }
                let mut phys = vec![PHYSICAL_MONITOR::default(); n as usize];
                if GetPhysicalMonitorsFromHMONITOR(h, &mut phys).is_err() {
                    continue;
                }
                for p in &phys {
                    f(p);
                }
                let _ = DestroyPhysicalMonitors(&phys);
            }
        }
    }

    /// Brilho (0..100) do primeiro monitor que responde.
    pub fn read() -> Option<u8> {
        let mut out = None;
        each(|p| {
            if out.is_some() {
                return;
            }
            let (mut lo, mut cur, mut hi) = (0u32, 0u32, 0u32);
            if unsafe { GetMonitorBrightness(p.hPhysicalMonitor, &mut lo, &mut cur, &mut hi) } != 0 && hi > lo {
                out = Some(((cur.saturating_sub(lo)) * 100 / (hi - lo)).min(100) as u8);
            }
        });
        out
    }

    /// Aplica o brilho (0..100) em todos os monitores que aceitam DDC/CI.
    pub fn set_all(percent: u8) {
        each(|p| {
            let (mut lo, mut cur, mut hi) = (0u32, 0u32, 0u32);
            if unsafe { GetMonitorBrightness(p.hPhysicalMonitor, &mut lo, &mut cur, &mut hi) } != 0 && hi > lo {
                let v = lo + (hi - lo) * percent.min(100) as u32 / 100;
                unsafe { SetMonitorBrightness(p.hPhysicalMonitor, v) };
            }
        });
    }
}

fn hidden(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

/// O PrismHub abre junto com o Windows?
pub fn autostart_enabled() -> bool {
    let mut size = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ, None, None, Some(&mut size)) }.is_ok()
}

/// Ao abrir com o Windows, fica só na bandeja? A escolha mora no próprio comando registrado.
pub fn autostart_minimized() -> bool {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    rc.is_ok() && String::from_utf16_lossy(&buf).trim_end_matches('\0').ends_with(MINIMIZED_ARG)
}

/// A imagem que o Windows usa de papel de parede. `None` = cor lisa ou arquivo que já não existe.
pub fn wallpaper() -> Option<std::path::PathBuf> {
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    let mut buf = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.ok()?;
    let len = buf.iter().position(|c| *c == 0)?;
    if len == 0 {
        return None;
    }
    let shown = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    // O Windows guarda uma cópia do que está na tela: vale se o original sumiu.
    let copy = std::env::var_os("APPDATA").map(|d| std::path::Path::new(&d).join("Microsoft\\Windows\\Themes\\TranscodedWallpaper"));
    [Some(shown), copy].into_iter().flatten().find(|p| p.is_file())
}

pub fn set_autostart(on: bool, minimized: bool) -> bool {
    if super::test_copy() {
        return false;
    }
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return false };
            let arg = if minimized { format!(" {MINIMIZED_ARG}") } else { String::new() };
            let cmd: Vec<u16> = format!("\"{}\"{arg}", exe.display()).encode_utf16().chain(std::iter::once(0)).collect();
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
    if super::test_copy() {
        return;
    }
    unsafe {
        let _ = SetSuspendState(false, false, false);
    }
}

/// Desliga o PC (o Windows ainda avisa os apps abertos).
pub fn shutdown() {
    if super::test_copy() {
        return;
    }
    let _ = hidden(Command::new("shutdown").args(["/s", "/t", "0"])).spawn();
}

/// Hiberna o PC (salva tudo em disco e desliga).
pub fn hibernate() {
    if super::test_copy() {
        return;
    }
    let _ = hidden(Command::new("shutdown").args(["/h"])).spawn();
}

/// Reinicia o PC (o Windows ainda avisa os apps abertos).
pub fn restart() {
    if super::test_copy() {
        return;
    }
    let _ = hidden(Command::new("shutdown").args(["/r", "/t", "0"])).spawn();
}

/// Bloqueia a sessão: volta para a tela de bloqueio do Windows.
pub fn lock() {
    if super::test_copy() {
        return;
    }
    let _ = hidden(Command::new("rundll32.exe").args(["user32.dll,LockWorkStation"])).spawn();
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn ddc_probe() {
        eprintln!("ddc: {:?}", super::ddc::read());
    }
}
