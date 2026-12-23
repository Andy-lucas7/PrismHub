//! Varredura de ROMs: extensões do perfil, agrupamento de discos (.m3u/.cue/.gdi, "Disc N"),
//! Switch por id de título (base, sem update/DLC) e jogos em pasta (Wii U).

use super::Profile;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::text;
use crate::util::fsx;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RomEntry {
    pub title: String,
    /// Arquivo passado ao emulador (ROM, EBOOT, .rpx) ou id do título (Vita3K).
    pub path: PathBuf,
    pub platform: Platform,
    /// Id estável dentro do emulador (serial, title id); sem ele, o caminho normalizado.
    pub key: Option<String>,
    pub core: Option<PathBuf>,
    pub extra: Vec<(String, String)>,
    pub size: Option<u64>,
    /// Veio de uma lista do próprio emulador (e não de varredura de pasta).
    pub listed: bool,
}

impl RomEntry {
    pub fn new(title: String, path: PathBuf, platform: Platform) -> Self {
        RomEntry { title, path, platform, key: None, core: None, extra: Vec::new(), size: None, listed: false }
    }

    pub fn id_part(&self) -> String {
        self.key.clone().unwrap_or_else(|| fsx::norm_path(&self.path))
    }

    pub fn into_game(self, p: &Profile, exe: &Path) -> Game {
        let rom = self.path.to_string_lossy().into_owned();
        let core = self.core.as_ref().map(|c| c.to_string_lossy().into_owned());
        let mut args = Vec::new();
        let mut skip_next = false;
        for (i, a) in p.args.iter().enumerate() {
            if skip_next {
                skip_next = false;
                continue;
            }
            // sem core conhecido, o RetroArch escolhe sozinho: tira "-L {core}"
            if a == "-L" && p.args.get(i + 1).map(|n| n == "{core}").unwrap_or(false) && core.is_none() {
                skip_next = true;
                continue;
            }
            args.push(a.replace("{rom}", &rom).replace("{core}", core.as_deref().unwrap_or("")));
        }
        let mut g = Game::new(
            format!("emu:{}:{}", p.id, self.id_part()),
            self.title,
            SourceKind::Emulator,
            self.platform,
            Launch::Emulator { emulator: p.id.clone(), exe: exe.to_path_buf(), args, rom: self.path.clone() },
        );
        g.install_dir = self.path.parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty());
        g.size = self.size;
        g.signals.push(if self.listed { format!("listado no {}", p.name) } else { format!("ROM para {}", p.name) });
        g.extra = self.extra;
        g.extra.push(("emulator".into(), p.id.clone()));
        g
    }
}

/// Plataforma pela extensão (quando não é ambígua).
fn platform_by_ext(ext: &str) -> Option<Platform> {
    Some(match ext {
        "nsp" | "xci" | "nca" | "nro" | "nso" | "nup" => Platform::Switch,
        "nes" | "fds" | "unf" => Platform::Nes,
        "sfc" | "smc" => Platform::Snes,
        "z64" | "n64" | "v64" => Platform::N64,
        "gba" => Platform::Gba,
        "gbc" => Platform::Gbc,
        "gb" | "sgb" => Platform::Gb,
        "nds" | "dsi" | "srl" => Platform::Nds,
        "3ds" | "cci" | "cxi" | "cia" | "3dsx" | "zcci" | "zcxi" | "z3dsx" => Platform::N3ds,
        "md" | "gen" | "smd" => Platform::Genesis,
        "sms" => Platform::MasterSystem,
        "gcm" | "gcz" | "tgc" => Platform::GameCube,
        "wbfs" | "wad" => Platform::Wii,
        "wud" | "wux" | "wua" | "rpx" | "wuhb" => Platform::WiiU,
        "cso" | "zso" => Platform::Ps2,
        "pbp" => Platform::Psp,
        "gdi" | "cdi" => Platform::Dreamcast,
        "xex" => Platform::Xbox360,
        _ => return None,
    })
}

/// Plataforma pelo nome de uma pasta acima ("ROMs/PS2/..." -> PS2).
fn platform_by_folders(f: &Path, root: &Path) -> Option<Platform> {
    let mut d = f.parent();
    while let Some(p) = d {
        if let Some(pl) = Platform::parse(&fsx::dir_name(p)) {
            return Some(pl);
        }
        if fsx::norm_path(p) == fsx::norm_path(root) {
            break;
        }
        d = p.parent();
    }
    None
}

