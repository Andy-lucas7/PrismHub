//! Liga a transmissão (`prism-stream`) ao hub: descobre qual jogo está aberto, anuncia na rede,
//! pede o código, abre o jogo escolhido e encerra quando ele fecha.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use prism_library::running::{is_helper, STORES};
use prism_library::{Game, Library, Picture};
use prism_stream::net::Offer;
use prism_stream::session::{Failure, Host, Item, Status};

use crate::elevation;
use crate::overlay::{sys, tasks, Overlay};
use crate::system::controls;

/// O que se quer transmitir. Sem janela, o jogo ainda vai ser aberto.
#[derive(Clone)]
pub struct Target {
    pub title: String,
    pub game: Option<Game>,
    pub hwnd: isize,
}

/// O que as telas precisam saber para desenhar.
#[derive(Clone, Default, PartialEq)]
pub struct Air {
    pub phone: Option<String>,
    pub pairing: bool,
    /// Celulares que responderam e quantos deles mostram um código.
    pub phones: usize,
    pub waiting: usize,
    pub failure: Option<Failure>,
}

impl Air {
    /// Linha de estado do popup do código. O segundo valor: é erro.
    pub fn message(&self) -> (String, bool) {
        match &self.failure {
            Some(Failure::WrongCode) => ("Código não confere. Confira no celular.".into(), true),
            Some(Failure::Network) => ("O celular saiu da rede. Digite o código de novo.".into(), true),
            Some(Failure::Other(e)) => (e.clone(), true),
            _ if self.pairing => ("Conectando…".into(), false),
            _ if self.phones == 0 => ("Nenhum celular na rede ainda. Abra o PrismHub no celular, no mesmo Wi-Fi.".into(), false),
            _ if self.waiting == 0 => ("Toque no card do jogo no celular para ver o código.".into(), false),
            _ => ("Digite o código que está no celular.".into(), false),
        }
    }
}

pub enum Event {
    /// Conectou: fechar os popups e, se for o caso, abrir este jogo.
    /// `remote`: o pedido veio do celular emparelhado, com o PrismHub talvez escondido.
    Connected { phone: String, launch: Option<Box<Game>>, remote: bool },
    /// O código foi recusado: as casas tremem e limpam.
    Refused,
    /// O jogo que o celular esperava não veio: abrir.
    Launch(Box<Game>),
    Ended(String),
}

struct Playing {
    hwnd: isize,
    title: String,
    game: Option<Game>,
    /// Chute: a janela que estava na frente enquanto o jogo pedido não aparecia. Vale só para a imagem
    /// desta transmissão; não é um jogo aberto.
    guessed: bool,
    /// O chute pode virar o jogo depois de um tempo (só quando não há outra forma de reconhecê-lo).
    lasting: bool,
    /// Janela do lançador de um atalho: a do jogo ainda pode vir depois.
    launcher: bool,
}

type Jpeg = Option<Arc<Vec<u8>>>;

pub struct Cast {
    host: Host,
    pub air: Air,
    status: Status,
    playing: Option<Playing>,
    target: Option<Target>,
    /// Jogo que a transmissão mandou abrir e ainda não tem janela.
    opening: Option<(Game, Instant)>,
    /// Último jogo que o hub mandou abrir e ainda não mostrou janela: id e quando.
    launched: Option<(String, Instant)>,
    /// Pedido do celular por um jogo que já está a caminho: espera a janela em vez de abrir outro.
    waiting: Option<Game>,
    /// Foi o celular que escolheu esse jogo: se for preciso abri-lo, ele é do celular.
    picked: bool,
    /// Desde quando a transmissão está sem janela.
    lost: Option<Instant>,
    /// Jogo que o celular abriu pela biblioteca: id, janela (0 até aparecer) e quando foi pedido.
    mine: Option<(String, isize, Instant)>,
    /// O celular encerrou antes de a janela desse jogo aparecer.
    closing: bool,
    checked: Instant,
    /// Jogo que a cópia anterior entregou ao reabrir como administrador.
    resume: Option<Resume>,
    /// Resposta do pedido de administrador ao Windows.
    elevating: Option<mpsc::Receiver<bool>>,
    /// Andamento da instalação do monitor virtual.
    driver_job: Option<mpsc::Receiver<crate::vdriver_job::Step>>,
    /// O Windows está esperando um OK na tela do PC.
    confirming: bool,
    /// Já há uma cópia elevada esperando este processo sair: nada mais é atendido.
    leaving: bool,
    wake: Arc<dyn Fn() + Send + Sync>,
    art: HashMap<PathBuf, Jpeg>,
    art_tx: mpsc::Sender<(PathBuf, Jpeg)>,
    art_rx: mpsc::Receiver<(PathBuf, Jpeg)>,
}

