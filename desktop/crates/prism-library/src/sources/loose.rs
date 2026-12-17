//! Jogos fora de loja: repacks, cópias piratas, jogos baixados do GitHub/itch, ports de PC.
//!
//! Cada pasta candidata (subpastas de `X:\Games`, `X:\Jogos`, pastas do usuário e destinos de
//! atalhos da Área de trabalho/Menu Iniciar) ganha uma nota de 0 a 100 por sinais concretos:
//! engine reconhecida, emulador de Steam/crack, APIs gráficas importadas pelo exe, port
//! conhecido. Sinais de aplicativo (Electron, Qt, empresas de utilitários) tiram pontos.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::text;
use crate::util::fsx::{self, Fp};
use crate::util::{lnk, pe};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub score: i32,
    pub engine: Option<&'static str>,
    pub signals: Vec<String>,
    pub product: Option<String>,
    /// Port conhecido: (título, plataforma de origem).
    pub port: Option<(&'static str, &'static str)>,
    /// A pasta é de uma loja/launcher/hub (Epic Launcher, Battle.net, HoYoPlay...), não de um jogo.
    pub launcher_dir: bool,
}

/// exe (minúsculo) -> (título, jogo/plataforma de origem)
const PORTS: &[(&str, &str, &str)] = &[
    ("soh.exe", "Ship of Harkinian", "Ocarina of Time (N64)"),
    ("2ship.exe", "2 Ship 2 Harkinian", "Majora's Mask (N64)"),
    ("zelda64recompiled.exe", "Zelda 64: Recompiled", "Majora's Mask (N64)"),
    ("zelda64recomp.exe", "Zelda 64: Recompiled", "Majora's Mask (N64)"),
    ("spaghettikart.exe", "SpaghettiKart", "Mario Kart 64 (N64)"),
    ("starship.exe", "Starship", "Star Fox 64 (N64)"),
    ("ghostship.exe", "Ghostship", "Super Mario 64 (N64)"),
    ("sm64coopdx.exe", "sm64coopdx", "Super Mario 64 (N64)"),
    ("sm64.us.f3dex2e.exe", "Super Mario 64 (sm64ex)", "Super Mario 64 (N64)"),
    ("sm64.jp.f3dex2e.exe", "Super Mario 64 (sm64ex)", "Super Mario 64 (N64)"),
    ("unleashedrecomp.exe", "Unleashed Recompiled", "Sonic Unleashed (X360)"),
    ("gk.exe", "OpenGOAL", "Jak and Daxter (PS2)"),
    ("zelda3.exe", "zelda3", "A Link to the Past (SNES)"),
    ("smw.exe", "Super Mario World (smw)", "Super Mario World (SNES)"),
    ("sonic3air.exe", "Sonic 3 A.I.R.", "Sonic 3 & Knuckles (Mega Drive)"),
    ("rsdkv5.exe", "Sonic Mania (RSDKv5)", "Sonic Mania"),
    ("rsdkv4.exe", "Sonic 1/2 (RSDKv4)", "Sonic the Hedgehog"),
    ("rsdkv3.exe", "Sonic CD (RSDKv3)", "Sonic CD"),
    ("srb2win.exe", "Sonic Robo Blast 2", "fangame"),
    ("ringracers.exe", "Dr. Robotnik's Ring Racers", "fangame"),
    ("re3.exe", "GTA III (re3)", "GTA III"),
    ("revc.exe", "GTA Vice City (reVC)", "GTA Vice City"),
    ("relcs.exe", "GTA Liberty City Stories (reLCS)", "GTA LCS"),
    ("openmw.exe", "OpenMW", "Morrowind"),
    ("openrct2.exe", "OpenRCT2", "RollerCoaster Tycoon 2"),
    ("openttd.exe", "OpenTTD", "Transport Tycoon Deluxe"),
    ("openloco.exe", "OpenLoco", "Locomotion"),
    ("devilutionx.exe", "DevilutionX", "Diablo"),
    ("gzdoom.exe", "GZDoom", "Doom"),
    ("uzdoom.exe", "UZDoom", "Doom"),
    ("dsda-doom.exe", "dsda-doom", "Doom"),
    ("crispy-doom.exe", "Crispy Doom", "Doom"),
    ("chocolate-doom.exe", "Chocolate Doom", "Doom"),
    ("ecwolf.exe", "ECWolf", "Wolfenstein 3D"),
    ("eduke32.exe", "EDuke32", "Duke Nukem 3D"),
    ("raze.exe", "Raze", "Build engine"),
    ("ioquake3.x86_64.exe", "ioquake3", "Quake III"),
    ("ioquake3.exe", "ioquake3", "Quake III"),
    ("dhewm3.exe", "dhewm3", "Doom 3"),
    ("yquake2.exe", "Yamagi Quake II", "Quake II"),
    ("ironwail.exe", "Ironwail", "Quake"),
    ("quakespasm.exe", "QuakeSpasm", "Quake"),
    ("openjk_sp.x86_64.exe", "OpenJK", "Jedi Academy"),
    ("openjk.x86_64.exe", "OpenJK", "Jedi Academy"),
    ("xash3d.exe", "Xash3D FWGS", "Half-Life"),
    ("vcmiclient.exe", "VCMI", "Heroes of Might and Magic III"),
    ("fheroes2.exe", "fheroes2", "Heroes of Might and Magic II"),
    ("openxcom.exe", "OpenXcom", "X-COM"),
    ("corsixth.exe", "CorsixTH", "Theme Hospital"),
    ("corsix-th.exe", "CorsixTH", "Theme Hospital"),
    ("augustus.exe", "Augustus", "Caesar III"),
    ("julius.exe", "Julius", "Caesar III"),
    ("d1x-rebirth.exe", "DXX-Rebirth", "Descent"),
    ("d2x-rebirth.exe", "DXX-Rebirth", "Descent II"),
    ("openjazz.exe", "OpenJazz", "Jazz Jackrabbit"),
    ("cataclysm-tiles.exe", "Cataclysm: DDA", "roguelike"),
    ("mindustry.exe", "Mindustry", "open source"),
    ("supertuxkart.exe", "SuperTuxKart", "open source"),
    ("0ad.exe", "0 A.D.", "open source"),
    ("pyrogenesis.exe", "0 A.D.", "open source"),
    ("wesnoth.exe", "Battle for Wesnoth", "open source"),
    ("veloren-voxygen.exe", "Veloren", "open source"),
];

