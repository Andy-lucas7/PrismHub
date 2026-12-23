//! Emuladores: perfis em dados (`profiles.json`), descoberta do exe, leitura das pastas e listas
//! de jogos que o próprio emulador já conhece, e varredura das ROMs.

mod readers;
mod roms;

use crate::config::Config;
use crate::model::{Game, Platform, SourceKind};
use crate::sources::Source;
use crate::util::fsx::{self, Fp};
use crate::util::lnk;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub use roms::{switch_rom, RomEntry};

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub platforms: Vec<String>,
    pub exe: Vec<String>,
    pub args: Vec<String>,
    pub ext: Vec<String>,
    pub reader: String,
    pub config: Vec<String>,
    /// Só fica com os jogos de Switch 2 (os de Switch 1 são dos outros emuladores).
    #[serde(default)]
    pub switch2_only: bool,
}

impl Profile {
    pub fn platforms(&self) -> Vec<Platform> {
        self.platforms.iter().filter_map(|p| Platform::parse(p)).collect()
    }
}

pub fn profiles() -> &'static [Profile] {
    static P: OnceLock<Vec<Profile>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(include_str!("profiles.json")).expect("profiles.json válido"))
}

pub fn profile(id: &str) -> Option<&'static Profile> {
    profiles().iter().find(|p| p.id == id)
}

/// Resultado da descoberta de emuladores, com a impressão digital das pastas olhadas.
/// A biblioteca guarda isso no snapshot para não refazer a busca a cada abertura.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Discovery {
    pub fingerprint: u64,
    pub exes: Vec<PathBuf>,
}

static DISCOVERY: Mutex<Option<(Instant, Discovery)>> = Mutex::new(None);

/// Semeia a descoberta (vinda do snapshot).
pub fn seed_discovery(d: Discovery) {
    *DISCOVERY.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now() - Duration::from_secs(60), d));
}

/// Descoberta atual (para gravar no snapshot).
pub fn current_discovery() -> Option<Discovery> {
    DISCOVERY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, d)| d.clone())
}

fn bases() -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    // AppData só guarda configuração dos emuladores; exes ficam em Programs (instalador por usuário)
    for v in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = fsx::env_dir(v) {
            bases.push(p);
        }
    }
    if let Some(p) = fsx::env_dir("LOCALAPPDATA") {
        bases.push(p.join("Programs"));
    }
    if let Some(h) = fsx::env_dir("USERPROFILE") {
        bases.push(h.join("scoop/apps"));
        bases.push(h.join("Emulators"));
        bases.push(h.join("Downloads"));
        bases.push(h.join("Desktop"));
    }
    for d in fsx::drives() {
        bases.push(d.clone());
        for n in ["Emulators", "Emuladores", "Emulation", "Emulacao", "Emulação", "Games", "Jogos", "Programs", "Apps"] {
            bases.push(d.join(n));
        }
    }
    if let Some(r) = crate::sources::steam::root() {
        bases.push(r.join("steamapps/common"));
    }
    bases.retain(|b| b.is_dir());
    bases
}

/// Impressão digital barata do que a descoberta olha: só `stat` das pastas-base, atalhos
/// e entradas de desinstalação (instalar ou extrair um emulador muda alguma delas).
fn discovery_fp() -> u64 {
    let mut fp = Fp::default();
    // emulador novo nos perfis: a descoberta guardada no snapshot não vale mais
    fp.str(include_str!("profiles.json"));
    for b in bases() {
        fp.stat(&b);
        // um nível abaixo das pastas de emuladores (Emulators/Switch/<novo>)
        let n = fsx::name_lower(&b);
        if n.starts_with("emula") || n == "emulators" {
            for s in fsx::list(&b) {
                fp.stat(&s);
            }
        }
    }
    for (d, _) in crate::sources::loose::shortcut_dirs() {
        fp.stat(&d);
    }
    for k in crate::util::reg::uninstall_keys() {
        fp.str(&k);
    }
    fp.finish()
}

fn discovered() -> Arc<Vec<PathBuf>> {
    let mut c = DISCOVERY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, d)) = c.as_mut() {
        if t.elapsed() < Duration::from_secs(5) {
            return Arc::new(d.exes.clone());
        }
        let fp = discovery_fp();
        if fp == d.fingerprint {
            d.exes.retain(|e| e.is_file());
            *t = Instant::now();
            return Arc::new(d.exes.clone());
        }
    }
    let t = Instant::now();
    let fp = discovery_fp();
    let t_fp = t.elapsed();
    let found = discover_full();
    if std::env::var_os("PRISM_TRACE").is_some() {
        eprintln!("  descoberta de emuladores: digital {:.1} ms, busca {:.1} ms", t_fp.as_secs_f64() * 1000.0, (t.elapsed() - t_fp).as_secs_f64() * 1000.0);
    }
    *c = Some((Instant::now(), Discovery { fingerprint: fp, exes: found.clone() }));
    Arc::new(found)
}