const LOOK: Duration = Duration::from_millis(500);
/// Jogo que troca de janela (do lançador para o jogo) tem este tempo para mostrar a nova.
const GONE: Duration = Duration::from_secs(6);
/// Sem reconhecer o exe depois disto, vale a janela que estiver na frente, para o celular não esperar
/// com o jogo já aberto. É provisório: o exe reconhecido ou outra janela na frente tomam o lugar.
const GUESS: Duration = Duration::from_secs(8);
/// Depois disto o chute vale como o jogo.
const SETTLE: Duration = Duration::from_secs(25);
const GIVE_UP: Duration = Duration::from_secs(180);
/// Loja atualizando ou sincronizando: até isto um jogo recém-pedido ainda pode nem ter processo.
const COMING: Duration = Duration::from_secs(45);

impl Cast {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
        let (art_tx, art_rx) = mpsc::channel();
        Self {
            host: Host::new(pc_id(), name, wake.clone(), Library::default_dir().join("paired-phones.json")),
            air: Air::default(),
            status: Status::Idle,
            playing: None,
            target: None,
            opening: None,
            launched: None,
            waiting: None,
            picked: false,
            lost: None,
            mine: None,
            closing: false,
            checked: Instant::now(),
            resume: std::env::args().skip_while(|a| a != RESUME_ARG).nth(1).and_then(|a| Resume::parse(&a)),
            elevating: None,
            driver_job: None,
            confirming: false,
            leaving: false,
            wake,
            art: HashMap::new(),
            art_tx,
            art_rx,
        }
    }

    /// O jogo aberto agora, para o "Jogando agora" da grade.
    /// O que foi mandado para o celular, mesmo que o jogo ainda esteja abrindo.
    pub fn on_air(&self) -> Option<Target> {
        self.target.clone().or_else(|| self.playing())
    }

    pub fn playing(&self) -> Option<Target> {
        self.playing.as_ref().filter(|p| !p.guessed).map(|p| Target { title: p.title.clone(), game: p.game.clone(), hwnd: p.hwnd })
    }

    pub fn connect(&mut self, code: &str) {
        let title = self.target.as_ref().map(|t| t.title.clone()).unwrap_or_default();
        self.host.clear_failure();
        self.host.connect(code, &title);
    }

    /// Celulares emparelhados, para as configurações: id, nome e quando conectou.
    pub fn paired(&self) -> Vec<(String, String, String)> {
        let now = prism_stream::links::now();
        self.host.links().into_iter().map(|l| (l.id, l.name, since(now.saturating_sub(l.last)))).collect()
    }

    pub fn forget(&mut self, id: &str) {
        self.host.forget(id);
    }

    pub fn clear_failure(&mut self) {
        self.host.clear_failure();
    }

    /// O hub mandou o Windows abrir este jogo.
    pub fn launched(&mut self, id: &str) {
        self.launched = Some((id.to_owned(), Instant::now()));
    }

    /// O Windows recusou: não há o que esperar.
    pub fn launch_failed(&mut self) {
        self.launched = None;
    }

    /// Sem janela ainda, mas já abrindo: pedido há pouco ou com o processo de pé.
    fn coming(&self, ov: &Overlay, id: &str) -> bool {
        self.launched.as_ref().is_some_and(|(x, at)| x == id && at.elapsed() < COMING)
            || tasks::any_process(|exe, pid| !is_helper(exe) && ov.recognize(exe, pid).is_some_and(|(g, _)| g.id == id))
    }

    /// O que abrir agora: nada, se o jogo já está a caminho.
    fn unless_coming(&mut self, ov: &Overlay, game: Option<Game>) -> Option<Game> {
        self.waiting = game.clone().filter(|g| self.coming(ov, &g.id));
        game.filter(|_| self.waiting.is_none())
    }

    /// O jogo pedido ainda está a caminho: a janela que está aberta agora é de outro.
    pub fn awaiting(&self) -> bool {
        self.waiting.is_some()
    }

    pub fn stop(&mut self) {
        self.waiting = None;
        self.opening = None;
        self.host.stop();
    }

    pub fn text_focus(&self, on: bool) {
        self.host.text_focus(on);
    }

    /// Transmitindo para um celular sem controle físico: quem abre o teclado é ele.
    pub fn phone_types(&self) -> bool {
        self.streaming() && !self.host.phone_has_pad()
    }

    /// `hwnd` é o jogo aberto (jogo desenha os próprios campos e não os informa).
    pub fn is_game(&self, hwnd: isize) -> bool {
        self.playing.as_ref().is_some_and(|p| p.hwnd == hwnd)
    }

    pub fn streaming(&self) -> bool {
        self.air.phone.is_some()
    }

    /// Há alguém vendo no celular.
    pub fn watched(&self) -> bool {
        self.streaming() && self.host.watching()
    }

    /// Anda tudo. `asking` = o que o popup do código (aberto) quer transmitir.
    pub fn tick(&mut self, ov: &Overlay, own: &[isize], share: bool, asking: Option<Target>, games: &[Game]) -> (bool, Option<Event>) {
        let mut event = None;
        if self.leaving {
            return (false, None);
        }
        if let Some(r) = self.resume.take() {
            self.adopt(r, games);
        }
        self.elevation();
        self.driver();
        // Sem atender mais nada: quem responde o celular daqui em diante é a cópia elevada.
        if self.leaving {
            return (true, None);
        }
        while let Ok((p, a)) = self.art_rx.try_recv() {
            self.art.insert(p, a);
        }
        if let Some(phone) = self.host.caller() {
            let games = games.to_vec();
            let playing = self.playing.as_ref().map(|p| p.title.clone()).unwrap_or_default();
            self.host.answer(phone, playing, Box::new(move || games.into_iter().map(item).collect()));
        }
        if self.host.take_close() {
            // Só o jogo que esta transmissão está mostrando e que o celular abriu.
            let shown = self.target.as_ref().and_then(|t| t.game.as_ref()).map(|g| g.id.as_str());
            self.closing = self.mine.as_ref().is_some_and(|m| Some(m.0.as_str()) == shown);
            self.close_mine();
        }
        let status = self.host.status();
        let called = matches!(status, Status::On { .. }).then(|| self.host.take_called()).flatten();
        if let (Some(asked), Status::On { phone, .. }) = (called, &status) {
            self.closing = false;
            self.picked = asked.is_some();
            let wanted = asked.and_then(|id| {
                let open = self.playing().filter(|t| t.game.as_ref().is_some_and(|g| g.id == id));
                // Aberto mas atrás de outra janela (ou de antes do PrismHub): entra nele, sem abrir de novo.
                let open = open.or_else(|| self.find_open(ov, &id));
                // Já aberto no PC não é do celular, a menos que ele mesmo o tenha aberto antes.
                // O que o PC está abrindo sozinho também não.
                if open.is_none() && !self.coming(ov, &id) {
                    self.mine = Some((id.clone(), 0, Instant::now()));
                }
                open.or_else(|| games.iter().find(|g| g.id == id).map(|g| Target { title: g.title.clone(), game: Some(g.clone()), hwnd: 0 }))
            });
            match wanted.or_else(|| self.playing()) {
                Some(t) => {
                    self.host.set_window(t.hwnd);
                    let wanted = t.game.clone().filter(|_| t.hwnd == 0);
                    // Entrou pela janela do lançador: a do jogo ainda vem, e a transmissão espera por ela.
                    let launcher = self.playing.as_ref().is_some_and(|p| p.launcher && p.hwnd == t.hwnd);
                    self.opening = t.game.clone().filter(|_| t.hwnd == 0 || launcher).map(|g| (g, Instant::now()));
                    let launch = self.unless_coming(ov, wanted);
                    self.lost = None;
                    self.target = Some(t);
                    self.status = status.clone();
                    event = Some(Event::Connected { phone: phone.clone(), launch: launch.map(Box::new), remote: true });
                }
                None => {
                    self.host.stop();
                    self.status = Status::Idle;
                    event = Some(Event::Ended("Não há jogo aberto para transmitir.".into()));
                }
            }
        } else if status != self.status {
            match (&self.status, &status) {
                (Status::Idle | Status::Pairing | Status::Failed(_), Status::On { phone, .. }) => {
                    let t = self.target.clone();
                    self.picked = false;
                    self.host.set_window(t.as_ref().map_or(0, |t| t.hwnd));
                    let launch = t.filter(|t| t.hwnd == 0).and_then(|t| t.game);
                    self.opening = launch.clone().map(|g| (g, Instant::now()));
                    let launch = self.unless_coming(ov, launch);
                    self.lost = None;
                    event = Some(Event::Connected { phone: phone.clone(), launch: launch.map(Box::new), remote: false });
                }
                (Status::Pairing, Status::Failed(Failure::WrongCode | Failure::Network)) => event = Some(Event::Refused),
                // A primeira imagem saiu: a sessão continua.
                (Status::On { .. }, Status::On { .. }) => {}
                (Status::On { .. }, Status::Failed(Failure::Other(e))) => event = Some(Event::Ended(e.clone())),
                (Status::On { .. }, _) => event = Some(Event::Ended("A transmissão acabou".into())),
                _ => {}
            }
            if !matches!(status, Status::On { .. }) {
                self.opening = None;
                self.waiting = None;
            }
            self.status = status.clone();
        }
        let on = matches!(self.status, Status::On { .. });
        let shown = self.on_air().filter(|_| on).and_then(|t| t.game);
        self.host.showing(shown.as_ref().map(|g| [g.id.as_str(), g.title.as_str(), g.platform.key()]));
        // Sem transmissão o chute não vale nada: a janela (Steam, navegador) segue viva com o jogo fechado.
        if !on {
            self.playing.take_if(|p| p.guessed);
        }

        if self.checked.elapsed() >= LOOK {
            self.checked = Instant::now();
            self.look(ov, own);
            if let Some(g) = self.waiting.clone().filter(|_| on) {
                if let Some(t) = self.find_open(ov, &g.id) {
                    self.waiting = None;
                    sys::focus_window(t.hwnd);
                } else if !self.coming(ov, &g.id) {
                    self.waiting = None;
                    self.opening = Some((g.clone(), Instant::now()));
                    if self.picked {
                        self.mine = Some((g.id.clone(), 0, Instant::now()));
                    }
                    event = Some(Event::Launch(Box::new(g)));
                }
            }
            // A janela do pedido apareceu: fechado depois disto, pode abrir de novo na hora.
            let shown = self.playing.as_ref().filter(|p| !p.guessed && !p.launcher).and_then(|p| p.game.as_ref());
            if self.launched.as_ref().is_some_and(|(id, _)| shown.is_some_and(|g| &g.id == id)) {
                self.launched = None;
            }
            self.track_mine();
            let blocked = sys::foreground()
                .filter(|f| on && !own.contains(&f.hwnd) && elevation::above_us(f.pid))
                .map(|f| match self.playing.as_ref().filter(|p| p.hwnd == f.hwnd) {
                    Some(p) => p.title.clone(),
                    None => f.title,
                });
            self.host.admin_block(blocked.as_deref());
            if on && self.follow(own) {
                self.host.stop();
                self.status = Status::Idle;
                event = Some(Event::Ended("O jogo fechou. A transmissão acabou.".into()));
            }
        }

        // Na rede aparece o jogo do popup ou, com a opção ligada, o que está aberto.
        // Conectado, o popup só mostra o visto: o alvo já é o que o jogo abriu.
        if asking.is_some() && !on {
            self.target = asking.clone();
        }
        let offer = match (&asking, &self.playing) {
            _ if on => None,
            (Some(t), _) => {
                let (title, game) = (t.title.clone(), t.game.clone());
                Some(Offer { title, art: self.jpeg(game.as_ref()), playing: t.hwnd != 0, window: t.hwnd })
            }
            (None, Some(p)) if share && !p.guessed => {
                let (title, game, window) = (p.title.clone(), p.game.clone(), p.hwnd);
                Some(Offer { title, art: self.jpeg(game.as_ref()), playing: true, window })
            }
            _ => None,
        };
        self.host.announce(offer, asking.is_some() && !on);

        let phones = if asking.is_some() { self.host.phones() } else { Vec::new() };
        let air = Air {
            phone: match &self.status {
                Status::On { phone, .. } => Some(phone.clone()),
                _ => None,
            },
            pairing: self.status == Status::Pairing,
            phones: phones.len(),
            waiting: phones.iter().filter(|p| p.waiting).count(),
            failure: match &self.status {
                Status::Failed(f) => Some(f.clone()),
                _ => None,
            },
        };
        let changed = air != self.air || event.is_some();
        self.air = air;
        (changed, event)
    }

    /// Procura o jogo entre todas as janelas abertas, e não só na da frente.
    fn find_open(&mut self, ov: &Overlay, id: &str) -> Option<Target> {
        let (hwnd, game, launcher) = tasks::list()
            .into_iter()
            .filter_map(|t| {
                let (g, launcher) = ov.recognize(t.exe.as_deref()?, t.pid)?;
                (g.id == id).then_some((t.hwnd, g, launcher))
            })
            // A janela do jogo antes da do lançador.
            .min_by_key(|w| w.2)?;
        self.playing = Some(Playing { hwnd, title: game.title.clone(), game: Some(game.clone()), guessed: false, lasting: false, launcher });
        Some(Target { title: game.title.clone(), game: Some(game), hwnd })
    }

    /// Jogo que a cópia anterior estava transmitindo: vale como aberto sem precisar reconhecê-lo de novo.
    fn adopt(&mut self, r: Resume, games: &[Game]) {
        if !sys::window_alive(r.hwnd) {
            return;
        }
        let game = games.iter().find(|g| g.id == r.game).cloned();
        let title = game.as_ref().map(|g| g.title.clone()).or_else(|| sys::window_title(r.hwnd));
        let Some(title) = title else { return };
        if let Some(g) = game.as_ref().filter(|_| r.mine) {
            self.mine = Some((g.id.clone(), r.hwnd, Instant::now()));
        }
        self.playing = Some(Playing { hwnd: r.hwnd, title, game, guessed: false, lasting: false, launcher: false });
    }

    /// O pedido do celular para reabrir como administrador. A pergunta do Windows segura a thread que
    /// pede, então ela é outra; este processo só sai depois do sim.
    fn elevation(&mut self) {
        match self.elevating.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(true)) => {
                self.elevating = None;
                self.leaving = true;
                self.host.restarting();
                crate::window::exit_hub();
            }
            Some(Ok(false) | Err(mpsc::TryRecvError::Disconnected)) => {
                self.elevating = None;
                self.host.elevate_refused();
            }
            Some(Err(mpsc::TryRecvError::Empty)) => {}
            None => {}
        }
        if !self.host.take_elevate() || self.elevating.is_some() || elevation::we() {
            return;
        }
        // O pid para a cópia nova esperar este sair; minimizada, para o jogo seguir na frente.
        let mut args: Vec<OsString> =
            vec!["--after".into(), std::process::id().to_string().into(), controls::MINIMIZED_ARG.into()];
        if let Some(p) = self.playing.as_ref().filter(|p| !p.guessed) {
            let id = p.game.as_ref().map_or_else(String::new, |g| g.id.clone());
            let mine = self.mine.as_ref().is_some_and(|m| m.0 == id);
            args.extend([RESUME_ARG.into(), Resume { hwnd: p.hwnd, mine, game: id }.to_string().into()]);
        }
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let _ = tx.send(elevation::reopen_as_admin(&args));
            wake();
        });
        self.elevating = Some(rx);
    }

    /// Instalação ou remoção do monitor virtual do ultrawide, fora da thread da tela.
    fn driver(&mut self) {
        while let Some((step, why)) = self.driver_job.as_ref().and_then(|j| j.try_recv().ok()) {
            self.host.driver_report(step, &why);
            if matches!(step, "done" | "refused" | "failed") {
                self.driver_job = None;
            }
            self.confirming = step == "waiting";
        }
        let asked = self.host.take_driver();
        if let (Some(ask), None) = (asked, &self.driver_job) {
            self.driver_job = Some(crate::vdriver_job::start(ask, self.wake.clone()));
        }
    }

    /// Há uma confirmação do Windows (administrador ou driver) possivelmente na tela do PC.
    pub fn confirming(&self) -> bool {
        self.confirming
    }

    /// Procura o jogo em primeiro plano. O que já foi achado vale enquanto a janela existir.
    fn look(&mut self, ov: &Overlay, own: &[isize]) {
        if self.playing.as_ref().is_some_and(|p| !sys::window_shown(p.hwnd)) {
            self.playing = None;
        }
        let Some(f) = sys::foreground().filter(|f| !own.contains(&f.hwnd)) else { return };
        if self.playing.as_ref().is_some_and(|p| p.hwnd == f.hwnd) {
            return;
        }
        if let Some((g, launcher)) = f.exe.as_deref().and_then(|e| ov.recognize(e, f.pid)) {
            self.playing = Some(Playing { hwnd: f.hwnd, title: g.title.clone(), game: Some(g), guessed: false, lasting: false, launcher });
        } else if let Some((g, at)) = self.opening.as_ref().filter(|(_, at)| at.elapsed() > GUESS) {
            // Launcher ou emulador desconhecido: vale o que está na frente, mesmo que um jogo aberto antes
            // ainda esteja anotado.
            let other = self.playing.as_ref().is_none_or(|p| p.guessed || p.game.as_ref().is_none_or(|x| x.id != g.id));
            if other {
                let shell = f.exe.as_ref().and_then(|e| e.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
                if !shell && !f.title.is_empty() && at.elapsed() < GIVE_UP {
                    // Só vira jogo aberto se o exe não tem como ser reconhecido e o programa nasceu do pedido.
                    let age = f.started.and_then(|s| s.elapsed().ok());
                    let lasting = may_last(g.install_dir.is_some(), f.exe.as_deref(), age, at.elapsed());
                    self.playing = Some(Playing { hwnd: f.hwnd, title: g.title.clone(), game: Some(g.clone()), guessed: true, lasting, launcher: false });
                }
            }
        }
    }

    /// Segue a janela do jogo que o celular abriu; fechado (ou nunca aberto), esquece.
    fn track_mine(&mut self) {
        let Some((id, hwnd, at)) = &mut self.mine else { return };
        // Um chute nunca vira o "jogo do celular": fechá-lo fecharia o programa errado.
        let same = self.playing.as_ref().filter(|p| !p.guessed && p.game.as_ref().is_some_and(|g| g.id == *id));
        match same {
            Some(p) => *hwnd = p.hwnd,
            // Cedo assim pode ter sido o lançador passando a vez: a janela do jogo ainda vem.
            None if *hwnd != 0 && !sys::window_alive(*hwnd) && at.elapsed() < SETTLE => *hwnd = 0,
            None if *hwnd != 0 && !sys::window_alive(*hwnd) => self.mine = None,
            None if *hwnd == 0 && at.elapsed() > GIVE_UP => self.mine = None,
            None => {}
        }
        if self.closing {
            self.close_mine();
        }
    }

    /// Fecha como o X da janela (o jogo pode salvar), assim que ela existir.
    fn close_mine(&mut self) {
        if !self.closing {
            return;
        }
        match &self.mine {
            Some((_, hwnd, _)) if *hwnd != 0 => {
                sys::close_window(*hwnd);
                self.mine = None;
                self.closing = false;
            }
            Some(_) => {}
            None => self.closing = false,
        }
    }

    /// Mantém a transmissão na janela certa. `true` = o jogo acabou.
    fn follow(&mut self, own: &[isize]) -> bool {
        // Transmitindo um programa fora da biblioteca: a janela dele é a referência.
        if let Some(t) = self.target.as_ref().filter(|t| t.hwnd != 0 && !own.contains(&t.hwnd)) {
            if sys::window_shown(t.hwnd) {
                self.lost = None;
                return false;
            }
        }
        let same = |g: &Option<Game>, p: &Playing| match (g, &p.game) {
            (Some(a), Some(b)) => a.id == b.id,
            _ => false,
        };
        let wanted = self.target.as_ref().and_then(|t| t.game.clone());
        if let Some(p) = self.playing.as_ref().filter(|p| same(&wanted, p)) {
            self.host.set_window(p.hwnd);
            let (hwnd, guessed, lasting, launcher) = (p.hwnd, p.guessed, p.lasting, p.launcher);
            if let Some(t) = &mut self.target {
                t.hwnd = hwnd;
            }
            // Chute ou lançador deixam a abertura em aberto por um tempo: a janela certa ainda pode aparecer.
            if (!guessed && !launcher) || self.opening.as_ref().is_none_or(|(_, at)| at.elapsed() > SETTLE) {
                self.opening = None;
                if let Some(p) = &mut self.playing {
                    p.guessed &= !lasting;
                }
            }
            self.lost = None;
            return false;
        }
        if let Some((_, at)) = &self.opening {
            return at.elapsed() > GIVE_UP;
        }
        self.lost.get_or_insert_with(Instant::now).elapsed() > GONE
    }

    /// Capa em JPEG para o celular, feita uma vez fora da thread da tela.
    fn jpeg(&mut self, g: Option<&Game>) -> Jpeg {
        let g = g?;
        // Com arte sem logo e logo separada, o celular recebe o mesmo "ícone" do card do PC.
        let (path, logo) = match crate::ui::edit::card_art(g) {
            Some((back, logo)) => (back.to_path_buf(), Some(logo.to_path_buf())),
            None => match g.art.picture()? {
                Picture::Cover(p) | Picture::Wide(p) | Picture::Icon(p) => (p.to_path_buf(), None),
            },
        };
        if let Some(a) = self.art.get(&path) {
            return a.clone();
        }
        self.art.insert(path.clone(), None);
        let tx = self.art_tx.clone();
        std::thread::spawn(move || {
            let a = match &logo {
                Some(logo) => compose(&path, logo),
                None => shrink(&path, None),
            };
            let _ = tx.send((path, a));
        });
        None
    }
}