/// Exes que nunca são o jogo.
fn is_junk_exe(n: &str) -> bool {
    const EXACT: &[&str] = &[
        "unitycrashhandler64.exe", "unitycrashhandler32.exe", "crashreportclient.exe", "crashpad_handler.exe", "createdump.exe",
        "dxsetup.exe", "dxwebsetup.exe", "vcredist_x64.exe", "vcredist_x86.exe", "vc_redist.x64.exe", "vc_redist.x86.exe",
        "ue4prereqsetup_x64.exe", "ueprereqsetup_x64.exe", "easyanticheat_setup.exe", "easyanticheat_eos_setup.exe",
        "battleye_launcher.exe", "be_service.exe", "notification_helper.exe", "quicksfv.exe", "7z.exe", "7za.exe",
        "gamelaunchhelper.exe", "cefsharp.browsersubprocess.exe", "zfgamebrowser.exe", "redprelauncher.exe", "dotnetfx.exe",
        "oalinst.exe", "physx_setup.exe", "touchup.exe", "cleanup.exe", "activation.exe", "uninstall.exe", "uninst.exe",
        "language changer.exe", "languagechanger.exe", "langselector.exe", "update.exe", "updater.exe", "patcher.exe",
        "launcherpatcher.exe", "crashsender.exe", "crashreporter.exe", "bugreporter.exe", "errorreporter.exe",
        "eac_launcher.exe", "start_protected_game.exe", "steamerrorreporter.exe", "steamerrorreporter64.exe", "unrealcefsubprocess.exe",
        "qtwebengineprocess.exe", "pkgutil.exe", "nw.exe", "node.exe", "python.exe", "pythonw.exe", "java.exe", "javaw.exe",
    ];
    if EXACT.contains(&n) {
        return true;
    }
    n.starts_with("unins")
        || n.starts_with("setup")
        || n.starts_with("install")
        || n.starts_with("vcredist")
        || n.starts_with("vc_redist")
        || n.starts_with("dotnet")
        || n.starts_with("ndp4")
        || n.starts_with("directx")
        || n.contains("crashhandler")
        || n.contains("crashreport")
        || n.ends_with("-cmd.exe")
        || n.ends_with("_cmd.exe")
}

/// Pastas que não vale descer.
fn skip_dir(n: &str, depth: usize) -> bool {
    const NAMES: &[&str] = &[
        "_redist", "redist", "_commonredist", "commonredist", "directx", "vcredist", "dotnet", "support", "__installer",
        ".egstore", "docs", "manual", "manuals", "soundtrack", "ost", "bonus ost", "artbook", "extras", "_extras", "movies",
        "videos", "paks", "shadercache", "logs", "screenshots", "saves", "savegames", "mods", "plugins", "prerequisites",
        "prereqs", "installers", "easyanticheat", "battleye", "localization", "locales", "fonts", "__pycache__", "node_modules",
        "resources", "jre", "jdk", "runtime", "python", "translations", "redistributables", "crashreportclient",
    ];
    NAMES.contains(&n) || n.ends_with("_data") || n.starts_with('.') || (depth >= 2 && (n == "content" || n == "engine" || n == "data"))
}

