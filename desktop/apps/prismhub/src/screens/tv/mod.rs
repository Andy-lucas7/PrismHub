//! Modo tela (TV/monitor, de longe), fiel ao canvas "Console · Destaque":
//! arte do jogo em foco no fundo, fileira de ícones no topo (o focado cresce e mostra o nome),
//! logo + Jogar/★/⋯ embaixo à esquerda, página do jogo que se expande do canto, painel Home
//! de vidro e splash com a grade de luzes ao abrir um jogo.

pub mod paint;
pub mod sections;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use prism_library::{Game, GameId, Launch, SourceKind};
use prism_ui::input::{InputRouter, NavAction};
use prism_ui::motion::{CubicBezier, Ease, Spring};
use prism_ui::tokens::SpringSpec;
use prism_ui::Direction;

use paint::{rgb, white, Anchor, Painter, BODY_FONT as BODY, HEAD_FONT as HEAD, SYMBOL_FONT as SYM, R};

/// O que a tela pede ao app.
pub enum TvRequest {
    Launch(Game),
    /// Abre o painel PrismHub (o menu único de todos os estilos).
    Menu,
    /// Configurações (as do modo portátil, que abrem por cima de qualquer modo).
    Settings,
    /// Ação da aba Editar dos detalhes (posição em `edit::actions`).
    EditAction(Game, usize),
    /// Busca global.
    Search,
    /// Favoritar ou desfavoritar o jogo (o app guarda nas preferências, que valem para todos os estilos).
    Fav(GameId),
    /// Próximo estilo da biblioteca (com transição).
    Style,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    Row,
    Buttons,
    /// Linha do topo: gato (0), abas (1..=n) e botão de estilo (n + 1), em `hf`.
    Header,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Hit {
    Tile(usize),
    Tab(usize),
    Play,
    Fav,
    More,
    Collapse,
    Style,
    Store,
    Section(usize),
    /// Painel de uma seção da página com ação (abrir pasta, página da loja, configuração).
    Panel(usize),
    HomeLogo,
    HomeScrim,
    CancelSplash,
}

/// Margem esquerda/direita comum do cabeçalho, da fileira e do bloco do jogo (alinhados na vertical).
const EDGE: f32 = 56.0;
/// Chave da aba Favoritos.
const FAV_KEY: &str = "*fav";
const SECTIONS: [&str; 6] = ["Visão geral", "Conquistas", "Saves", "Controle", "Opções de início", "Editar"];
const EDIT_SECTION: usize = 5;
/// Alcance do puxão das luzes (fração da grade).
const LIGHT_RANGE: f32 = 0.48;
const SPLASH_SECS: f32 = 2.6;
/// Mola da luz que segue o dedo/analógico (a mesma do easter egg do Android: k = 90, ζ = 0,72).
const LIGHT_SPRING: SpringSpec = SpringSpec { stiffness: 90.0, damping: 13.66, mass: 1.0 };

struct Splash {
    title: String,
    subtitle: String,
    t: f32,
    /// `true` = abertura do app (procurando jogos): fica até a biblioteca chegar.
    boot: bool,
}

pub struct TvScreen {
    games: Vec<Game>,
    /// Índices de `games` visíveis na aba atual.
    view: Vec<usize>,
    tabs: Vec<(String, Option<String>)>,
    tab: usize,
    i: usize,
    zone: Zone,
    button: usize,
    /// Foco na linha do topo (ver `Zone::Header`).
    hf: usize,
    /// Foco na página do jogo: 0 = seções, 1 = Jogar, 2 = loja, 3 = Recolher.
    pf: usize,
    /// Ponteiro (coordenadas de design) para o destaque de hover.
    hover_pt: Option<(f32, f32)>,
    /// O mouse mexeu depois da última tecla/botão: o destaque segue ele.
    mouse_led: bool,
    /// Destaque animado: retângulo atual, opacidade, camada e alvo do último quadro.
    hl: [f32; 4],
    hl_a: f32,
    hl_z: u32,
    hl_target: Option<(R, u32, Hit)>,
    /// Botão que o destaque mostra agora.
    hl_hit: Option<Hit>,

    tile_f: Vec<Spring>,
    label_w: Vec<f32>,
    row_scroll: Spring,
    grid_scroll: Spring,
    bg_prev: Option<PathBuf>,
    bg_cur: Option<PathBuf>,
    bg_fade: f32,
    /// Estilo Grade (em vez de Destaque) e colunas da última grade desenhada.
    pub grid: bool,
    grid_cols: usize,
    /// Foco veio do hover na Grade: a grade não rola para acompanhá-lo.
    grid_pin: bool,
    /// Linha do topo e linhas visíveis da Grade (a roda e o analógico direito rolam por linhas).
    grid_top: f32,
    grid_rows: usize,
    /// Depois de rolar, o jogo sob o mouse passa a ser o selecionado (até a grade parar).
    rehover: bool,
    wheel_acc: f32,
    /// Estilo de home em uso (o ícone do botão de estilo muda com ele).
    pub style: crate::screens::handheld::prefs::LibraryStyle,
    /// Estado do aparelho (rede) para o ícone do topo.
    pub dev: crate::system::DeviceStatus,
    /// Pílula de seleção das abas (apaga numa, acende na outra).
    tab_pill: crate::screens::handheld::PillFade,
    /// A última aba é a de Favoritos (só existe com algum favorito).
    fav_tab: bool,
    /// Entrada da aba Favoritos: 0 a 1 em 1 s.
    fav_show: f32,
    fav_synced: bool,

    expand: Spring,
    section: usize,
    /// Painel em foco na página (quando `pf == 4`) e pedido de confirmação para tirar o jogo.
    panel: usize,
    confirm_hide: bool,
    store_pick: usize,
    splash: Option<Splash>,
    splash_op: Spring,

    light: (Spring, Spring),
    /// Velocidade suavizada do puxão (alcances por segundo) e último alvo, para o zumbido.
    light_speed: f32,
    light_last: (f32, f32),
    time: f32,
    fav: HashSet<GameId>,
    status: Option<(String, f32)>,
    hits: Vec<(R, Hit)>,
    tile_slots: Vec<String>,
    requests: Vec<TvRequest>,
    last_launched: Option<String>,
    /// Arrasto do dedo/mouse ainda não convertido em passos (unidades do desenho).
    drag_acc: f32,
    /// Painéis da seção aberta, calculados uma vez por jogo e seção (lê o disco).
    sec_cache: Option<(GameId, usize, Vec<sections::Panel>)>,
}

impl TvScreen {
    pub fn new(games: Vec<Game>, scanning: bool) -> Self {
        let mut s = Self {
            games: Vec::new(),
            view: Vec::new(),
            tabs: Vec::new(),
            tab: 0,
            i: 0,
            zone: Zone::Row,
            button: 0,
            hf: 0,
            pf: 0,
            hover_pt: None,
            mouse_led: false,
            hl: [0.0; 4],
            hl_a: 0.0,
            hl_z: 0,
            hl_target: None,
            hl_hit: None,
            tile_f: Vec::new(),
            label_w: Vec::new(),
            row_scroll: Spring::carousel(0.0).with_rest(0.3, 1.0),
            grid_scroll: Spring::carousel(0.0).with_rest(0.002, 0.01),
            grid_pin: false,
            grid_top: 0.0,
            grid_rows: 1,
            rehover: false,
            wheel_acc: 0.0,
            bg_prev: None,
            bg_cur: None,
            bg_fade: 1.0,
            grid: false,
            grid_cols: 6,
            drag_acc: 0.0,
            sec_cache: None,
            expand: Spring::expand(0.0).with_rest(0.002, 0.01),
            section: 0,
            panel: 0,
            confirm_hide: false,
            store_pick: 0,
            splash: None,
            splash_op: Spring::tactile(0.0).with_rest(0.002, 0.01),
            light: (Spring::new(LIGHT_SPRING, 0.0), Spring::new(LIGHT_SPRING, 0.0)),
        light_speed: 0.0,
        light_last: (0.0, 0.0),
            time: 0.0,
            fav: HashSet::new(),
            style: crate::screens::handheld::prefs::LibraryStyle::Spotlight,
            dev: Default::default(),
            tab_pill: crate::screens::handheld::PillFade::new(0),
            fav_tab: false,
            fav_show: 1.0,
            fav_synced: false,
            status: None,
            hits: Vec::with_capacity(64),
            tile_slots: Vec::new(),
            requests: Vec::new(),
            last_launched: None,
        };
        s.set_games(games);
        if scanning && s.games.is_empty() {
            s.splash = Some(Splash { title: "Procurando jogos".into(), subtitle: "Steam, Epic, Xbox, emuladores e mais".into(), t: 0.0, boot: true });
            s.splash_op.snap(1.0);
        }
        s
    }

    /// Troca a biblioteca (varredura terminou) mantendo o jogo em foco.
    pub fn set_games(&mut self, games: Vec<Game>) {
        let keep = self.focused().map(|g| g.id.clone());
        self.games = games;
        let n = self.games.len();
        self.tile_f = (0..n).map(|_| Spring::tactile(0.0).with_rest(0.002, 0.01)).collect();
        self.label_w = vec![0.0; n];
        self.tile_slots = (0..n).map(|k| format!("tv.tile.{k}")).collect();
        self.rebuild_tabs();
        if let Some(id) = keep {
            if let Some(p) = self.view.iter().position(|&k| self.games[k].id == id) {
                self.i = p;
            }
        }
        if let Some(f) = self.view.get(self.i).and_then(|&k| self.tile_f.get_mut(k)) {
            f.snap(1.0);
        }
        self.bg_cur = self.focused().and_then(hero_path);
        self.bg_fade = 1.0;
        if self.splash.as_ref().is_some_and(|s| s.boot) {
            self.splash_op.set_target(0.0);
        }
    }