const RESUME_ARG: &str = "--retomar";

/// O jogo aberto, passado na linha de comando para a cópia elevada.
#[derive(Debug, PartialEq)]
struct Resume {
    hwnd: isize,
    /// Foi o celular que abriu: ele ainda pode fechar.
    mine: bool,
    /// Vazio: programa fora da biblioteca.
    game: String,
}

impl Resume {
    fn parse(s: &str) -> Option<Self> {
        let mut parts = s.splitn(3, ':');
        let hwnd = parts.next()?.parse().ok().filter(|h| *h != 0)?;
        let mine = parts.next()? == "1";
        Some(Self { hwnd, mine, game: parts.next()?.to_owned() })
    }
}

impl std::fmt::Display for Resume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{}", self.hwnd, u8::from(self.mine), self.game)
    }
}

/// Um chute pode passar a valer como o jogo aberto? Jogo com pasta de instalação é reconhecido pelo
/// exe: outra janela nunca é ele. Sem a pasta, só um programa que começou depois do pedido e não é
/// uma loja (a Steam e o aviso de atualização continuam abertos com o jogo fechado).
fn may_last(has_dir: bool, exe: Option<&std::path::Path>, age: Option<Duration>, asked: Duration) -> bool {
    let store = exe.and_then(|e| e.file_name()).is_none_or(|n| STORES.iter().any(|s| n.eq_ignore_ascii_case(s)));
    !has_dir && !store && age.is_some_and(|a| a <= asked)
}

