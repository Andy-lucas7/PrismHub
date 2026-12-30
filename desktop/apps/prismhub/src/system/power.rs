//! Bateria (GetSystemPowerStatus) e modo de energia do Windows (o mesmo seletor de 3 níveis de
//! Configurações > Sistema > Energia), via `PowerGetEffectiveOverlayScheme` /
//! `PowerSetActiveOverlayScheme` do powrprof.dll.

use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, IsPwrHibernateAllowed, PowerEnumerate, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex,
    PowerReadFriendlyName, PowerSetActiveScheme, PowerWriteACValueIndex, PowerWriteDCValueIndex, ACCESS_SCHEME, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Registry::HKEY;
use windows::Win32::System::SystemServices::{GUID_SLEEP_SUBGROUP, GUID_STANDBY_TIMEOUT, GUID_VIDEO_POWERDOWN_TIMEOUT, GUID_VIDEO_SUBGROUP};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// 0..=100.
    pub percent: u8,
    pub charging: bool,
    /// Na tomada (carregando ou cheia).
    pub plugged: bool,
    /// Economia de bateria do Windows ligada.
    pub saver: bool,
}

/// Bateria do aparelho, ou `None` se não houver (desktop) ou o estado for desconhecido.
pub fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // BatteryFlag: 128 = sem bateria, 255 = desconhecido.
    if s.BatteryFlag == 128 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
        return None;
    }
    let plugged = s.ACLineStatus == 1;
    Some(Battery {
        percent: s.BatteryLifePercent,
        charging: s.BatteryFlag & 8 != 0,
        plugged,
        saver: s.SystemStatusFlag == 1,
    })
}

/// Os três modos do Windows 11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerMode {
    Efficiency,
    Balanced,
    Performance,
}

impl PowerMode {
    pub const ALL: [PowerMode; 3] = [PowerMode::Efficiency, PowerMode::Balanced, PowerMode::Performance];

    pub fn label(self) -> &'static str {
        match self {
            PowerMode::Efficiency => "Economia",
            PowerMode::Balanced => "Equilibrado",
            PowerMode::Performance => "Desempenho",
        }
    }

    /// Nome igual ao das Configurações do Windows.
    pub fn windows_label(self) -> &'static str {
        match self {
            PowerMode::Efficiency => "Melhor eficiência de energia",
            PowerMode::Balanced => "Equilibrado",
            PowerMode::Performance => "Melhor desempenho",
        }
    }

    pub fn next(self) -> Self {
        match self {
            PowerMode::Efficiency => PowerMode::Balanced,
            PowerMode::Balanced => PowerMode::Performance,
            PowerMode::Performance => PowerMode::Efficiency,
        }
    }

    fn guid(self) -> GUID {
        match self {
            PowerMode::Efficiency => EFFICIENCY,
            PowerMode::Balanced => GUID::zeroed(),
            PowerMode::Performance => PERFORMANCE,
        }
    }

    fn from_guid(g: GUID) -> Self {
        if g == EFFICIENCY {
            PowerMode::Efficiency
        } else if g == PERFORMANCE || g == BETTER_PERFORMANCE {
            PowerMode::Performance
        } else {
            PowerMode::Balanced
        }
    }
}

/// Melhor eficiência de energia (no Windows 10, "Melhor duração da bateria").
const EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
/// Melhor desempenho.
const PERFORMANCE: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);
/// "Melhor desempenho" intermediário (Windows 10), tratado como desempenho.
const BETTER_PERFORMANCE: GUID = GUID::from_u128(0x3af9b8d9_7c97_431d_ad78_34a8bfea439f);

type GetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
// O GUID vai por valor; no x64 do Windows uma struct de 16 B por valor já vira ponteiro para
// uma cópia, e o Rust faz isso sozinho com `extern "system"`.
type SetOverlay = unsafe extern "system" fn(GUID) -> u32;

/// As duas funções existem no powrprof.dll do Windows 10/11, mas não no powrprof.lib do SDK:
/// carrega em tempo de execução. Sem elas (Windows antigo), o seletor some.
fn overlay_fns() -> Option<(GetOverlay, SetOverlay)> {
    use std::sync::OnceLock;
    use windows::core::s;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    static FNS: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    let (g, st) = (*FNS.get_or_init(|| unsafe {
        let lib = LoadLibraryW(windows::core::w!("powrprof.dll")).ok()?;
        let g = GetProcAddress(lib, s!("PowerGetEffectiveOverlayScheme"))?;
        let st = GetProcAddress(lib, s!("PowerSetActiveOverlayScheme"))?;
        Some((g as usize, st as usize))
    }))?;
    unsafe { Some((std::mem::transmute::<usize, GetOverlay>(g), std::mem::transmute::<usize, SetOverlay>(st))) }
}

