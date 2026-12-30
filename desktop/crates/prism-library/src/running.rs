//! De qual jogo da biblioteca é um programa aberto.

use crate::model::{Game, GameId, Launch};
use crate::util::lnk;
use std::path::Path;

/// Lojas: ficam abertas com o jogo fechado, então nunca são "o jogo" de um atalho.
pub const STORES: [&str; 8] = [
    "steam.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "galaxyclient.exe", "eadesktop.exe",
    "upc.exe", "ubisoftconnect.exe", "battle.net.exe",
];

/// Pastas de uso geral: um atalho para um exe solto nelas não faz delas a pasta do jogo.
const SHARED: [&str; 10] = [
    "desktop", "área de trabalho", "downloads", "documents", "documentos", "games", "jogos",
    "program files", "program files (x86)", "appdata",
];

/// Acompanhantes que moram na pasta do jogo e podem sobrar depois dele: vivos, não dizem que ele está abrindo.
pub fn is_helper(exe: &Path) -> bool {
    let name = fold(&exe.to_string_lossy());
    let name = name.rsplit('\\').next().unwrap_or_default();
    ["crash", "report", "service", "updat", "anticheat", "helper", "webview", "cefprocess"].iter().any(|h| name.contains(h))
}

pub struct Found<'a> {
    pub game: &'a Game,
    /// Achado pelo programa que o atalho abre: outro da mesma pasta ainda pode tomar o lugar dele.
    pub launcher: bool,
}

/// O que um atalho cadastrado como jogo abre.
struct Link {
    id: GameId,
    exe: String,
    dir: Option<String>,
}

/// Os atalhos são lidos uma vez, ao receber a biblioteca.
#[derive(Default)]
pub struct Matcher {
    links: Vec<Link>,
}

impl Matcher {
    pub fn new(games: &[Game]) -> Self {
        Self::from_targets(games.iter().filter_map(|g| match &g.launch {
            Launch::Exe { path, .. } if is_lnk(path) => Some((g.id.clone(), lnk::read(path)?.target?.to_string_lossy().into_owned())),
            _ => None,
        }))
    }

    fn from_targets(targets: impl Iterator<Item = (GameId, String)>) -> Self {
        let links = targets
            .filter_map(|(id, target)| {
                let exe = fold(&target);
                let (dir, name) = exe.rsplit_once('\\')?;
                // Atalho para a loja ou para o Windows (cmd, explorer) não diz qual programa é o jogo.
                if STORES.contains(&name) || dir.split('\\').any(|p| p == "windows") {
                    return None;
                }
                // Só o disco (sem `\`) ou pasta de uso geral não é a pasta do jogo.
                let own = dir.rsplit_once('\\').is_some_and(|(_, last)| !SHARED.contains(&last));
                let dir = own.then(|| dir.to_owned());
                Some(Link { id, exe, dir })
            })
            .collect();
        Self { links }
    }

    /// `recent`: últimos jogos abertos pelo hub. `family`: pacote da Store do processo, se for um.
    pub fn find<'a>(&self, games: &'a [Game], recent: &[GameId], exe: &Path, family: Option<&str>) -> Option<Found<'a>> {
        let exe = fold(&exe.to_string_lossy());
        let is = |p: &Path| fold(&p.to_string_lossy()) == exe;
        let found = |game| Found { game, launcher: false };
        if let Some(g) = games.iter().find(|g| matches!(&g.launch, Launch::Exe { path, .. } if is(path))) {
            return Some(found(g));
        }
        let game = |id: &GameId| games.iter().find(|g| &g.id == id);
        if let Some(l) = self.links.iter().find(|l| l.exe == exe) {
            if let Some(g) = game(&l.id) {
                return Some(Found { game: g, launcher: l.dir.is_some() });
            }
        }
        // Emulador: o último jogo aberto por esse emulador.
        if let Some(g) = recent.iter().filter_map(game).find(|g| matches!(&g.launch, Launch::Emulator { exe: x, .. } if is(x))) {
            return Some(found(g));
        }
        // Store/Xbox: o processo roda de dentro de WindowsApps, longe da pasta de instalação.
        if let Some(family) = family {
            let same = |g: &&Game| matches!(&g.launch, Launch::Appx { aumid } if aumid.split('!').next().is_some_and(|f| f.eq_ignore_ascii_case(family)));
            if let Some(g) = games.iter().find(same) {
                return Some(found(g));
            }
        }
        // Loja (Steam, Epic...) ou atalho: exe dentro da pasta do jogo; vence a mais funda.
        let installs = games
            .iter()
            // A pasta de um jogo cadastrado por atalho é a do atalho (a área de trabalho, por exemplo).
            .filter(|g| !matches!(&g.launch, Launch::Exe { path, .. } if is_lnk(path)))
            .filter_map(|g| Some((fold(&g.install_dir.as_ref()?.to_string_lossy()), g)));
        let linked = self.links.iter().filter_map(|l| Some((l.dir.clone()?, game(&l.id)?)));
        installs
            .chain(linked)
            .filter(|(dir, _)| inside(&exe, dir))
            .max_by_key(|(dir, _)| dir.len())
            .map(|(_, g)| found(g))
    }
}