fn words_overlap(a: &str, b: &str) -> f32 {
    let wa = text::words(a);
    let wb: HashSet<String> = text::words(b).into_iter().collect();
    if wa.is_empty() || wb.is_empty() {
        return 0.0;
    }
    // também casa "TEKKEN8" com "TEKKEN 8"
    let ja: String = wa.concat();
    let jb: String = {
        let mut v: Vec<&String> = wb.iter().collect();
        v.sort();
        v.into_iter().cloned().collect::<Vec<_>>().concat()
    };
    if !ja.is_empty() && (jb.contains(&ja) || ja.contains(&jb)) && ja.len() >= 3 {
        return 1.0;
    }
    wa.iter().filter(|w| wb.contains(*w)).count() as f32 / wa.len() as f32
}

struct Walk {
    exes: Vec<(PathBuf, usize, u64)>, // caminho, profundidade, tamanho
    names: HashSet<String>,           // nomes de arquivos e pastas (minúsculos) até a profundidade 2
    dirs_with_binaries: bool,
    pck: HashSet<String>,
}

fn walk(dir: &Path) -> Walk {
    let mut w = Walk { exes: Vec::new(), names: HashSet::new(), dirs_with_binaries: false, pck: HashSet::new() };
    let mut budget = 4000usize;
    fn rec(p: &Path, depth: usize, w: &mut Walk, budget: &mut usize) {
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for e in rd.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let Ok(ft) = e.file_type() else { continue };
            if depth <= 2 {
                w.names.insert(name.clone());
            }
            if ft.is_dir() {
                if name == "binaries" {
                    w.dirs_with_binaries = true;
                }
                if depth < 3 && !skip_dir(&name, depth) {
                    rec(&e.path(), depth + 1, w, budget);
                }
            } else if name.ends_with(".exe") {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                w.exes.push((e.path(), depth, len));
            } else if name.ends_with(".pck") {
                w.pck.insert(name.trim_end_matches(".pck").to_string());
            }
        }
    }
    rec(dir, 0, &mut w, &mut budget);
    w
}

/// Escolhe o exe do jogo numa pasta e devolve a análise. `None` se não houver exe plausível.
pub fn best_exe(dir: &Path) -> Option<(PathBuf, Analysis)> {
    analyze_dir(dir, None)
}

