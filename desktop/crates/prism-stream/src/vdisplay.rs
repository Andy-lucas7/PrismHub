//! Monitor virtual do modo ultrawide, pelo Virtual Display Driver (IddCx, assinado). O driver fica
//! instalado com o monitor desligado; durante a transmissão ele é ligado, vira o principal e recebe o
//! jogo. Nada disso é salvo no Windows: voltar é pedir a configuração salva, o que também acontece num
//! reinício. Se o app cair, o processo vigia (`--tela`, que só vive enquanto o monitor está ligado) faz a
//! volta.

use std::io::Write;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{CloseHandle, BOOL, ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, POINTL, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenMutexW, OpenProcess, SetEvent, WaitForMultipleObjects, INFINITE, PROCESS_SYNCHRONIZE,
    SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::{vdriver, wide};

/// Fabricante e produto no EDID do driver.
const HARDWARE: &str = "MTT1337";
pub const GUARD_ARG: &str = "--tela";
/// Jogo que volta para o monitor físico mais que isto fica lá.
const TRIES: u8 = 3;
/// Existe enquanto um processo está com o monitor virtual: some sozinho se ele morrer.
const OWNER: PCWSTR = w!("Local\\PrismHubTelaDono");

/// O evento que dispensa o vigia deste processo.
fn dismissal(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\PrismHubTelaVigia{pid}"))
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: handle válido e só deste dono.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// SAFETY: eventos e mutexes do Windows valem em qualquer thread.
unsafe impl Send for Owned {}

struct Config {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Result<Config, String> {
    unsafe {
        let (mut np, mut nm) = (0, 0);
        GetDisplayConfigBufferSizes(flags, &mut np, &mut nm).ok().map_err(|e| e.message())?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        QueryDisplayConfig(flags, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None)
            .ok()
            .map_err(|e| e.message())?;
        paths.truncate(np as usize);
        modes.truncate(nm as usize);
        Ok(Config { paths, modes })
    }
}

fn apply(c: Option<&Config>, flags: SET_DISPLAY_CONFIG_FLAGS) -> Result<(), String> {
    let r = unsafe { SetDisplayConfig(c.map(|c| &c.paths[..]), c.map(|c| &c.modes[..]), SDC_APPLY | flags) };
    if r == 0 {
        Ok(())
    } else {
        Err(format!("o Windows recusou a configuração das telas (erro {r})"))
    }
}

fn is_virtual(p: &DISPLAYCONFIG_PATH_INFO) -> bool {
    let header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
        adapterId: p.targetInfo.adapterId,
        id: p.targetInfo.id,
    };
    let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME { header, ..Default::default() };
    if unsafe { DisplayConfigGetDeviceInfo(&mut t.header) } != 0 {
        return false;
    }
    String::from_utf16_lossy(&t.monitorDevicePath).to_ascii_uppercase().contains(HARDWARE)
}

/// Nome GDI (`\\.\DISPLAYn`) da origem de um caminho ativo, terminado em zero.
fn source_name(p: &DISPLAYCONFIG_PATH_INFO) -> Option<[u16; 32]> {
    let header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
        adapterId: p.sourceInfo.adapterId,
        id: p.sourceInfo.id,
    };
    let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header, ..Default::default() };
    (unsafe { DisplayConfigGetDeviceInfo(&mut s.header) } == 0).then_some(s.viewGdiDeviceName)
}

fn active_virtual() -> Option<[u16; 32]> {
    query(QDC_ONLY_ACTIVE_PATHS).ok()?.paths.iter().find(|p| is_virtual(p)).and_then(source_name)
}

/// O driver está instalado e habilitado.
pub fn installed() -> bool {
    query(QDC_ALL_PATHS).is_ok_and(|c| c.paths.iter().any(|p| p.targetInfo.targetAvailable.as_bool() && is_virtual(p)))
}

