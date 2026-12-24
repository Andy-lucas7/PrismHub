//! API principal para a UI: abrir do snapshot na hora, atualizar em segundo plano, unir
//! duplicatas, buscar, montar o menu de adicionar e escolher jogos de dentro das fontes.

use crate::config::{Config, RomDir};
use crate::hubs::Hub;
use crate::menu::{self, AddMenu, BrowseTarget, Candidate};
use crate::model::{Art, Game, GameId, Launch, Platform, SourceKind};
use crate::search;
use crate::sources::{self, loose, Source};
use crate::store::{self, Snapshot, SourceSnap};
use crate::util::fsx;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Resultado de uma atualização.
#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    /// Fontes relidas (a impressão digital mudou).
    pub rescanned: Vec<String>,
    /// Fontes que não mudaram (reaproveitadas do snapshot).
    pub unchanged: Vec<String>,
    /// Fontes que sumiram (cliente desinstalado).
    pub removed: Vec<String>,
    /// Fontes que falharam (pânico isolado).
    pub failed: Vec<String>,
    pub fingerprint_ms: f64,
    pub scan_ms: f64,
    pub total_ms: f64,
    pub games: usize,
}

pub struct Library {
    path: PathBuf,
    snap: Snapshot,
    view: Vec<Game>,
    idx: Vec<search::Entry>,
}

impl Library {
    /// Abre a biblioteca a partir do snapshot em `dir` (cria vazia se não houver).
    /// Não varre nada: chame `refresh` depois, de preferência numa thread.
    pub fn open(dir: &Path) -> Library {
        let path = dir.join("library.bin");
        let snap = store::load(&path).unwrap_or_else(|| {
            // Arquivo que esta versão não sabe ler: guardar antes que o scan grave por cima.
            if path.exists() {
                let bak = path.with_extension("bin.ilegivel.bak");
                if !bak.exists() {
                    let _ = std::fs::copy(&path, &bak);
                }
            }
            Default::default()
        });
        if let Some(d) = snap.emu_discovery.clone() {
            crate::emu::seed_discovery(d);
        }
        let mut l = Library { path, snap, view: Vec::new(), idx: Vec::new() };
        l.rebuild();
        l
    }

    /// Há um arquivo de biblioteca que não dá para ler (ele vai ser refeito; a cópia fica ao lado).
    pub fn unreadable(dir: &Path) -> bool {
        let path = dir.join("library.bin");
        path.exists() && store::load(&path).is_none()
    }

    /// Pasta padrão de dados (`%LOCALAPPDATA%\PrismHub`).
    pub fn default_dir() -> PathBuf {
        fsx::env_dir("LOCALAPPDATA").or_else(|| fsx::env_dir("HOME").map(|h| h.join(".local/share"))).unwrap_or_default().join("PrismHub")
    }

    pub fn config(&self) -> &Config {
        &self.snap.config
    }

    /// Troca a configuração. O próximo `refresh` relê só as fontes afetadas.
    pub fn set_config(&mut self, cfg: Config) {
        self.snap.config = cfg;
        self.rebuild();
    }

    /// Jogos da biblioteca, já unidos e ordenados por título.
    pub fn games(&self) -> &[Game] {
        &self.view
    }

    pub fn game(&self, id: &str) -> Option<&Game> {
        self.view.iter().find(|g| g.id == id || g.also_in.iter().any(|a| a == id))
    }

    /// Plataformas presentes (para a barra de abas), na ordem: PC primeiro, depois por quantidade.
    pub fn platforms(&self) -> Vec<(Platform, usize)> {
        let mut m: HashMap<Platform, usize> = HashMap::new();
        for g in &self.view {
            *m.entry(g.platform.clone()).or_default() += 1;
        }
        let mut v: Vec<(Platform, usize)> = m.into_iter().collect();
        v.sort_by(|a, b| (b.0 == Platform::Pc).cmp(&(a.0 == Platform::Pc)).then(b.1.cmp(&a.1)).then(a.0.label().cmp(b.0.label())));
        v
    }

    /// Busca refinada (ver `search`). Devolve os jogos com a nota, melhor primeiro.
    pub fn search(&self, q: &str) -> Vec<(&Game, u32)> {
        let have: Vec<Platform> = self.platforms().into_iter().map(|(p, _)| p).collect();
        let query = search::parse(q, &have);
        search::run(&query, &self.view, &self.idx).into_iter().map(|h| (&self.view[h.index], h.score)).collect()
    }

    /// Atualiza: impressão digital de todas as fontes em paralelo, rescan só das que mudaram
    /// (também em paralelo), grava o snapshot. Seguro para rodar numa thread de fundo.
    pub fn refresh(&mut self) -> ScanReport {
        self.refresh_with(false)
    }

