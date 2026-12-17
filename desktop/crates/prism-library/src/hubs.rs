//! Outros hubs (LaunchBox, Heroic). Não entram no scan automático: o PrismHub é o hub, então
//! importar de outro é uma escolha do usuário no menu de adicionar.

use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx;
use crate::util::xml;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Hub {
    LaunchBox,
    Heroic,
    /// Jogos que o usuário adicionou à mão no app Xbox ("Adicionar um jogo do PC").
    XboxApp,
}

impl Hub {
    pub fn all() -> [Hub; 3] {
        [Hub::LaunchBox, Hub::Heroic, Hub::XboxApp]
    }
    pub fn key(self) -> &'static str {
        match self {
            Hub::LaunchBox => "launchbox",
            Hub::Heroic => "heroic",
            Hub::XboxApp => "xboxapp",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Hub::LaunchBox => "LaunchBox",
            Hub::Heroic => "Heroic",
            Hub::XboxApp => "app Xbox",
        }
    }
    /// Pasta de dados do hub, se estiver instalado.
    pub fn location(self) -> Option<PathBuf> {
        match self {
            Hub::Heroic => fsx::env_dir("APPDATA").map(|a| a.join("heroic")).filter(|p| p.is_dir()),
            Hub::XboxApp => fsx::env_dir("LOCALAPPDATA")
                .map(|a| a.join(r"Packages\Microsoft.GamingApp_8wekyb3d8bbwe\LocalState\ThirdPartyLibraries\CustomLibraryManagement"))
                .filter(|p| p.join("CustomLibraryManagement.manifest").is_file()),
            Hub::LaunchBox => {
                let mut c: Vec<PathBuf> = Vec::new();
                for e in crate::sources::common::uninstall().iter() {
                    if e.name.starts_with("LaunchBox") {
                        if let Some(l) = &e.install_location {
                            c.push(PathBuf::from(l.trim_matches('"')));
                        }
                    }
                }
                if let Some(h) = fsx::env_dir("USERPROFILE") {
                    c.push(h.join("LaunchBox"));
                }
                for d in fsx::drives() {
                    c.push(d.join("LaunchBox"));
                }
                c.into_iter().find(|p| p.join("Data/Platforms").is_dir())
            }
        }
    }
}

fn game(hub: Hub, id: &str, title: &str, launch: Launch) -> Game {
    let mut g = Game::new(format!("hub:{}:{id}", hub.key()), title, SourceKind::HubImport, Platform::Pc, launch);
    g.signals.push(format!("importado do {}", hub.label()));
    g
}

/// Lê todos os jogos que o hub conhece.
pub fn read(hub: Hub) -> Vec<Game> {
    let Some(base) = hub.location() else { return Vec::new() };
    match hub {
        Hub::LaunchBox => launchbox(&base),
        Hub::Heroic => heroic(&base),
        Hub::XboxApp => xbox_app(&base),
    }
}

fn xbox_app(base: &Path) -> Vec<Game> {
    let Some(j) = fsx::read_json(&base.join("CustomLibraryManagement.manifest")) else { return Vec::new() };
    let mut out = Vec::new();
    for (k, v) in j.get("gameCache").and_then(|c| c.as_object()).into_iter().flatten() {
        let s = |f: &str| v.get(f).and_then(|x| x.as_str()).unwrap_or("");
        let (title, dir, exe) = (s("title"), s("installLocation"), s("executableName"));
        if k == "version" || title.is_empty() || exe.is_empty() {
            continue;
        }
        let exe = PathBuf::from(dir).join(exe);
        // entradas para jogos que já foram apagados ficam de fora
        if !exe.is_file() {
            continue;
        }
        let args = crate::sources::steam::split_args(s("executableCommandArgs"));
        let mut g = game(Hub::XboxApp, k.trim_matches(|c| c == '{' || c == '}'), title, Launch::Exe { path: exe.clone(), args, cwd: exe.parent().map(Path::to_path_buf) });
        g.install_dir = exe.parent().map(Path::to_path_buf);
        let img = PathBuf::from(s("imagePath"));
        g.art.icon = if img.is_file() { Some(img) } else { Some(exe) };
        out.push(g);
    }
    out
}

