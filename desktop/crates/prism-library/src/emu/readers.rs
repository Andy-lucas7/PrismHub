//! O que cada emulador já sabe: pastas de jogos configuradas e listas próprias de jogos
//! (playlists do RetroArch, games.yml do RPCS3, pastas do shadPS4 e do Vita3K).

use super::roms::RomEntry;
use super::{config_files, read_sfo, Profile};
use crate::model::Platform;
use crate::util::fsx;
use std::path::{Path, PathBuf};

/// `chave = valor` de INI/TOML/YAML simples, com a seção atual. Aspas e espaços removidos.
fn kv(src: &str) -> Vec<(String, String, String)> {
    let mut sec = String::new();
    let mut v = Vec::new();
    for line in src.lines() {
        let l = line.trim();
        if l.starts_with('[') && l.ends_with(']') {
            sec = l[1..l.len() - 1].to_string();
            continue;
        }
        if l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        let Some(i) = l.find(|c| c == '=' || c == ':').filter(|i| {
            // "C:\..." no valor de YAML não é separador; a chave não tem barra
            !l[..*i].contains('\\') || l.as_bytes()[*i] == b'='
        }) else {
            continue;
        };
        let k = l[..i].trim().to_string();
        let val = l[i + 1..].trim().trim_matches('"').trim_matches('\'').to_string();
        v.push((sec.clone(), k, val));
    }
    v
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// Pastas de ROM configuradas no emulador: (pasta, recursiva).
pub fn rom_dirs(p: &Profile, exe: &Path) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    for cfg in config_files(p, exe) {
        let src = read(&cfg);
        match p.reader.as_str() {
            "qt_gamedirs" => {
                let entries = kv(&src);
                for (_, k, v) in &entries {
                    let kl = k.to_ascii_lowercase().replace('/', "\\");
                    if kl.contains("gamedirs\\") && kl.ends_with("\\path") && !v.is_empty() {
                        if matches!(v.to_ascii_uppercase().as_str(), "SDMC" | "USERNAND" | "SYSNAND" | "INSTALLED" | "SYSTEM") {
                            continue;
                        }
                        let deep_key = k.trim_end_matches("path").to_string() + "deep_scan";
                        let deep = entries.iter().any(|(_, k2, v2)| *k2 == deep_key && v2 == "true");
                        out.push((PathBuf::from(v.replace('/', "\\")), deep));
                    }
                }
            }
            "ryujinx" => {
                if let Some(j) = fsx::read_json(&cfg) {
                    for d in j.get("game_dirs").and_then(|g| g.as_array()).into_iter().flatten() {
                        if let Some(s) = d.as_str() {
                            out.push((PathBuf::from(s), true));
                        }
                    }
                }
            }
            "ini_gamelist" => {
                for (sec, k, v) in kv(&src) {
                    if sec.eq_ignore_ascii_case("GameList") && !v.is_empty() {
                        match k.as_str() {
                            "RecursivePaths" => out.push((PathBuf::from(v), true)),
                            "Paths" => out.push((PathBuf::from(v), false)),
                            _ => {}
                        }
                    }
                }
            }
            "dolphin" => {
                let e = kv(&src);
                let rec = e.iter().any(|(_, k, v)| k == "RecursiveISOPaths" && v.eq_ignore_ascii_case("true"));
                for (_, k, v) in e {
                    if k.starts_with("ISOPath") && k != "ISOPaths" && !v.is_empty() {
                        out.push((PathBuf::from(v), rec));
                    }
                }
            }
            "cemu" => {
                for el in crate::util::xml::parse(&src) {
                    if el.name == "Entry" && el.path.contains("GamePaths") && !el.text.is_empty() {
                        out.push((PathBuf::from(&el.text), true));
                    }
                }
            }
            "ppsspp" => {
                for (sec, k, v) in kv(&src) {
                    if sec == "General" && k == "CurrentDirectory" && !v.is_empty() {
                        out.push((PathBuf::from(v), false));
                    }
                }
            }
            "last_dir" => {
                for (_, k, v) in kv(&src) {
                    let kl = k.to_ascii_lowercase();
                    if (kl.contains("lastromfolder") || kl == "lastdirectory" || kl.contains("last_dir")) && !v.is_empty() {
                        out.push((PathBuf::from(v), false));
                    }
                }
            }
            "flycast" => {
                for (_, k, v) in kv(&src) {
                    if k == "Dreamcast.ContentPath" {
                        for d in v.split(';').filter(|d| !d.is_empty()) {
                            out.push((PathBuf::from(d), true));
                        }
                    }
                }
            }
            "retroarch" => {
                for (_, k, v) in kv(&src) {
                    if k == "rgui_browser_directory" && v != "default" && !v.is_empty() {
                        out.push((ra_path(exe, &v), false));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// `:\x` no retroarch.cfg é relativo à pasta do exe.
fn ra_path(exe: &Path, v: &str) -> PathBuf {
    match v.strip_prefix(":\\").or_else(|| v.strip_prefix(":/")) {
        Some(rel) => exe.parent().unwrap_or(Path::new("")).join(rel),
        None => PathBuf::from(v),
    }
}

fn ra_playlists(exe: &Path) -> PathBuf {
    let cfg = exe.parent().map(|d| d.join("retroarch.cfg")).unwrap_or_default();
    kv(&read(&cfg))
        .into_iter()
        .find(|(_, k, v)| k == "playlist_directory" && v != "default")
        .map(|(_, _, v)| ra_path(exe, &v))
        .unwrap_or_else(|| exe.parent().unwrap_or(Path::new("")).join("playlists"))
}

/// Arquivos de lista que, se mudarem, pedem rescan.
pub fn list_files(p: &Profile, exe: &Path) -> Vec<PathBuf> {
    match p.reader.as_str() {
        "retroarch" => fsx::list(&ra_playlists(exe)).into_iter().filter(|f| fsx::ext_lower(f) == "lpl").collect(),
        "rpcs3" => config_files(p, exe),
        "shadps4" | "vita3k" => game_dirs_special(p, exe),
        _ => Vec::new(),
    }
}

fn game_dirs_special(p: &Profile, exe: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match p.reader.as_str() {
        "shadps4" => {
            for c in config_files(p, exe) {
                let src = read(&c);
                for (_, k, v) in kv(&src) {
                    if k == "installDirs" || k == "installDir" {
                        // TOML: installDirs = ["a", "b"]
                        for part in v.trim_matches(|c| c == '[' || c == ']').split(',') {
                            let s = part.trim().trim_matches('"').replace("\\\\", "\\");
                            if !s.is_empty() {
                                dirs.push(PathBuf::from(s));
                            }
                        }
                    }
                }
            }
        }
        "vita3k" => {
            let mut pref = None;
            for c in config_files(p, exe) {
                pref = kv(&read(&c)).into_iter().find(|(_, k, _)| k == "pref-path").map(|(_, _, v)| PathBuf::from(v)).filter(|p| !p.as_os_str().is_empty());
            }
            let pref = pref.unwrap_or_else(|| exe.parent().unwrap_or(Path::new("")).to_path_buf());
            dirs.push(pref.join("ux0/app"));
        }
        _ => {}
    }
    dirs.retain(|d| d.is_dir());
    dirs
}

/// Plataforma a partir do nome da playlist do RetroArch ("Sony - PlayStation.lpl").
fn ra_platform(db: &str) -> Option<Platform> {
    let d = db.trim_end_matches(".lpl").to_ascii_lowercase();
    let map: &[(&str, Platform)] = &[
        ("playstation portable", Platform::Psp),
        ("playstation 2", Platform::Ps2),
        ("playstation", Platform::Ps1),
        ("super nintendo", Platform::Snes),
        ("nintendo entertainment system", Platform::Nes),
        ("family computer", Platform::Nes),
        ("nintendo 64", Platform::N64),
        ("game boy advance", Platform::Gba),
        ("game boy color", Platform::Gbc),
        ("game boy", Platform::Gb),
        ("nintendo ds", Platform::Nds),
        ("nintendo 3ds", Platform::N3ds),
        ("gamecube", Platform::GameCube),
        ("wii", Platform::Wii),
        ("mega drive", Platform::Genesis),
        ("genesis", Platform::Genesis),
        ("master system", Platform::MasterSystem),
        ("saturn", Platform::Saturn),
        ("dreamcast", Platform::Dreamcast),
        ("mame", Platform::Arcade),
        ("fbneo", Platform::Arcade),
        ("arcade", Platform::Arcade),
    ];
    map.iter().find(|(k, _)| d.contains(k)).map(|(_, p)| p.clone()).or_else(|| (!d.is_empty()).then(|| Platform::Other(db.trim_end_matches(".lpl").to_string())))
}

/// Jogos que o emulador lista por conta própria (não dependem de pasta de ROM).
pub fn listed_games(p: &Profile, exe: &Path) -> Vec<RomEntry> {
    let mut out = Vec::new();
    match p.reader.as_str() {
        "retroarch" => {
            for f in list_files(p, exe) {
                let Some(j) = fsx::read_json(&f) else { continue };
                let default_core = j.get("default_core_path").and_then(|c| c.as_str()).filter(|c| !c.is_empty() && *c != "DETECT").map(|c| ra_path(exe, c));
                let plat = ra_platform(&fsx::name_lower(&f).replace(".lpl", "")).or_else(|| ra_platform(&fsx::stem(&f)));
                for it in j.get("items").and_then(|i| i.as_array()).into_iter().flatten() {
                    let s = |k: &str| it.get(k).and_then(|v| v.as_str()).unwrap_or("");
                    let path = s("path");
                    if path.is_empty() {
                        continue;
                    }
                    // "jogo.zip#rom.sfc": o RetroArch abre o zip
                    let rom = PathBuf::from(path.split('#').next().unwrap_or(path));
                    if !rom.exists() {
                        continue;
                    }
                    let core = Some(s("core_path")).filter(|c| !c.is_empty() && *c != "DETECT").map(|c| ra_path(exe, c)).or(default_core.clone());
                    let label = s("label");
                    let title = if label.is_empty() { crate::text::clean_title(&fsx::stem(&rom)) } else { crate::text::clean_title(label) };
                    let mut e = RomEntry::new(title, rom, plat.clone().unwrap_or(Platform::Other("RetroArch".into())));
                    e.core = core;
                    e.extra.push(("playlist".into(), fsx::stem(&f)));
                    e.listed = true;
                    out.push(e);
                }
            }
        }
        "rpcs3" => {
            let exe_dir = exe.parent().unwrap_or(Path::new("")).to_path_buf();
            let mut seen = Vec::new();
            for c in config_files(p, exe) {
                for (_, serial, path) in kv(&read(&c)) {
                    if path.is_empty() || serial.contains(' ') {
                        continue;
                    }
                    let base = PathBuf::from(path.trim_end_matches('/').replace('/', "\\"));
                    let base = if base.is_relative() { exe_dir.join(base) } else { base };
                    let (sfo, eboot) = if base.join("PS3_GAME").is_dir() {
                        (base.join("PS3_GAME/PARAM.SFO"), base.join("PS3_GAME/USRDIR/EBOOT.BIN"))
                    } else {
                        (base.join("PARAM.SFO"), base.join("USRDIR/EBOOT.BIN"))
                    };
                    if !eboot.is_file() {
                        continue;
                    }
                    let title = read_sfo(&sfo).map(|(t, _)| t).unwrap_or_else(|| crate::text::clean_title(&fsx::dir_name(&base)));
                    let mut e = RomEntry::new(title, eboot, Platform::Ps3);
                    e.key = Some(serial.clone());
                    e.extra.push(("serial".into(), serial.clone()));
                    e.listed = true;
                    seen.push(serial);
                    out.push(e);
                }
            }
            // jogos de PSN instalados no HDD virtual (categoria HG), sem repetir discos/updates
            for d in fsx::list(&exe_dir.join("dev_hdd0/game")) {
                let id = fsx::dir_name(&d);
                if seen.contains(&id) || !d.join("USRDIR/EBOOT.BIN").is_file() {
                    continue;
                }
                let Ok(raw) = std::fs::read(d.join("PARAM.SFO")) else { continue };
                if !raw.windows(4).any(|w| w == b"HG\0\0") {
                    continue;
                }
                if let Some((t, _)) = read_sfo(&d.join("PARAM.SFO")) {
                    let mut e = RomEntry::new(t, d.join("USRDIR/EBOOT.BIN"), Platform::Ps3);
                    e.key = Some(id.clone());
                    e.extra.push(("serial".into(), id));
                    e.listed = true;
                    out.push(e);
                }
            }
        }
        "shadps4" => {
            for dir in game_dirs_special(p, exe) {
                for g in fsx::list(&dir) {
                    let eboot = g.join("eboot.bin");
                    if !eboot.is_file() {
                        continue;
                    }
                    let (title, id) = read_sfo(&g.join("sce_sys/param.sfo")).unwrap_or_else(|| (crate::text::clean_title(&fsx::dir_name(&g)), None));
                    let mut e = RomEntry::new(title, eboot, Platform::Ps4);
                    if let Some(id) = id {
                        e.key = Some(id.clone());
                        e.extra.push(("title_id".into(), id));
                    }
                    e.listed = true;
                    out.push(e);
                }
            }
        }
        "vita3k" => {
            for dir in game_dirs_special(p, exe) {
                for g in fsx::list(&dir) {
                    let id = fsx::dir_name(&g);
                    let Some((title, _)) = read_sfo(&g.join("sce_sys/param.sfo")) else { continue };
                    // Vita3K abre pelo id do título, não por arquivo
                    let mut e = RomEntry::new(title, PathBuf::from(&id), Platform::Vita);
                    e.key = Some(id.clone());
                    e.extra.push(("title_id".into(), id));
                    e.listed = true;
                    out.push(e);
                }
            }
        }
        "ppsspp" => {
            for c in config_files(p, exe) {
                for (sec, k, v) in kv(&read(&c)) {
                    if sec == "Recent" && k.starts_with("FileName") && !v.is_empty() {
                        let f = PathBuf::from(&v);
                        if f.is_file() {
                            let mut e = RomEntry::new(crate::text::clean_title(&fsx::stem(&f)), f, Platform::Psp);
                            e.listed = true;
                            out.push(e);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}