    /// Como `refresh`, mas relê tudo.
    pub fn rescan_all(&mut self) -> ScanReport {
        self.refresh_with(true)
    }

    fn refresh_with(&mut self, force: bool) -> ScanReport {
        let t0 = Instant::now();
        let cfg = self.snap.config.clone();
        let srcs = sources::all(&cfg);
        let mut rep = ScanReport::default();

        let trace = std::env::var_os("PRISM_TRACE").is_some();
        let fps = crate::par::map(srcs.iter().map(|s| s.as_ref()).collect::<Vec<&dyn Source>>(), |s| {
            let t = Instant::now();
            let r = (s.key(), s.fingerprint(&cfg));
            if trace {
                eprintln!("  fp {:<20} {:>8.1} ms", r.0, t.elapsed().as_secs_f64() * 1000.0);
            }
            r
        });
        rep.fingerprint_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let old: HashMap<String, SourceSnap> = std::mem::take(&mut self.snap.sources).into_iter().map(|s| (s.key.clone(), s)).collect();
        let mut todo: Vec<(&dyn Source, u64)> = Vec::new();
        let mut keep: Vec<SourceSnap> = Vec::new();
        for (s, fp) in srcs.iter().zip(fps) {
            let Some((key, fp)) = fp else {
                rep.failed.push(s.key());
                continue;
            };
            match old.get(&key) {
                Some(o) if o.fingerprint == fp && !force => {
                    rep.unchanged.push(key);
                    keep.push(o.clone());
                }
                _ => todo.push((s.as_ref(), fp)),
            }
        }
        let t1 = Instant::now();
        let scanned = crate::par::map(todo.clone(), |(s, fp)| {
            let t = Instant::now();
            let games = s.scan(&cfg);
            SourceSnap { key: s.key(), fingerprint: fp, games, scan_us: t.elapsed().as_micros() as u64 }
        });
        rep.scan_ms = t1.elapsed().as_secs_f64() * 1000.0;
        for ((s, _), r) in todo.iter().zip(scanned) {
            match r {
                Some(snap) => {
                    rep.rescanned.push(snap.key.clone());
                    keep.push(snap);
                }
                None => {
                    // falhou: mantém o que havia antes, se havia
                    rep.failed.push(s.key());
                    if let Some(o) = old.get(&s.key()) {
                        keep.push(o.clone());
                    }
                }
            }
        }
        let live: HashSet<String> = keep.iter().map(|s| s.key.clone()).collect();
        rep.removed = old.keys().filter(|k| !live.contains(*k)).cloned().collect();
        keep.sort_by(|a, b| a.key.cmp(&b.key));
        self.snap.sources = keep;
        self.snap.emu_discovery = crate::emu::current_discovery();
        self.rebuild();
        let _ = self.save();
        rep.games = self.view.len();
        rep.total_ms = t0.elapsed().as_secs_f64() * 1000.0;
        rep
    }

    pub fn save(&self) -> std::io::Result<()> {
        store::save(&self.path, &self.snap)
    }

    /// Detalhes por fonte do último scan (chave, jogos, tempo em ms).
    pub fn source_stats(&self) -> Vec<(String, usize, f64)> {
        self.snap.sources.iter().map(|s| (s.key.clone(), s.games.len(), s.scan_us as f64 / 1000.0)).collect()
    }

    // ---------- visão unida ----------

    fn accepted(&self, g: &Game) -> bool {
        match g.source {
            SourceKind::Loose => g.confidence >= self.snap.config.auto_min || self.snap.accepted.contains(&g.id),
            _ => true,
        }
    }

    fn rebuild(&mut self) {
        let hidden: HashSet<&str> = self.snap.hidden.iter().map(String::as_str).collect();
        let mut all: Vec<Game> = self
            .snap
            .sources
            .iter()
            .flat_map(|s| s.games.iter())
            .filter(|g| !crate::sources::common::non_game_title(&g.title))
            .chain(self.snap.manual.iter())
            .filter(|g| !hidden.contains(g.id.as_str()) && self.accepted(g))
            .cloned()
            .collect();
        if !self.snap.titles.is_empty() {
            let titles: HashMap<&str, &str> = self.snap.titles.iter().map(|(id, t)| (id.as_str(), t.as_str())).collect();
            for g in &mut all {
                if let Some(t) = titles.get(g.id.as_str()) {
                    g.title = t.to_string();
                    g.group = crate::text::group_key(t);
                }
            }
        }
        self.view = merge(&mut all);
        if !self.snap.art.is_empty() {
            let by_id: HashMap<&str, &crate::art::ArtEntry> = self.snap.art.iter().map(|e| (e.id.as_str(), e)).collect();
            for g in &mut self.view {
                let e = by_id.get(g.id.as_str()).or_else(|| g.also_in.iter().find_map(|a| by_id.get(a.as_str())));
                if let Some(e) = e {
                    let e = (*e).clone();
                    crate::art::apply(g, &e);
                }
            }
        }
        self.view.sort_by(|a, b| crate::text::fold(&a.title).cmp(&crate::text::fold(&b.title)));
        self.idx = self.view.iter().map(search::index).collect();
    }