/// Id de título do Switch no nome ("[01009AA000FAA000]").
fn switch_tid(name: &str) -> Option<u64> {
    let mut rest = name;
    while let Some(i) = rest.find('[') {
        let after = &rest[i + 1..];
        let end = after.find(']')?;
        let inner = &after[..end];
        if let Some(t) = title_id(inner) {
            return Some(t);
        }
        rest = &after[end..];
    }
    None
}

/// 16 dígitos hexadecimais começando em 01 (Switch) ou 04 (Switch 2).
fn title_id(s: &str) -> Option<u64> {
    let ok = s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit()) && (s.starts_with("01") || s.starts_with("04"));
    ok.then(|| u64::from_str_radix(s, 16).ok()).flatten()
}

/// Nome que começa direto no id ("0400486024dec000_v131072.nup").
fn leading_tid(name: &str) -> Option<u64> {
    title_id(name.get(..16)?)
}

pub fn is_switch2(tid: u64) -> bool {
    tid >> 56 == 0x04
}

/// Nome do jogo pela pasta, quando o arquivo só tem o id.
fn folder_title(f: &Path) -> Option<String> {
    f.ancestors().skip(1).take(3).map(fsx::dir_name).find(|n| {
        let k = n.to_ascii_lowercase();
        !matches!(k.as_str(), "" | "games" | "jogos" | "roms" | "switch" | "switch2" | "nsp" | "nup" | "xci" | "base") && leading_tid(n).is_none()
    })
    .map(|n| text::clean_title(&n))
}

fn disc_number(name: &str) -> Option<u32> {
    let l = name.to_ascii_lowercase();
    for tag in ["(disc ", "(disk ", "(cd", "[disc ", " disc "] {
        if let Some(i) = l.find(tag) {
            let n: String = l[i + tag.len()..].chars().skip_while(|c| *c == ' ').take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = n.parse() {
                return Some(v);
            }
        }
    }
    None
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>, budget: &mut usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => {
                if depth > 0 {
                    walk(&p, depth - 1, out, budget);
                }
            }
            Ok(_) => out.push(p),
            _ => {}
        }
    }
}

/// Nome e plataforma de um arquivo de Switch: os de Switch 2 (.nup ou id 04) ficam na aba deles,
/// e um nome que é só o id vira o da pasta.
pub fn switch_rom(f: &Path) -> (String, Platform) {
    let name = fsx::stem(f);
    let tid = switch_tid(&name).or_else(|| leading_tid(&name)).or_else(|| switch_tid(&fsx::dir_name(f.parent().unwrap_or(Path::new("")))));
    let two = fsx::ext_lower(f) == "nup" || tid.map_or(false, is_switch2);
    let title = leading_tid(&name).and_then(|_| folder_title(f)).unwrap_or_else(|| text::clean_title(&name));
    (title, if two { Platform::Switch2 } else { Platform::Switch })
}