/// Liga o monitor virtual ao lado dos que já estão ligados, sem mexer no modo deles.
fn attach() -> Result<(), String> {
    let mut now = query(QDC_ONLY_ACTIVE_PATHS)?;
    if now.paths.iter().any(is_virtual) {
        return Ok(());
    }
    let all = query(QDC_ALL_PATHS)?;
    // Cada monitor precisa da sua origem: uma que já está em uso viraria espelho.
    let used = |p: &DISPLAYCONFIG_PATH_INFO| {
        now.paths.iter().any(|a| a.sourceInfo.id == p.sourceInfo.id && a.sourceInfo.adapterId == p.sourceInfo.adapterId)
    };
    let mut path = *all
        .paths
        .iter()
        .find(|p| p.targetInfo.targetAvailable.as_bool() && is_virtual(p) && !used(p))
        .ok_or("o monitor virtual não está instalado")?;
    path.flags |= DISPLAYCONFIG_PATH_ACTIVE;
    path.sourceInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
    path.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
    now.paths.push(path);
    // Se o Windows não aceitar o caminho sem modo, "Estender" liga todos (a volta desliga e salva).
    apply(Some(&now), SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES).or_else(|_| apply(None, SDC_TOPOLOGY_EXTEND))
}

/// O monitor virtual está duplicando outro: mudar o modo dele mudaria o da pessoa.
fn mirrored() -> bool {
    let Ok(c) = query(QDC_ONLY_ACTIVE_PATHS) else { return false };
    c.paths.iter().filter(|p| is_virtual(p)).any(|v| {
        c.paths.iter().any(|p| !is_virtual(p) && p.sourceInfo.id == v.sourceInfo.id && p.sourceInfo.adapterId == v.sourceInfo.adapterId)
    })
}

/// Põe em (0, 0) a origem que `pick` escolher; o principal do Windows é quem está lá.
fn make_primary(c: &mut Config, pick: impl Fn(&DISPLAYCONFIG_PATH_INFO) -> bool) -> bool {
    let index = |p: &DISPLAYCONFIG_PATH_INFO| unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
    let Some(at) = c.paths.iter().find(|p| pick(p)).map(index) else { return false };
    let Some(m) = c.modes.get(at) else { return false };
    let base: POINTL = unsafe { m.Anonymous.sourceMode.position };
    for m in c.modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
        unsafe {
            m.Anonymous.sourceMode.position.x -= base.x;
            m.Anonymous.sourceMode.position.y -= base.y;
        }
    }
    true
}

fn set_mode(device: &[u16; 32], wd: u32, ht: u32, hz: u32) -> bool {
    let m = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY,
        dmPelsWidth: wd,
        dmPelsHeight: ht,
        dmDisplayFrequency: hz,
        ..Default::default()
    };
    // Sem CDS_UPDATEREGISTRY: vale só até a volta.
    let r = unsafe { ChangeDisplaySettingsExW(PCWSTR(device.as_ptr()), Some(&m), None, CDS_TYPE(0), None) };
    r == DISP_CHANGE_SUCCESSFUL
}

fn settings_file() -> PathBuf {
    let mut buf = [0u16; 260];
    let mut len = size_of::<[u16; 260]>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\MikeTheTech\\VirtualDisplayDriver"),
            w!("VDDPATH"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    let dir = if r.is_ok() {
        String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)])
    } else {
        r"C:\VirtualDisplayDriver".into()
    };
    Path::new(&dir).join("vdd_settings.xml")
}

/// Acrescenta o modo ao driver e o reinicia.
fn teach(wd: u32, ht: u32) -> Result<(), String> {
    let file = settings_file();
    let xml = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let Some(new) = wide::with_mode(&xml, wd, ht) else { return Ok(()) };
    std::fs::write(&file, new).map_err(|e| format!("sem permissão para gravar {}: {e}", file.display()))?;
    let cmd: Vec<u8> = "RELOAD_DRIVER".encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(r"\\.\pipe\MTTVirtualDisplayPipe")
        .and_then(|mut p| p.write_all(&cmd))
        .map_err(|e| format!("o driver não respondeu: {e}"))?;
    // Tempo de o monitor sair antes de procurar o novo.
    std::thread::sleep(Duration::from_secs(1));
    Ok(())
}