    // ---------- adicionar / esconder ----------

    /// Menu de adicionar, organizado por seções. Barato: usa o que o último scan achou.
    pub fn add_menu(&self) -> AddMenu {
        menu::build(self)
    }

    pub(crate) fn snapshot(&self) -> &Snapshot {
        &self.snap
    }

    pub(crate) fn in_library(&self, id: &str) -> bool {
        self.view.iter().any(|g| g.id == id || g.also_in.iter().any(|a| a == id))
    }

    /// O jogo já está na biblioteca por outro caminho (mesmo exe, mesma ROM ou mesma pasta)?
    pub(crate) fn covers(&self, g: &Game) -> bool {
        let target = |g: &Game| match &g.launch {
            Launch::Exe { path, .. } => Some(fsx::norm_path(path)),
            Launch::Emulator { rom, .. } => Some(fsx::norm_path(rom)),
            _ => None,
        };
        let (t, d) = (target(g), g.install_dir.as_ref().map(|d| fsx::norm_path(d)));
        self.view.iter().any(|o| {
            if t.is_some() && target(o) == t {
                return true;
            }
            match (&d, o.install_dir.as_ref().map(|x| fsx::norm_path(x))) {
                (Some(d), Some(od)) if !matches!(g.launch, Launch::Emulator { .. }) && od.matches('/').count() >= 1 => {
                    *d == od || d.starts_with(&(od.clone() + "/")) || od.starts_with(&(d.clone() + "/"))
                }
                _ => false,
            }
        })
    }

    /// Lista o que dá para escolher dentro de uma fonte, hub, emulador ou pasta.
    pub fn browse(&self, target: &BrowseTarget) -> Vec<Candidate> {
        menu::browse(self, target)
    }

    /// Adiciona candidatos escolhidos no `browse` (pelo id do jogo).
    pub fn add(&mut self, picked: &[Candidate]) {
        for c in picked {
            let id = c.game.id.clone();
            self.snap.hidden.retain(|h| *h != id);
            let from_scan = self.snap.sources.iter().any(|s| s.games.iter().any(|g| g.id == id));
            if from_scan {
                if c.game.source == SourceKind::Loose && !self.snap.accepted.contains(&id) {
                    self.snap.accepted.push(id);
                }
            } else if !self.snap.manual.iter().any(|g| g.id == id) {
                self.snap.manual.push(c.game.clone());
            }
        }
        self.rebuild();
        let _ = self.save();
    }

    /// Adiciona um exe escolhido à mão. A pasta é analisada para achar título, engine e o exe
    /// certo (se o usuário apontar o `-Shipping.exe`, por exemplo).
    pub fn add_exe(&mut self, exe: &Path, title: Option<&str>) -> Game {
        let dir = exe.parent().unwrap_or(exe).to_path_buf();
        let analysis = loose::analyze_dir(&dir, title).map(|(_, a)| a).unwrap_or_default();
        let t = title.map(str::to_string).or_else(|| analysis.port.map(|(t, _)| t.to_string())).unwrap_or_else(|| {
            let generic = matches!(fsx::name_lower(&dir).as_str(), "bin" | "x64" | "win64" | "binaries" | "game");
            if generic {
                analysis.product.clone().unwrap_or_else(|| crate::text::clean_title(&fsx::stem(exe)))
            } else {
                crate::text::clean_title(&fsx::dir_name(&dir))
            }
        });
        let mut g = Game::new(
            format!("manual:{}", fsx::norm_path(exe)),
            t,
            SourceKind::Manual,
            Platform::Pc,
            Launch::Exe { path: exe.to_path_buf(), args: vec![], cwd: Some(dir.clone()) },
        );
        g.engine = analysis.engine.map(str::to_string);
        g.signals = analysis.signals;
        g.art.icon = Some(exe.to_path_buf());
        g.install_dir = Some(dir);
        self.push_manual(g.clone());
        g
    }