    /// Abas: Tudo + cada plataforma presente (na ordem em que aparecem) + Favoritos, se houver.
    fn rebuild_tabs(&mut self) {
        let mut tabs: Vec<(String, Option<String>)> = vec![("Tudo".into(), None)];
        for g in &self.games {
            let key = g.platform.key().to_string();
            if !tabs.iter().any(|t| t.1.as_deref() == Some(&key)) {
                let label = if key == "pc" { "PC".to_string() } else { short_platform(g.platform.label()) };
                tabs.push((label, Some(key)));
            }
        }
        let was = self.fav_tab;
        let on_fav = was && self.tab + 1 == self.tabs.len();
        self.fav_tab = !self.fav.is_empty();
        if self.fav_tab {
            tabs.push((crate::screens::handheld::FAV_TAB.into(), Some(FAV_KEY.into())));
            if !was {
                self.fav_show = 0.0;
            }
        } else if on_fav {
            self.tab = 0;
            self.tab_pill.snap(0);
        }
        self.tabs = tabs;
        self.tab = self.tab.min(self.tabs.len().saturating_sub(1));
        self.rebuild_view();
    }

    /// Os favoritos vêm das preferências (valem para todos os estilos); a aba Favoritos acompanha.
    pub fn sync_favs(&mut self, favs: &std::collections::BTreeSet<String>) {
        let same = self.fav.len() == favs.len() && favs.iter().all(|f| self.fav.contains(f));
        if !self.fav_synced {
            self.fav_synced = true;
            self.fav = favs.iter().cloned().collect();
            self.rebuild_tabs();
            self.fav_show = 1.0;
        } else if !same {
            self.fav = favs.iter().cloned().collect();
            self.rebuild_tabs();
        }
    }

    fn rebuild_view(&mut self) {
        let key = self.tabs.get(self.tab).and_then(|t| t.1.clone());
        self.view = (0..self.games.len())
            .filter(|&k| match key.as_deref() {
                None => true,
                Some(FAV_KEY) => self.fav.contains(&self.games[k].id),
                Some(p) => self.games[k].platform.key() == p,
            })
            .collect();
        self.i = self.i.min(self.view.len().saturating_sub(1));
    }

    fn focused(&self) -> Option<&Game> {
        self.view.get(self.i).and_then(|&k| self.games.get(k))
    }

    pub fn take_requests(&mut self) -> Vec<TvRequest> {
        std::mem::take(&mut self.requests)
    }

    /// A janela voltou ao primeiro plano (o jogo fechou ou o usuário voltou): some o splash.
    pub fn resumed(&mut self) {
        if self.splash.as_ref().is_some_and(|s| !s.boot) {
            self.splash_op.set_target(0.0);
        }
    }

    fn set_focus(&mut self, i: usize) {
        if i == self.i || i >= self.view.len() {
            return;
        }
        self.grid_pin = false;
        self.i = i;
        let next = self.focused().and_then(hero_path);
        if next != self.bg_cur {
            self.bg_prev = self.bg_cur.take();
            self.bg_cur = next;
            self.bg_fade = 0.0;
        }
        self.store_pick = 0;
    }

    fn select_tab(&mut self, t: usize) {
        if t >= self.tabs.len() || t == self.tab {
            return;
        }
        self.tab = t;
        self.tab_pill.go(t);
        self.i = 0;
        self.rebuild_view();
        self.bg_prev = self.bg_cur.take();
        self.bg_cur = self.focused().and_then(hero_path);
        self.bg_fade = 0.0;
    }

    /// Foco na linha do topo; sair do gato faz ele piscar (como no portátil).
    fn set_header(&mut self, f: Option<usize>) {
        if self.zone == Zone::Header && self.hf == 0 && f != Some(0) {
            crate::ui::mark::focus_left();
        }
        match f {
            Some(i) => {
                self.zone = Zone::Header;
                self.hf = i;
            }
            None => self.zone = Zone::Row,
        }
    }

    /// O menu é um só em todos os estilos: o painel PrismHub do canto (o app o abre).
    fn open_home(&mut self) {
        self.requests.push(TvRequest::Menu);
    }

    /// Anda o destaque animado até o alvo do último quadro. `true` = ainda mexendo.
    fn step_highlight(&mut self, dt: f32) -> bool {
        let k = 1.0 - (-dt * 20.0).exp();
        let before = (self.hl, self.hl_a);
        match self.hl_target {
            Some((r, z, hit)) => {
                let t = [r.x, r.y, r.w, r.h];
                let same = self.hl_hit == Some(hit);
                if !same && self.hl_a > 0.02 {
                    // Outro botão: apaga aqui primeiro, na mesma velocidade em que acende lá.
                    self.hl_a -= self.hl_a * k;
                    if self.hl_a <= 0.02 {
                        self.hl_a = 0.0;
                    }
                } else {
                    // A posição só vale aqui: o mesmo botão movendo (rolagem) acompanha sem fade.
                    self.hl = t;
                    self.hl_z = z;
                    self.hl_hit = Some(hit);
                    self.hl_a += (1.0 - self.hl_a) * k;
                    if self.hl_a > 0.995 {
                        self.hl_a = 1.0;
                    }
                }
            }
            None => {
                // Saiu do botão: o contorno apaga por tempo, igual sempre, sem depender do mouse.
                self.hl_a = (self.hl_a - dt / 0.16).max(0.0);
            }
        }
        before != (self.hl, self.hl_a)
    }

    fn launch(&mut self) {
        let Some(g) = self.focused().cloned() else { return };
        let plat = if g.platform.key() == "pc" { "PC".to_string() } else { g.platform.label().to_string() };
        self.splash = Some(Splash { title: g.title.clone(), subtitle: format!("{plat} · preparando o jogo"), t: 0.0, boot: false });
        self.splash_op.set_target(1.0);
        self.last_launched = Some(g.title.clone());
        self.requests.push(TvRequest::Launch(g));
    }

    /// Editar: a aba Editar dos detalhes do jogo em foco.
    fn edit_focused(&mut self) {
        if self.focused().is_none() {
            return;
        }
        self.expand_page();
        self.section = EDIT_SECTION;
        self.pf = 4;
        self.panel = 0;
        self.confirm_hide = false;
    }