/// Liga, ajusta o modo e torna principal.
fn raise(wd: u32, ht: u32, hz: u32) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(10);
    let mut taught = false;
    loop {
        let r = attach().and_then(|()| {
            if mirrored() {
                // Separa: desliga o virtual e a próxima volta o liga ao lado.
                detach();
                return Err("o monitor virtual estava duplicando outro".to_string());
            }
            let device = active_virtual().ok_or("o monitor virtual não ligou")?;
            if set_mode(&device, wd, ht, hz) {
                Ok(())
            } else {
                Err(format!("o monitor virtual não aceitou {wd}x{ht} a {hz} Hz"))
            }
        });
        match r {
            Ok(()) => break,
            Err(e) if Instant::now() > until => return Err(e),
            Err(_) => {
                if !taught {
                    taught = true;
                    teach(wd, ht)?;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
    let mut now = query(QDC_ONLY_ACTIVE_PATHS)?;
    if !make_primary(&mut now, is_virtual) {
        return Err("o monitor virtual não ligou".into());
    }
    apply(Some(&now), SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES)
}

/// Desliga o monitor virtual e salva assim.
pub fn detach() {
    let Ok(mut now) = query(QDC_ONLY_ACTIVE_PATHS) else { return };
    if !now.paths.iter().any(is_virtual) || now.paths.iter().all(is_virtual) {
        return;
    }
    now.paths.retain(|p| !is_virtual(p));
    let first = now.paths[0].targetInfo.id;
    make_primary(&mut now, |p| p.targetInfo.id == first);
    let _ = apply(Some(&now), SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE);
}

/// Volta à configuração salva. `detach`: o monitor virtual estava desligado antes e assim deve ficar.
fn lower(off: bool) {
    let _ = apply(None, SDC_USE_DATABASE_CURRENT);
    if off {
        detach();
    }
}

/// Algum processo vivo está com o monitor virtual.
fn owned() -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, OWNER) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            // De um PrismHub como administrador: existe, só não se deixa abrir.
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        }
    }
}

/// Ao abrir o app: desfaz o que um processo que morreu deixou. A anotação (`mark`) diz se o monitor
/// virtual deve ficar desligado.
pub fn recover(mark: &Path) {
    if owned() {
        return;
    }
    match std::fs::read_to_string(mark) {
        Ok(s) => {
            lower(s.trim() == "1");
            let _ = std::fs::remove_file(mark);
        }
        // Instalado por aqui e ligado sem transmissão (o Windows faz isso quando os monitores mudam).
        Err(_) => {
            if active_virtual().is_some() && vdriver::state() == "ours" {
                detach();
            }
        }
    }
}

/// O processo vigia: se o dono morrer com o monitor ligado, desfaz. Dispensado, só sai.
pub fn guard(pid: u32, mark: &Path) {
    unsafe {
        let Ok(dismissed) = CreateEventW(None, true, false, &dismissal(pid)) else { return };
        let dismissed = Owned(dismissed);
        // Já desligado antes de o vigia abrir: não há o que vigiar.
        if !mark.exists() {
            return;
        }
        if let Ok(owner) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let owner = Owned(owner);
            // O primeiro da lista ganha: dispensado e logo depois fechado não mexe em nada.
            if WaitForMultipleObjects(&[dismissed.0, owner.0], false, INFINITE).0 == 0 {
                return;
            }
        }
    }
    recover(mark);
}

/// Janela levada ao monitor virtual, para voltar como estava.
struct Moved {
    hwnd: isize,
    place: WINDOWPLACEMENT,
    tries: u8,
}

/// O monitor virtual ligado. Largar o valor devolve as telas e as janelas.
pub struct Screen {
    pub size: [u32; 2],
    mark: PathBuf,
    detach: bool,
    moved: Vec<Moved>,
    dismiss: Owned,
    _owner: Owned,
}

fn monitor_rect(m: HMONITOR) -> Option<RECT> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(m, &mut i) }.as_bool().then_some(i.rcMonitor)
}

/// O `HMONITOR` de um nome GDI.
fn monitor_named(device: &[u16; 32]) -> Option<HMONITOR> {
    struct Find<'a>(&'a [u16; 32], Option<HMONITOR>);
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let find = unsafe { &mut *(data.0 as *mut Find) };
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(m, &mut i.monitorInfo) }.as_bool() && i.szDevice == *find.0 {
            find.1 = Some(m);
        }
        BOOL(1)
    }
    let mut f = Find(device, None);
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut f as *mut _ as isize));
    }
    f.1
}