fn is_lnk(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

/// Caminho comparável: o Windows ignora maiúsculas e aceita as duas barras.
fn fold(p: &str) -> String {
    p.chars().flat_map(char::to_lowercase).map(|c| if c == '/' { '\\' } else { c }).collect()
}

/// `exe` está dentro de `dir` (já dobrados): "Portal" não vale para "Portal 2".
fn inside(exe: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('\\');
    !dir.is_empty() && exe.strip_prefix(dir).is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, SourceKind};
    use std::path::PathBuf;

    fn game(id: &str, launch: Launch, dir: Option<&str>) -> Game {
        let mut g = Game::new(id.to_string(), id, SourceKind::Manual, Platform::Pc, launch);
        g.install_dir = dir.map(PathBuf::from);
        g
    }

    fn exe(path: &str) -> Launch {
        Launch::Exe { path: path.into(), args: vec![], cwd: None }
    }

    fn id(m: &Matcher, games: &[Game], path: &str, family: Option<&str>) -> Option<(String, bool)> {
        m.find(games, &[], Path::new(path), family).map(|f| (f.game.id.to_string(), f.launcher))
    }

    #[test]
    fn install_dir_matches_whole_folder_only() {
        let inside = |e: &str, d: &str| super::inside(&fold(e), &fold(d));
        assert!(inside(r"d:\jogos\portal\hl2.exe", r"d:\jogos\portal"));
        assert!(inside(r"D:\Jogos\Portal\bin\hl2.exe", r"d:/jogos/portal\"));
        assert!(!inside(r"d:\jogos\portal 2\portal2.exe", r"d:\jogos\portal"));
        assert!(!inside(r"d:\jogos", r"d:\jogos\portal"));
        assert!(!inside(r"d:\jogos\x.exe", ""));
    }

    /// O caso real: o jogo é um atalho na área de trabalho para um lançador, e quem fica na tela é
    /// outro exe da pasta do lançador.
    #[test]
    fn a_shortcut_game_is_the_program_it_opens() {
        let games = [game("gta", exe(r"C:\Users\x\Desktop\V.lnk"), Some(r"C:\Users\x\Desktop"))];
        let m = Matcher::from_targets([("gta".into(), r"C:\Users\x\Downloads\vodka\vodka-launcher.exe".to_string())].into_iter());
        assert_eq!(id(&m, &games, r"c:\users\x\downloads\vodka\vodka-launcher.exe", None), Some(("gta".into(), true)));
        assert_eq!(id(&m, &games, r"C:\Users\x\Downloads\vodka\vodka.exe", None), Some(("gta".into(), false)));
        assert_eq!(id(&m, &games, r"C:\Users\x\Desktop\outro.exe", None), None);
    }

    #[test]
    fn a_shortcut_never_claims_a_shared_folder_or_a_store() {
        let games = [game("a", exe(r"C:\a.lnk"), None), game("b", exe(r"C:\b.lnk"), None), game("c", exe(r"C:\c.lnk"), None)];
        let targets = [("a", r"C:\Users\x\Downloads\a.exe"), ("b", r"C:\Program Files (x86)\Steam\Steam.exe"), ("c", r"C:\Windows\System32\cmd.exe")];
        let m = Matcher::from_targets(targets.iter().map(|(i, t)| (i.to_string().into(), t.to_string())));
        assert_eq!(id(&m, &games, r"C:\Users\x\Downloads\a.exe", None), Some(("a".into(), false)));
        assert_eq!(id(&m, &games, r"C:\Users\x\Downloads\setup.exe", None), None);
        assert_eq!(id(&m, &games, r"C:\Program Files (x86)\Steam\Steam.exe", None), None);
        assert_eq!(id(&m, &games, r"C:\Windows\System32\cmd.exe", None), None);
    }

    #[test]
    fn leftovers_beside_a_game_are_not_the_game() {
        assert!(is_helper(Path::new(r"D:\Jogos\X\UnityCrashHandler64.exe")));
        assert!(is_helper(Path::new("d:/jogos/x/GameService.exe")));
        assert!(!is_helper(Path::new(r"D:\Services\X\game.exe")));
    }

    #[test]
    fn a_store_game_is_known_by_its_package() {
        let launch = Launch::Appx { aumid: "Microsoft.MinecraftUWP_8wekyb3d8bbwe!Game".into() };
        let games = [game("mc", launch, Some(r"E:\XboxGames\Minecraft\Content"))];
        let path = r"C:\Program Files\WindowsApps\Microsoft.MinecraftUWP_1.0_x64__8wekyb3d8bbwe\Minecraft.Windows.exe";
        let m = Matcher::new(&games);
        assert_eq!(id(&m, &games, path, Some("Microsoft.MinecraftUWP_8wekyb3d8bbwe")), Some(("mc".into(), false)));
        assert_eq!(id(&m, &games, path, None), None);
    }
}