    fn toggle_fav(&mut self) {
        if let Some(id) = self.focused().map(|g| g.id.clone()) {
            if !self.fav.remove(&id) {
                self.fav.insert(id.clone());
            }
            self.requests.push(TvRequest::Fav(id));
            self.rebuild_tabs();
        }
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), 3.0));
    }

    /// Retângulo (px do desenho) do jogo em foco, para o portal de lançamento.
    pub fn focused_rect(&self) -> Option<(f32, f32, f32, f32)> {
        self.hits.iter().rev().find(|(_, h)| matches!(h, Hit::Tile(i) if *i == self.i)).map(|(r, _)| (r.x, r.y, r.w, r.h))
    }

    /// Quem tem o foco agora (muda quando o foco anda, por qualquer entrada): base do som de mover.
    /// O primeiro número diz qual camada manda; trocar de camada não conta como mover.
    pub fn focus_key(&self) -> (u8, u64) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.i, self.tab, std::mem::discriminant(&self.zone), self.hf, self.button, self.pf, self.section).hash(&mut h);
        let layer = if self.expanded() { 3 } else { 4 };
        (layer, h.finish())
    }

    /// O que está sob o mouse (design): muda de valor ao passar de um botão a outro, para o som.
    pub fn hover_key(&self, x: f32, y: f32) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let hit = self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|h| h.1)?;
        if matches!(hit, Hit::HomeScrim) {
            return None;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        hit.hash(&mut h);
        Some(h.finish())
    }

    /// Camadas abertas (bits): a página do jogo.
    pub fn layer_bits(&self) -> u8 {
        u8::from(self.expanded())
    }

    fn expanded(&self) -> bool {
        self.expand.target > 0.5
    }

    /// Sem página, busca nem splash na frente: é onde o Esc abre o painel PrismHub.
    pub fn at_root(&self) -> bool {
        !self.expanded() && !self.splash_up() && self.zone == Zone::Row
    }

    fn splash_up(&self) -> bool {
        self.splash.is_some() && self.splash_op.target > 0.5
    }

    /// Opacidade da splash (0 = fora), para o gato aparecer junto da grade de luzes.
    pub fn splash_alpha(&self) -> f32 {
        if self.splash.is_some() {
            self.splash_op.value.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Zumbido do sabre `(ganho, vogal, tom)`: só com a splash na tela, puxada pelo dedo ou analógico.
    pub fn saber(&self) -> (f32, f32, f32) {
        if !self.splash_up() {
            return (0.0, 0.0, 0.0);
        }
        let (x, y) = self.light_last;
        let reach = x.hypot(y) / LIGHT_RANGE;
        let gain = (self.light_speed * 0.3 + reach * 0.22).clamp(0.0, 1.0);
        (gain, x / LIGHT_RANGE, -y / LIGHT_RANGE)
    }

    /// Aplica as ações do quadro e avança animações. `true` = ainda há movimento.
    pub fn update(&mut self, dt: f32, actions: &[NavAction], input: &InputRouter) -> bool {
        self.time += dt;
        for &a in actions {
            self.mouse_led = false;
            self.act(a);
        }

        // Luz do easter egg: segue o dedo no touchpad ou o analógico esquerdo.
        let (sx, sy) = input.stick_raw();
        let (tx, ty) = match input.touch_point() {
            Some(p) => ((p.x - 0.5) * 1.8, (p.y - 0.5) * 1.8),
            None => (sx * 0.42, sy * 0.42),
        };
        let (tx, ty) = (tx.clamp(-LIGHT_RANGE, LIGHT_RANGE), ty.clamp(-LIGHT_RANGE, LIGHT_RANGE));
        self.light.0.set_target(tx);
        self.light.1.set_target(ty);
        if dt > 0.0 {
            let inst = ((tx - self.light_last.0).hypot(ty - self.light_last.1) / LIGHT_RANGE) / dt;
            self.light_speed += (inst - self.light_speed) * 0.25;
        }
        self.light_last = (tx, ty);

        let mut moving = false;
        for (n, f) in self.tile_f.iter_mut().enumerate() {
            let on = self.view.get(self.i) == Some(&n);
            f.set_target(if on { 1.0 } else { 0.0 });
            moving |= f.step(dt);
        }
        moving |= self.row_scroll.step(dt);
        moving |= self.grid_scroll.step(dt);
        if self.rehover {
            if let Some((x, y)) = self.hover_pt.filter(|_| self.mouse_led) {
                self.hover(x, y);
            }
            if (self.grid_scroll.value - self.grid_top).abs() < 0.01 {
                self.rehover = false;
            }
            moving = true;
        }
        moving |= self.expand.step(dt);
        moving |= self.tab_pill.t.step(dt);
        if self.fav_show < 1.0 {
            self.fav_show = (self.fav_show + dt).min(1.0);
            moving = true;
        }
        moving |= self.splash_op.step(dt);
        moving |= self.light.0.step(dt) | self.light.1.step(dt);
        moving |= self.step_highlight(dt);
        if self.bg_fade < 1.0 {
            self.bg_fade = (self.bg_fade + dt / 0.65).min(1.0);
            moving = true;
        }
        if let Some(s) = &mut self.splash {
            s.t += dt;
            moving = true;
            if !s.boot && s.t > SPLASH_SECS {
                self.splash_op.set_target(0.0);
            }
            if self.splash_op.target < 0.5 && self.splash_op.value < 0.01 {
                self.splash = None;
            }
        }
        if let Some((_, t)) = &mut self.status {
            *t -= dt;
            moving = true;
            if *t <= 0.0 {
                self.status = None;
            }
        }
        moving
    }

    fn act(&mut self, a: NavAction) {
        use NavAction::*;
        self.rehover = false;
        if self.splash_up() {
            if a == Back {
                self.splash_op.set_target(0.0);
            }
            return;
        }
        if a == Home {
            self.open_home();
            return;
        }
        if self.expanded() {
            let before = (self.section, self.panel, self.pf);
            match a {
                Back | Favorite => self.collapse(),
                TabPrev => self.section = (self.section + SECTIONS.len() - 1) % SECTIONS.len(),
                TabNext => self.section = (self.section + 1) % SECTIONS.len(),
                // Seções embaixo; Jogar e loja no meio; Recolher no alto.
                Move(Direction::Left) if self.pf == 0 => self.section = self.section.saturating_sub(1),
                Move(Direction::Right) if self.pf == 0 => self.section = (self.section + 1).min(SECTIONS.len() - 1),
                Move(Direction::Left) if self.pf == 2 => self.pf = 1,
                Move(Direction::Right) if self.pf == 1 => self.pf = 2,
                Move(Direction::Left) if self.pf == 4 => self.panel = self.panel.saturating_sub(1),
                Move(Direction::Right) if self.pf == 4 => self.panel = (self.panel + 1).min(self.panel_count().saturating_sub(1)),
                Move(Direction::Up) => self.pf = match self.pf { 4 => 0, 0 => 1, 1 | 2 => 3, p => p },
                Move(Direction::Down) => self.pf = match self.pf { 3 => 1, 1 | 2 => 0, 0 | 4 => 4, p => p },
                Confirm => match self.pf {
                    2 => self.store_pick += 1,
                    3 => self.collapse(),
                    4 => self.open_panel(self.panel),
                    0 if self.section != 0 => {
                        let first = self.sec_cache.as_ref().and_then(|(_, _, v)| v.iter().position(|p| p.open.is_some()));
                        match first {
                            Some(k) => self.open_panel(k),
                            None => self.launch(),
                        }
                    }
                    _ => self.launch(),
                },
                Options => self.toggle_fav(),
                _ => {}
            }
            if (self.section, self.panel, self.pf) != before {
                self.confirm_hide = false;
                if self.section != before.0 {
                    self.panel = 0;
                }
            }
            return;
        }
        if self.zone == Zone::Header {
            let last = self.tabs.len() + 1;
            match a {
                Move(Direction::Left) => self.set_header(Some(self.hf.saturating_sub(1))),
                Move(Direction::Right) => self.set_header(Some((self.hf + 1).min(last))),
                Move(Direction::Down) | Back => self.set_header(None),
                Move(Direction::Up) => {}
                Confirm => {
                    if self.hf == 0 {
                        self.set_header(None);
                        self.open_home();
                    } else if self.hf == last {
                        self.requests.push(TvRequest::Style);
                    } else {
                        self.select_tab(self.hf - 1);
                    }
                }
                _ => {
                    self.set_header(None);
                    self.act(a);
                }
            }
            return;
        }
        match a {
            Move(Direction::Left) if self.zone == Zone::Row => self.set_focus(self.i.saturating_sub(1)),
            Move(Direction::Right) if self.zone == Zone::Row => self.set_focus((self.i + 1).min(self.view.len().saturating_sub(1))),
            Move(Direction::Down) if self.grid && self.zone == Zone::Row => {
                let n = self.view.len();
                let t = self.i + self.grid_cols;
                if t < n {
                    self.set_focus(t);
                } else if self.i / self.grid_cols < (n.max(1) - 1) / self.grid_cols {
                    self.set_focus(n - 1);
                }
            }
            Move(Direction::Up) if self.grid && self.zone == Zone::Row && self.i >= self.grid_cols => self.set_focus(self.i - self.grid_cols),
            // A Grade não tem a barra Jogar/★/⋯: embaixo da última linha não há para onde ir.
            Move(Direction::Down) if self.grid && self.zone == Zone::Row && !self.view.is_empty() => {
                self.zone = Zone::Buttons;
                self.button = 1;
            }
            Move(Direction::Down) if self.grid => {}
            Move(Direction::Down) if self.zone == Zone::Row && !self.view.is_empty() => {
                self.zone = Zone::Buttons;
                self.button = 0;
            }
            Move(Direction::Down) if self.zone == Zone::Row => {}
            Move(Direction::Up) if self.zone == Zone::Buttons => self.zone = Zone::Row,
            Move(Direction::Up) if self.zone == Zone::Row => {
                self.set_header(Some(if self.tabs.len() > 1 { 1 + self.tab } else { 0 }));
            }
            Move(Direction::Left) => self.button = self.button.saturating_sub(1).max(if self.grid { 1 } else { 0 }),
            Move(Direction::Right) => self.button = (self.button + 1).min(2),
            PagePrev => self.set_focus(self.i.saturating_sub(6)),
            PageNext => self.set_focus((self.i + 6).min(self.view.len().saturating_sub(1))),
            TabPrev | TabNext if self.tabs.len() > 1 => {
                let n = self.tabs.len();
                self.select_tab(if a == TabNext { (self.tab + 1) % n } else { (self.tab + n - 1) % n });
            }
            Confirm => match (self.zone, self.button) {
                (Zone::Buttons, 1) => self.toggle_fav(),
                (Zone::Buttons, 2) => self.expand_page(),
                _ => self.launch(),
            },
            Favorite => self.expand_page(),
            Options => self.edit_focused(),
            Start => self.requests.push(TvRequest::Settings),
            Help => self.requests.push(TvRequest::Search),
            Back => self.zone = Zone::Row,
            _ => {}
        }
    }

    /// Arrasto com o dedo ou o mouse (unidades do desenho): a fileira anda um jogo a cada
    /// passo; na Grade, o arrasto vertical anda uma linha. Inércia vem do app (`fling`).
    pub fn drag(&mut self, dx: f32, dy: f32) -> bool {
        if self.expanded() || self.view.is_empty() {
            return false;
        }
        let (d, step, by) = if self.grid { (-dy, 300.0, self.grid_cols.max(1)) } else { (-dx, 124.0, 1) };
        self.drag_acc += d;
        let mut moved = false;
        while self.drag_acc.abs() >= step {
            let fwd = self.drag_acc > 0.0;
            self.drag_acc -= if fwd { step } else { -step };
            let last = self.view.len() - 1;
            let t = if fwd { (self.i + by).min(last) } else { self.i.saturating_sub(by) };
            if t == self.i {
                self.drag_acc = 0.0;
                break;
            }
            self.zone = Zone::Row;
            self.set_focus(t);
            moved = true;
        }
        moved
    }

    /// Fim do arrasto: zera o resto para o próximo começar limpo.
    pub fn drag_end(&mut self) {
        self.drag_acc = 0.0;
    }

    /// A roda rola a Grade (e não troca de jogo): só com a grade na frente, sem página nem splash.
    pub fn grid_scrolls(&self) -> bool {
        self.grid && !self.expanded() && !self.splash_up()
    }

    /// Fora da Grade, a roda sempre passa os jogos um por um, mesmo com o mouse sobre um botão.
    pub fn row_scrolls(&self) -> bool {
        !self.grid && !self.expanded() && !self.splash_up() && !self.view.is_empty()
    }

    pub fn wheel_row(&mut self, notches: f32) {
        self.mouse_led = false;
        self.wheel_acc += notches;
        while self.wheel_acc >= 1.0 {
            self.wheel_acc -= 1.0;
            self.zone = Zone::Row;
            self.set_focus(self.i.saturating_sub(1));
        }
        while self.wheel_acc <= -1.0 {
            self.wheel_acc += 1.0;
            self.zone = Zone::Row;
            self.set_focus((self.i + 1).min(self.view.len().saturating_sub(1)));
        }
    }

    /// Roda do mouse na Grade: rola as linhas visíveis (não troca de jogo); quem seleciona é o hover.
    pub fn wheel(&mut self, notches: f32) {
        self.wheel_acc += notches;
        while self.wheel_acc >= 1.0 {
            self.wheel_acc -= 1.0;
            self.scroll_rows(-1, false);
        }
        while self.wheel_acc <= -1.0 {
            self.wheel_acc += 1.0;
            self.scroll_rows(1, false);
        }
    }

    /// Rola a Grade `dir` linhas (+ = para baixo). Com o analógico (`pick`), a seleção acompanha:
    /// se o jogo em foco sair da tela, o foco vai para a mesma coluna da linha visível mais próxima.
    pub fn scroll_rows(&mut self, dir: i32, pick: bool) {
        if !self.grid || self.expanded() || self.view.is_empty() {
            return;
        }
        let cols = self.grid_cols.max(1);
        let max_top = ((self.view.len() - 1) / cols).saturating_sub(self.grid_rows - 1) as f32;
        let from = self.grid_top;
        self.grid_top = (self.grid_top + dir as f32).clamp(0.0, max_top);
        self.grid_pin = true;
        if self.grid_top == from {
            return;
        }
        if pick {
            let top = self.grid_top as usize;
            let row = (self.i / cols).clamp(top, top + self.grid_rows - 1);
            let t = (row * cols + self.i % cols).min(self.view.len() - 1);
            if t != self.i {
                self.zone = Zone::Row;
                let pin = self.grid_top;
                self.set_focus(t);
                self.grid_pin = true;
                self.grid_top = pin;
            }
        } else if self.hover_pt.is_some() {
            self.rehover = true;
        }
    }

    /// Toque longo (ou botão direito): abre a página do jogo sob o ponteiro.
    pub fn long_press(&mut self, x: f32, y: f32) {
        if self.expanded() {
            return;
        }
        let hit = self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|h| h.1);
        if let Some(Hit::Tile(i)) = hit {
            self.zone = Zone::Row;
            self.set_focus(i);
            self.expand_page();
        }
    }

    /// Painéis da seção aberta do jogo em foco (cacheados: alguns leem o disco).
    fn section_panels(&mut self) -> Vec<sections::Panel> {
        let Some(g) = self.focused() else { return Vec::new() };
        let id = g.id.clone();
        if let Some((cid, sec, v)) = &self.sec_cache {
            if *cid == id && *sec == self.section && self.section != EDIT_SECTION {
                return v.clone();
            }
        }
        let v = if self.section == EDIT_SECTION {
            crate::ui::edit::actions(g, self.confirm_hide).into_iter().enumerate().map(|(k, (cap, value, note))| sections::Panel { cap: cap.into(), value: value.into(), note: note.into(), big: false, open: Some(format!("edit:{k}")) }).collect()
        } else if self.section == 0 { overview_panels(g).into_iter().map(|(c, v, n, b)| sections::Panel { cap: c, value: v, note: n, big: b, open: None }).collect() } else { sections::panels(g, self.section) };
        self.sec_cache = Some((id, self.section, v.clone()));
        v
    }

    /// Abre o alvo de um painel (pasta, página da loja, configuração do controle).
    fn open_panel(&mut self, k: usize) {
        let target = self.sec_cache.as_ref().and_then(|(_, _, v)| v.get(k)).and_then(|p| p.open.clone());
        if let Some(a) = target.as_deref().and_then(|t| t.strip_prefix("edit:")).and_then(|a| a.parse::<usize>().ok()) {
            self.panel = k;
            if a == crate::ui::edit::HIDE_ACTION && !self.confirm_hide {
                self.confirm_hide = true;
                return;
            }
            self.confirm_hide = false;
            if let Some(g) = self.focused().cloned() {
                self.requests.push(TvRequest::EditAction(g, a));
            }
            if a == crate::ui::edit::HIDE_ACTION {
                self.collapse();
            }
            return;
        }
        match target {
            Some(t) => {
                if let Err(e) = crate::launch::shell_open(&t) {
                    self.say(&format!("Não abriu: {e}"));
                }
            }
            None => {}
        }
    }

    fn panel_count(&self) -> usize {
        self.sec_cache.as_ref().map_or(0, |(_, _, v)| v.len())
    }

    fn expand_page(&mut self) {
        self.pf = 0;
        self.expand.set_target(1.0);
    }

    fn collapse(&mut self) {
        self.pf = 0;
        self.expand.set_target(0.0);
    }

    /// Clique/toque em coordenadas de design.
    /// Mouse passando por cima: só os botões acendem; a fileira nunca rola por hover.
    pub fn hover(&mut self, x: f32, y: f32) {
        // Mexer o mouse devolve o destaque a ele (o foco do teclado no topo e na página some).
        if self.hover_pt.is_none_or(|(hx, hy)| (hx - x).abs() + (hy - y).abs() > 3.0) {
            if self.zone == Zone::Header {
                self.set_header(None);
            }
            self.pf = 0;
            self.mouse_led = true;
        }
        self.hover_pt = Some((x, y));
        if self.expanded() {
            return;
        }
        let hit = self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|h| h.1);
        match hit {
            // Grade: o hover marca o jogo, sem rolar. Destaque: hover nunca muda o foco,
            // pois isso rolava a fileira sozinha.
            Some(Hit::Tile(i)) if self.grid && (i != self.i || self.zone != Zone::Row) => {
                self.zone = Zone::Row;
                self.set_focus(i);
                self.grid_pin = true;
            }
            Some(Hit::Play) if self.zone != Zone::Buttons || self.button != 0 => {
                self.zone = Zone::Buttons;
                self.button = 0;
            }
            Some(Hit::Fav) if self.zone != Zone::Buttons || self.button != 1 => {
                self.zone = Zone::Buttons;
                self.button = 1;
            }
            Some(Hit::More) if self.zone != Zone::Buttons || self.button != 2 => {
                self.zone = Zone::Buttons;
                self.button = 2;
            }
            _ => {}
        }
    }

    pub fn click(&mut self, x: f32, y: f32) {
        let hit = self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|h| h.1);
        {
            use prism_cat::sound::Sfx;
            match hit {
                None => {}
                Some(Hit::Tab(_) | Hit::Section(_)) => crate::sfx::intent(Sfx::Section),
                Some(Hit::Fav | Hit::Style) => crate::sfx::intent(Sfx::Layout),
                Some(Hit::Collapse | Hit::HomeScrim | Hit::CancelSplash) => crate::sfx::intent(Sfx::Back),
                Some(_) => crate::sfx::intent(Sfx::Select),
            }
        }
        match hit {
            Some(Hit::Tile(i)) => {
                if i == self.i {
                    self.expand_page();
                } else {
                    self.zone = Zone::Row;
                    self.set_focus(i);
                }
            }
            Some(Hit::Tab(t)) => self.select_tab(t),
            Some(Hit::Play) => self.launch(),
            Some(Hit::Fav) => self.toggle_fav(),
            Some(Hit::More) => self.expand_page(),
            Some(Hit::Collapse) => self.collapse(),
            Some(Hit::Store) => self.store_pick += 1,
            Some(Hit::Section(s)) => {
                self.section = s;
                self.panel = 0;
                self.confirm_hide = false;
            }
            Some(Hit::Panel(k)) => self.open_panel(k),
            Some(Hit::Style) => self.requests.push(TvRequest::Style),
            Some(Hit::HomeLogo) => self.open_home(),
            Some(Hit::HomeScrim) => {}
            Some(Hit::CancelSplash) => self.splash_op.set_target(0.0),
            None => {}
        }
    }

    // ───────────────────────── desenho ─────────────────────────

    pub fn draw(&mut self, p: &mut Painter, input: &InputRouter, scanning: bool) {
        self.hits.clear();
        let (w, h) = (p.w, p.h);
        let clock = clock_text();
        let cur = self.focused().cloned();

        // Fundo: arte do jogo em foco (troca com fade de 650 ms, curva "decelerate").
        p.rect(0, R::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 1.0]);
        // Sem arte nenhuma: um degradê suave em vez de tela preta.
        p.gradient(0, R::new(0.0, 0.0, w, h), 0.0, [0.16, 0.17, 0.30, 1.0], [0.03, 0.03, 0.06, 1.0], [0.7, 0.9]);
        let fade = Ease::Decelerate.curve().ease(self.bg_fade);
        if fade < 1.0 {
            if let Some(prev) = self.bg_prev.clone() {
                p.image_cover(1, &prev, R::new(0.0, 0.0, w, h), 0.0, 1.0, (0.5, 0.5), None);
            }
        }
        if let Some(bg) = self.bg_cur.clone() {
            p.image_cover(2, &bg, R::new(0.0, 0.0, w, h), 0.0, fade, (0.5, 0.5), None);
        }
        // Luz que segue o dedo/analógico (easter egg do Android, discreto aqui).
        let (lx, ly) = (self.light.0.value, self.light.1.value);
        if lx.abs() + ly.abs() > 0.01 {
            let c = (w * (0.5 + lx), h * (0.5 + ly));
            p.radial(3, R::new(c.0 - 520.0, c.1 - 520.0, 1040.0, 1040.0), white(0.10), white(0.0));
        }
        // Escurecimento do canvas: esquerda, base e topo.
        let clear = [0.0, 0.0, 0.0, 0.0];
        // Um degradê só (dois retângulos vizinhos deixavam uma linha fina na emenda).
        p.gradient(4, R::new(0.0, 0.0, w * 0.68, h), 0.0, [0.0, 0.0, 0.0, 0.86], [0.0, 0.0, 0.0, 0.0], [1.0, 0.0]);
        p.gradient(4, R::new(0.0, h * 0.58, w, h * 0.42), 0.0, [0.0, 0.0, 0.0, 0.35], [0.0, 0.0, 0.0, 0.95], [0.0, 1.0]);
        p.gradient(4, R::new(0.0, h * 0.40, w, h * 0.18), 0.0, clear, [0.0, 0.0, 0.0, 0.35], [0.0, 1.0]);
        p.gradient(4, R::new(0.0, 0.0, w, h * 0.22), 0.0, [0.0, 0.0, 0.0, 0.6], clear, [0.0, 1.0]);

        self.draw_header(p, &clock);
        if self.grid {
            p.rect(5, R::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.55]);
            self.draw_grid(p);
            self.draw_grid_bar(p);
        } else {
            self.draw_row(p);
        }
        if self.grid {
        } else if let Some(g) = &cur {
            self.draw_info(p, g, input);
        } else if !scanning {
            p.text(30, "tv.empty", "Nenhum jogo encontrado", HEAD, 44.0, 700, 96.0, h - 300.0, Anchor::Start, white(1.0), 0.0);
            p.text(30, "tv.empty2", "Instale um jogo na Steam, Epic ou Xbox, ou adicione uma pasta de ROMs.", BODY, 21.0, 400, 96.0, h - 236.0, Anchor::Start, rgb(0xd0d0d6, 1.0), 0.0);
        }

        let e = self.expand.value.clamp(0.0, 1.2);
        if e > 0.002 {
            if let Some(g) = &cur {
                self.draw_page(p, g, e, &clock, input);
            }
        }
        if let Some((msg, t)) = &self.status {
            let a = t.clamp(0.0, 0.4) / 0.4;
            let msg = msg.clone();
            let tw = 22.0 * msg.chars().count() as f32 * 0.52 + 56.0;
            let r = R::new((w - tw) * 0.5, h - 150.0, tw, 56.0);
            p.glass(90, r, 28.0, self.bg_cur.as_deref(), [0.11, 0.11, 0.13, 0.74], a, false);
            p.text(91, "tv.status", &msg, BODY, 20.0, 500, w * 0.5, h - 135.0, Anchor::Center, white(a), 0.0);
        }
        self.draw_highlight(p);
        let so = self.splash_op.value.clamp(0.0, 1.0);
        if so > 0.002 {
            self.draw_splash(p, so);
        }
    }

    /// Alvo do destaque: o botão com o foco do teclado/controle ou, sem ele, o botão sob o mouse.
    fn highlight_target(&self) -> Option<(R, u32, Hit)> {
        if self.splash_up() {
            return None;
        }
        let find = |want: Hit| self.hits.iter().rev().find(|(_, h)| *h == want).map(|(r, _)| *r);
        let page = self.expanded();
        let keyboard = if page {
            match self.pf {
                1 => Some(Hit::Play),
                2 => Some(Hit::Store),
                3 => Some(Hit::Collapse),
                _ => None,
            }
        } else {
            match self.zone {
                Zone::Header if self.hf == 0 => Some(Hit::HomeLogo),
                Zone::Header if self.hf > self.tabs.len() => Some(Hit::Style),
                Zone::Header => Some(Hit::Tab(self.hf - 1)),
                Zone::Buttons => Some([Hit::Play, Hit::Fav, Hit::More][self.button.min(2)]),
                _ => None,
            }
        };
        let z = |h: Hit| match h {
            Hit::Play | Hit::Store | Hit::Collapse | Hit::Section(_) if page => 110,
            Hit::Play | Hit::Fav | Hit::More => 42,
            _ => 22,
        };
        if let Some(h) = keyboard.filter(|_| !self.mouse_led) {
            return find(h).map(|r| (r, z(h), h));
        }
        if !self.mouse_led {
            return None;
        }
        let (x, y) = self.hover_pt?;
        let (r, h) = *self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)?;
        let button = if page {
            matches!(h, Hit::Play | Hit::Store | Hit::Collapse | Hit::Section(_))
        } else {
            matches!(h, Hit::Play | Hit::Fav | Hit::More | Hit::Tab(_) | Hit::Style | Hit::HomeLogo)
        };
        button.then(|| (r, z(h), h))
    }

    /// Destaque único e animado: o mesmo anel branco do foco de antes. Ao trocar de botão ele
    /// apaga no atual e acende no próximo, com a mesma velocidade (teclado, controle e mouse).
    fn draw_highlight(&mut self, p: &mut Painter) {
        self.hl_target = self.highlight_target();
        if self.hl_a < 0.02 {
            return;
        }
        let o = 6.0;
        let r = R::new(self.hl[0] - o, self.hl[1] - o, self.hl[2] + 2.0 * o, self.hl[3] + 2.0 * o);
        let radius = if r.w < r.h * 3.5 { r.h.min(r.w) * 0.5 } else { 14.0 };
        p.stroke(self.hl_z, r, radius, 3.0, white(self.hl_a));
    }

    fn draw_header(&mut self, p: &mut Painter, clock: &str) {
        let w = p.w;
        let mid = 72.0;
        // Marca do hub (o gato): toca para abrir o painel.
        let logo = R::new(EDGE, 44.0, 56.0, 56.0);
        draw_mark(p, 20, R::new(EDGE + 4.0, 48.0, 48.0, 48.0), 1.0);
        self.hits.push((logo, Hit::HomeLogo));

        // Abas de plataforma num trilho de vidro (o mesmo do modo portátil); a pílula branca
        // apaga numa aba e acende na outra. A aba Favoritos entra em 1 s, e o trilho cresce junto.
        let tint = [0.11, 0.11, 0.13, 0.42];
        let rail_x = EDGE + 70.0;
        let (rail_h, pad) = (52.0, 38.0);
        let fav_e = if self.fav_tab { let t = self.fav_show.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) } else { 1.0 };
        let last = self.tabs.len().saturating_sub(1);
        let mut x = rail_x + 4.0;
        let mut spans = Vec::with_capacity(self.tabs.len());
        for t in 0..self.tabs.len() {
            let label = self.tabs[t].0.clone();
            let (tw, _) = p.measure(&format!("tv.tab.{t}"), &label, HEAD, 22.0, 600, Anchor::Start, 0.0);
            let e = if self.fav_tab && t == last { fav_e } else { 1.0 };
            let sw = (tw + pad) * e;
            spans.push((x, sw));
            x += sw + 2.0 * e;
        }
        let rail = R::new(rail_x, mid - rail_h * 0.5, x - rail_x + 2.0, rail_h);
        p.glass(19, rail, rail_h * 0.5, self.bg_cur.as_deref(), tint, 1.0, false);
        for (i, a) in self.tab_pill.parts() {
            if let Some(&(sx, sw)) = spans.get(i) {
                if a > 0.01 {
                    p.rect(20, R::new(sx, rail.y + 4.0, sw, rail_h - 8.0), (rail_h - 8.0) * 0.5, white(a));
                }
            }
        }
        let cur = self.tab_pill.cur.min(self.tabs.len().saturating_sub(1));
        for t in 0..self.tabs.len() {
            let (sx, sw) = spans[t];
            let e = if self.fav_tab && t == last { fav_e } else { 1.0 };
            let color = if cur == t { [0.0, 0.0, 0.0, e] } else { rgb(0xc4c4cc, e) };
            let label = self.tabs[t].0.clone();
            let (_, th) = p.measure(&format!("tv.tab.{t}"), &label, HEAD, 22.0, 600, Anchor::Start, 0.0);
            p.text(21, &format!("tv.tab.{t}"), &label, HEAD, 22.0, 600, sx + sw * 0.5, mid - th * 0.5, Anchor::Center, color, 0.0);
            self.hits.push((R::new(sx, rail.y + 4.0, sw, rail_h - 8.0), Hit::Tab(t)));
        }

        // Botão de estilo: do lado direito do trilho, da mesma altura, com o ícone do estilo.
        let sb = R::new(rail.x + rail.w + 12.0, rail.y, rail_h, rail_h);
        p.glass(19, sb, rail_h * 0.5, self.bg_cur.as_deref(), tint, 1.0, false);
        crate::screens::style_icon::draw(p, 21, crate::screens::handheld::paint::Rect::new(sb.x + 14.0, sb.y + 14.0, 24.0, 24.0), self.style, white(1.0));
        self.hits.push((sb, Hit::Style));
        if let Some((a, b)) = crate::screens::style_icon::name_phase(self.style) {
            paint::LETTER_EM.store(0.09f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
            let label = self.style.label();
            let (_, th) = p.measure("tv.style.name", label, HEAD, 20.0, 400, Anchor::Start, 0.0);
            let (x, y) = (sb.x + sb.w + 18.0, sb.y + sb.h * 0.5 - th * 0.5);
            let spread = 7.0 * b;
            if b > 0.02 {
                for (dx, dy) in [(spread, 0.0), (-spread, 0.0), (0.0, spread), (0.0, -spread)] {
                    p.text(21, "tv.style.name", label, HEAD, 20.0, 400, x + dx, y + dy, Anchor::Start, white(a * 0.22), 0.0);
                }
            }
            p.text(21, "tv.style.name", label, HEAD, 20.0, 400, x, y, Anchor::Start, white(a * (1.0 - 0.6 * b)), 0.0);
            paint::LETTER_EM.store(0, std::sync::atomic::Ordering::Relaxed);
        }

        // Relógio e rede, à direita.
        let cx = w - EDGE;
        let (cw, _) = p.measure("tv.clock", clock, HEAD, 25.0, 600, Anchor::Start, 0.0);
        p.text(20, "tv.clock", clock, HEAD, 25.0, 600, cx, mid - 17.0, Anchor::End, rgb(0xe4e4ea, 1.0), 0.0);
        let nx = cx - cw - 18.0 - 26.0;
        crate::screens::status::network_icon(
            p,
            20,
            crate::screens::handheld::paint::Rect::new(nx, mid - 9.5, 26.0, 19.0),
            &self.dev,
            1.18,
            rgb(0xe4e4ea, 1.0),
        );
    }

    /// Alguma rolagem ainda não chegou ao alvo? O alvo é definido durante o desenho (depois do passo
    /// do quadro), então só depois do `draw` dá para saber: o app pede outro quadro enquanto isto for
    /// verdade, senão a rolagem só avançaria um passo por evento do mouse.
    pub fn scroll_pending(&self) -> bool {
        !self.grid_scroll.is_settled() || !self.row_scroll.is_settled()
    }

    /// Estilo Grade: capas verticais em colunas, a do foco com anel e o nome embaixo.
    fn draw_grid(&mut self, p: &mut Painter) {
        let (w, h) = (p.w, p.h);
        let (tw, gap) = (170.0f32, 26.0f32);
        let th = tw * 1.5;
        let cols = (((w - 192.0 + gap) / (tw + gap)).floor() as usize).max(1);
        self.grid_cols = cols;
        let top = 140.0;
        let rows_vis = (((h - top - 160.0 + gap) / (th + gap + 30.0)).floor() as usize).max(1);
        let focus_row = self.i / cols;
        let first = focus_row.saturating_sub(rows_vis - 1);
        self.grid_rows = rows_vis;
        let max_top = ((self.view.len().max(1) - 1) / cols).saturating_sub(rows_vis - 1) as f32;
        if self.grid_pin {
            self.grid_top = self.grid_top.clamp(0.0, max_top);
        } else {
            self.grid_top = first as f32;
        }
        self.grid_scroll.set_target(self.grid_top);
        let sc = self.grid_scroll.value;
        if self.grid_scroll.target != self.grid_scroll.value && std::env::var_os("PRISM_PROF").is_some() {
            eprintln!("[scroll] alvo {:.3} posicao {:.4}", self.grid_scroll.target, sc);
        }
        let total_w = cols as f32 * tw + (cols - 1) as f32 * gap;
        let x0 = (w - total_w) * 0.5;
        for (vi, &k) in self.view.iter().enumerate() {
            let row = vi / cols;
            let rel = row as f32 - sc;
            if rel < -1.0 || rel > rows_vis as f32 {
                continue;
            }
            // Some e aparece nas bordas enquanto rola, sem corte seco.
            let edge = (1.0 + rel).clamp(0.0, 1.0).min((rows_vis as f32 - rel).clamp(0.0, 1.0));
            if edge < 0.01 {
                continue;
            }
            let fc = self.tile_f[k].value.clamp(0.0, 1.0);
            let base = R::new(x0 + (vi % cols) as f32 * (tw + gap), top + rel * (th + gap + 30.0), tw, th);
            let z = 1.0 + 0.07 * fc;
            let r = R::new(base.x - base.w * (z - 1.0) * 0.5, base.y - base.h * (z - 1.0) * 0.5, base.w * z, base.h * z);
            let g = &self.games[k];
            if fc > 0.01 {
                p.shadow(30, R::new(r.x, r.y + 14.0, r.w, r.h), 18.0, 36.0, white(0.18 * fc * edge));
            }
            let op = (0.8 + 0.2 * fc) * edge;
            let path = g.art.cover.clone().filter(|c| is_image(c)).or_else(|| tile_path(g));
            let drew = path.map(|t| p.image_cover(31, &t, r, 18.0, op, (0.5, 0.2), None)).unwrap_or(false);
            if !drew {
                p.gradient(31, r, 18.0, [0.16 * edge, 0.17 * edge, 0.23 * edge, 1.0], [0.07, 0.07, 0.10, 1.0], [0.6, 0.8]);
                let slot = self.tile_slots[k].clone();
                p.text(32, &slot, &initials(&g.title), HEAD, 40.0, 700, r.x + r.w * 0.5, r.y + th * 0.5 - 24.0, Anchor::Center, white(0.85 * edge), 0.0);
            }
            if drew && crate::screens::handheld::logo_overlay(g) {
                // Como no Android: escurecido embaixo, logo do jogo (ou o nome) por cima.
                p.gradient(32, R::new(r.x, r.y + r.h * 0.45, r.w, r.h * 0.55), 18.0, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.62 * op], [0.0, 1.0]);
                let lb = R::new(r.x + r.w * 0.11, r.y + r.h - 16.0 - r.h * 0.2, r.w * 0.78, r.h * 0.2);
                let logo = g.art.logo.clone().filter(|l| is_image(l));
                if logo.map(|l| p.image_contain_bc(33, &l, lb, op).is_some()) != Some(true) && fc <= 0.01 {
                    let nm = crate::ui::paint::ellipsize(&g.title, 18);
                    let slot = format!("{}.in", self.tile_slots[k]);
                    p.text(33, &slot, &nm, HEAD, 16.0, 700, r.x + r.w * 0.5, r.y + r.h - 34.0, Anchor::Center, white(0.9 * op), 0.0);
                }
            }
            if fc > 0.01 {
                p.stroke(33, R::new(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0), 22.0, 3.0, white(fc * edge));
                let name = crate::ui::paint::ellipsize(&g.title, 22);
                // Um slot por card: com um só, o nome do card que sai e o do que entra disputavam o
                // mesmo texto e o antigo aparecia distorcido durante a troca.
                let slot = format!("{}.name", self.tile_slots[k]);
                p.text(34, &slot, &name, HEAD, 18.0, 700, r.x + r.w * 0.5, r.y + r.h + 18.0, Anchor::Center, white(fc * edge), 0.0);
            }
            if edge > 0.5 {
                self.hits.push((base, Hit::Tile(vi)));
            }
        }
    }

    /// Grade: editar, favoritar e detalhes do jogo em foco, embaixo à direita (a mesma ordem do Destaque).
    fn draw_grid_bar(&mut self, p: &mut Painter) {
        let Some(g) = self.focused().cloned() else { return };
        let fav = self.fav.contains(&g.id);
        let y = p.h - 52.0 - 66.0;
        let more = R::new(p.w - EDGE - 66.0, y, 66.0, 66.0);
        let favr = R::new(more.x - 82.0, y, 66.0, 66.0);
        for r in [favr, more] {
            p.glass(40, r, 33.0, self.bg_cur.as_deref(), [0.11, 0.11, 0.13, 0.42], 1.0, false);
        }
        if let Some(&(full, line)) = crate::ui::star::STARS.get() {
            let c = if fav { rgb(0xffd76a, 1.0) } else { white(1.0) };
            let r = R::new(favr.x + 18.0, favr.y + 18.0, 30.0, 30.0);
            let q = p.quad(r).kind(prism_engine::compositor::QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color([c[0], c[1], c[2], 1.0]);
            p.push(41, if fav { full } else { line }, q);
        }
        p.text(41, "tv.more", "⋯", SYM, 28.0, 700, more.x + 33.0, more.y + 13.0, Anchor::Center, white(1.0), 0.0);
        self.hits.push((favr, Hit::Fav));
        self.hits.push((more, Hit::More));
    }

    fn draw_row(&mut self, p: &mut Painter) {
        let w = p.w;
        // Posições sem rolagem; a mola desloca a fileira para manter o foco à vista.
        let mut x = 0.0;
        let mut focus_x = 0.0;
        let mut xs = Vec::with_capacity(self.view.len());
        for (vi, &k) in self.view.iter().enumerate() {
            let f = self.tile_f[k].value.clamp(0.0, 1.2);
            let tile = 124.0 + 44.0 * f;
            xs.push((x, tile, f));
            if vi == self.i {
                focus_x = x;
            }
            x += tile + 18.0 + (20.0 + self.label_w[k]) * f.clamp(0.0, 1.0);
        }
        let room = w - EDGE * 2.0 - 134.0 - 400.0;
        self.row_scroll.set_target((focus_x - room * 0.5).max(0.0));
        let scroll = self.row_scroll.value;
        let cy = 150.0 + 90.0 + 34.0;
        for (vi, &k) in self.view.iter().enumerate() {
            let (x0, tile, f) = xs[vi];
            let x = EDGE + x0 - scroll;
            if x > w + 200.0 || x + tile + 400.0 < 0.0 {
                continue;
            }
            let r = R::new(x, cy - tile * 0.5, tile, tile);
            let radius = 18.0 + 6.0 * f;
            let fc = f.clamp(0.0, 1.0);
            let op = 0.55 + 0.45 * fc;
            if fc > 0.01 {
                p.shadow(30, R::new(r.x, r.y + 18.0, r.w, r.h), radius, 44.0, white(0.16 * fc));
            }
            let g = &self.games[k];
            let drew = tile_path(g).map(|t| p.image_cover(31, &t, r, radius, op, (0.5, 0.18), None)).unwrap_or(false);
            if !drew {
                p.gradient(31, r, radius, [0.16 * op, 0.17 * op, 0.23 * op, 1.0], [0.07, 0.07, 0.10, 1.0], [0.6, 0.8]);
                let initials = initials(&g.title);
                let slot = self.tile_slots[k].clone();
                p.text(32, &slot, &initials, HEAD, 30.0 + 10.0 * fc, 700, r.x + r.w * 0.5, cy - 20.0 - 6.0 * fc, Anchor::Center, white(0.85 * op), 0.0);
            }
            p.stroke(33, r, radius, 2.0, white(fc));
            self.hits.push((r, Hit::Tile(vi)));
            if fc > 0.02 {
                let name = crate::ui::paint::ellipsize(&g.title, 26);
                let (lw, _) = p.text(33, "tv.rowname", &name, HEAD, 24.0, 700, r.x + tile + 20.0, cy - 17.0, Anchor::Start, white(fc), 0.0);
                self.label_w[k] = lw.min(360.0);
            }
        }
    }

    fn draw_info(&mut self, p: &mut Painter, g: &Game, input: &InputRouter) {
        let h = p.h;
        let fav = self.fav.contains(&g.id);
        let buttons_y = h - 52.0 - 66.0;
        let meta_y = buttons_y - 34.0 - 26.0;
        let logo_box = R::new(EDGE, meta_y - 26.0 - 170.0, 620.0, 170.0);

        // Logo do jogo; sem logo, o nome em letra grande.
        let logo_r = g
            .art
            .logo
            .as_deref()
            .filter(|p| is_image(p))
            .and_then(|l| p.image_contain_lb(40, l, logo_box, 1.0));
        let right = match logo_r {
            Some(r) => r.x + r.w,
            None => {
                let size = if g.title.chars().count() > 28 { 56.0 } else { 72.0 };
                let (_, th) = p.measure("tv.bigtitle", &g.title, HEAD, size, 800, Anchor::Start, 900.0);
                let (tw, _) = p.measure("tv.bigtitle1", &g.title, HEAD, size, 800, Anchor::Start, 0.0);
                p.text(40, "tv.bigtitle", &g.title, HEAD, size, 800, EDGE, logo_box.y + logo_box.h - th, Anchor::Start, white(1.0), 900.0);
                EDGE + tw
            }
        };
        // Selo de plataforma/loja (contorno, caixa alta).
        let plat = if g.platform.key() == "pc" { "PC".to_string() } else { short_platform(g.platform.label()) };
        let tag = if g.platform.key() == "pc" { store_name(g).to_string() } else { plat.clone() }.to_uppercase();
        let _ = right;
        let tag_x = EDGE;
        let base_y = meta_y + 38.0;
        let console_logo = if g.platform.key() == "pc" { None } else { crate::ui::consoles::logo(g.platform.key()) };
        let store_icon: Option<std::path::PathBuf> = None; // loja: só o nome na caixa com borda
        if let Some(l) = console_logo {
            // Emulado: só o logo do console, uma vez.
            p.image_contain_lb(41, &l, R::new(tag_x, base_y - 40.0, 150.0, 40.0), 1.0);
        } else if let Some(ic) = store_icon {
            // Loja: só o ícone branco vazado, sem caixa.
            p.image_contain_lb(41, &ic, R::new(tag_x, base_y - 40.0, 44.0, 40.0), 1.0);
        } else if crate::ui::consoles::is_native_unknown(g) {
            // Jogo avulso, atalho da Steam ou nativo sem origem: o logo do Windows 11, branco vazado.
            let (sz, gap) = (15.0, 3.0);
            for (i, (dx, dy)) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
                let _ = i;
                p.rect(41, R::new(tag_x + dx * (sz + gap), base_y - 36.0 + dy * (sz + gap), sz, sz), 1.5, white(1.0));
            }
        } else {
            let (tw, _) = p.text(41, "tv.tag", &tag, BODY, 13.0, 600, tag_x + 12.0, base_y - 26.0, Anchor::Start, white(1.0), 0.0);
            p.stroke(41, R::new(tag_x, base_y - 32.0, tw + 24.0, 32.0), 8.0, 1.5, white(0.55));
        }
        if fav {
            let r = R::new(EDGE, logo_box.y - 24.0 - 34.0, 136.0, 34.0);
            p.glass(41, r, 9.0, self.bg_cur.as_deref(), [0.11, 0.11, 0.13, 0.42], 1.0, false);
            p.text(42, "tv.favchip", "★  FAVORITO", SYM, 13.0, 600, r.x + 12.0, r.y + 8.0, Anchor::Start, white(1.0), 0.0);
        }
        // Sem linha de tamanho/origem aqui: a etiqueta ao lado do título já diz de onde vem.

        // Jogar · ★ · ⋯
        let play = R::new(EDGE, buttons_y, 196.0, 66.0);
        p.rect(40, play, 33.0, white(1.0));
        play_icon(p, 41, play.x + 46.0, play.y + 24.0, 18.0, [0.0, 0.0, 0.0, 1.0]);
        p.text(41, "tv.play", "Jogar", HEAD, 24.0, 700, play.x + 78.0, play.y + 16.0, Anchor::Start, [0.0, 0.0, 0.0, 1.0], 0.0);
        self.hits.push((play, Hit::Play));
        let favr = R::new(play.x + play.w + 16.0, buttons_y, 66.0, 66.0);
        p.glass(40, favr, 33.0, self.bg_cur.as_deref(), [0.11, 0.11, 0.13, 0.42], 1.0, false);
        let star_c = if fav { rgb(0xffd76a, 1.0) } else { white(1.0) };
        if let Some(&(full, line)) = crate::ui::star::STARS.get() {
            let sz = 30.0;
            let r = R::new(favr.x + 33.0 - sz * 0.5, favr.y + 33.0 - sz * 0.5, sz, sz);
            let c = [star_c[0] * star_c[3], star_c[1] * star_c[3], star_c[2] * star_c[3], star_c[3]];
            let q = p.quad(r).kind(prism_engine::compositor::QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color(c);
            p.push(41, if fav { full } else { line }, q);
        }
        self.hits.push((favr, Hit::Fav));
        let more = R::new(favr.x + 66.0 + 16.0, buttons_y, 66.0, 66.0);
        p.glass(40, more, 33.0, self.bg_cur.as_deref(), [0.11, 0.11, 0.13, 0.42], 1.0, false);
        p.text(41, "tv.more", "⋯", SYM, 28.0, 700, more.x + 33.0, more.y + 13.0, Anchor::Center, white(1.0), 0.0);
        self.hits.push((more, Hit::More));
        let _ = input;
    }

    fn draw_page(&mut self, p: &mut Painter, g: &Game, e: f32, clock: &str, _input: &InputRouter) {
        let (w, h) = (p.w, p.h);
        let from = R::new(EDGE, 640.0, 620.0, 300.0);
        let to = R::new(24.0, 24.0, w - 48.0, h - 48.0);
        let r = R::lerp(from, to, e);
        let rad = 28.0 + 2.0 * e.min(1.0);
        let op = e.clamp(0.0, 1.0);
        let inner = ((e - 0.35) / 0.65).clamp(0.0, 1.0);
        let z = 100;
        p.shadow(z, R::new(r.x, r.y + 60.0, r.w, r.h), rad, 140.0, [0.0, 0.0, 0.0, 0.7 * op]);
        p.rect(z + 1, r, rad, [0.0196, 0.0196, 0.0235, op]);
        let hero_h = 600.0_f32.min(r.h);
        if let Some(hero) = hero_path(g) {
            p.image_cover(z + 2, &hero, R::new(r.x, r.y, r.w, hero_h), 0.0, op, (0.5, 0.3), Some((r, rad)));
        }
        let base = [0.0196, 0.0196, 0.0235];
        p.gradient(z + 3, R::new(r.x, r.y, r.w, hero_h + 2.0), 0.0, [base[0], base[1], base[2], 0.5 * op], [base[0], base[1], base[2], op], [0.0, 1.0]);
        p.gradient(z + 3, R::new(r.x, r.y, r.w * 0.6, hero_h), 0.0, [base[0], base[1], base[2], 0.75 * op], [base[0], base[1], base[2], 0.0], [1.0, 0.0]);
        p.stroke(z + 4, r, rad, 1.0, white(0.16 * op));
        self.hits.push((r, Hit::HomeScrim)); // bloqueia cliques atrás da página (sem ação própria)
        self.hits.pop();
        if inner <= 0.01 {
            return;
        }
        let a = inner;
        let (ox, oy) = (r.x, r.y);
        let z = z + 5;
        // Recolher (B) e hora.
        let col = R::new(ox + 72.0, oy + 40.0, 150.0, 48.0);
        p.glass(z, col, 24.0, None, [0.11, 0.11, 0.13, 0.42], a, false);
        p.stroke(z + 1, R::new(col.x + 10.0, col.y + 9.0, 30.0, 30.0), 15.0, 1.5, white(a));
        p.text(z + 1, "tv.pg.b", "B", BODY, 14.0, 700, col.x + 25.0, col.y + 15.0, Anchor::Center, white(a), 0.0);
        p.text(z + 1, "tv.pg.col", "Recolher", BODY, 17.0, 500, col.x + 50.0, col.y + 13.0, Anchor::Start, white(a), 0.0);
        self.hits.push((col, Hit::Collapse));
        p.text(z, "tv.pg.clock", clock, HEAD, 22.0, 600, ox + r.w - 72.0, oy + 50.0, Anchor::End, white(a), 0.0);

        // Logo/nome + Jogar + loja.
        let lb = R::new(ox + 72.0, oy + 250.0 - 150.0 + 60.0, 560.0, 150.0);
        let drew = g.art.logo.as_deref().filter(|p| is_image(p)).and_then(|l| p.image_contain_lb(z, l, lb, a)).is_some();
        if !drew {
            let size = if g.title.chars().count() > 28 { 52.0 } else { 64.0 };
            let (_, th) = p.measure("tv.pg.title", &g.title, HEAD, size, 800, Anchor::Start, 1100.0);
            p.text(z, "tv.pg.title", &g.title, HEAD, size, 800, lb.x, lb.y + lb.h - th, Anchor::Start, white(a), 1100.0);
        }
        let by = lb.y + lb.h + 30.0;
        let play = R::new(ox + 72.0, by, 184.0, 62.0);
        p.rect(z, play, 31.0, white(a));
        play_icon(p, z + 1, play.x + 42.0, play.y + 23.0, 16.0, [0.0, 0.0, 0.0, a]);
        p.text(z + 1, "tv.pg.play", "Jogar", HEAD, 22.0, 700, play.x + 72.0, play.y + 15.0, Anchor::Start, [0.0, 0.0, 0.0, a], 0.0);
        self.hits.push((play, Hit::Play));
        let stores = store_options(g);
        let store = stores[self.store_pick % stores.len()].clone();
        let (sw, _) = measure(&store, 19.0);
        let sr = R::new(play.x + play.w + 14.0, by, sw + 24.0 * 2.0 + 24.0, 62.0);
        p.glass(z, sr, 31.0, None, [0.11, 0.11, 0.13, 0.42], a, false);
        let (stw, _) = p.text(z + 1, "tv.pg.store", &store, HEAD, 19.0, 600, sr.x + 24.0, sr.y + 18.0, Anchor::Start, white(a), 0.0);
        p.text(z + 1, "tv.pg.caret", "▾", SYM, 16.0, 400, sr.x + 24.0 + stw + 12.0, sr.y + 19.0, Anchor::Start, white(a), 0.0);
        self.hits.push((sr, Hit::Store));

        // Seções.
        let mut sx = ox + 72.0;
        let sy = oy + 600.0;
        for (k, label) in SECTIONS.iter().enumerate() {
            let on = k == self.section;
            let c = if on { white(a) } else { [0.557, 0.557, 0.588, a] };
            let (tw, _) = p.text(z, &format!("tv.pg.sec{k}"), label, HEAD, 23.0, 600, sx, sy, Anchor::Start, c, 0.0);
            if on {
                p.rect(z, R::new(sx, sy + 38.0, tw, 3.0), 1.5, white(a));
            }
            self.hits.push((R::new(sx, sy - 6.0, tw, 50.0), Hit::Section(k)));
            sx += tw + 40.0;
        }

        // Painéis de vidro com dados reais.
        let top = oy + 676.0;
        let panels = self.section_panels();
        let cols = panels.len().max(4) as f32;
        let pw = (r.w - 144.0 - 22.0 * (cols - 1.0)) / cols;
        let ph = (r.h - 676.0 - 40.0).clamp(120.0, 330.0);
        for (k, sections::Panel { cap, value, note, big, open }) in panels.iter().enumerate() {
            let pr = R::new(ox + 72.0 + k as f32 * (pw + 22.0), top, pw, ph);
            p.glass(z, pr, 22.0, None, [0.11, 0.11, 0.13, 0.42], a, false);
            if open.is_some() {
                // Painel com ação: seta no canto e clicável (Enter abre o primeiro).
                p.text(z + 1, &format!("tv.pg.o{k}"), "↗", SYM, 20.0, 600, pr.x + pw - 28.0, pr.y + 24.0, Anchor::End, white(0.8 * a), 0.0);
                self.hits.push((pr, Hit::Panel(k)));
            }
            if self.pf == 4 && self.panel == k {
                p.stroke(z + 1, pr, 22.0, 3.0, white(a));
            }
            if self.section == EDIT_SECTION && k == crate::ui::edit::LOGO_ACTION {
                // Chave liga/desliga da logo.
                let lit = value == "Ligada";
                let tr = R::new(pr.x + pw - 92.0, pr.y + 60.0, 64.0, 34.0);
                p.rect(z + 1, tr, 17.0, if lit { [0.30, 0.78, 0.45, a] } else { white(0.22 * a) });
                p.rect(z + 2, R::new(if lit { tr.x + 34.0 } else { tr.x + 4.0 }, tr.y + 4.0, 26.0, 26.0), 13.0, white(a));
            }
            p.text(z + 1, &format!("tv.pg.k{k}"), &cap.to_uppercase(), BODY, 13.0, 600, pr.x + 28.0, pr.y + 28.0, Anchor::Start, [0.706, 0.706, 0.737, a], 0.0);
            let vs = if *big { 56.0 } else if self.section == EDIT_SECTION { 28.0 } else { 34.0 };
            p.text(z + 1, &format!("tv.pg.v{k}"), value, HEAD, vs, 700, pr.x + 28.0, pr.y + ph * 0.5 - vs * 0.6, Anchor::Start, white(a), pw - 56.0);
            p.text(z + 1, &format!("tv.pg.n{k}"), note, BODY, 17.0, 400, pr.x + 28.0, pr.y + ph - 28.0 - 22.0, Anchor::Start, [0.769, 0.769, 0.796, a], pw - 56.0);
        }
    }

    fn draw_splash(&mut self, p: &mut Painter, op: f32) {
        let (w, h) = (p.w, p.h);
        let z = 300;
        p.rect(z, R::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, op]);
        p.radial(z + 1, R::new(w * 0.1, h * 0.06, w * 0.8, h * 0.8), white(0.08 * op), white(0.0));
        self.hits.push((R::new(0.0, 0.0, w, h), Hit::CancelSplash));
        self.hits.pop();
        let Some(s) = &self.splash else { return };
        let (title, sub, t) = (s.title.clone(), s.subtitle.clone(), s.t);
        let cy = h * 0.5;
        p.text(z + 2, "tv.sp.t", &title, HEAD, 34.0, 700, w * 0.5, cy - 60.0, Anchor::Center, white(op), 1200.0);
        p.text(z + 2, "tv.sp.s", &sub, BODY, 19.0, 400, w * 0.5, cy - 6.0, Anchor::Center, [0.706, 0.706, 0.737, op], 0.0);
        // Grade de luzes 3×3 (keyframes do canvas: .1 → 1 em 40% → .1, ciclo de 2,43 s).
        let delays = [0.0, 1.35, 0.54, 1.89, 1.08, 2.16, 0.27, 1.62, 0.81];
        let curve = CubicBezier::from_array([0.05, 0.7, 0.1, 1.0]);
        let size = 56.0;
        let gx = w * 0.5 - size * 0.5;
        let gy = cy + 60.0;
        // Easter egg: dedo/analógico puxam as luzes, cada uma com um atraso diferente.
        let (lx, ly) = (self.light.0.value, self.light.1.value);
        for (n, d) in delays.iter().enumerate() {
            let (c, r) = ((n % 3) as f32, (n / 3) as f32);
            let ph = ((t + d) % 2.43) / 2.43;
            let o = if ph < 0.4 { 0.1 + 0.9 * curve.ease(ph / 0.4) } else { 1.0 - 0.9 * curve.ease((ph - 0.4) / 0.6) };
            let pull = 60.0 * (1.0 + n as f32 * 0.15);
            let cell = R::new(gx + (11.0 + 30.0 * c) * size / 100.0 + lx * pull, gy + (11.0 + 30.0 * r) * size / 100.0 + ly * pull, 18.0 * size / 100.0, 18.0 * size / 100.0);
            p.rect(z + 2, cell, 6.0 * size / 100.0, white(o * op));
        }
        // B Cancelar.
        let (lw, _) = measure("Cancelar", 17.0);
        p.text(z + 2, "tv.sp.c", "Cancelar", BODY, 17.0, 500, w - 96.0 - lw, h - 48.0 - 26.0, Anchor::Start, [0.604, 0.604, 0.635, op], 0.0);
        let bx = w - 96.0 - lw - 10.0 - 30.0;
        p.stroke(z + 2, R::new(bx, h - 48.0 - 30.0, 30.0, 30.0), 15.0, 1.5, [0.604, 0.604, 0.635, op]);
        p.text(z + 3, "tv.sp.b", "B", BODY, 13.0, 700, bx + 15.0, h - 48.0 - 24.0, Anchor::Center, [0.604, 0.604, 0.635, op], 0.0);
        self.hits.push((R::new(bx, h - 90.0, w - bx, 90.0), Hit::CancelSplash));
    }
}