fn launchbox(base: &Path) -> Vec<Game> {
    let resolve = |p: &str| -> PathBuf {
        let pb = PathBuf::from(p);
        if pb.is_relative() {
            base.join(pb)
        } else {
            pb
        }
    };
    // emuladores: id -> (exe, linha de comando)
    let mut emus: Vec<(String, PathBuf, String)> = Vec::new();
    if let Ok(src) = std::fs::read_to_string(base.join("Data/Emulators.xml")) {
        let els = xml::parse(&src);
        let mut cur: (String, String, String) = Default::default();
        for e in els.iter().filter(|e| e.path.starts_with("LaunchBox/Emulator/")) {
            match e.name.as_str() {
                "ID" => cur.0 = e.text.clone(),
                "ApplicationPath" => cur.1 = e.text.clone(),
                "CommandLine" => {
                    cur.2 = e.text.clone();
                    emus.push((cur.0.clone(), resolve(&cur.1), cur.2.clone()));
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for f in fsx::list(&base.join("Data/Platforms")) {
        if fsx::ext_lower(&f) != "xml" {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(&f) else { continue };
        let els = xml::parse(&src);
        let plat = Platform::parse(&fsx::stem(&f)).unwrap_or(Platform::Other(fsx::stem(&f)));
        // campos chegam em sequência dentro de cada <Game>
        let mut fields: Vec<(String, String)> = Vec::new();
        let flush = |fields: &mut Vec<(String, String)>, out: &mut Vec<Game>| {
            let get = |k: &str| fields.iter().find(|(a, _)| a == k).map(|(_, b)| b.as_str()).unwrap_or("");
            let (id, title, app) = (get("ID"), get("Title"), get("ApplicationPath"));
            if !id.is_empty() && !title.is_empty() && !app.is_empty() {
                let path = resolve(app);
                let emu = emus.iter().find(|(eid, _, _)| eid == get("Emulator"));
                let launch = match emu {
                    Some((eid, exe, cmd)) if !get("Emulator").is_empty() => {
                        let mut args = crate::sources::steam::split_args(cmd);
                        args.extend(crate::sources::steam::split_args(get("CommandLine")));
                        args.push(path.to_string_lossy().into_owned());
                        Launch::Emulator { emulator: format!("launchbox:{eid}"), exe: exe.clone(), args, rom: path.clone() }
                    }
                    _ => Launch::Exe { path: path.clone(), args: crate::sources::steam::split_args(get("CommandLine")), cwd: path.parent().map(Path::to_path_buf) },
                };
                let mut g = game(Hub::LaunchBox, id, title, launch);
                g.platform = if emu.is_some() { plat.clone() } else { Platform::Pc };
                g.install_dir = path.parent().map(Path::to_path_buf);
                out.push(g);
            }
            fields.clear();
        };
        for e in els {
            if e.name == "Game" && e.path == "LaunchBox/Game" {
                flush(&mut fields, &mut out);
            } else if e.path.starts_with("LaunchBox/Game/") {
                fields.push((e.name, e.text));
            }
        }
        flush(&mut fields, &mut out);
    }
    out
}

fn heroic(base: &Path) -> Vec<Game> {
    let mut out = Vec::new();
    // Epic via Legendary
    if let Some(j) = fsx::read_json(&base.join("legendaryConfig/legendary/installed.json")) {
        for (app, v) in j.as_object().into_iter().flatten() {
            let title = v.get("title").and_then(|t| t.as_str()).unwrap_or(app);
            let mut g = game(Hub::Heroic, app, title, Launch::Uri(format!("heroic://launch/legendary/{app}")));
            g.install_dir = v.get("install_path").and_then(|p| p.as_str()).map(PathBuf::from);
            out.push(g);
        }
    }
    // GOG
    if let Some(j) = fsx::read_json(&base.join("gog_store/installed.json")) {
        for v in j.get("installed").and_then(|i| i.as_array()).into_iter().flatten() {
            let Some(app) = v.get("appName").and_then(|a| a.as_str()) else { continue };
            let dir = v.get("install_path").and_then(|p| p.as_str()).map(PathBuf::from);
            let title = dir.as_ref().map(|d| fsx::stem(d)).unwrap_or_else(|| app.to_string());
            let mut g = game(Hub::Heroic, app, &title, Launch::Uri(format!("heroic://launch/gog/{app}")));
            g.install_dir = dir;
            out.push(g);
        }
    }
    // Amazon (Nile)
    if let Some(j) = fsx::read_json(&base.join("nile_config/nile/installed.json")) {
        for v in j.as_array().into_iter().flatten() {
            let Some(id) = v.get("id").and_then(|a| a.as_str()) else { continue };
            let dir = v.get("path").and_then(|p| p.as_str()).map(PathBuf::from);
            let title = dir.as_ref().map(|d| fsx::stem(d)).unwrap_or_else(|| id.to_string());
            let mut g = game(Hub::Heroic, id, &title, Launch::Uri(format!("heroic://launch/nile/{id}")));
            g.install_dir = dir;
            out.push(g);
        }
    }
    // Apps adicionados à mão no Heroic
    if let Some(j) = fsx::read_json(&base.join("sideload_apps/library.json")) {
        for v in j.get("games").and_then(|g| g.as_array()).into_iter().flatten() {
            let (Some(app), Some(title)) = (v.get("app_name").and_then(|a| a.as_str()), v.get("title").and_then(|a| a.as_str())) else { continue };
            let Some(exe) = v.get("install").and_then(|i| i.get("executable")).and_then(|e| e.as_str()) else { continue };
            let exe = PathBuf::from(exe);
            let mut g = game(Hub::Heroic, app, title, Launch::Exe { path: exe.clone(), args: vec![], cwd: exe.parent().map(Path::to_path_buf) });
            g.install_dir = exe.parent().map(Path::to_path_buf);
            out.push(g);
        }
    }
    out
}