    /// Adiciona uma ROM avulsa com o emulador escolhido (ou o primeiro instalado que aceita a extensão).
    pub fn add_rom(&mut self, rom: &Path, emulator: Option<&str>) -> Option<Game> {
        let ext = fsx::ext_lower(rom);
        let inst = crate::emu::installed(&self.snap.config);
        let (p, exe) = inst.into_iter().find(|(p, _)| emulator.map_or_else(|| (!p.switch2_only || ext == "nup") && p.ext.iter().any(|e| *e == ext), |id| p.id == id))?;
        let mut platform = p.platforms().first().cloned().unwrap_or(Platform::Other(p.name.clone()));
        let mut title = crate::text::clean_title(&fsx::stem(rom));
        if platform == Platform::Switch {
            (title, platform) = crate::emu::switch_rom(rom);
        }
        let mut e = crate::emu::RomEntry::new(title, rom.to_path_buf(), platform);
        e.size = std::fs::metadata(rom).ok().map(|m| m.len());
        let mut g = e.into_game(p, &exe);
        g.source = SourceKind::Manual;
        g.id = format!("manual:{}", fsx::norm_path(rom));
        self.push_manual(g.clone());
        Some(g)
    }

    /// Adiciona um atalho de protocolo (ex.: `steam://`, `com.epicgames.launcher://`, `heroic://`).
    pub fn add_uri(&mut self, title: &str, uri: &str) -> Game {
        let g = Game::new(format!("manual:{uri}"), title, SourceKind::Manual, Platform::Pc, Launch::Uri(uri.to_string()));
        self.push_manual(g.clone());
        g
    }

    /// Registra uma pasta de ROMs (vale para todos os emuladores que aceitam os arquivos dela,
    /// ou só para `emulator`). Os jogos entram no próximo `refresh`.
    pub fn add_rom_folder(&mut self, path: &Path, platform: Option<Platform>, emulator: Option<String>) {
        let d = RomDir { path: path.to_path_buf(), platform, emulator };
        if !self.snap.config.rom_dirs.contains(&d) {
            self.snap.config.rom_dirs.push(d);
        }
        let _ = self.save();
    }

    /// Registra uma pasta de jogos avulsos (cada subpasta vira candidato).
    pub fn add_game_folder(&mut self, path: &Path) {
        if !self.snap.config.game_dirs.iter().any(|p| fsx::norm_path(p) == fsx::norm_path(path)) {
            self.snap.config.game_dirs.push(path.to_path_buf());
        }
        let _ = self.save();
    }

    /// Aponta o exe de um emulador que a descoberta não achou.
    pub fn set_emulator_exe(&mut self, emulator: &str, exe: &Path) {
        self.snap.config.emulator_exes.retain(|(id, _)| id != emulator);
        self.snap.config.emulator_exes.push((emulator.to_string(), exe.to_path_buf()));
        let _ = self.save();
    }

    /// Esconde um jogo (some da biblioteca e não volta no próximo scan).
    pub fn hide(&mut self, id: &str) {
        for i in self.merged_ids(id) {
            if !self.snap.hidden.contains(&i) {
                self.snap.hidden.push(i.clone());
            }
            self.snap.manual.retain(|g| g.id != i);
            self.snap.accepted.retain(|a| *a != i);
        }
        self.rebuild();
        let _ = self.save();
    }