// ───────────────────────── auxiliares ─────────────────────────

fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
}

/// Arte de fundo: hero, senão a larga, senão a capa.
fn hero_path(g: &Game) -> Option<PathBuf> {
    let a = &g.art;
    [&a.hero, &a.wide, &a.cover].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::wide(g))
}

/// Ícone quadrado da fileira: capa (recortada no alto), senão ícone, senão a larga.
fn tile_path(g: &Game) -> Option<PathBuf> {
    let a = &g.art;
    [&a.cover, &a.icon, &a.wide, &a.hero].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::cover(g))
}

fn initials(title: &str) -> String {
    let words: Vec<&str> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect::<String>().to_uppercase(),
        [a, b, ..] => format!("{}{}", a.chars().next().unwrap_or('?'), b.chars().next().unwrap_or('?')).to_uppercase(),
    }
}

use crate::screens::handheld::short_platform;

fn store_name(g: &Game) -> String {
    match g.source {
        SourceKind::Emulator => match &g.launch {
            Launch::Emulator { emulator, .. } => emulator.clone(),
            _ => "Emulador".into(),
        },
        s => s.label().to_string(),
    }
}

/// Lojas onde o jogo está (a união de duplicatas guarda as outras em `also_in`).
fn store_options(g: &Game) -> Vec<String> {
    let mut v = vec![store_name(g)];
    for id in &g.also_in {
        let label = id.split(':').next().unwrap_or(id).to_string();
        let label = match label.as_str() {
            "steam" => "Steam".to_string(),
            "epic" => "Epic Games".to_string(),
            "gog" => "GOG".to_string(),
            "xbox" => "Xbox".to_string(),
            other => other.to_string(),
        };
        if !v.contains(&label) {
            v.push(label);
        }
    }
    v
}

