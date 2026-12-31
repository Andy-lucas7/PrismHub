//! Mouse e teclado USB virtuais (FakerInput, MIT, assinado pelo autor). Para o Windows é um aparelho de
//! verdade: vale no menu Iniciar, nas janelas de administrador e na tela escurecida em que ele pede
//! permissão, onde o `SendInput` não chega. Sem o driver, tudo aqui devolve `false` e quem chamou
//! segue pelo `SendInput`.
//!
//! O driver não vem com o PrismHub: é baixado quando a pessoa pede. `install` e `remove` rodam numa
//! cópia do app aberta como administrador.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{w, GUID, HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS,
    HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, MapVirtualKeyExW, ToUnicodeEx, VkKeyScanExW, HKL, MAPVK_VK_TO_VSC_EX, VK_CAPITAL,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, SM_CXSCREEN, SM_CYSCREEN};

use crate::vdriver::{self, Root};

/// Versão travada: um pacote diferente deste não é instalado.
pub const URL: &str = "https://github.com/Ryochan7/FakerInput/releases/download/v0.1.0/FakerInput_0.1.0_x64.msi";
const SHA256: &str = "30cf218b624740a91be4fcca3adfb4550ba8cc8f31ac9625fe39d238e64d13ea";
pub const INSTALL_ARG: &str = "--instalar-mouse";
pub const REMOVE_ARG: &str = "--remover-mouse";

const DEVICE: Root =
    Root { hardware_id: r"root\FakerInput", class: GUID::from_u128(0x4d36e97d_e325_11ce_bfc1_08002be10318), class_name: w!("System") };
const VENDOR: u16 = 0xFE0F;
const PRODUCT: u16 = 0x00FF;

const KEYBOARD: u8 = 1;
const RELATIVE: u8 = 3;
const ABSOLUTE: u8 = 4;
const CONTROL: u8 = 0x40;
const CONTROL_LEN: usize = 65;

const REOPEN: Duration = Duration::from_secs(3);

const SHIFT: u8 = 0x02;
const ALT_GR: u8 = 0x40;
const SPACE: u8 = 0x2C;

struct Device {
    handle: HANDLE,
    buttons: u8,
    mods: u8,
    keys: [u8; 6],
}

// SAFETY: o handle vale em qualquer thread; o acesso é sempre pelo `Mutex`.
unsafe impl Send for Device {}

struct Slot {
    device: Option<Device>,
    /// Última procura: sem o driver, ela não se repete a cada movimento.
    tried: Option<Instant>,
}

static SLOT: Mutex<Slot> = Mutex::new(Slot { device: None, tried: None });

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: handle só deste dono.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

/// A coleção de comandos do driver, entre todos os aparelhos HID.
fn find() -> Option<HANDLE> {
    // SAFETY: os buffers têm os tamanhos informados e cada handle é fechado ou devolvido.
    unsafe {
        let guid = HidD_GetHidGuid();
        let mut len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len < 2 {
            return None;
        }
        let mut list = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&guid, PCWSTR::null(), &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return None;
        }
        list.split(|c| *c == 0).filter(|p| !p.is_empty()).find_map(|p| {
            let path = HSTRING::from_wide(p).ok()?;
            // Acesso zero basta para identificar, e não esbarra em quem usa o aparelho.
            let open = |access: u32| {
                CreateFileW(&path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), HANDLE::default()).ok()
            };
            let probe = open(0)?;
            let ours = is_control(probe);
            let _ = CloseHandle(probe);
            if ours { open(GENERIC_WRITE.0) } else { None }
        })
    }
}

unsafe fn is_control(h: HANDLE) -> bool {
    let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
    if !HidD_GetAttributes(h, &mut a).as_bool() || (a.VendorID, a.ProductID) != (VENDOR, PRODUCT) {
        return false;
    }
    let mut data = PHIDP_PREPARSED_DATA::default();
    if !HidD_GetPreparsedData(h, &mut data).as_bool() {
        return false;
    }
    let mut caps = HIDP_CAPS::default();
    let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
    let _ = HidD_FreePreparsedData(data);
    ok && (caps.UsagePage, caps.Usage) == (0xFF00, 1) && caps.OutputReportByteLength as usize == CONTROL_LEN
}

