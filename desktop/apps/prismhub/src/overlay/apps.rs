//! Os apps que a busca do Windows reconhece (a pasta virtual `shell:AppsFolder`: programas do
//! Menu Iniciar e pacotes da Store), para abrir um deles por cima do jogo.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use prism_library::util::lnk;
use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop,
    IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory, SHCreateItemFromParsingName, SHGetKnownFolderPath,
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
    /// Nome do programa de destino ("regedit", "cmd"): a busca do Windows também acha por ele.
    pub alias: String,
    /// Atalho que a pasta de apps não lista (Área de Trabalho, `.url` do Menu Iniciar).
    pub path: Option<PathBuf>,
}

/// Apps sugeridos antes de digitar, quando ainda não há histórico.
const SUGGESTED: [&str; 11] = [
    "steam", "discord", "google chrome", "opera", "firefox", "microsoft edge", "spotify", "obs studio", "whatsapp",
    "explorador de arquivos", "epic games",
];

impl App {
    pub fn launch(&self) -> Result<(), String> {
        crate::launch::shell_open(&self.shell_name())
    }

    fn shell_name(&self) -> String {
        match &self.path {
            Some(p) => p.to_string_lossy().into_owned(),
            None => format!("shell:AppsFolder\\{}", self.id),
        }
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
        let (mut apps, mut targets) = list().unwrap_or_default();
        add_shortcuts(&mut apps, &mut targets);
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
            if save_icon(&apps[*i].shell_name(), &path).is_some() {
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

/// Os apps da pasta de apps e os programas para onde os atalhos deles apontam.
fn list() -> windows::core::Result<(Vec<App>, HashSet<String>)> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        let mut targets = HashSet::new();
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
                let target = link_target(&item);
                // Programas clássicos trazem o caminho no próprio id quando não há atalho com destino.
                let dest = target.as_deref().unwrap_or(&id);
                if is_junk(&name, dest) {
                    continue;
                }
                let alias = alias_of(dest);
                targets.insert(fold(dest));
                out.push(App { name, id, icon: None, alias, path: None });
            }
        }
        Ok((out, targets))
    }
}

/// O destino que o Shell enxerga num atalho (ou num item da pasta de apps).
fn link_target(item: &IShellItem) -> Option<String> {
    unsafe {
        let p = item.cast::<IShellItem2>().ok()?.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}

fn ext_of(target: &str) -> String {
    let file = target.rsplit('\\').next().unwrap_or_default();
    file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// O que o Menu Iniciar guarda junto dos programas e não é um app: desinstaladores, manuais,
/// leia-me e links de site.
fn is_junk(name: &str, target: &str) -> bool {
    const DOCS: [&str; 11] = ["chm", "htm", "html", "pdf", "txt", "rtf", "md", "url", "doc", "docx", "ini"];
    let n = fold(name);
    let t = target.to_ascii_lowercase();
    ["uninstall", "desinstala", "readme", "read me", "leia-me"].iter().any(|k| n.starts_with(k))
        || t.starts_with("http://")
        || t.starts_with("https://")
        // Só em caminho: o id de um pacote também tem pontos.
        || (t.contains('\\') && DOCS.contains(&ext_of(&t).as_str()))
}

/// "…\\regedit.exe" → "regedit"; ids de pacote (sem `.exe`) não viram apelido.
fn alias_of(target: &str) -> String {
    let file = target.rsplit('\\').next().unwrap_or_default();
    match file.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("msc") || ext.eq_ignore_ascii_case("cpl") => fold(stem),
        _ => String::new(),
    }
}

/// O que a busca do Windows mostra como app e a pasta de apps não lista: os jogos e programas com
/// atalho solto na Área de Trabalho e os atalhos de internet de lojas (`steam://…`) e ClickOnce.
/// Os `.lnk` do Menu Iniciar ficam de fora: a pasta de apps já é a lista deles, e o que ela omite
/// é justamente ferramenta e executável avulso.
fn add_shortcuts(apps: &mut Vec<App>, targets: &mut HashSet<String>) {
    let mut known: HashSet<String> = apps.iter().map(|a| fold(&a.name)).collect();
    let roots = [(&FOLDERID_Programs, 4, false), (&FOLDERID_CommonPrograms, 4, false), (&FOLDERID_Desktop, 0, true), (&FOLDERID_PublicDesktop, 0, true)];
    for (root, depth, desktop) in roots {
        let Some(dir) = known_folder(root) else { continue };
        let mut files = Vec::new();
        shortcuts_in(&dir, depth, &mut files);
        // Nomes mais curtos primeiro: o original entra antes de "… - Copia".
        files.sort_by_key(|p| p.file_stem().map_or(0, |s| s.len()));
        for path in files {
            let Some((target, args)) = app_target(&path, desktop) else { continue };
            let Some(name) = display_name(&path) else { continue };
            let (n, dest) = (fold(&name), fold(&target));
            // O mesmo programa já listado: sem argumentos, ou com o nome dele e um enfeite
            // ("Discord - atalho"). Com outro nome e argumentos é outro app (PWA, perfil, jogo).
            let repeated = if dest.is_empty() {
                // Sem destino para comparar, só o que o próprio Windows marca como cópia.
                is_marked_copy(&n, &known)
            } else {
                targets.contains(&dest) && (args.is_empty() || is_copy(&n, &known))
            };
            if !is_junk(&name, &target) && !repeated && known.insert(n) {
                // Vazio = atalho que não deu para ler; não serve para comparar.
                if !dest.is_empty() && args.is_empty() {
                    targets.insert(dest);
                }
                let id = path.to_string_lossy().into_owned();
                apps.push(App { name, id, icon: None, alias: alias_of(&target), path: Some(path) });
            }
        }
    }
}

/// Para onde o atalho leva e com que argumentos, se ele é de um app; `None` para pasta,
/// documento e site.
fn app_target(path: &Path, desktop: bool) -> Option<(String, String)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if ext == "appref-ms" {
        return Some((path.to_string_lossy().into_owned(), String::new()));
    }
    if ext == "lnk" && !desktop {
        return None;
    }
    let Some(sc) = lnk::read(path) else {
        // Atalho na nuvem com o OneDrive parado não abre para leitura, mas na Área de Trabalho
        // é quase sempre de um jogo ou programa: fica na lista pelo nome.
        return (desktop && std::fs::read(path).is_err()).then(Default::default);
    };
    match sc.url {
        Some(url) => is_store_link(&url).then_some((url, String::new())),
        None => {
            // Alguns `.lnk` só guardam a lista de ids do Shell, sem o caminho em texto.
            let t = match sc.target {
                Some(t) => t.to_string_lossy().into_owned(),
                None => {
                    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) }.ok()?;
                    let t = link_target(&item)?;
                    // Jogo apagado deixa o atalho para trás; com a unidade fora, fica.
                    let p = Path::new(&t);
                    if !p.exists() && p.ancestors().last().is_some_and(Path::exists) {
                        return None;
                    }
                    t
                }
            };
            (ext_of(&t) == "exe").then_some((t, sc.args))
        }
    }
}

