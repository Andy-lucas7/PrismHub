//! Ícone na bandeja do sistema: o gato branco do menu do app Android. Clique abre o hub;
//! botão direito mostra "Abrir PrismHub" e "Sair". Fechar a janela só a esconde.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadImageW, SetForegroundWindow,
    TrackPopupMenu, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

/// Mensagem que o ícone manda para a janela.
pub const WM_TRAY: u32 = WM_APP + 1;
/// Recursos (`prismhub.rc`): 1 = ícone do app, 2 = gato da bandeja.
pub const APP_ICON: u16 = 1;
const TRAY_ICON: u16 = 2;
const ID: u32 = 1;
pub const CMD_OPEN: u32 = 100;
pub const CMD_QUIT: u32 = 101;

fn res(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

/// Ícone dos recursos do exe no tamanho pedido (0 = padrão do sistema).
pub fn load_icon(hinstance: HINSTANCE, id: u16, size: i32) -> HICON {
    unsafe {
        LoadImageW(hinstance, res(id), IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .unwrap_or_default()
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ID,
        ..Default::default()
    }
}

pub fn add(hwnd: HWND, hinstance: HINSTANCE) {
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = load_icon(hinstance, TRAY_ICON, 32);
    for (dst, src) in d.szTip.iter_mut().zip("PrismHub".encode_utf16()) {
        *dst = src;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
    }
}

pub fn remove(hwnd: HWND) {
    let d = data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
    }
}

/// Menu do botão direito. Devolve o comando escolhido (0 = nada).
pub fn menu(hwnd: HWND) -> u32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        let _ = AppendMenuW(m, MF_STRING, CMD_OPEN as usize, w!("Abrir PrismHub"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, CMD_QUIT as usize, w!("Sair"));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Sem isto o menu não fecha ao clicar fora.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(m);
        cmd.0 as u32
    }
}