/// O relatório do aparelho dentro do de comando.
fn wrap(report: &[u8]) -> [u8; CONTROL_LEN] {
    let mut out = [0; CONTROL_LEN];
    out[0] = CONTROL;
    out[1] = report.len() as u8;
    out[2..2 + report.len()].copy_from_slice(report);
    out
}

fn relative(buttons: u8, dx: i16, dy: i16, wheel: i8) -> [u8; 8] {
    let (x, y) = (dx.to_le_bytes(), dy.to_le_bytes());
    [RELATIVE, buttons, x[0], x[1], y[0], y[1], wheel as u8, 0]
}

fn absolute(x: u16, y: u16) -> [u8; 8] {
    let (x, y) = (x.to_le_bytes(), y.to_le_bytes());
    [ABSOLUTE, 0, x[0], x[1], y[0], y[1], 0, 0]
}

/// O pixel `p` de uma tela de `size` na escala do aparelho (0 a 32767), pelo meio do pixel.
fn to_scale(p: i32, size: i32) -> u16 {
    let size = i64::from(size.max(1));
    let p = i64::from(p).clamp(0, size - 1);
    ((2 * p + 1) * 32767 / (2 * size)) as u16
}

impl Device {
    /// O driver recusa enquanto o Windows não leu o relatório anterior, e um relatório recusado se
    /// perde: sem insistir, um botão ficaria preso.
    fn write(&self, report: &[u8]) -> bool {
        let data = wrap(report);
        for _ in 0..20 {
            // SAFETY: o buffer vive durante a chamada, que é síncrona.
            if unsafe { WriteFile(self.handle, Some(&data), None, None) }.is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_micros(500));
        }
        false
    }

    fn keyboard(&self) -> bool {
        let k = self.keys;
        self.write(&[KEYBOARD, self.mods, 0, k[0], k[1], k[2], k[3], k[4], k[5]])
    }

    fn set_key(&mut self, usage: u8, down: bool) -> bool {
        if usage >= 0xE0 {
            let bit = 1 << (usage - 0xE0);
            self.mods = if down { self.mods | bit } else { self.mods & !bit };
        } else if !down {
            self.keys.iter_mut().filter(|k| **k == usage).for_each(|k| *k = 0);
        } else if !self.keys.contains(&usage) {
            let Some(free) = self.keys.iter_mut().find(|k| **k == 0) else { return false };
            *free = usage;
        }
        self.keyboard()
    }

    fn holds(&self, usage: u8) -> bool {
        if usage >= 0xE0 { self.mods & (1 << (usage - 0xE0)) != 0 } else { self.keys.contains(&usage) }
    }

    /// Uma tecla de texto, sem mexer no que estiver segurado.
    fn stroke(&self, s: Stroke) -> bool {
        self.write(&[KEYBOARD, self.mods | s.mods, 0, s.usage, 0, 0, 0, 0, 0]) && self.keyboard()
    }

    /// Nada apertado.
    fn rest(&mut self) -> bool {
        (self.buttons, self.mods, self.keys) = (0, 0, [0; 6]);
        self.keyboard() && self.write(&relative(0, 0, 0, 0))
    }
}

/// Usa o aparelho, abrindo-o se preciso. `false`: não há driver, ou ele parou de responder.
fn with(f: impl FnOnce(&mut Device) -> bool) -> bool {
    let mut slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    if slot.device.is_none() {
        if slot.tried.is_some_and(|t| t.elapsed() < REOPEN) {
            return false;
        }
        slot.tried = Some(Instant::now());
        let Some(handle) = find() else { return false };
        let mut d = Device { handle, buttons: 0, mods: 0, keys: [0; 6] };
        // Uma cópia do PrismHub que caiu pode ter deixado algo apertado.
        if !d.rest() {
            return false;
        }
        slot.device = Some(d);
    }
    slot.device.as_mut().is_some_and(f)
}

/// Como [`with`], para o que escreve: uma falha solta o aparelho e devolve a vez ao `SendInput`.
fn drive(f: impl FnOnce(&mut Device) -> bool) -> bool {
    let ok = with(f);
    if !ok {
        SLOT.lock().unwrap_or_else(|e| e.into_inner()).device = None;
    }
    ok
}