/// Um jogo na biblioteca do celular. A capa só é lida se o celular pedir a lista.
fn item(g: Game) -> Item {
    let (id, title) = (g.id.clone(), g.title.clone());
    let art = Box::new(move || {
        let logo = g.art.logo.as_deref().filter(|_| crate::screens::handheld::logo_overlay(&g));
        match g.art.picture()? {
            Picture::Cover(p) | Picture::Wide(p) | Picture::Icon(p) => shrink(p, logo).map(|a| a.to_vec()),
        }
    });
    Item { id, title, art }
}

fn since(secs: u64) -> String {
    match secs {
        0..=119 => "Conectou agora há pouco".into(),
        120..=7199 => format!("Última conexão há {} min", secs / 60),
        7200..=172_799 => format!("Última conexão há {} h", secs / 3600),
        _ => format!("Última conexão há {} dias", secs / 86_400),
    }
}

/// Quadrado 320×320: a arte recortada no centro, um pouco escurecida, e a logo por cima.
fn compose(back: &std::path::Path, logo: &std::path::Path) -> Jpeg {
    let open = |p: &std::path::Path| image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok();
    let mut base = open(back)?.resize_to_fill(320, 320, image::imageops::FilterType::Triangle).to_rgba8();
    for px in base.pixels_mut() {
        for c in &mut px.0[..3] {
            *c = (*c as u32 * 160 / 255) as u8;
        }
    }
    let logo = open(logo)?.resize(294, 243, image::imageops::FilterType::Triangle).to_rgba8();
    let (x, y) = ((320 - logo.width()) / 2, (320 - logo.height()) / 2);
    image::imageops::overlay(&mut base, &logo, x.into(), y.into());
    let rgb = image::DynamicImage::ImageRgba8(base).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&rgb).ok()?;
    Some(Arc::new(out))
}

