//! Bateria (GetSystemPowerStatus) e modo de energia do Windows (o mesmo seletor de 3 níveis de
//! Configurações > Sistema > Energia), via `PowerGetEffectiveOverlayScheme` /
//! `PowerSetActiveOverlayScheme` do powrprof.dll.

use windows::core::GUID;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// 0..=100.
    pub percent: u8,
    pub charging: bool,
    /// Na tomada (carregando ou cheia).
    pub plugged: bool,
    /// Economia de bateria do Windows ligada.
    pub saver: bool,
    /// Tempo restante em minutos, quando o Windows sabe (só na bateria).
    pub minutes_left: Option<u32>,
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
        minutes_left: (!plugged && s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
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
        if g == EFFICIENCY || g == BETTER_BATTERY {
            PowerMode::Efficiency
        } else if g == PERFORMANCE || g == BETTER_PERFORMANCE {
            PowerMode::Performance
        } else {
            PowerMode::Balanced
        }
    }
}

/// Melhor eficiência de energia.
const EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
/// "Melhor bateria" (Windows 10), tratado como eficiência.
const BETTER_BATTERY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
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
    overlay_fns().is_some_and(|(_, set)| unsafe { set(mode.guid()) == 0 })
}