/// O mouse e o teclado USB estão valendo.
pub fn ready() -> bool {
    with(|_| true)
}

/// Tamanho do monitor principal, o único que a posição do mouse USB alcança (ele começa em 0, 0).
pub fn screen() -> (i32, i32) {
    // SAFETY: só consulta.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// Ponteiro no pixel (x, y) do monitor principal.
pub fn move_to(x: i32, y: i32) -> bool {
    let (w, h) = screen();
    drive(|d| d.write(&absolute(to_scale(x, w), to_scale(y, h))))
}

pub fn move_by(dx: i32, dy: i32) -> bool {
    let n = |v: i32| v.clamp(-32767, 32767) as i16;
    drive(|d| d.write(&relative(d.buttons, n(dx), n(dy), 0)))
}

/// Roda do mouse em dentes; positivo = para cima.
pub fn wheel(notches: i32) -> bool {
    drive(|d| d.write(&relative(d.buttons, 0, 0, notches.clamp(-127, 127) as i8)))
}

/// `button`: 0 esquerdo, 1 direito, 2 do meio. Soltar um botão que não foi apertado aqui devolve `false`.
pub fn button(button: u8, down: bool) -> bool {
    let bit = 1u8 << button;
    if !down && !with(|d| d.buttons & bit != 0) {
        return false;
    }
    drive(|d| {
        d.buttons = if down { d.buttons | bit } else { d.buttons & !bit };
        d.write(&relative(d.buttons, 0, 0, 0))
    })
}

/// Solta tudo o que estiver apertado.
pub fn release() {
    drive(Device::rest);
}

/// Aperta ou solta a tecla de código virtual `vk`.
pub fn key(vk: u16, down: bool) -> bool {
    let Some(usage) = usage_of(vk, layout()) else { return false };
    if !down && !with(|d| d.holds(usage)) {
        return false;
    }
    drive(|d| d.set_key(usage, down))
}

/// Aperta ou solta a tecla da posição `scan` (scancode do Windows; `extended` = com o prefixo E0).
pub fn key_at(scan: u16, extended: bool, down: bool) -> bool {
    let usage = if extended { usage_of_extended(scan) } else { usage_of_scan(u32::from(scan)) };
    let Some(usage) = usage else { return false };
    if !down && !with(|d| d.holds(usage)) {
        return false;
    }
    drive(|d| d.set_key(usage, down))
}

/// Combinação inteira: aperta na ordem e solta na inversa. `false`: nada foi apertado.
pub fn chord(vks: &[u16]) -> bool {
    let hkl = layout();
    let Some(usages) = vks.iter().map(|vk| usage_of(*vk, hkl)).collect::<Option<Vec<u8>>>() else { return false };
    drive(|d| {
        let down = usages.iter().all(|u| d.set_key(*u, true));
        // Solta todas, mesmo que uma falhe.
        let stuck = usages.iter().rev().filter(|u| !d.set_key(**u, false)).count();
        down && stuck == 0
    })
}

/// Digita `c` pelas teclas do layout de quem está na frente. `false`: esse layout não o alcança.
pub fn type_char(c: char) -> bool {
    if !ready() {
        return false;
    }
    let Some(strokes) = strokes(c, layout()) else { return false };
    drive(|d| strokes.iter().all(|s| d.stroke(*s)))
}

fn layout() -> HKL {
    // SAFETY: só consulta; a janela pode não existir mais.
    unsafe {
        let hkl = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        if hkl.is_invalid() { GetKeyboardLayout(0) } else { hkl }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Stroke {
    mods: u8,
    usage: u8,
}

/// A tecla que dá `c` neste layout, e se ela é um acento que espera a próxima letra.
fn scan_char(c: char, hkl: HKL) -> Option<(Stroke, bool)> {
    let unit = u16::try_from(u32::from(c)).ok()?;
    // SAFETY: só consulta o layout; o sinalizador 4 não mexe no estado do teclado.
    unsafe {
        let r = VkKeyScanExW(unit, hkl);
        if r == -1 {
            return None;
        }
        let (vk, need) = ((r & 0xFF) as u16, (r >> 8) as u8);
        let mut mods = match need & 0xFE {
            0 => 0,
            6 => ALT_GR,
            _ => return None,
        };
        if need & 1 != 0 {
            mods |= SHIFT;
        }
        let usage = usage_of(vk, hkl)?;
        let mut state = [0u8; 256];
        for (bit, held) in [(1u8, 0x10usize), (2, 0x11), (4, 0x12)] {
            state[held] = if need & bit != 0 { 0x80 } else { 0 };
        }
        let mut buf = [0u16; 8];
        let dead = ToUnicodeEx(u32::from(vk), MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_VSC_EX, hkl), &state, &mut buf, 4, hkl) < 0;
        // Com o Caps Lock ligado a letra sai trocada: o Shift desfaz.
        if c.is_alphabetic() && GetKeyState(i32::from(VK_CAPITAL.0)) & 1 != 0 {
            mods ^= SHIFT;
        }
        Some((Stroke { mods, usage }, dead))
    }
}

fn strokes(c: char, hkl: HKL) -> Option<Vec<Stroke>> {
    match c {
        '\n' | '\r' => return Some(vec![Stroke { mods: 0, usage: 0x28 }]),
        '\u{8}' => return Some(vec![Stroke { mods: 0, usage: 0x2A }]),
        _ => {}
    }
    if let Some((s, dead)) = scan_char(c, hkl) {
        // Acento sozinho: o espaço o solta.
        return Some(if dead { vec![s, Stroke { mods: 0, usage: SPACE }] } else { vec![s] });
    }
    // A barra do ABNT2 fica numa tecla que o aparelho não tem; a do teclado numérico serve.
    if c == '/' {
        return Some(vec![Stroke { mods: 0, usage: 0x54 }]);
    }
    let (accent, base) = split_accent(c)?;
    match (scan_char(accent, hkl)?, scan_char(base, hkl)?) {
        ((a, true), (b, false)) => Some(vec![a, b]),
        _ => None,
    }
}

fn split_accent(c: char) -> Option<(char, char)> {
    const PLAIN: &str = "aeiouAEIOU";
    let of = |accent: char, letters: &str, plain: &str| letters.chars().position(|l| l == c).and_then(|i| plain.chars().nth(i)).map(|b| (accent, b));
    of('´', "áéíóúÁÉÍÓÚ", PLAIN)
        .or_else(|| of('`', "àèìòùÀÈÌÒÙ", PLAIN))
        .or_else(|| of('^', "âêîôûÂÊÎÔÛ", PLAIN))
        .or_else(|| of('¨', "äëïöüÄËÏÖÜ", PLAIN))
        .or_else(|| of('~', "ãõñÃÕÑ", "aonAON"))
}

fn usage_of(vk: u16, hkl: HKL) -> Option<u8> {
    // As que o Windows confunde com as do teclado numérico.
    Some(match vk {
        0x21 => 0x4B,
        0x22 => 0x4E,
        0x23 => 0x4D,
        0x24 => 0x4A,
        0x25 => 0x50,
        0x26 => 0x52,
        0x27 => 0x4F,
        0x28 => 0x51,
        0x2C => 0x46,
        0x2D => 0x49,
        0x2E => 0x4C,
        0x5B => 0xE3,
        0x5C => 0xE7,
        0x5D => 0x65,
        0x6F => 0x54,
        0xA3 => 0xE4,
        0xA5 => 0xE6,
        // SAFETY: só consulta.
        _ => return usage_of_scan(unsafe { MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_VSC_EX, hkl) }),
    })
}

/// Posição da tecla (scancode do Windows) → código USB HID.
fn usage_of_scan(scan: u32) -> Option<u8> {
    const BY_SCAN: [u8; 0x59] = [
        0, 0x29, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A, 0x2B, // 00: Esc 1..0 - = apagar Tab
        0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x28, 0xE0, 0x04, 0x16, // 10: QWERTYUIOP [ ] Enter Ctrl A S
        0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x35, 0xE1, 0x31, 0x1D, 0x1B, 0x06, 0x19, // 20: DFGHJKL ; ' ` Shift \ ZXCV
        0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0x55, 0xE2, 0x2C, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, // 30: BNM , . / Shift * Alt espaço Caps F1-F5
        0x3F, 0x40, 0x41, 0x42, 0x43, 0x53, 0x47, 0x5F, 0x60, 0x61, 0x56, 0x5C, 0x5D, 0x5E, 0x57, 0x59, // 40: F6-F10 Num Scroll numérico
        0x5A, 0x5B, 0x62, 0x63, 0, 0, 0x64, 0x44, 0x45, // 50: numérico, <>, F11, F12
    ];
    BY_SCAN.get(scan as usize).copied().filter(|u| *u != 0)
}

fn usage_of_extended(scan: u16) -> Option<u8> {
    Some(match scan {
        0x1C => 0x58,
        0x1D => 0xE4,
        0x35 => 0x54,
        0x37 => 0x46,
        0x38 => 0xE6,
        0x47 => 0x4A,
        0x48 => 0x52,
        0x49 => 0x4B,
        0x4B => 0x50,
        0x4D => 0x4F,
        0x4F => 0x4D,
        0x50 => 0x51,
        0x51 => 0x4E,
        0x52 => 0x49,
        0x53 => 0x4C,
        0x5B => 0xE3,
        0x5C => 0xE7,
        0x5D => 0x65,
        _ => return None,
    })
}

/// "none": sem driver. "ours": instalado por aqui (dá para remover). "other": já estava no PC.
pub fn state() -> &'static str {
    match (ready(), vdriver::home("mouse").is_ok_and(|d| d.exists())) {
        (false, _) => "none",
        (true, true) => "ours",
        (true, false) => "other",
    }
}