/// No máximo 320×480, qualidade 85. `logo`: por cima da capa, como na home.
fn shrink(path: &std::path::Path, logo: Option<&std::path::Path>) -> Jpeg {
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let small = if img.width() > 320 || img.height() > 480 { img.resize(320, 480, image::imageops::FilterType::Triangle) } else { img };
    // Transparência (ícone de exe) vira fundo escuro, e não preto recortado.
    let mut rgba = small.to_rgba8();
    if let Some(l) = logo.and_then(|l| image::ImageReader::open(l).ok()?.with_guessed_format().ok()?.decode().ok()) {
        let (w, h) = (rgba.width(), rgba.height());
        // Escurece de 45% para baixo até 62%, e a logo entra nos 78% da largura.
        let from = h * 45 / 100;
        for (_, y, px) in rgba.enumerate_pixels_mut() {
            if y > from {
                let k = 255 - 158 * (y - from) / (h - from);
                for c in &mut px.0[..3] {
                    *c = (*c as u32 * k / 255) as u8;
                }
            }
        }
        let l = l.resize(w * 78 / 100, h / 5, image::imageops::FilterType::Triangle).to_rgba8();
        let at = ((w - l.width()) / 2, h.saturating_sub(h / 30 + l.height()));
        image::imageops::overlay(&mut rgba, &l, at.0.into(), at.1.into());
    }
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (d, s) in rgb.pixels_mut().zip(rgba.pixels()) {
        let a = s[3] as u32;
        for (i, bg) in [22u32, 22, 30].into_iter().enumerate() {
            d[i] = ((s[i] as u32 * a + bg * (255 - a)) / 255) as u8;
        }
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&rgb).ok()?;
    Some(Arc::new(out))
}