    /// Renomeia (vale para jogos de qualquer fonte e continua valendo depois de um scan). O nome
    /// vai para todas as cópias unidas no card, senão a da outra loja voltaria a aparecer sozinha.
    pub fn rename(&mut self, id: &str, title: &str) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        for i in self.merged_ids(id) {
            self.snap.titles.retain(|(k, _)| *k != i);
            self.snap.titles.push((i, title.to_string()));
        }
        self.rebuild();
        let _ = self.save();
    }

    /// O jogo e as cópias dele que a união juntou no mesmo card.
    fn merged_ids(&self, id: &str) -> Vec<GameId> {
        match self.game(id) {
            Some(g) => std::iter::once(g.id.clone()).chain(g.also_in.iter().cloned()).collect(),
            None => vec![id.to_string()],
        }
    }

    /// Troca o arquivo que o jogo abre (exe, atalho ou ROM). Vira cópia manual, que ganha da
    /// original na união: o jogo passa a abrir pelo arquivo escolhido, não mais pela loja.
    pub fn set_location(&mut self, id: &str, file: &Path) {
        let Some(id) = self.game(id).map(|g| g.id.clone()) else { return };
        // O registro cru, sem a arte e o nome aplicados por cima (esses continuam valendo pelo id).
        let raw = self.snap.manual.iter().chain(self.snap.sources.iter().flat_map(|s| s.games.iter())).find(|g| g.id == id);
        let Some(mut g) = raw.cloned() else { return };
        g.source = SourceKind::Manual;
        let dir = file.parent().map(Path::to_path_buf);
        g.launch = match g.launch {
            Launch::Emulator { emulator, exe, mut args, rom } => {
                let old = rom.to_string_lossy().into_owned();
                let new = file.to_string_lossy().into_owned();
                for a in &mut args {
                    *a = a.replace(&old, &new);
                }
                Launch::Emulator { emulator, exe, args, rom: file.to_path_buf() }
            }
            Launch::Exe { args, .. } => Launch::Exe { path: file.to_path_buf(), args, cwd: dir.clone() },
            _ => Launch::Exe { path: file.to_path_buf(), args: Vec::new(), cwd: dir.clone() },
        };
        g.install_dir = dir;
        g.also_in.clear();
        self.snap.manual.retain(|m| m.id != g.id);
        self.snap.manual.push(g);
        self.rebuild();
        let _ = self.save();
    }

    // ---------- arte ----------

    /// Pasta da arte baixada e dos ícones extraídos.
    pub fn art_dir(&self) -> PathBuf {
        self.path.parent().map(|d| d.join("art")).unwrap_or_else(|| PathBuf::from("art"))
    }

    fn art_entry(&mut self, id: &str) -> &mut crate::art::ArtEntry {
        if let Some(i) = self.snap.art.iter().position(|e| e.id == id) {
            return &mut self.snap.art[i];
        }
        self.snap.art.push(crate::art::ArtEntry { id: id.to_string(), ..Default::default() });
        self.snap.art.last_mut().expect("acabou de entrar")
    }

    /// Ícone de cada exe em 256 px (PNG em cache) para os jogos sem ícone utilizável. É a reserva
    /// imediata, sem rede: todo jogo de PC tem uma imagem antes da capa online chegar.
    /// Devolve quantos ícones novos entraram.
    pub fn fetch_icons(&mut self) -> usize {
        let dir = self.art_dir();
        let jobs: Vec<(String, PathBuf)> = self
            .view
            .iter()
            .filter(|g| !g.art.icon.as_ref().is_some_and(|p| crate::art::is_image(p) && p.is_file()))
            .filter_map(|g| {
                let from_art = g.art.icon.clone().filter(|p| {
                    let e = fsx::ext_lower(p);
                    (e == "exe" || e == "ico") && p.is_file()
                });
                let exe = from_art.or_else(|| match &g.launch {
                    Launch::Exe { path, .. } if fsx::ext_lower(path) == "exe" => Some(path.clone()),
                    _ => None,
                })?;
                Some((g.id.clone(), exe))
            })
            .collect();
        if jobs.is_empty() {
            return 0;
        }
        let found = crate::par::map(jobs, |(id, exe)| crate::art::icon::exe_icon(&exe, &dir).map(|p| (id, p)));
        let mut n = 0;
        for (id, png) in found.into_iter().flatten().flatten() {
            self.art_entry(&id).auto.icon = Some(png);
            n += 1;
        }
        if n > 0 {
            self.rebuild();
            let _ = self.save();
        }
        n
    }

    /// Jogos que ainda precisam de arte online (sem capa nem fundo, ou sem logo), fora os que
    /// já foram buscados ou que falharam há menos de 24 h.
    pub fn art_missing(&self) -> Vec<GameId> {
        let now = crate::art::now_secs();
        self.view
            .iter()
            .filter(|g| {
                let need = crate::art::Need::of_game(g);
                (need.cover || need.hero) && !matches!(g.platform, Platform::Other(_))
            })
            .filter(|g| match self.snap.art.iter().find(|e| e.id == g.id) {
                // Concluído só com logo (sem capa nem fundo online) e arte local fraca: tenta de novo.
                // Capa automática antiga, sem marcador (`.clean`/`.printed`): baixa de novo e marca,
                // como o Android faz com as capas sem marcador.
                Some(e) if e.online == crate::art::OnlineState::Done => {
                    !(e.auto.cover.is_some() || e.auto.hero.is_some() || e.auto.wide.is_some())
                        || crate::art::Need::of_game(g).cover
                }
                Some(e) => match e.online {
                    crate::art::OnlineState::Miss(t) => now.saturating_sub(t) > crate::art::MISS_RETRY_SECS,
                    _ => true,
                },
                None => true,
            })
            .map(|g| g.id.clone())
            .collect()
    }

    /// Confere pela imagem (OCR) as capas baixadas cujo marcador ainda não foi verificado.
    /// Devolve quantas mudaram de decisão, para a tela redesenhar.
    pub fn verify_covers(&mut self) -> usize {
        let dir = self.art_dir();
        let jobs: Vec<(PathBuf, String, bool)> = self
            .view
            .iter()
            .filter_map(|g| {
                let c = g.art.cover.clone()?;
                let own = c.starts_with(&dir) && crate::art::is_image(&c);
                (own && crate::art::cover_needs_check(&c)).then(|| (c.clone(), g.title.clone(), crate::art::cover_is_clean(&c)))
            })
            .collect();
        let n = jobs.len();
        if n == 0 {
            return 0;
        }
        let results = crate::par::map(jobs, |(c, title, was)| {
            crate::art::verify_cover(&c, &title);
            crate::art::cover_is_clean(&c) != was
        });
        results.into_iter().flatten().filter(|&b| b).count()
    }

    /// Busca capa, fundo e logo online para até `budget` jogos sem arte (em paralelo).
    /// Devolve quantos ganharam alguma imagem. Respeita `Config::online_art`.
    pub fn fetch_online_art(&mut self, budget: usize) -> usize {
        if !self.snap.config.online_art {
            return 0;
        }
        let ids: Vec<GameId> = self.art_missing().into_iter().take(budget).collect();
        let jobs: Vec<(Game, crate::art::Need)> = ids.iter().filter_map(|id| self.game(id).map(|g| (g.clone(), crate::art::Need::of_game(&g)))).collect();
        if jobs.is_empty() {
            return 0;
        }
        let dir = self.art_dir();
        let key = self.snap.config.steamgriddb_key.clone();
        let results = crate::par::map(jobs, |(g, need)| {
            let (art, online) = crate::art::fetch_auto(&g, need, &dir, key.as_deref());
            (g.id, art, online)
        });
        let mut n = 0;
        for (id, art, online) in results.into_iter().flatten() {
            let found = art.cover.is_some() || art.hero.is_some() || art.wide.is_some() || art.logo.is_some();
            if !found && !online {
                continue; // sem rede: tenta de novo na próxima
            }
            let e = self.art_entry(&id);
            for (d, s) in [(&mut e.auto.cover, art.cover), (&mut e.auto.hero, art.hero), (&mut e.auto.wide, art.wide), (&mut e.auto.logo, art.logo)] {
                if s.is_some() {
                    *d = s;
                }
            }
            let main = e.auto.cover.is_some() || e.auto.hero.is_some() || e.auto.wide.is_some();
            e.online = if main { crate::art::OnlineState::Done } else { crate::art::OnlineState::Miss(crate::art::now_secs()) };
            n += usize::from(found);
        }
        self.rebuild();
        let _ = self.save();
        n
    }

    /// Busca manual de arte ("qual jogo é este?"): Steam e, com chave, SteamGridDB.
    pub fn art_search(&self, query: &str) -> Vec<crate::art::ArtMatch> {
        crate::art::online::search(query, self.snap.config.steamgriddb_key.as_deref())
    }

    /// Miniatura de um resultado da busca de arte, no disco.
    pub fn art_thumb(&self, m: &crate::art::ArtMatch) -> Option<PathBuf> {
        m.thumb_url.as_deref().and_then(|u| crate::art::thumb(u, &self.art_dir()))
    }

    /// Aplica o resultado escolhido como arte do usuário (a automática nunca troca).
    /// `false` se nada pôde ser baixado.
    pub fn apply_art(&mut self, id: &str, m: &crate::art::ArtMatch) -> bool {
        let dir = self.art_dir();
        let art = crate::art::fetch_match(m, id, &dir, self.snap.config.steamgriddb_key.as_deref());
        let any = art.cover.is_some() || art.hero.is_some() || art.wide.is_some() || art.logo.is_some() || art.icon.is_some();
        if any {
            let e = self.art_entry(id);
            e.user = art;
            e.online = crate::art::OnlineState::Done;
            self.rebuild();
            let _ = self.save();
        }
        any
    }

    /// Troca uma imagem por um arquivo escolhido à mão (copiado para a pasta de arte).
    pub fn set_art_file(&mut self, id: &str, kind: crate::art::ArtKind, file: &Path) -> bool {
        let dir = self.art_dir();
        let ext = fsx::ext_lower(file);
        let name = format!("user_{:?}_{:016x}_{}.{ext}", kind, crate::art::fnv(id.as_bytes()), crate::art::now_secs()).to_lowercase();
        let out = dir.join(name);
        if std::fs::create_dir_all(&dir).is_err() || std::fs::copy(file, &out).is_err() {
            return false;
        }
        let e = self.art_entry(id);
        let slot = match kind {
            crate::art::ArtKind::Cover => &mut e.user.cover,
            crate::art::ArtKind::Wide => &mut e.user.wide,
            crate::art::ArtKind::Hero => &mut e.user.hero,
            crate::art::ArtKind::Logo => &mut e.user.logo,
            crate::art::ArtKind::Icon => &mut e.user.icon,
        };
        *slot = Some(out);
        self.rebuild();
        let _ = self.save();
        true
    }

    /// Limpa um espaço de arte escolhido à mão (volta o automático só nele).
    pub fn clear_art(&mut self, id: &str, kind: crate::art::ArtKind) {
        if let Some(e) = self.snap.art.iter_mut().find(|e| e.id == id) {
            match kind {
                crate::art::ArtKind::Cover => e.user.cover = None,
                crate::art::ArtKind::Wide => e.user.wide = None,
                crate::art::ArtKind::Hero => e.user.hero = None,
                crate::art::ArtKind::Logo => e.user.logo = None,
                crate::art::ArtKind::Icon => e.user.icon = None,
            }
        }
        self.rebuild();
        let _ = self.save();
    }

    /// Volta para a arte automática (apaga as escolhas do usuário deste jogo).
    pub fn reset_art(&mut self, id: &str) {
        if let Some(e) = self.snap.art.iter_mut().find(|e| e.id == id) {
            e.user = Art::default();
            e.online = crate::art::OnlineState::Never;
        }
        self.rebuild();
        let _ = self.save();
    }

    /// Chave do SteamGridDB (vazia = sem). Jogos que falharam são tentados de novo com ela.
    pub fn set_steamgriddb_key(&mut self, key: Option<String>) {
        self.snap.config.steamgriddb_key = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
        for e in &mut self.snap.art {
            if matches!(e.online, crate::art::OnlineState::Miss(_)) {
                e.online = crate::art::OnlineState::Never;
            }
        }
        let _ = self.save();
    }

    fn push_manual(&mut self, g: Game) {
        self.snap.hidden.retain(|h| *h != g.id);
        self.snap.manual.retain(|m| m.id != g.id);
        self.snap.manual.push(g);
        self.rebuild();
        let _ = self.save();
    }

    /// Jogos de um hub, para importar (não entra sozinho).
    pub fn hub_games(&self, hub: Hub) -> Vec<Candidate> {
        menu::browse(self, &BrowseTarget::Hub(hub))
    }
}