impl Screen {
    pub fn open(wd: u32, ht: u32, hz: u32, mark: PathBuf) -> Result<Self, String> {
        if !installed() {
            return Err("o monitor virtual não está instalado".into());
        }
        // Instalado por aqui, só a transmissão o usa: sempre volta desligado.
        let detach = active_virtual().is_none() || vdriver::state() == "ours";
        let me = std::process::id();
        let fail = |e: windows::core::Error| e.message();
        let owner = Owned(unsafe { CreateMutexW(None, false, OWNER) }.map_err(fail)?);
        let dismiss = Owned(unsafe { CreateEventW(None, true, false, &dismissal(me)) }.map_err(fail)?);
        unsafe {
            let _ = windows::Win32::System::Threading::ResetEvent(dismiss.0);
        }
        std::fs::write(&mark, u8::from(detach).to_string()).map_err(|e| e.to_string())?;
        // Daqui em diante, largar `screen` desfaz o que já foi feito.
        let screen = Self { size: [wd, ht], mark, detach, moved: Vec::new(), dismiss, _owner: owner };
        // O vigia nasce antes da mudança: sem ele não se mexe nas telas.
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x8;
        std::env::current_exe()
            .and_then(|exe| {
                std::process::Command::new(exe)
                    .arg(GUARD_ARG)
                    .arg(me.to_string())
                    .arg(&screen.mark)
                    .creation_flags(DETACHED_PROCESS)
                    .spawn()
            })
            .map_err(|e| format!("o vigia das telas não abriu: {e}"))?;
        raise(wd, ht, hz)?;
        Ok(screen)
    }

    pub fn monitor(&self) -> Option<HMONITOR> {
        monitor_named(&active_virtual()?)
    }

    /// Leva a janela do jogo ao monitor virtual. `false`: ela não vai (jogo como administrador, tela
    /// cheia exclusiva) e a transmissão segue no monitor onde ela está.
    pub fn bring(&mut self, hwnd: isize) -> bool {
        let Some(target) = self.monitor() else { return false };
        let h = HWND(hwnd as *mut _);
        unsafe {
            let iconic = IsIconic(h).as_bool();
            if !iconic && MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY) == target {
                return true;
            }
            let Some(to) = monitor_rect(target) else { return false };
            let at = match self.moved.iter().position(|m| m.hwnd == hwnd) {
                Some(i) => i,
                None => {
                    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                    if GetWindowPlacement(h, &mut place).is_err() {
                        return false;
                    }
                    self.moved.push(Moved { hwnd, place, tries: 0 });
                    self.moved.len() - 1
                }
            };
            if self.moved[at].tries >= TRIES {
                return false;
            }
            self.moved[at].tries += 1;
            // Tela cheia exclusiva costuma minimizar quando as telas mudam.
            if iconic {
                let _ = ShowWindow(h, SW_RESTORE);
                if MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY) == target {
                    return true;
                }
            }
            let mut r = RECT::default();
            let mut from = RECT::default();
            if GetWindowRect(h, &mut r).is_err() {
                return false;
            }
            if let Some(f) = monitor_rect(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY)) {
                from = f;
            }
            // Sem esperar a janela: um jogo travado não pode travar o vídeo.
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let full = r.left <= from.left && r.top <= from.top && r.right >= from.right && r.bottom >= from.bottom;
            let zoomed = IsZoomed(h).as_bool();
            let resizable = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
            if zoomed {
                let _ = ShowWindowAsync(h, SW_RESTORE);
            }
            let (tw, th) = (to.right - to.left, to.bottom - to.top);
            let moved = if full && !zoomed {
                SetWindowPos(h, None, to.left, to.top, tw, th, flags)
            } else {
                let (ww, wh) = ((r.right - r.left).min(tw), (r.bottom - r.top).min(th));
                SetWindowPos(h, None, to.left + (tw - ww) / 2, to.top + (th - wh) / 2, ww, wh, flags)
            };
            if zoomed || (!full && resizable) {
                let _ = ShowWindowAsync(h, SW_MAXIMIZE);
            }
            if moved.is_err() {
                return false;
            }
            // A mudança é assíncrona: espera pouco, para a captura já abrir no monitor certo.
            let until = Instant::now() + Duration::from_millis(500);
            while MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY) != target {
                if Instant::now() > until {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            true
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        lower(self.detach);
        let _ = std::fs::remove_file(&self.mark);
        for m in &self.moved {
            let mut place = m.place;
            // Sem esperar um jogo travado, e sem devolvê-lo minimizado.
            place.flags |= WPF_ASYNCWINDOWPLACEMENT;
            if place.showCmd == SW_SHOWMINIMIZED.0 as u32 {
                place.showCmd = SW_SHOWNORMAL.0 as u32;
            }
            unsafe {
                let _ = SetWindowPlacement(HWND(m.hwnd as *mut _), &place);
            }
        }
        unsafe {
            let _ = SetEvent(self.dismiss.0);
        }
    }
}
