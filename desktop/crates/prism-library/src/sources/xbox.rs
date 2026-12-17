//! Xbox / Game Pass / Microsoft Store: pacotes registrados no AppModel com `MicrosoftGame.config`
//! (só jogos têm), mais as pastas `XboxGames` das unidades. Abre por AUMID (`shell:AppsFolder`).

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use crate::util::reg::{self, Hive};
use crate::util::xml;
use std::path::{Path, PathBuf};

const REPO: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

/// (nome completo do pacote, pasta raiz)
fn packages() -> Vec<(String, PathBuf)> {
    let Some(k) = reg::open(Hive::Cu, REPO) else { return Vec::new() };
    k.subkeys()
        .into_iter()
        .filter_map(|full| {
            let root = k.sub(&full)?.str("PackageRootFolder")?;
            Some((full, PathBuf::from(root)))
        })
        .collect()
}

/// Pastas `X:\XboxGames\<jogo>\Content` (o app Xbox instala aqui; o pacote aponta para WindowsApps).
fn xbox_game_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in fsx::drives() {
        for g in fsx::list(&d.join("XboxGames")) {
            let c = g.join("Content");
            if c.is_dir() {
                v.push(c);
            }
        }
    }
    v
}

fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    // NTFS não diferencia caixa: listar a pasta (WindowsApps, centenas de pacotes) só custaria tempo
    if cfg!(windows) {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    fsx::list(dir).into_iter().find(|p| fsx::name_lower(p) == lower)
}

/// Resolve "Logo.png" para o arquivo real (pode vir com `.scale-200` / `.targetsize-256`).
fn asset(dir: &Path, rel: &str) -> Option<PathBuf> {
    let p = dir.join(rel.replace('\\', "/"));
    if p.is_file() {
        return Some(p);
    }
    let parent = p.parent()?;
    let stem = fsx::stem(&p).to_ascii_lowercase();
    fsx::list(parent)
        .into_iter()
        .filter(|f| fsx::name_lower(f).starts_with(&format!("{stem}.")))
        .max_by_key(|f| std::fs::metadata(f).map(|m| m.len()).unwrap_or(0))
}

struct Parsed {
    name: String,
    title: Option<String>,
    app_id: String,
    exe: Option<String>,
    logo_big: Option<String>,
    logo: Option<String>,
    splash: Option<String>,
}

fn parse(dir: &Path) -> Option<Parsed> {
    let cfg = find_ci(dir, "MicrosoftGame.config")?;
    let els = xml::parse(&std::fs::read_to_string(&cfg).ok()?);
    let shell = els.iter().find(|e| e.name == "ShellVisuals");
    let ident = els.iter().find(|e| e.name == "Identity")?;
    let exe = els.iter().find(|e| e.name == "Executable" && e.path.contains("ExecutableList"));
    let mut p = Parsed {
        name: ident.attr("Name")?.to_string(),
        title: shell.and_then(|s| s.attr("DefaultDisplayName")).filter(|t| !t.starts_with("ms-resource")).map(str::to_string),
        app_id: exe.and_then(|e| e.attr("Id")).unwrap_or("Game").to_string(),
        exe: exe.and_then(|e| e.attr("Name")).map(str::to_string),
        logo_big: shell.and_then(|s| s.attr("Square480x480Logo")).map(str::to_string),
        logo: shell.and_then(|s| s.attr("Square150x150Logo")).map(str::to_string),
        splash: shell.and_then(|s| s.attr("SplashScreenImage")).map(str::to_string),
    };
    // o appxmanifest manda no Id da aplicação e às vezes tem o nome legível
    if let Some(m) = find_ci(dir, "appxmanifest.xml").and_then(|f| std::fs::read_to_string(f).ok()) {
        let me = xml::parse(&m);
        if let Some(app) = me.iter().find(|e| e.name == "Application" && e.path.ends_with("Applications/Application")) {
            if let Some(id) = app.attr("Id") {
                p.app_id = id.to_string();
            }
        }
        if p.title.is_none() {
            p.title = me.iter().find(|e| e.name == "DisplayName" && e.path.ends_with("Properties/DisplayName")).map(|e| e.text.clone()).filter(|t| !t.is_empty() && !t.starts_with("ms-resource"));
        }
    }
    Some(p)
}

pub struct Xbox;

impl Source for Xbox {
    fn key(&self) -> String {
        "xbox".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Xbox
    }
    fn present(&self, _: &Config) -> bool {
        packages().iter().any(|(n, _)| n.starts_with("Microsoft.GamingApp_")) || !xbox_game_dirs().is_empty()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        for (n, _) in packages() {
            fp.str(&n);
        }
        for d in xbox_game_dirs() {
            fp.stat(&d);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        // nome do pacote -> pasta legível em XboxGames (WindowsApps costuma negar listagem)
        let mut xdirs: Vec<(String, PathBuf)> = Vec::new();
        for d in xbox_game_dirs() {
            if let Some(p) = parse(&d) {
                xdirs.push((p.name, d));
            }
        }
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (full, root) in packages() {
            let parts: Vec<&str> = full.split('_').collect();
            if parts.len() < 5 {
                continue;
            }
            let (name, publisher_id) = (parts[0], parts[parts.len() - 1]);
            let dir = xdirs.iter().find(|(n, _)| n == name).map(|(_, d)| d.clone()).unwrap_or(root);
            let Some(p) = parse(&dir) else { continue };
            if !seen.insert(name.to_string()) || cfg.is_excluded(&dir) {
                continue;
            }
            let family = format!("{name}_{publisher_id}");
            let title = p.title.clone().unwrap_or_else(|| dir.parent().map(fsx::stem).unwrap_or_else(|| name.to_string()));
            let mut g = Game::new(format!("xbox:{family}"), title, SourceKind::Xbox, Platform::Pc, Launch::Appx { aumid: format!("{family}!{}", p.app_id) });
            // logos do pacote são quadrados: servem de ícone grande, não de capa vertical
            g.art.icon = p.logo_big.as_deref().and_then(|l| asset(&dir, l))
                .or_else(|| p.logo.as_deref().and_then(|l| asset(&dir, l)))
                .or_else(|| p.exe.as_deref().map(|e| dir.join(e)));
            g.art.wide = p.splash.as_deref().and_then(|l| asset(&dir, l));
            g.install_dir = Some(dir);
            g.extra.push(("family".into(), family));
            out.push(g);
        }
        out
    }
}