/// Identificador deste PC, sorteado uma vez por instalação.
fn pc_id() -> String {
    let path = Library::default_dir().join("stream-id.txt");
    if let Ok(s) = std::fs::read_to_string(&path) {
        let s = s.trim();
        if s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return s.to_owned();
        }
    }
    let id = prism_stream::crypto::hex(&prism_stream::crypto::random::<16>());
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = crate::write_whole(&path, id.as_bytes());
    id
}

#[cfg(test)]
mod tests {
    use super::{may_last, Resume};
    use std::path::Path;
    use std::time::Duration;

    #[test]
    fn the_handed_over_game_survives_the_command_line() {
        for r in [Resume { hwnd: 0x2a_0c1e, mine: true, game: "steam:1969370".into() }, Resume { hwnd: 7, mine: false, game: String::new() }] {
            assert_eq!(Resume::parse(&r.to_string()), Some(r));
        }
        assert_eq!(Resume::parse("0:0:x"), None);
        assert_eq!(Resume::parse("lixo"), None);
    }

    #[test]
    fn only_an_unrecognizable_game_keeps_a_guess() {
        let asked = Duration::from_secs(30);
        let (new, old) = (Some(Duration::from_secs(20)), Some(Duration::from_secs(3600)));
        let game = Some(Path::new("game.exe"));
        assert!(may_last(false, game, new, asked));
        // Trailmakers: tem pasta, então a janela da frente nunca vira ele.
        assert!(!may_last(true, game, new, asked));
        // Programa que já estava aberto, loja recém-aberta ou processo que não se deixa ler.
        assert!(!may_last(false, game, old, asked));
        assert!(!may_last(false, Some(Path::new("Steam.exe")), new, asked));
        assert!(!may_last(false, None, new, asked));
    }
}