pub fn scan(p: &Profile, dirs: &[(PathBuf, bool)], cfg: &Config) -> Vec<RomEntry> {
    let exts: HashSet<String> = p.ext.iter().map(|e| e.to_ascii_lowercase()).collect();
    let plats = p.platforms();
    let mut out = Vec::new();
    for (dir, recursive) in dirs {
        let mut files = Vec::new();
        let mut budget = 50_000;
        // mesmo sem "recursivo", olha um nível (jogos costumam vir numa pasta própria)
        walk(dir, if *recursive { 5 } else { 1 }, &mut files, &mut budget);
        files.retain(|f| !cfg.is_excluded(f));
        // arquivos citados por .m3u/.cue/.gdi não viram jogo próprio
        let mut hidden: HashSet<String> = HashSet::new();
        for f in &files {
            if matches!(fsx::ext_lower(f).as_str(), "m3u" | "cue" | "gdi") {
                for line in std::fs::read_to_string(f).unwrap_or_default().lines() {
                    let l = line.trim();
                    let name = if let Some(r) = l.strip_prefix("FILE ") {
                        r.trim_start_matches('"').split('"').next().unwrap_or("").to_string()
                    } else if fsx::ext_lower(f) == "gdi" {
                        l.split_whitespace().nth(4).unwrap_or("").trim_matches('"').to_string()
                    } else if !l.starts_with('#') {
                        l.to_string()
                    } else {
                        String::new()
                    };
                    if !name.is_empty() {
                        hidden.insert(fsx::norm_path(&f.parent().unwrap_or(Path::new("")).join(name)));
                    }
                }
            }
        }
        let mut switch_seen: HashMap<u64, usize> = HashMap::new();
        for f in files {
            let ext = fsx::ext_lower(&f);
            if !exts.contains(&ext) || hidden.contains(&fsx::norm_path(&f)) {
                continue;
            }
            let name = fsx::stem(&f);
            // Wii U em pasta: code/*.rpx, título no meta/meta.xml
            if ext == "rpx" {
                let Some(root) = f.parent().filter(|c| fsx::name_lower(c) == "code").and_then(|c| c.parent()) else { continue };
                let title = std::fs::read_to_string(root.join("meta/meta.xml"))
                    .ok()
                    .and_then(|x| crate::util::xml::parse(&x).into_iter().find(|e| e.name == "longname_en").map(|e| e.text.replace('\n', " ")))
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| text::clean_title(&fsx::dir_name(root)));
                out.push(RomEntry::new(title, f, Platform::WiiU));
                continue;
            }
            // disco 2+ sem m3u: fica só o disco 1
            if disc_number(&name).map_or(false, |n| n > 1) {
                continue;
            }
            let platform = platform_by_ext(&ext)
                .filter(|pl| plats.is_empty() || plats.contains(pl))
                .or_else(|| platform_by_folders(&f, dir).filter(|pl| plats.is_empty() || plats.contains(pl)))
                .or_else(|| plats.first().cloned());
            let Some(mut platform) = platform else { continue };
            let tid = switch_tid(&name).or_else(|| leading_tid(&name)).or_else(|| switch_tid(&fsx::dir_name(f.parent().unwrap_or(Path::new("")))));
            if p.switch2_only && ext != "nup" && !tid.map_or(false, is_switch2) {
                continue;
            }
            if platform == Platform::Switch && (ext == "nup" || tid.map_or(false, is_switch2)) {
                platform = Platform::Switch2;
            }
            let title = leading_tid(&name).and_then(|_| folder_title(&f)).unwrap_or_else(|| text::clean_title(&name));
            let mut e = RomEntry::new(title, f.clone(), platform.clone());
            e.size = std::fs::metadata(&f).ok().map(|m| m.len());
            if matches!(platform, Platform::Switch | Platform::Switch2) {
                if let Some(tid) = tid {
                    let base = tid & !0xFFF;
                    // update (0x800) e DLC (outros) ficam com o jogo base
                    if tid & 0xFFF != 0 {
                        continue;
                    }
                    let k = format!("{base:016X}");
                    if let Some(&i) = switch_seen.get(&base) {
                        // duas cópias do mesmo jogo: fica a maior (normalmente a mais completa)
                        let prev: &mut RomEntry = &mut out[i];
                        if prev.size < e.size {
                            prev.path = e.path.clone();
                            prev.size = e.size;
                        }
                        continue;
                    }
                    e.key = Some(k.clone());
                    e.extra.push(("title_id".into(), k));
                    switch_seen.insert(base, out.len());
                }
            }
            out.push(e);
        }
    }
    out
}

/// Junta entradas repetidas (mesma chave/caminho). Listas do emulador ganham da varredura.
pub fn dedup(v: Vec<RomEntry>) -> Vec<RomEntry> {
    let mut out: Vec<RomEntry> = Vec::with_capacity(v.len());
    let mut idx: HashMap<String, usize> = HashMap::new();
    for e in v {
        let k = e.id_part();
        let pk = fsx::norm_path(&e.path);
        match idx.get(&k).or_else(|| idx.get(&pk)).copied() {
            Some(i) => {
                if e.listed && !out[i].listed {
                    out[i] = e;
                }
            }
            None => {
                idx.insert(k, out.len());
                idx.insert(pk, out.len());
                out.push(e);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tid() {
        assert_eq!(switch_tid("Sonic Mania [01009AA000FAA000][USA][v0]"), Some(0x01009AA000FAA000));
        let upd = switch_tid("KOF XIII [0100DC701A388800][v65536][US]").unwrap();
        assert_ne!(upd & 0xFFF, 0);
        // Switch 2
        assert!(is_switch2(switch_tid("Star Fox [0400E88025B1A000]-NSP").unwrap()));
        assert_eq!(leading_tid("0400486024dec000_v131072"), Some(0x0400486024DEC000));
        let f = Path::new("E:/Games/Legend of Zelda - Ocarina of Time/games/0400486024dec000_v131072.nup");
        assert_eq!(switch_rom(f), ("Legend of Zelda - Ocarina of Time".to_string(), Platform::Switch2));
        assert_eq!(switch_rom(Path::new("x/Sonic Mania [01009AA000FAA000].nsp")).1, Platform::Switch);
        assert_eq!(disc_number("Final Fantasy VII (USA) (Disc 2)"), Some(2));
    }
}
