//! Steam: `libraryfolders.vdf` + `appmanifest_*.acf` em todas as bibliotecas, arte do
//! `librarycache` (ou da grade personalizada do usuário) e atalhos "não Steam" do `shortcuts.vdf`.

use super::Source;
use crate::config::Config;
use crate::model::{Art, Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use crate::util::reg::{self, Hive};
use crate::util::vdf;
use std::path::{Path, PathBuf};

pub fn root() -> Option<PathBuf> {
    let p = reg::open(Hive::Cu, r"Software\Valve\Steam")
        .and_then(|k| k.str("SteamPath"))
        .or_else(|| reg::open(Hive::Lm, r"SOFTWARE\Valve\Steam").and_then(|k| k.str("InstallPath")))
        .map(PathBuf::from)
        .or_else(|| {
            #[cfg(not(windows))]
            {
                fsx::env_dir("HOME").map(|h| h.join(".local/share/Steam"))
            }
            #[cfg(windows)]
            {
                None
            }
        })?;
    p.join("steamapps").is_dir().then_some(p)
}

fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![root.to_path_buf()];
    if let Ok(s) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
        let v = vdf::parse_text(&s);
        if let Some(lf) = v.get("libraryfolders") {
            for (_, e) in lf.entries() {
                let p = match e {
                    vdf::Vdf::Str(s) => Some(s.as_str()),
                    m => m.str("path"),
                };
                if let Some(p) = p {
                    let p = PathBuf::from(p);
                    if !libs.iter().any(|l| fsx::norm_path(l) == fsx::norm_path(&p)) {
                        libs.push(p);
                    }
                }
            }
        }
    }
    libs.retain(|l| l.join("steamapps").is_dir());
    libs
}

/// Apps da Steam que não são jogos: runtimes, Proton, redistribuíveis, SDKs, servidores.
const TOOL_IDS: &[u32] = &[
    228980, 250820, 1070560, 1391110, 1628350, 1493710, 1826330, 2180100, 2348590, 2805730, 3658110, 1887720, 1420170, 961940,
    1113280, 1245040, 431960,
];

fn is_tool(appid: u32, name: &str) -> bool {
    if TOOL_IDS.contains(&appid) {
        return true;
    }
    let n = name.to_ascii_lowercase();
    const BAD: &[&str] = &[
        "redistributable", "steamworks common", "proton ", "proton-", "steam linux runtime", "steamvr", "dedicated server",
        "soundtrack", " ost", "sdk", "benchmark", "steam audio", "source filmmaker", "artbook", "wallpaper engine",
    ];
    n.starts_with("proton") || BAD.iter().any(|b| n.contains(b))
}

/// Tipo de cada app instalado ("game", "application", "tool", "demo", "music", ...) lido do
/// `appcache/appinfo.vdf`. Pula direto pelos tamanhos das entradas e só decodifica as pedidas.
pub fn app_types(root: &Path, wanted: &[u32]) -> std::collections::HashMap<u32, String> {
    let mut out = std::collections::HashMap::new();
    let Ok(b) = std::fs::read(root.join("appcache/appinfo.vdf")) else { return out };
    let rd32 = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?)) };
    let Some(magic) = rd32(0) else { return out };
    let (mut p, table) = match magic {
        0x0756_4429 => {
            // v29: tabela de strings no fim, offset em i64 depois do universo
            let off = b.get(8..16).and_then(|s| s.try_into().ok()).map(u64::from_le_bytes).unwrap_or(0) as usize;
            let mut t = Vec::new();
            if let Some(n) = rd32(off) {
                let mut q = off + 4;
                for _ in 0..n {
                    t.push(vdf::cstr(&b, &mut q));
                }
            }
            (16usize, Some(t))
        }
        0x0756_4428 | 0x0756_4427 => (8usize, None),
        _ => return out,
    };
    let fixed = if magic == 0x0756_4427 { 44 } else { 64 };
    while let (Some(appid), Some(size)) = (rd32(p), rd32(p + 4)) {
        if appid == 0 {
            break;
        }
        let start = p + 8;
        let end = start + size as usize;
        if end > b.len() {
            break;
        }
        if wanted.contains(&appid) {
            let kv = &b[start + fixed..end];
            let v = match &table {
                Some(t) => vdf::parse_binary_table(kv, t),
                None => vdf::parse_binary(kv),
            };
            let ty = v.get("appinfo").and_then(|a| a.get("common")).and_then(|c| c.str("type")).map(|s| s.to_ascii_lowercase());
            if let Some(ty) = ty {
                out.insert(appid, ty);
            }
        }
        p = end;
    }
    out
}

