//! Os apps que a busca do Windows reconhece (a pasta virtual `shell:AppsFolder`: programas do
//! Menu Iniciar e pacotes da Store), para abrir um deles por cima do jogo.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName,
    SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY,
};

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub name: String,
    /// Id dentro de `shell:AppsFolder`.
    pub id: String,
    /// PNG do ícone no cache (`None` = ainda não extraído).
    pub icon: Option<PathBuf>,
}

/// Apps sugeridos antes de digitar, quando ainda não há histórico.
const SUGGESTED: [&str; 11] = [
    "steam", "discord", "google chrome", "opera", "firefox", "microsoft edge", "spotify", "obs studio", "whatsapp",
    "explorador de arquivos", "epic games",
];

impl App {
    pub fn launch(&self) -> Result<(), String> {
        crate::launch::shell_open(&format!("shell:AppsFolder\\{}", self.id))
    }
}

/// Lista numa thread. O canal recebe primeiro os nomes (rápido, já dá para buscar) e depois a
/// mesma lista com os ícones.
pub fn read() -> mpsc::Receiver<Vec<App>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-apps".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut apps = list().unwrap_or_default();
        apps.sort_by_cached_key(|a| fold(&a.name));
        apps.dedup_by(|a, b| a.id == b.id);
        let dir = prism_library::Library::default_dir().join("appicons");
        let _ = std::fs::create_dir_all(&dir);
        for a in &mut apps {
            a.icon = Some(icon_path(&dir, &a.id)).filter(|p| p.is_file());
        }
        if tx.send(apps.clone()).is_err() {
            return;
        }
        // Os sugeridos e os ainda sem ícone; manda a lista de tempos em tempos.
        let mut order: Vec<usize> = (0..apps.len()).filter(|&i| apps[i].icon.is_none()).collect();
        order.sort_by_key(|&i| suggestion_rank(&apps[i]).unwrap_or(SUGGESTED.len()));
        for (n, i) in order.iter().enumerate() {
            let path = icon_path(&dir, &apps[*i].id);
            if save_icon(&format!("shell:AppsFolder\\{}", apps[*i].id), &path).is_some() {
                apps[*i].icon = Some(path);
            }
            if (n % 16 == 15 || n + 1 == order.len()) && tx.send(apps.clone()).is_err() {
                return;
            }
        }
    });
    rx
}

fn icon_path(dir: &Path, id: &str) -> PathBuf {
    // FNV-1a: nome de arquivo estável para um id com barras e pontos.
    let h = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    dir.join(format!("{h:016x}.png"))
}

/// Ícone de um programa aberto, pelo exe (extraído uma vez). Chame com o COM iniciado.
pub fn exe_icon(exe: &Path) -> Option<PathBuf> {
    let dir = prism_library::Library::default_dir().join("appicons");
    let _ = std::fs::create_dir_all(&dir);
    let name = exe.to_string_lossy();
    let path = icon_path(&dir, &name);
    if !path.is_file() {
        save_icon(&name, &path)?;
    }
    Some(path)
}

/// Ícone de 64 px que o Explorer mostraria, gravado em PNG. `item` é um nome do Shell.
fn save_icon(item: &str, path: &Path) -> Option<()> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(item), None).ok()?;
        let bmp = item.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let out = pixels(bmp).and_then(|(w, h, rgba)| image::RgbaImage::from_raw(w, h, rgba)?.save(path).ok());
        let _ = DeleteObject(bmp);
        out
    }
}

unsafe fn pixels(bmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut info = BITMAP::default();
    if GetObjectW(bmp, std::mem::size_of::<BITMAP>() as i32, Some((&mut info as *mut BITMAP).cast())) == 0 {
        return None;
    }
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let lines = GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    if lines == 0 {
        return None;
    }
    // BGRA com alfa pré-multiplicado para RGBA direto.
    let opaque_missing = buf.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    for p in buf.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        if opaque_missing {
            p[3] = 255;
        } else if p[3] > 0 && p[3] < 255 {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = (u32::from(*c) * 255 / a).min(255) as u8;
            }
        }
    }
    Some((w as u32, h as u32, buf))
}

/// Pixels RGBA do ícone de `item` (um nome do Shell) com até `side` px. Chame com o COM iniciado.
pub fn icon_pixels(item: &str, side: i32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(item), None).ok()?;
        let bmp = item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let out = pixels(bmp);
        let _ = DeleteObject(bmp);
        out
    }
}

fn suggestion_rank(a: &App) -> Option<usize> {
    let n = fold(&a.name);
    SUGGESTED.iter().position(|s| n.starts_with(&fold(s)))
}

/// O que aparece antes de digitar: os últimos abertos por aqui, depois os mais comuns que o PC
/// tem. Não completa com o resto da lista: app qualquer só atrapalha.
pub fn suggestions(apps: &[App], recent: &[String], max: usize) -> Vec<usize> {
    let mut out: Vec<usize> = recent.iter().filter_map(|id| apps.iter().position(|a| &a.id == id)).collect();
    let mut common: Vec<(usize, usize)> = apps.iter().enumerate().filter_map(|(i, a)| suggestion_rank(a).map(|r| (r, i))).collect();
    common.sort();
    for i in common.into_iter().map(|c| c.1) {
        if out.len() >= max {
            break;
        }
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out.truncate(max);
    out
}

fn list() -> windows::core::Result<Vec<App>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        loop {
            let mut one = [None];
            let mut n = 0u32;
            if items.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let text = |kind: SIGDN| {
                let p = item.GetDisplayName(kind).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as *const _));
                s.filter(|s| !s.is_empty())
            };
            if let (Some(name), Some(id)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING)) {
                out.push(App { name, id, icon: None });
            }
        }
        Ok(out)
    }
}

/// Minúsculas e sem acento, para "configuracoes" achar "Configurações".
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Índices dos apps que casam com a busca: nome que começa com ela, depois palavra que começa,
/// depois qualquer trecho (todas as palavras digitadas precisam aparecer).
pub fn search(apps: &[App], query: &str) -> Vec<usize> {
    let q = fold(query.trim());
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut hits: Vec<(u8, usize)> = apps
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let n = fold(&a.name);
            if !words.iter().all(|w| n.contains(w)) {
                return None;
            }
            let rank = if n.starts_with(&q) {
                0
            } else if words.iter().all(|w| n.split_whitespace().any(|p| p.starts_with(w))) {
                1
            } else {
                2
            };
            Some((rank, i))
        })
        .collect();
    hits.sort();
    hits.into_iter().map(|h| h.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(names: &[&str]) -> Vec<App> {
        names.iter().map(|n| App { name: (*n).into(), id: (*n).into(), icon: None }).collect()
    }

    #[test]
    fn prefix_wins_and_accents_are_ignored() {
        let a = apps(&["Editor de Código", "Configurações", "OBS Studio", "Visual Studio Code"]);
        assert_eq!(search(&a, "configuracoes"), [1]);
        assert_eq!(search(&a, "cod"), [0, 3]);
        assert_eq!(search(&a, "studio vis"), [3]);
        assert_eq!(search(&a, ""), [0, 1, 2, 3]);
        assert!(search(&a, "xyz").is_empty());
    }

    #[test]
    fn suggestions_put_recent_first() {
        let a = apps(&["Aaa", "Discord", "Steam", "Zeta"]);
        // "Aaa" não é recente nem comum: não entra só para completar.
        assert_eq!(suggestions(&a, &["Zeta".into()], 4), [3, 2, 1]);
    }

    #[test]
    fn windows_lists_installed_apps() {
        assert!(!read().recv().unwrap().is_empty());
    }
}