fn discover_full() -> Vec<PathBuf> {
    let names: Vec<String> = profiles().iter().flat_map(|p| p.exe.iter().map(|e| e.to_ascii_lowercase())).collect();
    let mut found: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if p.is_file() && names.contains(&fsx::name_lower(&p)) && !found.iter().any(|f| fsx::norm_path(f) == fsx::norm_path(&p)) {
            found.push(p);
        }
    };
    // 1) entradas de desinstalação (ícone ou pasta)
    for e in crate::sources::common::uninstall().iter() {
        if let Some(i) = &e.icon {
            push(PathBuf::from(i.split(',').next().unwrap_or(i).trim_matches('"')));
        }
        if let Some(l) = &e.install_location {
            for n in &names {
                push(PathBuf::from(l.trim_matches('"')).join(n));
            }
        }
    }
    let tr = std::env::var_os("PRISM_TRACE").is_some();
    let t0 = Instant::now();
    if tr { eprintln!("    desinstalação {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0); }
    // 2) atalhos
    let mut lnks = Vec::new();
    for (d, depth) in crate::sources::loose::shortcut_dirs() {
        collect(&d, depth + 1, &mut lnks);
    }
    for l in lnks {
        if let Some(t) = lnk::read(&l).and_then(|s| s.target) {
            push(t);
        }
    }
    if tr { eprintln!("    atalhos {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0); }
    // 3) pastas típicas (raso: pasta/emulador/exe), uma thread por pasta-base
    let names_ref = &names;
    let per_base = crate::par::map(bases(), |b| {
        let mut hits = Vec::new();
        for sub in fsx::list(&b) {
            let sn = fsx::name_lower(&sub);
            // pastas do sistema e caches gigantes não têm emulador
            if sn.starts_with('$')
                || sn.starts_with('.')
                || matches!(sn.as_str(), "windows" | "programdata" | "users" | "system volume information" | "recovery" | "perflogs" | "windowsapps" | "packages" | "microsoft" | "temp" | "node_modules" | "cargo-target" | "cargo-home" | "rustup-home" | "npm-cache" | "pip-cache" | "nuget-packages" | "gradle" | "android")
                || !sub.is_dir()
            {
                continue;
            }
            let inner = fsx::list(&sub);
            let small = inner.len() < 64;
            for f in inner {
                let fname = fsx::name_lower(&f);
                if names_ref.contains(&fname) {
                    hits.push(f);
                } else if (small || fname == "current") && !fname.contains('.') && f.is_dir() {
                    // um nível a mais (Emulators/Switch/Eden/eden.exe, scoop/apps/x/current)
                    for g in fsx::list(&f) {
                        if names_ref.contains(&fsx::name_lower(&g)) {
                            hits.push(g);
                        }
                    }
                }
            }
        }
        hits
    });
    for h in per_base.into_iter().flatten().flatten() {
        push(h);
    }
    found
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for e in fsx::list(dir) {
        if e.is_dir() {
            if depth > 0 {
                collect(&e, depth - 1, out);
            }
        } else if fsx::ext_lower(&e) == "lnk" {
            out.push(e);
        }
    }
}

/// Exe do emulador: escolha do usuário, ou o primeiro achado na descoberta.
pub fn find_exe(p: &Profile, cfg: &Config) -> Option<PathBuf> {
    if let Some(e) = cfg.emulator_exe(&p.id).filter(|e| e.is_file()) {
        return Some(e.clone());
    }
    let names: Vec<String> = p.exe.iter().map(|e| e.to_ascii_lowercase()).collect();
    discovered().iter().find(|f| names.contains(&fsx::name_lower(f))).cloned()
}

/// Arquivos de configuração existentes do perfil, com `{appdata}` etc. resolvidos.
pub fn config_files(p: &Profile, exe: &Path) -> Vec<PathBuf> {
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let docs = fsx::env_dir("USERPROFILE").map(|h| h.join("Documents")).unwrap_or_default();
    p.config
        .iter()
        .map(|c| {
            let s = c
                .replace("{exe_dir}", &exe_dir.to_string_lossy())
                .replace("{appdata}", &fsx::env_dir("APPDATA").unwrap_or_default().to_string_lossy())
                .replace("{localappdata}", &fsx::env_dir("LOCALAPPDATA").unwrap_or_default().to_string_lossy())
                .replace("{documents}", &docs.to_string_lossy());
            PathBuf::from(s)
        })
        .filter(|p| p.is_file())
        .collect()
}

/// Uma fonte por emulador instalado.
pub fn sources(cfg: &Config) -> Vec<Box<dyn Source>> {
    profiles()
        .iter()
        .filter_map(|p| Some(Box::new(Emu { p, exe: find_exe(p, cfg)? }) as Box<dyn Source>))
        .collect()
}

/// Emuladores instalados (para o menu de adicionar).
pub fn installed(cfg: &Config) -> Vec<(&'static Profile, PathBuf)> {
    profiles().iter().filter_map(|p| Some((p, find_exe(p, cfg)?))).collect()
}

pub struct Emu {
    pub p: &'static Profile,
    pub exe: PathBuf,
}

impl Emu {
    /// Pastas de ROM: as do emulador + as do usuário que servem para ele.
    fn rom_dirs(&self, cfg: &Config) -> Vec<(PathBuf, bool)> {
        let mut dirs = readers::rom_dirs(self.p, &self.exe);
        let plats = self.p.platforms();
        for d in &cfg.rom_dirs {
            let fits = d.emulator.as_deref() == Some(self.p.id.as_str())
                || (d.emulator.is_none() && d.platform.as_ref().map_or(true, |pl| plats.contains(pl) || plats.is_empty()));
            if fits {
                dirs.push((d.path.clone(), true));
            }
        }
        dirs.retain(|(d, _)| d.is_dir() && !cfg.is_excluded(d));
        dirs.dedup_by(|a, b| fsx::norm_path(&a.0) == fsx::norm_path(&b.0));
        dirs
    }

    /// Todos os jogos que este emulador enxerga (inclusive os que o usuário escondeu).
    pub fn entries(&self, cfg: &Config) -> Vec<RomEntry> {
        let mut v = readers::listed_games(self.p, &self.exe);
        let dirs = self.rom_dirs(cfg);
        v.extend(roms::scan(self.p, &dirs, cfg));
        roms::dedup(v)
    }
}

impl Source for Emu {
    fn key(&self) -> String {
        format!("emu:{}", self.p.id)
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Emulator
    }
    fn label(&self) -> String {
        self.p.name.clone()
    }
    fn present(&self, _: &Config) -> bool {
        self.exe.is_file()
    }
    fn fingerprint(&self, cfg: &Config) -> u64 {
        let mut fp = Fp::default();
        // perfil mudado (extensões, plataformas): relê os jogos deste emulador
        fp.str(include_str!("profiles.json"));
        fp.stat(&self.exe);
        for c in config_files(self.p, &self.exe) {
            fp.stat(&c);
        }
        for f in readers::list_files(self.p, &self.exe) {
            fp.stat(&f);
        }
        for (d, _) in self.rom_dirs(cfg) {
            fp.dir_shallow(&d);
            for s in fsx::list(&d).into_iter().filter(|s| s.is_dir()) {
                fp.stat(&s);
            }
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        self.entries(cfg).into_iter().map(|e| e.into_game(self.p, &self.exe)).collect()
    }
}

/// Varre pastas avulsas com as regras de ROM do perfil (usado ao escolher uma pasta no menu).
pub fn scan_dirs(p: &Profile, dirs: &[(PathBuf, bool)], cfg: &Config) -> Vec<RomEntry> {
    roms::dedup(roms::scan(p, dirs, cfg))
}

/// Lê `PARAM.SFO` (PS3/PS4/Vita/PSP): TITLE e TITLE_ID.
pub fn read_sfo(path: &Path) -> Option<(String, Option<String>)> {
    let b = std::fs::read(path).ok()?;
    if b.get(0..4)? != b"\0PSF" {
        return None;
    }
    let u32a = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?)) };
    let u16a = |o: usize| -> Option<u16> { Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?)) };
    let keys = u32a(8)? as usize;
    let data = u32a(12)? as usize;
    let n = u32a(16)? as usize;
    let (mut title, mut id) = (None, None);
    for i in 0..n.min(128) {
        let e = 20 + i * 16;
        let ko = u16a(e)? as usize;
        let len = u32a(e + 4)? as usize;
        let off = u32a(e + 12)? as usize;
        let kb = b.get(keys + ko..)?;
        let key = String::from_utf8_lossy(&kb[..kb.iter().position(|&c| c == 0)?]).into_owned();
        let val = b.get(data + off..data + off + len)?;
        let val = String::from_utf8_lossy(&val[..val.iter().position(|&c| c == 0).unwrap_or(val.len())]).trim().to_string();
        match key.as_str() {
            "TITLE" => title = Some(val),
            "TITLE_ID" => id = Some(val),
            _ => {}
        }
    }
    Some((title?, id))
}
