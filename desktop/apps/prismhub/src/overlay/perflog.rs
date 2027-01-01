//! O contador de FPS sem rodar o PrismHub como administrador: põe o usuário no grupo "Usuários de
//! log de desempenho" do Windows (uma vez, com a pergunta do Windows). Vale no próximo login.

use std::ffi::OsString;

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::NetworkManagement::NetManagement::{NetLocalGroupAddMembers, LOCALGROUP_MEMBERS_INFO_0};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows::Win32::Security::{GetTokenInformation, LookupAccountSidW, TokenUser, PSID, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub const ARG: &str = "--liberar-fps";
/// "Usuários de log de desempenho", em qualquer idioma.
const GROUP: &str = "S-1-5-32-559";
const ERROR_MEMBER_IN_ALIAS: u32 = 1378;

/// O SID do usuário deste processo, em texto. Vai por argumento: quem confirma a pergunta do Windows
/// pode ser outra conta.
fn user_sid() -> Option<String> {
    // SAFETY: token e textos liberados aqui; o buffer é alinhado e do tamanho informado.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut buf = [0u64; 32];
        let mut len = 0;
        let got = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), std::mem::size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        got.ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let out = text.to_string().ok();
        let _ = LocalFree(HLOCAL(text.0.cast()));
        out
    }
}

/// Pede a permissão ao Windows e espera. Chamar fora da thread da tela.
pub fn grant() -> bool {
    let Some(sid) = user_sid() else { return false };
    crate::elevation::run_as_admin(&[OsString::from(ARG), OsString::from(sid)]) == Some(0)
}

fn sid_of(text: &str) -> Option<PSID> {
    let mut sid = PSID::default();
    // SAFETY: texto terminado em zero; o SID fica alocado até o processo sair.
    unsafe { ConvertStringSidToSidW(&HSTRING::from(text), &mut sid) }.ok()?;
    Some(sid)
}

fn add(user: &str) -> Option<()> {
    let (group, member) = (sid_of(GROUP)?, sid_of(user)?);
    let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
    let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: buffers do tamanho informado.
    unsafe { LookupAccountSidW(PCWSTR::null(), group, PWSTR(name.as_mut_ptr()), &mut n, PWSTR(domain.as_mut_ptr()), &mut d, &mut kind) }.ok()?;
    let entry = LOCALGROUP_MEMBERS_INFO_0 { lgrmi0_sid: member };
    // SAFETY: uma entrada do nível 0.
    let r = unsafe { NetLocalGroupAddMembers(PCWSTR::null(), PCWSTR(name.as_ptr()), 0, std::ptr::from_ref(&entry).cast(), 1) };
    (r == 0 || r == ERROR_MEMBER_IN_ALIAS).then_some(())
}

/// A cópia elevada: recebe o SID e devolve o código de saída.
pub fn elevated(args: &[OsString]) -> i32 {
    args.first().and_then(|a| a.to_str()).and_then(add).map_or(1, |()| 0)
}