/// Modo atual, ou `None` se o Windows não oferece modos de energia aqui.
pub fn current_mode() -> Option<PowerMode> {
    let mut g = GUID::zeroed();
    let (get, _) = overlay_fns()?;
    let rc = unsafe { get(&mut g) };
    (rc == 0).then(|| PowerMode::from_guid(g))
}

/// Troca o modo. `false` se o Windows recusou (aparelho sem suporte).
pub fn set_mode(mode: PowerMode) -> bool {
    !super::test_copy() && overlay_fns().is_some_and(|(_, set)| unsafe { set(mode.guid()) == 0 })
}

// ───────────────────────── Planos e tempos ─────────────────────────

/// Um plano de energia do Windows.
#[derive(Clone, Debug)]
pub struct Plan {
    pub id: GUID,
    pub name: String,
}

pub fn plans() -> Vec<Plan> {
    let mut out = Vec::new();
    for index in 0.. {
        let mut id = GUID::zeroed();
        let mut size = std::mem::size_of::<GUID>() as u32;
        // SAFETY: o buffer é um GUID do tamanho informado.
        let rc = unsafe { PowerEnumerate(HKEY::default(), None, None, ACCESS_SCHEME, index, Some(std::ptr::from_mut(&mut id).cast()), &mut size) };
        if rc.0 != 0 {
            break;
        }
        let mut name = [0u16; 256];
        let mut size = std::mem::size_of_val(&name) as u32;
        // SAFETY: `size` é o tamanho do buffer em bytes.
        let rc = unsafe { PowerReadFriendlyName(HKEY::default(), Some(&id), None, None, Some(name.as_mut_ptr().cast()), &mut size) };
        if rc.0 == 0 {
            let n = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            out.push(Plan { id, name: String::from_utf16_lossy(&name[..n]) });
        }
    }
    out
}

pub fn active_plan() -> Option<GUID> {
    let mut p: *mut GUID = std::ptr::null_mut();
    // SAFETY: o Windows aloca o GUID; copiamos e liberamos.
    unsafe {
        if PowerGetActiveScheme(HKEY::default(), &mut p).0 != 0 || p.is_null() {
            return None;
        }
        let g = *p;
        let _ = LocalFree(HLOCAL(p.cast()));
        Some(g)
    }
}

/// Troca o plano. `false` se o plano não existe neste PC (ex.: notebooks com só "Equilibrado").
pub fn set_plan(id: &GUID) -> bool {
    // SAFETY: o GUID vive durante a chamada.
    !super::test_copy() && unsafe { PowerSetActiveScheme(HKEY::default(), Some(id)).0 == 0 }
}

/// O que o Windows faz depois de um tempo sem uso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    ScreenOff,
    Sleep,
}

impl Idle {
    fn guids(self) -> (GUID, GUID) {
        match self {
            Idle::ScreenOff => (GUID_VIDEO_SUBGROUP, GUID_VIDEO_POWERDOWN_TIMEOUT),
            Idle::Sleep => (GUID_SLEEP_SUBGROUP, GUID_STANDBY_TIMEOUT),
        }
    }
}

fn on_battery() -> bool {
    battery().is_some_and(|b| !b.plugged)
}

/// Segundos até agir no plano ativo, para a fonte de energia de agora (0 = nunca).
pub fn idle_timeout(what: Idle) -> Option<u32> {
    let plan = active_plan()?;
    let (sub, setting) = what.guids();
    let mut v = 0u32;
    // SAFETY: ponteiros válidos durante a chamada.
    let ok = unsafe {
        if on_battery() {
            PowerReadDCValueIndex(HKEY::default(), Some(&plan), Some(&sub), Some(&setting), &mut v) == 0
        } else {
            PowerReadACValueIndex(HKEY::default(), Some(&plan), Some(&sub), Some(&setting), &mut v).0 == 0
        }
    };
    ok.then_some(v)
}

/// Grava o tempo no plano ativo (o próprio usuário pode, sem administrador) e já o aplica.
pub fn set_idle_timeout(what: Idle, seconds: u32) -> bool {
    if super::test_copy() {
        return false;
    }
    let Some(plan) = active_plan() else { return false };
    let (sub, setting) = what.guids();
    // SAFETY: ponteiros válidos durante a chamada.
    let ok = unsafe {
        if on_battery() {
            PowerWriteDCValueIndex(HKEY::default(), &plan, Some(&sub), Some(&setting), seconds) == 0
        } else {
            PowerWriteACValueIndex(HKEY::default(), &plan, Some(&sub), Some(&setting), seconds).0 == 0
        }
    };
    ok && set_plan(&plan)
}

pub fn can_hibernate() -> bool {
    // SAFETY: só consulta.
    unsafe { IsPwrHibernateAllowed().0 != 0 }
}