pub fn analyze_dir(dir: &Path, hint_title: Option<&str>) -> Option<(PathBuf, Analysis)> {
    let w = walk(dir);
    let folder = hint_title.map(str::to_string).unwrap_or_else(|| fsx::dir_name(dir));
    let has = |n: &str| w.names.contains(n);
    let has_prefix = |p: &str| w.names.iter().any(|n| n.starts_with(p));
    let has_suffix = |s: &str| w.names.iter().any(|n| n.ends_with(s));

    // Engine (nível de pasta)
    let mut a = Analysis::default();
    let eng = |name: &'static str, pts: i32, a: &mut Analysis| {
        if a.engine.is_none() {
            a.engine = Some(name);
            a.score += pts;
            a.signals.push(format!("engine {name}"));
        }
    };
    // nome de release de scene/repack: "Jogo.v1.2.3-GRUPO" (na pasta ou numa subpasta)
    let release_like = |n: &str| -> bool {
        let Some((head, group)) = n.rsplit_once('-') else { return false };
        (3..=12).contains(&group.len())
            && group.chars().all(|c| c.is_ascii_alphanumeric())
            && head.contains('.')
            && (head.contains(".v") || head.contains("build") || head.matches('.').count() >= 2)
    };
    let release = release_like(&folder.to_ascii_lowercase()) || w.names.iter().any(|n| release_like(n));
    if has("unityplayer.dll") || has("gameassembly.dll") {
        eng("Unity", 40, &mut a);
    }
    if w.dirs_with_binaries && (has("engine") || w.exes.iter().any(|(p, _, _)| fsx::name_lower(p).contains("-win64-shipping"))) {
        eng("Unreal", 45, &mut a);
    }
    if !w.pck.is_empty() {
        eng("Godot", 40, &mut a);
    }
    if has("data.win") {
        eng("GameMaker", 40, &mut a);
    }
    if has("renpy") || has_suffix(".rpa") {
        eng("Ren'Py", 40, &mut a);
    }
    if has("www") && has("nw.dll") || has_suffix(".rgss3a") || has_suffix(".rgssad") || has_prefix("rgss") {
        eng("RPG Maker", 40, &mut a);
    }
    if has("love.dll") {
        eng("LÖVE", 40, &mut a);
    }
    if has("fna.dll") || has("monogame.framework.dll") || has("microsoft.xna.framework.dll") {
        eng("FNA/MonoGame/XNA", 35, &mut a);
    }
    if has("re_chunk_000.pak") {
        eng("RE Engine", 45, &mut a);
    }
    if has("crysystem.dll") {
        eng("CryEngine", 40, &mut a);
    }
    if has("hl2.exe") || (has("bin") && has("platform") && has_suffix(".vpk")) {
        eng("Source", 40, &mut a);
    }
    if has_suffix(".forge") {
        eng("Anvil", 40, &mut a);
    }
    if has("archive") && has("r6") || has("redengine") {
        eng("REDengine", 40, &mut a);
    }
    if has("ebootloader.exe") || has("cdvdman.irx") {
        eng("PS2 port", 30, &mut a);
    }

    // Emulador de Steam, crack ou repack
    let crack: &[(&str, &str)] = &[
        ("steam_emu.ini", "emulador de Steam"),
        ("steam_settings", "Goldberg"),
        ("steam_appid.txt", "steam_appid"),
        ("onlinefix.ini", "Online-Fix"),
        ("onlinefix64.dll", "Online-Fix"),
        ("codex.ini", "CODEX"),
        ("codex64.dll", "CODEX"),
        ("cpy.ini", "CPY"),
        ("empress.ini", "EMPRESS"),
        ("cream_api.ini", "CreamAPI"),
        ("smartsteamemu.ini", "SmartSteamEmu"),
        ("ali213.ini", "ALI213"),
        ("3dmgame.ini", "3DM"),
        ("tenoke.ini", "TENOKE"),
        ("rune.ini", "RUNE"),
        ("flt.ini", "FLT"),
        ("ofme", "OFME"),
        ("unsteam.ini", "Unsteam"),
        ("winmm.dll", ""),
    ];
    let mut cracked = false;
    for (f, label) in crack {
        if !label.is_empty() && has(f) {
            if !cracked {
                a.score += 25;
            }
            cracked = true;
            a.signals.push(format!("{label}"));
        }
    }
    if !cracked && (has("steam_api64.dll") || has("steam_api.dll")) {
        a.score += 15;
        a.signals.push("steam_api".into());
    }
    if has("unins000.exe") && has("unins000.dat") {
        // sinal informativo: muito app também usa Inno Setup
        a.signals.push("instalado por repack/instalador".into());
    }
    a.launcher_dir = w.exes.iter().any(|(p, d, _)| *d <= 2 && { let n = fsx::name_lower(p); n != "launcher.exe" && is_launcher_exe(&n) });
    let folder_l = folder.to_ascii_lowercase();
    if ["-ofme", "-codex", "-empress", "-tenoke", "-rune", "-flt", "fitgirl", "dodi", "elamigos", "-plaza", "-skidrow", "-gog"]
        .iter()
        .any(|t| folder_l.contains(t))
    {
        a.score += 20;
        a.signals.push("nome de release".into());
    } else if release {
        a.score += 20;
        a.signals.push("nome de release".into());
    }

    // Sinais de aplicativo
    let steamish = cracked || has("steam_api64.dll") || has("steam_api.dll");
    if (has("app.asar") || has("chrome_100_percent.pak") || has("resources.pak") && has("libegl.dll")) && a.engine.is_none() && !steamish {
        a.score -= 45;
        a.signals.push("app Electron/Chromium".into());
    }
    if (has("qt5core.dll") || has("qt6core.dll")) && a.engine.is_none() {
        a.score -= 30;
        a.signals.push("app Qt".into());
    }

    // Escolha do exe: pré-nota barata, PE só dos melhores
    let mut cands: Vec<(PathBuf, i32)> = w
        .exes
        .iter()
        .filter(|(p, _, _)| !is_junk_exe(&fsx::name_lower(p)))
        .map(|(p, depth, len)| {
            let n = fsx::name_lower(p);
            let stem = fsx::stem(p);
            let mut s = 0i32;
            s += (words_overlap(&stem, &folder) * 40.0) as i32;
            s -= *depth as i32 * 6;
            if *len < 150_000 {
                s -= 10;
            }
            if *len > 5_000_000 {
                s += 8;
            }
            if n.contains("-win64-shipping") || n.contains("-wingdk-shipping") {
                s += 10;
            }
            if n.contains("launcher") || n.contains("config") || n.contains("settings") || n.contains("editor") || n.contains("server") || n.contains("benchmark") {
                s -= 12;
            }
            if n.ends_with("_be.exe") || n.ends_with("_eac.exe") {
                s -= 5;
            }
            if PORTS.iter().any(|(e, _, _)| *e == n) {
                s += 50;
            }
            if w.pck.contains(n.trim_end_matches(".exe")) {
                s += 20;
            }
            (p.clone(), s)
        })
        .collect();
    if cands.is_empty() {
        return None;
    }
    cands.sort_by(|a, b| b.1.cmp(&a.1));
    cands.truncate(5);

    let mut best: Option<(PathBuf, i32, Option<pe::PeInfo>)> = None;
    for (p, pre) in cands {
        let info = pe::read(&p);
        let mut s = pre;
        if let Some(i) = &info {
            if i.is_dll || !i.gui && !matches!(a.engine, Some("Godot")) {
                s -= 25;
            }
            if i.imports.iter().any(|d| d.starts_with("d3d") || d == "dxgi.dll" || d == "vulkan-1.dll" || d == "opengl32.dll") {
                s += 10;
            }
            if i.imports.iter().any(|d| d.starts_with("xinput") || d == "dinput8.dll" || d.starts_with("sdl2") || d.starts_with("sdl3")) {
                s += 8;
            }
        }
        if best.as_ref().map_or(true, |b| s > b.1) {
            best = Some((p, s, info));
        }
    }
    let (exe, exe_score, info) = best?;
    // UE: o stub da raiz (<Proj>.exe) abre o -Shipping com os argumentos certos
    let exe = if fsx::name_lower(&exe).contains("-shipping") {
        let proj = fsx::stem(&exe).split('-').next().unwrap_or("").to_string();
        let stub = dir.join(format!("{proj}.exe"));
        if stub.is_file() {
            stub
        } else {
            exe
        }
    } else {
        exe
    };
    // a nota do exe serve para escolher o exe; no "é jogo?" pesa pouco (apps também casam nome)
    a.score += exe_score.clamp(-30, 10);

    if let Some(i) = &info {
        let g = i.imports.iter().any(|d| d.starts_with("d3d") || d == "dxgi.dll" || d == "vulkan-1.dll" || d == "opengl32.dll");
        if g {
            a.score += 12;
            a.signals.push("API gráfica".into());
        }
        if i.imports.iter().any(|d| d.starts_with("xinput") || d == "dinput8.dll" || d.starts_with("sdl2") || d.starts_with("sdl3") || d == "gameinput.dll") {
            a.score += 10;
            a.signals.push("controle (XInput/DInput/SDL)".into());
        }
        if i.imports.iter().any(|d| d.starts_with("qt5") || d.starts_with("qt6") || d.starts_with("wxmsw")) {
            a.score -= 30;
            a.signals.push("interface de aplicativo".into());
        }
        let company = i.company.as_deref().unwrap_or("").to_ascii_lowercase();
        const APP_VENDORS: &[&str] = &[
            "microsoft", "google", "nvidia", "advanced micro devices", "amd", "intel", "adobe", "oracle", "logitech", "razer",
            "corsair", "kaspersky", "iobit", "videolan", "obs project", "krita", "kde", "win.rar", "cpuid", "techpowerup",
            "famatech", "canon", "unity technologies", "nefarius", "valve", "epic games, inc.", "electronic arts", "ubisoft",
            "blizzard", "riot games", "cognosphere", "mozilla", "opera", "discord", "spotify", "jetbrains", "github",
        ];
        if APP_VENDORS.iter().any(|v| company.contains(v)) && a.engine.is_none() && !cracked {
            a.score -= 35;
            a.signals.push(format!("aplicativo de {}", i.company.clone().unwrap_or_default()));
        }
        let desc = format!("{} {}", i.product_name.as_deref().unwrap_or(""), i.file_description.as_deref().unwrap_or("")).to_ascii_lowercase();
        if ["driver", "utility", "configurator", "installer", "setup", "updater", "uninstall", "launcher for"].iter().any(|k| desc.contains(k)) {
            a.score -= 20;
        }
        if desc.contains("game") || desc.contains("jogo") {
            a.score += 5;
        }
        a.product = i.product_name.clone().or_else(|| i.file_description.clone());
    }
    let n = fsx::name_lower(&exe);
    if let Some((_, t, o)) = PORTS.iter().find(|(e, _, _)| *e == n) {
        a.port = Some((t, o));
        a.score = a.score.max(95);
        a.signals.push(format!("port de {o}"));
    }
    a.score = a.score.clamp(0, 100);
    Some((exe, a))
}

