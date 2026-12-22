//! Seções da página do jogo além da Visão geral: Conquistas, Saves, Controle e Opções de início.
//! Cada painel mostra o que dá para saber no PC e, quando existe, um atalho real (pasta de saves,
//! página de conquistas, configuração do controle na Steam, pasta do jogo).

use std::path::{Path, PathBuf};

use prism_library::{Game, Launch, SourceKind};

/// Um painel de vidro da página. `open` = alvo do ShellExecute (pasta, URL ou protocolo).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub cap: String,
    pub value: String,
    pub note: String,
    pub big: bool,
    pub open: Option<String>,
}

fn panel(cap: &str, value: impl Into<String>, note: impl Into<String>, open: Option<String>) -> Panel {
    Panel { cap: cap.into(), value: value.into(), note: note.into(), big: false, open }
}

/// Painéis da seção `section` (1 = Conquistas, 2 = Saves, 3 = Controle, 4 = Opções de início).
pub fn panels(g: &Game, section: usize) -> Vec<Panel> {
    match section {
        1 => achievements(g),
        2 => saves(g),
        3 => controller(g),
        _ => launch_options(g),
    }
}

/// Os painéis da página do jogo: só o que serve num hub. Origem e instalação sempre; saves,
/// controle e conquistas só quando há algo para abrir.
pub fn details(g: &Game) -> Vec<Panel> {
    let store = match &g.launch {
        Launch::Emulator { emulator, .. } => emulator.clone(),
        _ => g.source.label().to_string(),
    };
    let plat = if g.platform.key() == "pc" { "PC".to_string() } else { g.platform.label().to_string() };
    let dir = g.install_dir.as_ref().map(|d| d.display().to_string());
    let size = g.size.map(|b| format!("{:.1} GB", b as f64 / 1e9));
    let mut v = vec![
        panel("Plataforma", plat, store, None),
        panel("Instalação", size.unwrap_or_else(|| if dir.is_some() { "Abrir pasta".into() } else { "—".into() }), dir.clone().unwrap_or_else(|| "Pasta não informada pela loja".into()), dir),
    ];
    let mut extra = |list: Vec<Panel>| v.extend(list.into_iter().find(|p| p.open.is_some() && p.cap != "Pasta do jogo"));
    extra(saves(g));
    extra(controller(g));
    if appid(g).is_some() {
        extra(achievements(g));
    }
    v
}

fn appid(g: &Game) -> Option<&str> {
    (g.source == SourceKind::Steam).then(|| g.extra("appid")).flatten()
}

fn achievements(g: &Game) -> Vec<Panel> {
    if let Some(id) = appid(g) {
        return vec![
            panel("Conquistas", "Steam", "Lista, progresso e raridade na página da comunidade", Some(format!("steam://openurl/https://steamcommunity.com/stats/{id}/achievements"))),
            panel("Seu progresso", "Na Steam", "Abre o seu perfil de conquistas deste jogo", Some(format!("steam://url/StatsPage/{id}"))),
        ];
    }
    match g.source {
        SourceKind::Xbox => vec![panel("Conquistas", "Xbox", "Abre as conquistas no app Xbox", Some("xbox://".into()))],
        SourceKind::Gog => vec![panel("Conquistas", "GOG Galaxy", "Ficam no GOG Galaxy, que guarda o progresso da conta", Some("goggalaxy://".into()))],
        SourceKind::Epic => vec![panel("Conquistas", "Epic Games", "Ficam na biblioteca da Epic, na página do jogo", Some("com.epicgames.launcher://store/library".into()))],
        _ if !matches!(g.launch, Launch::Emulator { .. }) => vec![panel("Conquistas", "Sem conta ligada", "Este jogo não vem de uma loja com conquistas", None)],
        _ => vec![panel("Conquistas", "RetroAchievements", "Ative no emulador com a sua conta do retroachievements.org", Some("https://retroachievements.org".into()))],
    }
}

/// Pastas onde jogos de PC costumam salvar, procuradas pelo nome do jogo.
fn save_dirs(g: &Game) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let names = name_variants(&g.title);
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = env("USERPROFILE");
    let docs = home.as_ref().map(|h| h.join("Documents"));
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(d) = &docs {
        roots.push(d.join("My Games"));
        roots.push(d.clone());
    }
    if let Some(h) = &home {
        roots.push(h.join("Saved Games"));
        roots.push(h.join("AppData").join("LocalLow"));
    }
    roots.extend(env("APPDATA"));
    roots.extend(env("LOCALAPPDATA"));
    for r in &roots {
        for n in &names {
            let p = r.join(n);
            if p.is_dir() && !found.contains(&p) {
                found.push(p);
            }
        }
        // LocalLow e AppData costumam ter a empresa no meio: <raiz>\<empresa>\<jogo>.
        if r.ends_with("LocalLow") {
            if let Ok(rd) = std::fs::read_dir(r) {
                for e in rd.flatten().take(200) {
                    for n in &names {
                        let p = e.path().join(n);
                        if p.is_dir() && !found.contains(&p) {
                            found.push(p);
                        }
                    }
                }
            }
        }
    }
    if let Some(id) = appid(g) {
        // Steam Cloud: userdata\<conta>\<appid>.
        let steam = env("ProgramFiles(x86)").map(|p| p.join("Steam").join("userdata"));
        if let Some(Ok(rd)) = steam.map(std::fs::read_dir) {
            for e in rd.flatten() {
                let p = e.path().join(id);
                if p.is_dir() {
                    found.push(p);
                }
            }
        }
    }
    found
}

