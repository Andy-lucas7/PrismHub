//! Modelo do menu "Adicionar jogo" e da escolha de jogos de dentro das fontes.
//!
//! Seções, nesta ordem:
//! 1. Sugestões: exe avulsos com nota média que precisam de um "sim" do usuário.
//! 2. Lojas e serviços: cada loja instalada, com quantos jogos dela estão fora da biblioteca.
//! 3. Emuladores: cada emulador instalado; abrir lista as ROMs/jogos que ele enxerga.
//! 4. Outros hubs: importar do LaunchBox ou do Heroic (nunca automático).
//! 5. Manual: escolher exe, ROM, pasta de jogos, pasta de ROMs ou um endereço (URI).

use crate::config::Config;
use crate::hubs::Hub;
use crate::library::Library;
use crate::model::{Game, SourceKind};
use crate::sources::loose;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BrowseTarget {
    /// Fonte automática pela chave ("steam", "epic", "emu:eden", "exe").
    Source(String),
    /// Outro hub.
    Hub(Hub),
    /// Pasta escolhida: cada subpasta é analisada como jogo e cada ROM reconhecida entra.
    Folder(PathBuf),
    /// Sugestões de exe avulsos.
    Suggestions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MenuAction {
    Browse(BrowseTarget),
    /// Abrir seletor de arquivo de exe e chamar `Library::add_exe`.
    PickExe,
    /// Abrir seletor de ROM e chamar `Library::add_rom`.
    PickRom,
    /// Abrir seletor de pasta e chamar `browse(Folder)` (escolher) ou `add_game_folder` (vigiar).
    PickGameFolder,
    /// Abrir seletor de pasta e chamar `add_rom_folder`.
    PickRomFolder,
    /// Pedir título + endereço e chamar `add_uri`.
    EnterUri,
    /// Apontar o exe de um emulador não encontrado (`set_emulator_exe`).
    LocateEmulator(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionKind {
    Suggestions,
    Stores,
    Emulators,
    Hubs,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    /// Linha secundária ("12 jogos, 2 fora da biblioteca", "Switch", "Escolher um .exe").
    pub detail: String,
    pub icon: Option<PathBuf>,
    pub action: MenuAction,
    /// Quantos jogos dali ainda não estão na biblioteca (selo no item).
    pub pending: usize,
    /// Item desabilitado (ex.: emulador conhecido mas não encontrado).
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuSection {
    pub kind: SectionKind,
    pub title: String,
    pub items: Vec<MenuItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddMenu {
    pub sections: Vec<MenuSection>,
}

/// Um jogo para marcar e adicionar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub game: Game,
    pub in_library: bool,
    /// Por que foi detectado ("Unity, Goldberg, API gráfica").
    pub note: String,
}

fn cand(lib: &Library, g: Game) -> Candidate {
    let note = g.signals.join(", ");
    Candidate { in_library: lib.in_library(&g.id) || lib.covers(&g), game: g, note }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn suggestions(lib: &Library) -> Vec<Game> {
    let cfg: &Config = lib.config();
    let snap = lib.snapshot();
    let mut v: Vec<Game> = snap
        .sources
        .iter()
        .filter(|s| s.key == "exe")
        .flat_map(|s| s.games.iter())
        .filter(|g| g.confidence < cfg.auto_min && g.confidence >= cfg.suggest_min)
        .filter(|g| !snap.hidden.contains(&g.id) && !lib.in_library(&g.id))
        // pasta já coberta por um jogo da biblioteca (Genshin pelo HoYoPlay, subpasta de um jogo)
        .filter(|g| {
            let Some(d) = g.install_dir.as_ref().map(|d| crate::util::fsx::norm_path(d)) else { return true };
            !lib.games().iter().any(|o| {
                o.install_dir.as_ref().map_or(false, |od| {
                    let od = crate::util::fsx::norm_path(od);
                    od.matches('/').count() >= 1 && (d == od || d.starts_with(&(od.clone() + "/")) || od.starts_with(&(d.clone() + "/")))
                })
            })
        })
        .cloned()
        .collect();
    v.sort_by(|a, b| b.confidence.cmp(&a.confidence));
    v
}

pub fn build(lib: &Library) -> AddMenu {
    let snap = lib.snapshot();
    let cfg = lib.config();
    let mut sections = Vec::new();

    let sug = suggestions(lib);
    if !sug.is_empty() {
        sections.push(MenuSection {
            kind: SectionKind::Suggestions,
            title: "Sugestões".into(),
            items: vec![MenuItem {
                id: "suggestions".into(),
                label: "Talvez sejam jogos".into(),
                detail: format!("{} encontrados no PC; confirme quais são jogos", sug.len()),
                icon: None,
                action: MenuAction::Browse(BrowseTarget::Suggestions),
                pending: sug.len(),
                available: true,
            }],
        });
    }

    // Lojas: todas as fontes de loja presentes, mesmo com zero jogos
    let srcs = crate::sources::all(cfg);
    let mut stores = Vec::new();
    let mut emus = Vec::new();
    for s in &srcs {
        let key = s.key();
        let games: Vec<&Game> = snap.sources.iter().filter(|x| x.key == key).flat_map(|x| x.games.iter()).collect();
        let pending = games.iter().filter(|g| !lib.in_library(&g.id)).count();
        let item = MenuItem {
            id: key.clone(),
            label: s.label(),
            detail: if pending > 0 {
                format!("{}, {} fora da biblioteca", plural(games.len(), "jogo", "jogos"), pending)
            } else {
                plural(games.len(), "jogo", "jogos")
            },
            icon: if s.kind().is_store() {
                crate::sources::launcher_exe(&key).and_then(|exe| crate::art::icon::exe_icon(&exe, &lib.art_dir()))
            } else {
                None
            },
            action: MenuAction::Browse(BrowseTarget::Source(key.clone())),
            pending,
            available: true,
        };
        match s.kind() {
            k if k.is_store() => {
                if s.present(cfg) || !games.is_empty() {
                    stores.push(item);
                }
            }
            SourceKind::Emulator => emus.push(item),
            _ => {}
        }
    }
    sections.push(MenuSection { kind: SectionKind::Stores, title: "Lojas e serviços".into(), items: stores });

    // Emuladores instalados + conhecidos não encontrados (para apontar o exe)
    let found: Vec<String> = emus.iter().map(|i| i.id.trim_start_matches("emu:").to_string()).collect();
    for it in emus.iter_mut() {
        if let Some(p) = crate::emu::profile(it.id.trim_start_matches("emu:")) {
            let plats: Vec<String> = p.platforms().iter().map(|p| p.label().to_string()).collect();
            if !plats.is_empty() {
                it.detail = format!("{} · {}", plats.join(", "), it.detail);
            }
        }
    }
    for p in crate::emu::profiles() {
        if !found.contains(&p.id) {
            emus.push(MenuItem {
                id: format!("emu:{}", p.id),
                label: p.name.clone(),
                detail: "Não encontrado. Mostrar onde está".into(),
                icon: None,
                action: MenuAction::LocateEmulator(p.id.clone()),
                pending: 0,
                available: false,
            });
        }
    }
    sections.push(MenuSection { kind: SectionKind::Emulators, title: "Emuladores".into(), items: emus });

    let hubs: Vec<MenuItem> = Hub::all()
        .into_iter()
        .filter(|h| h.location().is_some())
        .map(|h| MenuItem {
            id: format!("hub:{}", h.key()),
            label: format!("Importar do {}", h.label()),
            detail: "Escolha quais jogos trazer".into(),
            icon: None,
            action: MenuAction::Browse(BrowseTarget::Hub(h)),
            pending: 0,
            available: true,
        })
        .collect();
    if !hubs.is_empty() {
        sections.push(MenuSection { kind: SectionKind::Hubs, title: "Outros hubs".into(), items: hubs });
    }

    let m = |id: &str, label: &str, detail: &str, action: MenuAction| MenuItem {
        id: id.into(),
        label: label.into(),
        detail: detail.into(),
        icon: None,
        action,
        pending: 0,
        available: true,
    };
    sections.push(MenuSection {
        kind: SectionKind::Manual,
        title: "Adicionar à mão".into(),
        items: vec![
            m("pick-exe", "Jogo do PC (.exe)", "Escolha o executável; título e ícone saem sozinhos", MenuAction::PickExe),
            m("pick-folder", "Pasta de jogos", "Mostra os jogos de uma pasta para você marcar", MenuAction::PickGameFolder),
            m("pick-rom", "ROM", "Escolha o arquivo; o emulador certo é escolhido pela extensão", MenuAction::PickRom),
            m("rom-folder", "Pasta de ROMs", "Vigia a pasta e adiciona o que entrar nela", MenuAction::PickRomFolder),
            m("uri", "Atalho de outra loja ou app", "steam://, heroic://, endereço de protocolo", MenuAction::EnterUri),
        ],
    });
    AddMenu { sections }
}

pub fn browse(lib: &Library, target: &BrowseTarget) -> Vec<Candidate> {
    let cfg = lib.config();
    let mut v: Vec<Candidate> = match target {
        BrowseTarget::Source(key) => {
            let snap = lib.snapshot();
            let mut games: Vec<Game> = snap.sources.iter().filter(|s| s.key == *key).flat_map(|s| s.games.iter().cloned()).collect();
            // fonte ainda não varrida (ex.: emulador recém-apontado): varre agora
            if games.is_empty() {
                if let Some(s) = crate::sources::all(cfg).into_iter().find(|s| s.key() == *key) {
                    games = s.scan(cfg);
                }
            }
            games.into_iter().map(|g| cand(lib, g)).collect()
        }
        BrowseTarget::Hub(h) => crate::hubs::read(*h).into_iter().map(|g| cand(lib, g)).collect(),
        BrowseTarget::Suggestions => suggestions(lib).into_iter().map(|g| cand(lib, g)).collect(),
        BrowseTarget::Folder(dir) => {
            let mut out: Vec<Game> = Vec::new();
            // subpastas e a própria pasta como jogos de PC
            let mut dirs: Vec<PathBuf> = crate::util::fsx::list(dir).into_iter().filter(|d| d.is_dir()).collect();
            dirs.push(dir.clone());
            let found = crate::par::map(dirs, |d| {
                let (exe, a) = loose::analyze_dir(&d, None)?;
                (a.score >= 20).then(|| {
                    loose::to_game(&loose::Candidate { title: a.port.map(|(t, _)| t.to_string()).unwrap_or_else(|| crate::text::clean_title(&crate::util::fsx::dir_name(&d))), dir: d, exe, analysis: a, from_shortcut: None })
                })
            });
            out.extend(found.into_iter().flatten().flatten());
            // ROMs para cada emulador instalado
            for (p, exe) in crate::emu::installed(cfg) {
                let entries = crate::emu::scan_dirs(p, &[(dir.clone(), true)], cfg);
                out.extend(entries.into_iter().map(|e| e.into_game(p, &exe)));
            }
            // a mesma ROM aceita por dois emuladores aparece uma vez (o primeiro perfil ganha)
            let mut seen = std::collections::HashSet::new();
            out.retain(|g| match &g.launch {
                crate::model::Launch::Emulator { rom, .. } => seen.insert(crate::util::fsx::norm_path(rom)),
                _ => true,
            });
            out.into_iter().map(|g| cand(lib, g)).collect()
        }
    };
    v.sort_by(|a, b| a.in_library.cmp(&b.in_library).then(crate::text::fold(&a.game.title).cmp(&crate::text::fold(&b.game.title))));
    v
}