/// Pastas comuns de jogos em cada unidade e do usuário.
pub fn default_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in fsx::drives() {
        for n in ["Games", "Jogos", "Game", "Juegos", "Repacks", "PC Games", "games"] {
            let p = d.join(n);
            if p.is_dir() && !v.iter().any(|x: &PathBuf| fsx::norm_path(x) == fsx::norm_path(&p)) {
                v.push(p);
            }
        }
    }
    // um nível abaixo da raiz também ("E:\\ssd sa400\\games", "D:\\Backup\\Jogos")
    for d in fsx::drives() {
        for sub in fsx::list(&d) {
            let n = fsx::name_lower(&sub);
            if n.starts_with('$') || matches!(n.as_str(), "windows" | "program files" | "program files (x86)" | "programdata" | "users" | "system volume information") {
                continue;
            }
            for g in ["games", "jogos"] {
                let p = sub.join(g);
                if p.is_dir() && !v.iter().any(|x: &PathBuf| fsx::norm_path(x) == fsx::norm_path(&p)) {
                    v.push(p);
                }
            }
        }
    }
    if let Some(h) = fsx::env_dir("USERPROFILE").or_else(|| fsx::env_dir("HOME")) {
        for n in ["Games", "Jogos"] {
            let p = h.join(n);
            if p.is_dir() {
                v.push(p);
            }
        }
    }
    v
}