/// "opera gx - copia": o sufixo que o Explorer põe ao duplicar um atalho.
fn is_marked_copy(name: &str, known: &HashSet<String>) -> bool {
    [" - copia", " - copy", " - atalho", " - shortcut", " (2)"].iter().any(|m| name.strip_suffix(m).is_some_and(|base| known.contains(base)))
}

/// "discord - atalho" e "google chrome - copia" são cópias de um nome já listado.
fn is_copy(name: &str, known: &HashSet<String>) -> bool {
    known.iter().any(|k| name.strip_prefix(k.as_str()).is_some_and(|rest| rest.starts_with([' ', '-'])))
}

/// `steam://…`, `com.epicgames.launcher://…`: abre um programa, não uma página.
fn is_store_link(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| !["http", "https", "file", "ftp", "mailto"].iter().any(|k| scheme.eq_ignore_ascii_case(k)))
}

fn shortcuts_in(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 0 {
                shortcuts_in(&path, depth - 1, out);
            }
        } else if path.extension().is_some_and(|x| ["lnk", "url", "appref-ms"].iter().any(|k| x.eq_ignore_ascii_case(k))) {
            out.push(path);
        }
    }
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// O nome que o Explorer mostra (sem extensão e traduzido).
fn display_name(path: &Path) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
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

/// Índices dos apps que casam com a busca: nome que começa com ela (ou o programa exato), depois
/// palavra que começa, programa que começa e qualquer trecho do nome.
pub fn search(apps: &[App], query: &str) -> Vec<usize> {
    let q = fold(query.trim());
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut hits: Vec<(u8, usize)> = apps
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let n = fold(&a.name);
            let named = words.iter().all(|w| n.contains(w));
            let aliased = !q.is_empty() && a.alias.starts_with(&q);
            if !named && !aliased {
                return None;
            }
            let rank = if n.starts_with(&q) || (aliased && a.alias == q) {
                0
            } else if named && words.iter().all(|w| n.split_whitespace().any(|p| p.starts_with(w))) {
                1
            } else if aliased {
                2
            } else {
                3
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
        names.iter().map(|n| App { name: (*n).into(), id: (*n).into(), icon: None, alias: String::new(), path: None }).collect()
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
    fn finds_by_program_name() {
        let mut a = apps(&["Editor do Registro", "Registro de Voz", "Prompt de Comando"]);
        a[0].alias = alias_of("C:\\Windows\\regedit.exe");
        a[2].alias = alias_of("{1AC14E77}\\cmd.exe");
        assert_eq!(search(&a, "regedit"), [0]);
        assert_eq!(search(&a, "cmd"), [2]);
        assert_eq!(alias_of("Microsoft.WindowsCalculator_8wekyb!App"), "");
    }

    #[test]
    fn manuals_and_uninstallers_are_not_apps() {
        assert!(is_junk("Uninstall Foo", "C:\\Foo\\unins000.exe"));
        assert!(is_junk("Desinstalação HoYoPlay", "C:\\Foo\\uninstall.exe"));
        assert!(is_junk("Edit CPU-Z Config File", "C:\\Foo\\cpuz.ini"));
        assert!(is_junk("Foo Help", "C:\\Foo\\help.chm"));
        let known = HashSet::from(["discord".to_string()]);
        assert!(is_copy("discord - atalho", &known) && !is_copy("discordia", &known));
        assert!(is_marked_copy("discord - copia", &known) && !is_marked_copy("discord-conta2", &known));
        assert!(is_junk("Foo no site", "https://foo.com"));
        assert!(!is_junk("Foo", "C:\\Foo\\foo.exe"));
        // Id de pacote: os pontos não são extensão.
        assert!(!is_junk("Documentos", "Contoso.Doc_8wekyb!App.md"));
        assert!(is_store_link("steam://rungameid/10"));
        assert!(!is_store_link("https://foo.com"));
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