pub fn verified(msi: &[u8]) -> bool {
    vdriver::hash_is(msi, SHA256)
}

pub fn install(msi: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let io = |e: std::io::Error| e.to_string();
    let bytes = std::fs::read(msi).map_err(io)?;
    if !verified(&bytes) {
        return Err("o pacote baixado não é o esperado".into());
    }
    // Daqui em diante só a cópia na pasta de administrador, que ninguém troca no meio.
    let dir = vdriver::home("mouse")?;
    std::fs::create_dir_all(&dir).map_err(io)?;
    let done = place(&dir, &bytes, |copy, out| {
        // Só extrai: o instalador do pacote rodaria sem tela e o Windows não teria onde perguntar.
        let args = format!("/a \"{}\" /qn TARGETDIR=\"{}\"", copy.display(), out.display());
        let s = std::process::Command::new(vdriver::system("msiexec.exe")?).raw_arg(args).status().map_err(io)?;
        s.success().then_some(()).ok_or_else(|| format!("o pacote não abriu ({s})"))
    });
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    done
}

fn place(dir: &Path, bytes: &[u8], extract: impl FnOnce(&Path, &Path) -> Result<(), String>) -> Result<(), String> {
    let copy = dir.join("driver.msi");
    std::fs::write(&copy, bytes).map_err(|e| e.to_string())?;
    let out = dir.join("arquivos");
    extract(&copy, &out)?;
    vdriver::add_device(&DEVICE, &out.join(r"ProgramFiles64Folder\Ryochan7\FakerInput\FakerInput.inf"))?;
    let until = Instant::now() + Duration::from_secs(20);
    while find().map(|h| unsafe { CloseHandle(h) }).is_none() {
        if Instant::now() > until {
            return Err("o driver foi instalado, mas o mouse USB não apareceu. Reinicie o PC.".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

pub fn remove() -> Result<(), String> {
    let dir = vdriver::home("mouse")?;
    if !dir.exists() {
        return Err("esse driver não foi instalado pelo PrismHub".into());
    }
    // O PrismHub que pediu ainda está soltando o aparelho, que respondeu à pergunta do Windows.
    std::thread::sleep(Duration::from_secs(1));
    let pending = vdriver::remove_devices(&DEVICE)?;
    let _ = std::fs::remove_dir_all(dir);
    if pending { Err("Reinicie o PC para terminar de remover".into()) } else { Ok(()) }
}

/// Solta o aparelho, com tudo desapertado: o Windows não remove o driver de um aparelho aberto.
pub fn close() {
    let mut slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(d) = &mut slot.device {
        d.rest();
    }
    slot.device = None;
    slot.tried = Some(Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relatorios_no_formato_do_driver() {
        let r = wrap(&relative(1, -2, 300, -1));
        assert_eq!(r[..10], [0x40, 8, 3, 1, 0xFE, 0xFF, 0x2C, 0x01, 0xFF, 0]);
        assert_eq!(r.len(), 65);
        assert_eq!(absolute(0x1234, 0x7FFF)[..6], [4, 0, 0x34, 0x12, 0xFF, 0x7F]);
    }

    /// O Windows leva 0..32767 a 0..65535 e daí ao pixel: cada pixel precisa voltar nele mesmo.
    #[test]
    fn posicao_cai_no_pixel_pedido() {
        for size in [720, 1080, 1366, 2160, 3840, 7680] {
            for p in 0..size {
                let raw = i64::from(to_scale(p, size)) * 65535 / 32767;
                assert_eq!(raw * i64::from(size) / 65536, i64::from(p), "{p} de {size}");
            }
        }
    }

    #[test]
    fn teclas_por_posicao() {
        assert_eq!(usage_of_scan(0x11), Some(0x1A)); // W
        assert_eq!(usage_of_scan(0x38), Some(0xE2)); // Alt
        assert_eq!(usage_of_scan(0x3E), Some(0x3D)); // F4
        assert_eq!(usage_of_scan(0x58), Some(0x45)); // F12
        assert_eq!(usage_of_scan(0x73), None);
        assert_eq!(split_accent('ã'), Some(('~', 'a')));
        assert_eq!(split_accent('É'), Some(('´', 'E')));
        assert_eq!(split_accent('ç'), None);
    }

    /// Num Windows de verdade, como administrador, com `FAKERINPUT_MSI` apontando para o pacote:
    /// `cargo test -p prism-stream usb_de_verdade -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn usb_de_verdade() {
        use windows::Win32::Foundation::{HWND, POINT};
        use windows::Win32::System::StationsAndDesktops::*;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        use windows::Win32::UI::WindowsAndMessaging::*;

        let at = || {
            let mut p = POINT::default();
            unsafe { GetCursorPos(&mut p) }.map(|_| (p.x, p.y)).unwrap_or((-1, -1))
        };
        let until = |what: &str, ok: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !ok() {
                assert!(t.elapsed() < Duration::from_secs(2), "{what}: não aconteceu, cursor em {:?}", at());
                std::thread::yield_now();
            }
            t.elapsed()
        };
        install(Path::new(&std::env::var_os("FAKERINPUT_MSI").unwrap())).unwrap();
        assert!(ready());
        assert_eq!(state(), "ours");

        let mut slowest = Duration::ZERO;
        for i in 0..500 {
            let to = (10 + i, 20 + i / 2);
            assert!(move_to(to.0, to.1));
            slowest = slowest.max(until("posição", &|| at() == to));
        }
        println!("500 posições exatas; a mais lenta em {slowest:?}");
        assert!(move_by(40, 0));
        until("relativo", &|| at().0 > 509);

        let held = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0;
        assert!(button(1, true));
        until("botão direito", &|| held(VK_RBUTTON));
        assert!(button(1, false) && !button(1, false));
        until("soltar", &|| !held(VK_RBUTTON));

        assert!(key(0x10, true));
        until("Shift", &|| held(VK_SHIFT));
        assert!(key(0x10, false));
        until("soltar o Shift", &|| !held(VK_SHIFT));

        // Texto pelas teclas do layout ABNT2, sem o caminho Unicode.
        unsafe {
            let hkl = LoadKeyboardLayoutW(w!("00010416"), KLF_ACTIVATE).unwrap();
            ActivateKeyboardLayout(hkl, KLF_SETFORPROCESS).unwrap();
            let edit = CreateWindowExW(WS_EX_TOPMOST, w!("EDIT"), w!(""), WS_POPUP | WS_VISIBLE, 0, 0, 600, 60, HWND::default(), HMENU::default(), None, None).unwrap();
            let fg = GetForegroundWindow();
            println!("na frente: {fg:?}, thread {}", GetCurrentThreadId());
            let pump = |ms: u64| {
                let end = Instant::now() + Duration::from_millis(ms);
                let mut m = MSG::default();
                while Instant::now() < end {
                    while PeekMessageW(&mut m, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            // Um clique do mouse USB traz a janela para a frente, como o de um mouse comum.
            for _ in 0..10 {
                assert!(move_to(300, 30) && button(0, true));
                pump(50);
                assert!(button(0, false));
                pump(200);
                if GetForegroundWindow() == edit {
                    break;
                }
            }
            assert_eq!(GetForegroundWindow(), edit);
            ActivateKeyboardLayout(hkl, KLF_SETFORPROCESS).unwrap();
            pump(100);
            println!("layout pedido {hkl:?}, em uso {:?}", layout());
            println!("editor {edit:?}, na frente {:?}, foco {:?}, sob o cursor {:?} {:?}", GetForegroundWindow(), GetFocus(), WindowFromPoint(POINT { x: 300, y: 30 }), at());
            let text = "Olá, AÇÃO ç/ü ~1@#";
            for c in text.chars() {
                assert!(type_char(c), "{c} {:?}", strokes(c, layout()));
                pump(15);
            }
            pump(300);
            let mut buf = [0u16; 64];
            let n = GetWindowTextW(edit, &mut buf) as usize;
            println!("digitado: {:?}", String::from_utf16_lossy(&buf[..n]));
            assert_eq!(String::from_utf16_lossy(&buf[..n]), text);
            assert!(chord(&[0x10, 0x24]) && key(0x2E, true) && key(0x2E, false));
            pump(300);
            assert_eq!(GetWindowTextW(edit, &mut buf), 0, "Shift+Home e Delete apagam tudo");
            let _ = DestroyWindow(edit);
        }

        // Outra área de trabalho na tela, como a de permissão: a consulta falha e o USB continua valendo.
        assert!(crate::input::pointer().is_ok());
        std::thread::spawn(move || unsafe {
            let home = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(0x1000_0000)).unwrap();
            let other = CreateDesktopW(w!("prismhub-teste"), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SwitchDesktop(other).unwrap();
            let blind = std::thread::spawn(|| crate::input::pointer().is_err()).join().unwrap();
            let moved = move_to(77, 99);
            SetThreadDesktop(other).unwrap();
            let t = Instant::now();
            let mut p = POINT::default();
            while (p.x, p.y) != (77, 99) && t.elapsed() < Duration::from_secs(2) {
                let _ = GetCursorPos(&mut p);
            }
            // O toque e o teclado do celular passam para os aparelhos USB enquanto a pergunta está aberta.
            use crate::wire::Event;
            let (w, h) = screen();
            let mut phone = crate::input::Injector::new(std::sync::Arc::new(|_, _, _| {}));
            phone.screen = windows::Win32::Foundation::RECT { left: 0, top: 0, right: w, bottom: h };
            let seen = |ok: &dyn Fn() -> bool| {
                let t = Instant::now();
                while !ok() && t.elapsed() < Duration::from_secs(2) {}
                ok()
            };
            // Uma thread nova nasce na área comum, como as do PrismHub: para ela a consulta falha.
            let steps = std::thread::spawn(move || {
                phone.apply(vec![Event::MouseAt(32768, 32768), Event::MouseMove(5, 0), Event::Key(15, true)]);
                phone
            });
            let mut phone = steps.join().unwrap();
            let middle = seen(&|| (at().0 - w / 2 - 5).abs() <= 1 && (at().1 - h / 2).abs() <= 1);
            let tab = seen(&|| held(VK_TAB));
            phone.apply(vec![Event::Key(15, false)]);
            let untab = seen(&|| !held(VK_TAB));
            println!("celular na outra área: cursor {:?} {middle}, Tab {tab}, solto {untab}", at());
            SwitchDesktop(home).unwrap();
            assert!(middle && tab && untab);
            assert!(blind, "a consulta devia falhar fora da área de trabalho comum");
            assert!(moved && (p.x, p.y) == (77, 99), "{p:?}");
        })
        .join()
        .unwrap();

        close();
        println!("remoção: {:?}", remove());
        std::thread::sleep(REOPEN);
        assert_eq!(state(), "none");
    }
}