/// Atalhos da Área de trabalho e do Menu Iniciar (usuário e todos os usuários).
pub fn shortcut_dirs() -> Vec<(PathBuf, usize)> {
    let mut v = Vec::new();
    if let Some(h) = fsx::env_dir("USERPROFILE") {
        v.push((h.join("Desktop"), 0));
        v.push((h.join("OneDrive/Desktop"), 0));
        v.push((h.join("OneDrive/Área de Trabalho"), 0));
    }
    if let Some(p) = fsx::env_dir("PUBLIC") {
        v.push((p.join("Desktop"), 0));
    }
    if let Some(a) = fsx::env_dir("APPDATA") {
        v.push((a.join(r"Microsoft\Windows\Start Menu\Programs"), 2));
    }
    if let Some(a) = fsx::env_dir("ProgramData") {
        v.push((a.join(r"Microsoft\Windows\Start Menu\Programs"), 2));
    }
    v.retain(|(p, _)| p.is_dir());
    v
}

fn collect_shortcuts(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for e in fsx::list(dir) {
        if e.is_dir() {
            if depth > 0 {
                collect_shortcuts(&e, depth - 1, out);
            }
        } else if matches!(fsx::ext_lower(&e).as_str(), "lnk" | "url") {
            out.push(e);
        }
    }
}

/// Sobe do exe até a pasta do jogo: para antes de Program Files, raiz da unidade ou pasta de jogos.
pub fn game_root_for(exe: &Path, roots: &[PathBuf]) -> PathBuf {
    let mut dir = exe.parent().unwrap_or(exe).to_path_buf();
    loop {
        let n = fsx::name_lower(&dir);
        let Some(parent) = dir.parent() else { break };
        let pn = fsx::name_lower(parent);
        let parent_is_container = parent.parent().is_none()
            || matches!(pn.as_str(), "program files" | "program files (x86)" | "programs" | "games" | "jogos" | "appdata" | "local" | "roaming")
            || roots.iter().any(|r| fsx::norm_path(r) == fsx::norm_path(parent));
        let is_bin = matches!(n.as_str(), "bin" | "bin64" | "binaries" | "win64" | "win32" | "x64" | "x86" | "game" | "retail" | "release" | "shipping");
        if parent_is_container || !is_bin {
            break;
        }
        dir = parent.to_path_buf();
    }
    dir
}