fn art(root: &Path, appid: &str) -> Art {
    let mut a = Art::default();
    // grade personalizada (userdata/*/config/grid) ganha da oficial
    for u in fsx::list(&root.join("userdata")) {
        let g = u.join("config/grid");
        if !g.is_dir() {
            continue;
        }
        let pick = |suffix: &str| fsx::first_existing(["png", "jpg", "webp"].iter().map(|e| g.join(format!("{appid}{suffix}.{e}"))));
        a.cover = a.cover.or_else(|| pick("p"));
        a.wide = a.wide.or_else(|| pick(""));
        a.hero = a.hero.or_else(|| pick("_hero"));
        a.logo = a.logo.or_else(|| pick("_logo"));
        a.icon = a.icon.or_else(|| pick("_icon"));
    }
    let lc = root.join("appcache/librarycache");
    let dir = lc.join(appid);
    let find = |name: &str| -> Option<PathBuf> {
        // layout novo: <appid>/<nome> ou <appid>/<hash>/<nome>; antigo: <appid>_<nome>
        let direct = dir.join(name);
        if direct.is_file() {
            return Some(direct);
        }
        for sub in fsx::list(&dir) {
            if sub.is_dir() && sub.join(name).is_file() {
                return Some(sub.join(name));
            }
        }
        let flat = lc.join(format!("{appid}_{name}"));
        flat.is_file().then_some(flat)
    };
    a.cover = a.cover.or_else(|| find("library_600x900.jpg")).or_else(|| find("library_capsule.jpg"));
    a.hero = a.hero.or_else(|| find("library_hero.jpg"));
    a.logo = a.logo.or_else(|| find("logo.png"));
    a.wide = a.wide.or_else(|| find("header.jpg"));
    a.icon = a.icon.or_else(|| find("icon.jpg"));
    a
}

pub struct Steam;

impl Source for Steam {
    fn key(&self) -> String {
        "steam".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Steam
    }
    fn present(&self, _: &Config) -> bool {
        root().is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        if let Some(r) = root() {
            fp.stat(&r.join("steamapps/libraryfolders.vdf"));
            for l in libraries(&r) {
                fp.dir_shallow(&l.join("steamapps"));
            }
            // arte nova baixada pela Steam também conta
            fp.stat(&r.join("appcache/librarycache"));
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let Some(r) = root() else { return Vec::new() };
        let mut out = Vec::new();
        let mut kinds: Vec<(u32, Game)> = Vec::new();
        for lib in libraries(&r) {
            let apps = lib.join("steamapps");
            for f in fsx::list(&apps) {
                let n = fsx::name_lower(&f);
                if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                    continue;
                }
                let Ok(s) = std::fs::read_to_string(&f) else { continue };
                let v = vdf::parse_text(&s);
                let Some(st) = v.get("AppState") else { continue };
                let (Some(appid), Some(name)) = (st.int("appid"), st.str("name")) else { continue };
                let flags = st.int("StateFlags").unwrap_or(0);
                if flags & 4 == 0 || is_tool(appid, name) {
                    continue;
                }
                let dir = st.str("installdir").map(|d| apps.join("common").join(d));
                if dir.as_ref().map_or(false, |d| cfg.is_excluded(d)) {
                    continue;
                }
                let id = appid.to_string();
                let mut g = Game::new(format!("steam:{id}"), name, SourceKind::Steam, Platform::Pc, Launch::Uri(format!("steam://rungameid/{id}")));
                g.install_dir = dir;
                g.size = st.str("SizeOnDisk").and_then(|s| s.parse().ok());
                g.art = art(&r, &id);
                g.extra.push(("appid".into(), id));
                kinds.push((appid, g));
            }
        }
        // Steam marca o tipo de cada app: aplicativos (DSX, Wallpaper Engine) e ferramentas ficam de fora
        let ids: Vec<u32> = kinds.iter().map(|(a, _)| *a).collect();
        let types = app_types(&r, &ids);
        for (appid, mut g) in kinds {
            match types.get(&appid).map(String::as_str) {
                Some("application") | Some("tool") | Some("config") | Some("music") | Some("video") | Some("dlc") => continue,
                Some(t) => g.extra.push(("steam_type".into(), t.to_string())),
                None => {}
            }
            out.push(g);
        }
        out
    }
}

