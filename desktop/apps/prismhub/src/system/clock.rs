//! Hora local e fuso horário do Windows.

use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_SUCCESS, HANDLE, LPARAM, LUID, WPARAM};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
    TOKEN_QUERY,
};
use windows::Win32::System::Registry::{RegCloseKey, RegLoadMUIStringW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemDirectoryW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Time::{
    EnumDynamicTimeZoneInformation, GetDynamicTimeZoneInformation, SetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{SendNotifyMessageW, HWND_BROADCAST, WM_SETTINGCHANGE};

/// Fusos do Windows, do oeste para o leste, com o nome que ele mostra.
#[derive(Clone, Debug, Default)]
pub struct Zones {
    /// (chave, nome).
    pub list: Vec<(String, String)>,
    pub current: Option<usize>,
}

/// "terça, 30 de dezembro de 2026 · 03:34".
pub fn now() -> String {
    const DAYS: [&str; 7] = ["domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado"];
    const MONTHS: [&str; 12] =
        ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
    let t = unsafe { GetLocalTime() };
    let day = DAYS.get(t.wDayOfWeek as usize).copied().unwrap_or("");
    let month = MONTHS.get((t.wMonth as usize).wrapping_sub(1)).copied().unwrap_or("");
    format!("{day}, {} de {month} de {} · {:02}:{:02}", t.wDay, t.wYear, t.wHour, t.wMinute)
}

fn key_of(z: &DYNAMIC_TIME_ZONE_INFORMATION) -> String {
    let n = z.TimeZoneKeyName.iter().position(|c| *c == 0).unwrap_or(z.TimeZoneKeyName.len());
    String::from_utf16_lossy(&z.TimeZoneKeyName[..n])
}

fn each_zone() -> impl Iterator<Item = DYNAMIC_TIME_ZONE_INFORMATION> {
    (0..).map_while(|i| {
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        (unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } == ERROR_SUCCESS.0).then_some(z)
    })
}

/// Nome no idioma do Windows ("(UTC-03:00) Brasília").
fn display_name(key: &str) -> Option<String> {
    let path = HSTRING::from(format!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Time Zones\\{key}"));
    unsafe {
        let mut h = HKEY::default();
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, &path, 0, KEY_READ, &mut h).ok().ok()?;
        // O valor é "@tzres.dll,-n", sem caminho: diz onde procurar.
        let mut dir = [0u16; 261];
        GetSystemDirectoryW(Some(&mut dir[..260]));
        let mut buf = [0u16; 256];
        // Sem o ponteiro do tamanho o Windows recusa a chamada (ERROR_INVALID_PARAMETER).
        let mut needed = 0u32;
        let rc = RegLoadMUIStringW(h, w!("MUI_Display"), PWSTR(buf.as_mut_ptr()), (buf.len() * 2) as u32, Some(&mut needed), 0, PCWSTR(dir.as_ptr()));
        let _ = RegCloseKey(h);
        rc.ok().ok()?;
        let n = buf.iter().position(|c| *c == 0)?;
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

pub fn zones() -> Zones {
    let mut all: Vec<(i32, String, String)> = each_zone()
        .map(|z| {
            let key = key_of(&z);
            let name = display_name(&key).unwrap_or_else(|| key.clone());
            (z.Bias, key, name)
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
    let mut now = DYNAMIC_TIME_ZONE_INFORMATION::default();
    unsafe { GetDynamicTimeZoneInformation(&mut now) };
    let key = key_of(&now);
    let current = all.iter().position(|z| z.1 == key);
    Zones { list: all.into_iter().map(|(_, k, n)| (k, n)).collect(), current }
}

/// Troca o fuso. Contas comuns têm esse privilégio, mas ele vem desligado: liga só para isto.
pub fn set_zone(key: &str) -> bool {
    if super::test_copy() {
        return false;
    }
    let Some(zone) = each_zone().find(|z| key_of(z) == key) else { return false };
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut luid = LUID::default();
        let mut tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        let mut ok = LookupPrivilegeValueW(None, w!("SeTimeZonePrivilege"), &mut luid).is_ok();
        if ok {
            tp.Privileges[0] = LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED };
            // Devolve sucesso mesmo sem conceder; quem diz é o último erro.
            ok = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None).is_ok() && GetLastError() == ERROR_SUCCESS;
        }
        if ok {
            ok = SetDynamicTimeZoneInformation(&zone).is_ok();
            tp.Privileges[0].Attributes = Default::default();
            let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(token);
        if ok {
            // Avisa os programas abertos (o relógio da barra, por exemplo).
            let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("intl").as_ptr() as isize));
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    /// Lê o registro do Windows de verdade: cada fuso tem de vir com o nome que ele mostra.
    #[test]
    #[ignore = "depende dos nomes do Windows"]
    fn zones_have_windows_names() {
        let z = super::zones();
        assert!(z.current.is_some());
        let raw: Vec<_> = z.list.iter().filter(|(_, n)| !n.starts_with("(UTC")).collect();
        assert!(raw.is_empty(), "{raw:?}");
    }
}