/// Entrada de desinstalação sem pasta (MSI): procura `Program Files\[<editora>\]<nome>`.
fn by_name_in_program_files(name: &str, publisher: &str) -> Option<PathBuf> {
    let name = strip_version(name);
    for v in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(pf) = fsx::env_dir(v) else { continue };
        let direct = pf.join(&name);
        if direct.is_dir() {
            return Some(direct);
        }
        if !publisher.is_empty() {
            let p = pf.join(publisher).join(&name);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

/// "Jogo X, versão 1.2" / "Jogo X version 1.0.3" / "Jogo X v1.2" -> "Jogo X"
fn strip_version(name: &str) -> String {
    let l = name.to_lowercase();
    let mut cut = name.len();
    for tag in [", versão", " versão ", ", version", " version ", " - version", " build "] {
        if let Some(i) = l.find(tag) {
            cut = cut.min(i);
        }
    }
    if let Some(i) = l.rfind(" v") {
        if l[i + 2..].chars().next().map_or(false, |c| c.is_ascii_digit()) {
            cut = cut.min(i);
        }
    }
    // tamanho em bytes do `name` e da versão minúscula podem diferir com acentos: corta com segurança
    let mut s: String = name.char_indices().take_while(|(i, _)| *i < cut).map(|(_, c)| c).collect();
    s = s.trim_end_matches(|c: char| c == ',' || c == '-' || c.is_whitespace()).to_string();
    if s.is_empty() {
        name.to_string()
    } else {
        s
    }
}

/// Um candidato antes de virar jogo: a pasta, o título e a análise.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub dir: PathBuf,
    pub exe: PathBuf,
    pub title: String,
    pub analysis: Analysis,
    pub from_shortcut: Option<PathBuf>,
}

fn emulator_exe_names() -> HashSet<String> {
    crate::emu::profiles().iter().flat_map(|p| p.exe.iter().map(|e| e.to_ascii_lowercase())).collect()
}

/// Exes de lojas/launchers/apps que não são jogo, mesmo com atalho.
fn is_launcher_exe(n: &str) -> bool {
    matches!(
        n,
        "steam.exe" | "epicgameslauncher.exe" | "galaxyclient.exe" | "eadesktop.exe" | "origin.exe" | "upc.exe" | "ubisoftconnect.exe"
            | "battle.net.exe" | "battle.net launcher.exe" | "riotclientservices.exe" | "launcher.exe" | "hoyoplay.exe"
            | "launcher_epic.exe" | "playnite.desktopapp.exe" | "playnite.fullscreenapp.exe" | "launchbox.exe" | "bigbox.exe"
            | "heroic.exe" | "itch.exe" | "amazon games.exe" | "xboxpcapp.exe" | "minecraftlauncher.exe" | "prismhub.exe"
    )
}

/// Varre pastas e atalhos e devolve todos os candidatos com nota (inclusive os fracos, para sugestões).
pub fn candidates(cfg: &Config) -> Vec<Candidate> {
    let mut roots: Vec<PathBuf> = cfg.game_dirs.clone();
    if cfg.default_game_dirs {
        roots.extend(default_roots());
    }
    let emus = emulator_exe_names();
    let mut dirs: Vec<(PathBuf, Option<String>, Option<PathBuf>, i32)> = Vec::new(); // pasta, título, atalho, bônus
    for r in &roots {
        for d in fsx::list(r) {
            if d.is_dir() && !cfg.is_excluded(&d) {
                dirs.push((d, None, None, 15));
            }
        }
    }
    if cfg.default_game_dirs {
        let mut lnks = Vec::new();
        for (d, depth) in shortcut_dirs() {
            collect_shortcuts(&d, depth, &mut lnks);
        }
        for l in lnks {
            let Some(sc) = lnk::read(&l) else { continue };
            let Some(t) = sc.target.filter(|t| fsx::ext_lower(t) == "exe" && t.is_file()) else { continue };
            let n = fsx::name_lower(&t);
            if is_junk_exe(&n) || is_launcher_exe(&n) || emus.contains(&n) || cfg.is_excluded(&t) {
                continue;
            }
            let root = game_root_for(&t, &roots);
            if fsx::drives().iter().any(|d| fsx::norm_path(d) == fsx::norm_path(&root)) {
                continue;
            }
            dirs.push((root, Some(fsx::stem(&l)), Some(l), 5));
        }
    }
    // Entradas de desinstalação: repacks e instaladores (Inno "_is1", NSIS) registram nome e pasta.
    // É o mesmo sinal que o app do Xbox usa para mostrar jogos fora de loja.
    if cfg.default_game_dirs {
        for e in super::common::uninstall().iter() {
            let pub_l = e.publisher.to_ascii_lowercase();
            if ["microsoft", "nvidia", "advanced micro devices", "intel", "realtek", "oracle", "google", "adobe"].iter().any(|v| pub_l.contains(v)) {
                continue;
            }
            let dir = e
                .install_location
                .as_ref()
                .map(|l| PathBuf::from(l.trim_matches('"')))
                .filter(|d| d.is_dir())
                .or_else(|| {
                    let i = e.icon.as_ref()?;
                    let exe = PathBuf::from(i.split(',').next().unwrap_or(i).trim_matches('"'));
                    // ícones de MSI ficam em Windows\Installer: não dizem onde o jogo está
                    let n = fsx::norm_path(&exe);
                    (fsx::ext_lower(&exe) == "exe" && exe.is_file() && !n.contains("/windows/installer/") && !n.contains("/package cache/"))
                        .then(|| game_root_for(&exe, &roots))
                })
                .or_else(|| by_name_in_program_files(&e.name, &e.publisher));
            let Some(dir) = dir else { continue };
            if cfg.is_excluded(&dir) || fsx::drives().iter().any(|d| fsx::norm_path(d) == fsx::norm_path(&dir)) {
                continue;
            }
            // repack/instalador de jogo costuma ser Inno Setup (chave "<id>_is1")
            let bonus = 5;
            dirs.push((dir, Some(strip_version(&e.name)), None, bonus));
        }
    }
    // uma análise por pasta; atalho e desinstalação dão o título, pasta de jogos dá o bônus
    let mut merged: Vec<(PathBuf, Option<String>, Option<PathBuf>, i32)> = Vec::new();
    for (d, t, l, b) in dirs {
        let k = fsx::norm_path(&d);
        if let Some(m) = merged.iter_mut().find(|m| fsx::norm_path(&m.0) == k) {
            m.1 = m.1.take().or(t);
            m.2 = m.2.take().or(l);
            m.3 = m.3.max(b);
        } else {
            merged.push((d, t, l, b));
        }
    }
    // pastas de lojas/serviços que trazem exes Unreal/Unity mas não são jogos
    const SERVICE_PATHS: &[&str] = &[
        "/epic games/launcher", "/epic games/epic online services", "/epic games/directxredist", "/steam/steamapps/common/steamworks",
        "/windowsapps/", "/microsoft/edge", "/nvidia corporation/", "/riot client", "/battle.net", "/ea desktop", "/ubisoft game launcher",
        "/gog galaxy", "/hoyoplay", "/rockstar games/launcher", "/itch/app-",
    ];
    merged.retain(|(d, _, _, _)| {
        let n = fsx::norm_path(d) + "/";
        !SERVICE_PATHS.iter().any(|s| n.contains(s)) && !n.ends_with("/epic games/")
    });
    let results = crate::par::map(merged, |(dir, title, lnk, bonus)| {
        let (exe, mut a) = analyze_dir(&dir, title.as_deref())?;
        if a.launcher_dir || emus.contains(&fsx::name_lower(&exe)) || is_launcher_exe(&fsx::name_lower(&exe)) {
            return None;
        }
        a.score = (a.score + bonus).clamp(0, 100);
        let generic = matches!(fsx::name_lower(&dir).as_str(), "game" | "bin" | "x64" | "win64" | "app" | "release");
        let title = match (&a.port, title) {
            (Some((t, _)), _) => t.to_string(),
            (None, Some(t)) => t,
            (None, None) if generic => a.product.clone().unwrap_or_else(|| text::clean_title(&fsx::dir_name(&dir))),
            (None, None) => text::clean_title(&fsx::dir_name(&dir)),
        };
        Some(Candidate { dir, exe, title, analysis: a, from_shortcut: lnk })
    });
    results.into_iter().flatten().flatten().collect()
}

pub fn to_game(c: &Candidate) -> Game {
    let kind = if c.analysis.port.is_some() { SourceKind::Port } else { SourceKind::Loose };
    let mut g = Game::new(
        format!("{}:{}", kind.key(), fsx::norm_path(&c.exe)),
        c.title.clone(),
        kind,
        Platform::Pc,
        Launch::Exe { path: c.exe.clone(), args: vec![], cwd: c.exe.parent().map(Path::to_path_buf) },
    );
    g.confidence = c.analysis.score as u8;
    g.signals = c.analysis.signals.clone();
    g.engine = c.analysis.engine.map(str::to_string);
    g.art.icon = Some(c.exe.clone());
    g.install_dir = Some(c.dir.clone());
    if let Some((_, o)) = c.analysis.port {
        g.extra.push(("port_of".into(), o.into()));
    }
    g
}

pub struct Loose;

impl Source for Loose {
    fn key(&self) -> String {
        "exe".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Loose
    }
    fn present(&self, _: &Config) -> bool {
        true
    }
    fn fingerprint(&self, cfg: &Config) -> u64 {
        let mut fp = Fp::default();
        let mut roots = cfg.game_dirs.clone();
        if cfg.default_game_dirs {
            roots.extend(default_roots());
            for (d, depth) in shortcut_dirs() {
                fp.dir_shallow(&d);
                if depth > 0 {
                    for s in fsx::list(&d).into_iter().filter(|s| s.is_dir()) {
                        fp.stat(&s);
                    }
                }
            }
        }
        for r in roots {
            fp.dir_shallow(&r);
        }
        if cfg.default_game_dirs {
            for k in crate::util::reg::uninstall_keys() {
                fp.str(&k);
            }
        }
        fp.u64(cfg.auto_min as u64);
        fp.finish()
    }
    /// Guarda todos os candidatos acima de `suggest_min`; a biblioteca mostra só os de nota
    /// `>= auto_min` e o resto vira sugestão no menu de adicionar.
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        candidates(cfg).iter().filter(|c| c.analysis.score >= cfg.suggest_min as i32).map(to_game).collect()
    }
}
