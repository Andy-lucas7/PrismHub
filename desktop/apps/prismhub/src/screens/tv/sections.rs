//! Painéis da página do jogo: Plataforma, Saves, Controle e Conquistas.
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

/// Primeiro painel que abre algo. O foco só para nesses: os outros são informação.
pub fn first_open(v: &[Panel]) -> Option<usize> {
    v.iter().position(|p| p.open.is_some())
}

/// O próximo painel que abre algo, para a direita (`fwd`) ou para a esquerda de `from`.
pub fn next_open(v: &[Panel], from: usize, fwd: bool) -> Option<usize> {
    if fwd {
        v.iter().skip(from + 1).position(|p| p.open.is_some()).map(|i| from + 1 + i)
    } else {
        v.iter().take(from).rposition(|p| p.open.is_some())
    }
}

/// Os painéis da página do jogo: só o que serve num hub. Plataforma sempre; saves,
/// controle e conquistas só quando há algo para abrir.
pub fn details(g: &Game) -> Vec<Panel> {
    let store = match &g.launch {
        Launch::Emulator { emulator, .. } => emulator_name(emulator),
        _ => g.source.label().to_string(),
    };
    let plat = match g.platform.key() {
        "pc" => "PC".to_string(),
        "switch" if g.extra("title_id").is_some_and(|t| t.starts_with("04")) => "Nintendo Switch 2".to_string(),
        _ => g.platform.label().to_string(),
    };
    let mut v = vec![panel("Plataforma", plat, store, None)];
    let mut extra = |list: Vec<Panel>| v.extend(list.into_iter().find(|p| p.open.is_some() && p.cap != "Pasta do jogo"));
    extra(saves(g));
    extra(controller(g));
    if appid(g).is_some() {
        extra(achievements(g));
    }
    v
}

/// O "sobre" do jogo: descrição e linhas (rótulo, valor). O que vem da rede chega depois.
pub fn about(g: &Game) -> (String, Vec<(&'static str, String)>) {
    let info = prism_library::info::get(g, true).unwrap_or_default();
    let mut rows = vec![("Desenvolvedora", info.developer)];
    if rows[0].1 != info.publisher {
        rows.push(("Publicadora", info.publisher));
    }
    rows.push(("Lançamento", info.released));
    rows.push(("Gênero", info.genres));
    rows.push(("Tamanho", g.size.map(size_text).unwrap_or_default()));
    rows.push(("Engine", g.engine.clone().unwrap_or_default()));
    rows.retain(|r| !r.1.is_empty());
    let mut text = info.about;
    if text.chars().count() > 300 {
        text = text.chars().take(300).collect::<String>();
        text.truncate(text.rfind(' ').unwrap_or(text.len()));
        text.push('…');
    }
    (text, rows)
}

fn size_text(bytes: u64) -> String {
    let gb = bytes as f64 / (1u64 << 30) as f64;
    if gb >= 1.0 {
        format!("{gb:.1} GB").replace('.', ",")
    } else {
        format!("{} MB", (bytes >> 20).max(1))
    }
}

fn emulator_name(id: &str) -> String {
    prism_library::emu::profile(id).map_or_else(|| id.to_string(), |p| p.name.clone())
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
            emulator_name(emulator),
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
        return vec![panel("Controle", emulator_name(emulator), "O mapeamento fica nas configurações do emulador", Some(exe.display().to_string()))];
    }
    vec![
        panel("Controle", "Do próprio jogo", "O jogo usa o layout dele. Para remapear, adicione-o à Steam e use o Steam Input", None),
        panel("No hub", "Configurações", "Troca de A e B e teclas em Configurações › Controles", None),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_variants_drop_symbols_and_short() {
        assert_eq!(name_variants("Portal 2™"), vec!["Portal 2".to_string(), "Portal2".to_string()]);
        assert!(name_variants("Q:").is_empty());
    }

    #[test]
    fn focus_skips_panels_without_action() {
        let v = vec![panel("a", "", "", None), panel("b", "", "", Some("x".into())), panel("c", "", "", None), panel("d", "", "", Some("y".into()))];
        assert_eq!(first_open(&v), Some(1));
        assert_eq!(next_open(&v, 1, true), Some(3));
        assert_eq!(next_open(&v, 3, false), Some(1));
        assert_eq!(next_open(&v, 1, false), None);
        assert_eq!(first_open(&v[..1]), None);
    }
}