fn size_text(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1.0 {
        format!("{:.1} GB", gb).replace('.', ",")
    } else {
        format!("{} MB", bytes / 1_048_576)
    }
}

fn meta_line(g: &Game) -> String {
    let mut parts = vec![store_name(g)];
    if let Some(s) = g.size {
        parts.push(size_text(s));
    }
    if let Some(e) = &g.engine {
        parts.push(e.clone());
    }
    if g.also_in.len() > 0 {
        parts.push(format!("também em {} loja{}", g.also_in.len(), if g.also_in.len() > 1 { "s" } else { "" }));
    }
    parts.join(" · ")
}

type Panel = (String, String, String, bool);

fn overview_panels(g: &Game) -> Vec<Panel> {
    let launch = match &g.launch {
        Launch::Uri(_) => "Abre pela loja".to_string(),
        Launch::Exe { .. } => "Executável direto".to_string(),
        Launch::Appx { .. } => "Pacote da Microsoft Store".to_string(),
        Launch::Emulator { emulator, .. } => format!("Pelo {emulator}, sem a interface dele"),
    };
    let plat = if g.platform.key() == "pc" { "PC".to_string() } else { g.platform.label().to_string() };
    let dir = g.install_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_else(|| "Pasta não informada pela loja".into());
    let detect = g.engine.clone().unwrap_or_else(|| if g.confidence >= 100 { "Loja".into() } else { format!("{}%", g.confidence) });
    let signals = if g.signals.is_empty() { "Encontrado pela loja".to_string() } else { g.signals.iter().take(3).cloned().collect::<Vec<_>>().join(" · ") };
    vec![
        ("Loja".into(), store_name(g), match store_options(g).len().saturating_sub(1) { 0 => "Só nesta loja".to_string(), 1 => "Também em 1 outra loja".to_string(), n => format!("Também em {n} outras lojas") }, false),
        ("Plataforma".into(), plat, launch, false),
        ("Instalação".into(), g.size.map(size_text).unwrap_or_else(|| "—".into()), dir, g.size.is_some()),
        ("Detecção".into(), detect, signals, false),
    ]
}