/// Jogos "não Steam" que o usuário colocou na Steam (emuladores, repacks, outras lojas).
pub struct SteamShortcuts;

impl Source for SteamShortcuts {
    fn key(&self) -> String {
        "steam-shortcut".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::SteamShortcut
    }
    fn present(&self, _: &Config) -> bool {
        root().is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        if let Some(r) = root() {
            for u in fsx::list(&r.join("userdata")) {
                fp.stat(&u.join("config/shortcuts.vdf"));
            }
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let Some(r) = root() else { return Vec::new() };
        let mut out = Vec::new();
        for u in fsx::list(&r.join("userdata")) {
            let Ok(b) = std::fs::read(u.join("config/shortcuts.vdf")) else { continue };
            let v = vdf::parse_binary(&b);
            let Some(list) = v.get("shortcuts") else { continue };
            for (_, s) in list.entries() {
                let Some(name) = s.str("AppName").or_else(|| s.str("appname")) else { continue };
                let Some(exe) = s.str("Exe") else { continue };
                let exe = PathBuf::from(exe.trim_matches('"'));
                // atalho velho para um jogo apagado não entra
                if !exe.is_file() || cfg.is_excluded(&exe) || is_launcher_shortcut(&exe) {
                    continue;
                }
                let appid = s.int("appid").unwrap_or(0);
                let cwd = s.str("StartDir").map(|d| PathBuf::from(d.trim_matches('"'))).filter(|d| !d.as_os_str().is_empty());
                let args = split_args(s.str("LaunchOptions").unwrap_or(""));
                // atalho com o nome do exe ("re7", "mysummercar"): o nome da pasta do jogo é melhor
                let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
                let title = if squash(name) == squash(&fsx::stem(&exe)) {
                    let root = super::loose::game_root_for(&exe, &super::loose::default_roots());
                    let t = crate::text::clean_title(&fsx::dir_name(&root));
                    if t.is_empty() { name.to_string() } else { t }
                } else {
                    name.to_string()
                };
                let mut g = Game::new(
                    format!("steam-shortcut:{appid}"),
                    title,
                    SourceKind::SteamShortcut,
                    Platform::Pc,
                    Launch::Exe { path: exe.clone(), args, cwd: cwd.clone() },
                );
                g.install_dir = cwd.or_else(|| exe.parent().map(Path::to_path_buf));
                let grid = u.join("config/grid");
                let pick = |sfx: &str| fsx::first_existing(["png", "jpg", "webp"].iter().map(|e| grid.join(format!("{appid}{sfx}.{e}"))));
                g.art = Art { cover: pick("p"), wide: pick(""), hero: pick("_hero"), logo: pick("_logo"), icon: s.str("icon").map(PathBuf::from).or(Some(exe)) };
                g.signals.push("atalho na Steam".into());
                out.push(g);
            }
        }
        out
    }
}

/// Atalhos que só abrem outra loja (o jogo de verdade já vem dessa loja).
fn is_launcher_shortcut(exe: &Path) -> bool {
    matches!(
        fsx::name_lower(exe).as_str(),
        "epicgameslauncher.exe" | "galaxyclient.exe" | "eadesktop.exe" | "upc.exe" | "battle.net.exe" | "steam.exe"
    )
}

/// Divide argumentos respeitando aspas.
pub fn split_args(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in s.chars() {
        match c {
            '"' => q = !q,
            ' ' | '\t' if !q => {
                if !cur.is_empty() {
                    v.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    v
}
