//! Seletores do Windows (arquivo e pasta) e leitura da área de transferência.
//! Os seletores são modais da janela do hub; o próprio diálogo mantém as mensagens andando.

use std::path::PathBuf;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Exe,
    Rom,
    Image,
    Folder,
}

/// COM no modo de apartamento (uma vez por thread; repetir é inofensivo).
pub fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Abre o seletor e devolve o caminho escolhido (`None` = cancelado).
pub fn pick(owner: isize, kind: Pick, title: &str) -> Option<PathBuf> {
    com_init();
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut opts = dlg.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
        match kind {
            Pick::Folder => opts |= FOS_PICKFOLDERS,
            _ => opts |= FOS_FILEMUSTEXIST,
        }
        dlg.SetOptions(opts).ok()?;
        let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        let _ = dlg.SetTitle(PCWSTR(title.as_ptr()));
        let filters: Vec<COMDLG_FILTERSPEC> = match kind {
            Pick::Exe => vec![
                COMDLG_FILTERSPEC { pszName: w!("Programas"), pszSpec: w!("*.exe;*.lnk;*.bat;*.cmd") },
                COMDLG_FILTERSPEC { pszName: w!("Todos os arquivos"), pszSpec: w!("*.*") },
            ],
            Pick::Rom => vec![
                COMDLG_FILTERSPEC {
                    pszName: w!("ROMs e imagens de disco"),
                    pszSpec: w!("*.iso;*.chd;*.cue;*.bin;*.gdi;*.cso;*.rvz;*.wbfs;*.gcm;*.nup;*.nsp;*.xci;*.nca;*.nro;*.nso;*.3ds;*.cia;*.nds;*.gba;*.gbc;*.gb;*.sfc;*.smc;*.nes;*.n64;*.z64;*.v64;*.md;*.gen;*.sms;*.gg;*.pce;*.pbp;*.elf;*.pkg;*.zip;*.7z"),
                },
                COMDLG_FILTERSPEC { pszName: w!("Todos os arquivos"), pszSpec: w!("*.*") },
            ],
            Pick::Image => vec![COMDLG_FILTERSPEC { pszName: w!("Imagens"), pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp") }],
            Pick::Folder => Vec::new(),
        };
        if !filters.is_empty() {
            let _ = dlg.SetFileTypes(&filters);
        }
        dlg.Show(HWND(owner as _)).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as *const _));
        path
    }
}

/// Texto da área de transferência (CF_UNICODETEXT), sem quebras de linha.
pub fn clipboard_text(owner: isize) -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        OpenClipboard(HWND(owner as _)).ok()?;
        let out = (|| {
            let h: HANDLE = GetClipboardData(CF_UNICODETEXT).ok()?;
            let g = HGLOBAL(h.0);
            let ptr = GlobalLock(g) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 8192 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        out.map(|s| s.replace(['\r', '\n'], " ").trim().to_string())
    }
}