fn name_variants(title: &str) -> Vec<String> {
    let clean: String = title.chars().filter(|c| !matches!(c, ':' | '™' | '®' | '?' | '*' | '"' | '<' | '>' | '|' | '/' | '\\')).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut v = vec![clean.clone()];
    let joined: String = clean.chars().filter(|c| !c.is_whitespace()).collect();
    if joined != clean && !joined.is_empty() {
        v.push(joined);
    }
    v.retain(|s| s.chars().count() >= 3);
    v
}

fn saves(g: &Game) -> Vec<Panel> {
    if let Launch::Emulator { emulator, exe, .. } = &g.launch {
        let dir = exe.parent().map(Path::to_path_buf);
        return vec![panel(
            "Saves",
            emulator.clone(),
            "Ficam na pasta do emulador (estados rápidos pelo painel da sobreposição)",
            dir.map(|d| d.display().to_string()),
        )];
    }
    let dirs = save_dirs(g);
    if dirs.is_empty() {
        let mut v = vec![panel("Saves", "Não achei a pasta", "Procurei em Documentos, Saved Games e AppData pelo nome do jogo", None)];
        if let Some(d) = &g.install_dir {
            v.push(panel("Pasta do jogo", "Abrir", "Alguns jogos salvam dentro da própria pasta", Some(d.display().to_string())));
        }
        return v;
    }
    dirs.into_iter()
        .take(4)
        .map(|d| {
            let label = d.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let cloud = appid(g).is_some() && d.components().any(|c| c.as_os_str() == "userdata");
            let (cap, value) = if cloud { ("Steam Cloud", "Sincronizado".to_string()) } else { ("Saves", label) };
            panel(cap, value, d.display().to_string(), Some(d.display().to_string()))
        })
        .collect()
}

fn controller(g: &Game) -> Vec<Panel> {
    if let Some(id) = appid(g) {
        return vec![
            panel("Controle", "Steam Input", "Remapeie botões e o layout só deste jogo", Some(format!("steam://controllerconfig/{id}"))),
            panel("Layouts da comunidade", "Steam", "Procure configurações prontas de outros jogadores", Some(format!("steam://controllerconfig/{id}"))),
        ];
    }
    if let Launch::Emulator { emulator, exe, .. } = &g.launch {
        return vec![panel("Controle", emulator.clone(), "O mapeamento fica nas configurações do emulador", Some(exe.display().to_string()))];
    }
    vec![
        panel("Controle", "Do próprio jogo", "O jogo usa o layout dele. Para remapear, adicione-o à Steam e use o Steam Input", None),
        panel("No hub", "Configurações", "Troca de A e B e teclas em Configurações › Controles", None),
    ]
}

fn launch_options(g: &Game) -> Vec<Panel> {
    let mut v = Vec::new();
    match &g.launch {
        Launch::Uri(u) => {
            v.push(panel("Como abre", "Pela loja", u.clone(), None));
            if let Some(id) = appid(g) {
                v.push(panel("Opções da Steam", "Propriedades", "Argumentos de início e versão ficam nas propriedades do jogo", Some(format!("steam://gameproperties/{id}"))));
            }
        }
        Launch::Exe { path, args, .. } => {
            let a = if args.is_empty() { "Sem argumentos".to_string() } else { args.join(" ") };
            v.push(panel("Executável", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), a, path.parent().map(|d| d.display().to_string())));
        }
        Launch::Appx { aumid } => v.push(panel("Como abre", "Microsoft Store", aumid.clone(), None)),
        Launch::Emulator { emulator, args, rom, .. } => {
            v.push(panel("Emulador", emulator.clone(), args.join(" "), None));
            v.push(panel("Arquivo", rom.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), rom.display().to_string(), rom.parent().map(|d| d.display().to_string())));
        }
    }
    if let Some(d) = &g.install_dir {
        v.push(panel("Pasta do jogo", "Abrir", d.display().to_string(), Some(d.display().to_string())));
    }
    v.truncate(4);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_variants_drop_symbols_and_short() {
        assert_eq!(name_variants("Portal 2™"), vec!["Portal 2".to_string(), "Portal2".to_string()]);
        assert!(name_variants("Q:").is_empty());
    }
}