/// Prioridade na união de duplicatas: a loja de verdade ganha do atalho e do exe solto.
fn rank(s: SourceKind) -> u8 {
    match s {
        SourceKind::Manual => 0,
        SourceKind::Steam | SourceKind::Epic | SourceKind::Gog | SourceKind::Xbox | SourceKind::Ea | SourceKind::Ubisoft
        | SourceKind::BattleNet | SourceKind::Amazon | SourceKind::Riot | SourceKind::Rockstar | SourceKind::HoYoPlay => 1,
        SourceKind::Itch => 2,
        SourceKind::Emulator => 3,
        SourceKind::HubImport => 4,
        SourceKind::SteamShortcut => 5,
        SourceKind::Port => 6,
        SourceKind::Loose => 7,
    }
}

/// Une duplicatas:
/// 1. ids iguais (cópia manual substitui a da fonte);
/// 2. exe avulso/atalho/port dentro da pasta de um jogo de loja some (a loja já cobre);
/// 3. mesmo título normalizado na mesma plataforma vira um card só, com `also_in`.
fn merge(all: &mut Vec<Game>) -> Vec<Game> {
    // 1
    let mut by_id: HashMap<String, Game> = HashMap::new();
    for g in all.drain(..) {
        match by_id.get(&g.id) {
            Some(prev) if rank(prev.source) <= rank(g.source) => {}
            _ => {
                by_id.insert(g.id.clone(), g);
            }
        }
    }
    let mut v: Vec<Game> = by_id.into_values().collect();
    v.sort_by(|a, b| rank(a.source).cmp(&rank(b.source)).then(b.confidence.cmp(&a.confidence)).then(a.id.cmp(&b.id)));

    // 2: dono = jogo de fonte mais forte cuja pasta contém (ou está dentro de) a do mais fraco
    let owned: Vec<(String, u8)> = v
        .iter()
        .filter(|g| rank(g.source) <= 5)
        .filter_map(|g| Some((fsx::norm_path(g.install_dir.as_ref()?), rank(g.source))))
        .filter(|(d, _)| d.matches('/').count() >= 1)
        .collect();
    let exe_of = |g: &Game| match &g.launch {
        Launch::Exe { path, .. } => Some(fsx::norm_path(path)),
        _ => None,
    };
    let mut kept: Vec<Game> = Vec::with_capacity(v.len());
    let mut alias: Vec<(usize, String)> = Vec::new();
    for g in v {
        if rank(g.source) >= 5 {
            let dir = g.install_dir.as_ref().map(|d| fsx::norm_path(d));
            let exe = exe_of(&g);
            let my = rank(g.source);
            let covered = owned.iter().position(|(o, r)| {
                *r < my
                    && (dir.as_ref().map_or(false, |d| d == o || d.starts_with(&(o.clone() + "/")) || o.starts_with(&(d.clone() + "/")))
                        || exe.as_ref().map_or(false, |e| e.starts_with(&(o.clone() + "/"))))
            });
            if let Some(i) = covered {
                if std::env::var_os("PRISM_TRACE").is_some() {
                    eprintln!("  une {} -> pasta de {:?}", g.id, owned[i]);
                }
                // acha o dono para registrar o alias
                let od = &owned[i].0;
                if let Some(k) = kept.iter().position(|k| k.install_dir.as_ref().map(|d| fsx::norm_path(d)) == Some(od.clone())) {
                    alias.push((k, g.id.clone()));
                }
                continue;
            }
        }
        kept.push(g);
    }
    for (k, id) in alias {
        kept[k].also_in.push(id);
    }

    // 3
    let mut out: Vec<Game> = Vec::with_capacity(kept.len());
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    for g in kept {
        if g.group.is_empty() {
            out.push(g);
            continue;
        }
        let k = (g.group.clone(), g.platform.key().to_string());
        match seen.get(&k) {
            Some(&i) => {
                let extra = std::iter::once(g.id.clone()).chain(g.also_in.iter().cloned());
                out[i].also_in.extend(extra);
                // arte que falta no principal vem da duplicata
                let a = &mut out[i].art;
                a.cover = a.cover.take().or(g.art.cover);
                a.hero = a.hero.take().or(g.art.hero);
                a.logo = a.logo.take().or(g.art.logo);
                a.wide = a.wide.take().or(g.art.wide);
                a.icon = a.icon.take().or(g.art.icon);
            }
            None => {
                seen.insert(k, out.len());
                out.push(g);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(name: &str) -> Library {
        let dir = std::env::temp_dir().join(format!("prismhub-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let steam = Game::new("steam:1", "Jogo X", SourceKind::Steam, Platform::Pc, Launch::Uri("steam://rungameid/1".into()));
        let epic = Game::new("epic:1", "Jogo X", SourceKind::Epic, Platform::Pc, Launch::Uri("epic://1".into()));
        let mut l = Library::open(&dir);
        l.snap.sources = vec![
            SourceSnap { key: "epic".into(), fingerprint: 1, games: vec![epic], scan_us: 0 },
            SourceSnap { key: "steam".into(), fingerprint: 1, games: vec![steam], scan_us: 0 },
        ];
        l.rebuild();
        l
    }

    #[test]
    fn rename_store_game_keeps_one_card_and_survives_reopen() {
        let mut l = lib("rename");
        assert_eq!(l.games().len(), 1);
        let id = l.games()[0].id.clone();
        l.rename(&id, "Outro nome");
        assert_eq!(l.games().iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Outro nome"]);
        let dir = l.path.parent().unwrap().to_path_buf();
        assert_eq!(Library::open(&dir).games()[0].title, "Outro nome");
        // Desinstalado: o jogo renomeado some junto com a fonte.
        l.snap.sources.clear();
        l.rebuild();
        assert!(l.games().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn set_location_wins_over_the_store_copy() {
        let mut l = lib("local");
        let id = l.games()[0].id.clone();
        l.set_location(&id, Path::new("C:/Jogos/X/x.exe"));
        assert_eq!(l.games().len(), 1);
        assert!(matches!(&l.games()[0].launch, Launch::Exe { path, .. } if path.ends_with("x.exe")));
        let _ = std::fs::remove_dir_all(l.path.parent().unwrap());
    }

    #[test]
    fn snapshot_v3_opens_without_titles() {
        let mut l = lib("v3");
        l.snap.hidden.push("a:b".into());
        l.save().unwrap();
        let mut b = std::fs::read(&l.path).unwrap();
        b[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(b.pop(), Some(0));
        std::fs::write(&l.path, b).unwrap();
        let back = store::load(&l.path).expect("versão 3 ainda abre");
        assert_eq!(back.hidden, l.snap.hidden);
        assert_eq!(back.sources.len(), 2);
        let _ = std::fs::remove_dir_all(l.path.parent().unwrap());
    }
}