/// Largura aproximada de um texto (para posicionar antes de desenhar).
fn measure(s: &str, size: f32) -> (f32, f32) {
    (s.chars().count() as f32 * size * 0.56, size * 1.3)
}

/// Chip com contorno (L1/R1) centrado verticalmente em `mid`. Devolve a largura.
fn chip(p: &mut Painter, z: u32, slot: &str, s: &str, x: f32, mid: f32, color: [f32; 4]) -> f32 {
    let w = measure(s, 13.0).0 + 18.0;
    p.stroke(z, R::new(x, mid - 14.0, w, 28.0), 7.0, 1.0, white(0.35));
    p.text(z, slot, s, BODY, 13.0, 600, x + w * 0.5, mid - 9.0, Anchor::Center, color, 0.0);
    w
}

/// Triângulo de "play" feito de três quads finos girados não existe no motor: usa o glifo.
fn play_icon(p: &mut Painter, z: u32, x: f32, y: f32, size: f32, color: [f32; 4]) {
    p.text(z, &format!("tv.playicon.{}", size as u32), "▶", SYM, size, 400, x, y - size * 0.25, Anchor::Center, color, 0.0);
}

/// Texturas do gato para a marca do cabeçalho (preenchidas pelo app ao criar a GPU).
pub static MARK: std::sync::OnceLock<prism_cat::CatAssets> = std::sync::OnceLock::new();

/// Marca do PrismHub: o gato do protótipo (mesma silhueta, orelha de vidro, olhos), parado.
fn draw_mark(p: &mut Painter, z: u32, r: R, op: f32) {
    let k = p.k;
    let c = [(r.x + r.w * 0.5) * k, (r.y + r.h * 0.5) * k];
    if let Some(a) = MARK.get() {
        let pose = crate::ui::mark::pose(op);
        crate::ui::mark::set_rect(c[0], c[1], r.h * k * 0.6);
        a.draw(p.canvas, z, prism_cat::CatPlacement::centered(c, r.h * k * 0.95), &pose);
        return;
    }
    let half = [r.w * 0.33 * k, r.h * 0.33 * k];
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let q = prism_engine::compositor::QuadInstance::new(c, half, [s, s, -s, s], 1.0)
        .radius(r.w * 0.12 * k)
        .color(white(0.95 * op))
        .border(1.5 * k, white(0.9 * op));
    p.push(z, prism_engine::compositor::TextureId::WHITE, q);
}

#[cfg(windows)]
fn clock_text() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

#[cfg(not(windows))]
fn clock_text() -> String {
    String::new()
}
