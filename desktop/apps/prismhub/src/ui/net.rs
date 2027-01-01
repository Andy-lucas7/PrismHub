//! Wi-Fi e Bluetooth como modelo, sem desenho: lista de redes ou de aparelhos, conectar,
//! desconectar, parear e esquecer. O menu rápido e as páginas das configurações usam o mesmo.
//! Tudo que bloqueia roda em thread; `tick` só recolhe os resultados.

use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use prism_ui::input::NavAction;
use prism_ui::Direction;

use super::paint::ic;
use crate::system::bt::{self, Device, Kind};
use crate::system::radios::{self, RadioWhich, Radios};
use crate::system::wlan::{self, Network, ScanError, Security};

/// Por quanto tempo um pedido de procura continua: sem fim, o rádio atrapalharia o próprio controle.
const DISCOVER: Duration = Duration::from_secs(60);

/// Áreas clicáveis dos avisos (senha e número do pareamento).
pub mod dialog {
    pub const FIELD: u8 = 0;
    pub const ACCEPT: u8 = 1;
    pub const CANCEL: u8 = 2;
    pub const EYE: u8 = 3;
}

pub enum Item {
    Net(Network),
    Dev(Device),
}

pub struct Pin {
    pub number: String,
    answer: Sender<bool>,
    /// 0 = é o mesmo, 1 = cancelar. Nasce no Cancelar, contra o Enter repetido.
    pub focus: usize,
}

/// Senha de uma rede nova.
pub struct Password {
    pub net: Network,
    pub text: String,
    pub show: bool,
    /// 0 = campo, 1 = Conectar, 2 = Cancelar.
    pub focus: usize,
}

#[derive(Default)]
struct Pending {
    location: Option<Receiver<bool>>,
    wifi: Option<Receiver<Result<Vec<Network>, ScanError>>>,
    bt: Option<Receiver<Vec<Device>>>,
    op: Option<Receiver<Result<(), String>>>,
    code: Option<Receiver<(String, bool)>>,
    answer: Option<Sender<bool>>,
    radios: Option<Receiver<Radios>>,
    switch: Option<Receiver<(Radios, bool)>>,
}

pub struct Net {
    pub which: RadioWhich,
    open: bool,
    pub items: Vec<Item>,
    pub loaded: bool,
    pub pass: Option<Password>,
    /// Número a conferir no pareamento: nada é aceito sem a resposta.
    pub pin: Option<Pin>,
    /// `None` = o PC não tem este rádio (ou ainda não respondeu).
    pub on: Option<bool>,
    /// O que está sendo feito agora (nome e verbo).
    pub busy: Option<(String, &'static str)>,
    pub message: String,
    /// A última tentativa que falhou (nome e motivo): o motivo aparece na própria linha.
    pub failed: Option<(String, String)>,
    pub needs_location: bool,
    discover_until: Option<Instant>,
    pending: Pending,
    refreshed: Instant,
    /// O rádio já respondeu uma vez (`on` vale, mesmo sendo `None`).
    pub asked_radio: bool,
    /// A leitura em curso é nossa, não um pedido: nada na tela diz "Procurando".
    quiet: bool,
    /// Última lista de aparelhos que chegou, ainda incompleta.
    found: Vec<Device>,
    /// Sobe a cada mudança terminada (conectar, desconectar, ligar o rádio).
    pub changes: u32,
}

impl Default for Net {
    fn default() -> Self {
        Self {
            which: RadioWhich::Wifi,
            open: false,
            items: Vec::new(),
            loaded: false,
            pass: None,
            pin: None,
            on: None,
            busy: None,
            message: String::new(),
            failed: None,
            needs_location: false,
            discover_until: None,
            pending: Pending::default(),
            refreshed: Instant::now(),
            asked_radio: false,
            quiet: false,
            found: Vec::new(),
            changes: 0,
        }
    }
}

impl Net {
    pub fn new(which: RadioWhich) -> Self {
        Self { which, ..Self::default() }
    }

    pub fn open(&mut self, which: RadioWhich) {
        *self = Self::new(which);
        self.start_reading();
    }

    /// Volta a uma página já aberta antes: o que ela mostrava continua, e a releitura não aparece.
    pub fn resume(&mut self) {
        self.message.clear();
        self.failed = None;
        self.start_reading();
        self.quiet = true;
    }

    fn start_reading(&mut self) {
        self.open = true;
        self.pending.radios = Some(radios::read());
        self.reload(self.which == RadioWhich::Wifi);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pass = None;
        // Largar o canal sem responder recusa o pareamento.
        self.pin = None;
        self.pending.code = None;
        self.pending.answer = None;
        self.discover_until = None;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// O campo da senha está em foco: o teclado virtual abre sozinho.
    pub fn wants_text(&self) -> bool {
        self.open && self.pass.as_ref().is_some_and(|p| p.focus == 0)
    }

    /// Procurando aparelhos novos.
    pub fn discovering(&self) -> bool {
        self.discover_until.is_some_and(|t| t > Instant::now())
    }

    pub fn searching(&self) -> bool {
        !self.loaded || (self.pending.wifi.is_some() && !self.quiet) || (self.discovering() && self.pending.bt.is_some())
    }

    /// Lê a lista em segundo plano. `fresh` varre de novo (Wi-Fi) ou procura novos (Bluetooth).
    pub fn reload(&mut self, fresh: bool) {
        self.refreshed = Instant::now();
        self.quiet = !fresh;
        if fresh && self.on.is_none() && self.pending.radios.is_none() {
            self.pending.radios = Some(radios::read());
        }
        match self.which {
            RadioWhich::Wifi => self.pending.wifi = Some(wlan::list(fresh)),
            RadioWhich::Bluetooth => {
                if fresh {
                    self.discover_until = Some(Instant::now() + DISCOVER);
                }
                self.pending.bt = Some(bt::list(self.discovering()));
            }
        }
    }

    /// Pede ao Windows a permissão de localização (é ela que libera a lista de redes).
    pub fn ask_location(&mut self) {
        if self.pending.location.is_none() {
            self.message.clear();
            self.pending.location = Some(wlan::request_location());
        }
    }

    pub fn tick(&mut self) -> bool {
        let mut again = false;
        if let Some(r) = self.pending.radios.as_ref().and_then(|c| c.try_recv().ok()) {
            self.pending.radios = None;
            self.asked_radio = true;
            self.on = if self.which == RadioWhich::Wifi { r.wifi } else { r.bluetooth };
            again = true;
        }
        if let Some((r, ok)) = self.pending.switch.as_ref().and_then(|c| c.try_recv().ok()) {
            self.pending.switch = None;
            self.on = if self.which == RadioWhich::Wifi { r.wifi } else { r.bluetooth };
            if ok {
                self.changes += 1;
                self.loaded = false;
                self.reload(self.which == RadioWhich::Wifi);
            } else {
                self.message = "O Windows não deixou mudar este rádio".into();
            }
            again = true;
        }
        // As listas chegam em etapas: o canal só sai quando a thread termina.
        while let Some(c) = &self.pending.wifi {
            match c.try_recv() {
                Ok(r) => {
                    self.loaded = true;
                    self.needs_location = matches!(r, Err(ScanError::NeedsLocation(_)));
                    let mut v = match r {
                        Ok(v) | Err(ScanError::NeedsLocation(v)) => v,
                        Err(ScanError::NoAdapter) => Vec::new(),
                    };
                    if self.quiet {
                        keep_order(&mut v, &self.items);
                    }
                    self.items = v.into_iter().map(Item::Net).collect();
                    again = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.pending.wifi = None;
                    again = true;
                }
            }
        }
        while let Some(c) = &self.pending.bt {
            match c.try_recv() {
                Ok(v) => {
                    self.loaded = true;
                    // Os pareados chegam primeiro: os novos já achados esperam a lista inteira.
                    let old = std::mem::take(&mut self.items).into_iter().filter(|i| match i {
                        Item::Dev(d) => !d.paired && v.iter().all(|n| n.id != d.id),
                        Item::Net(_) => false,
                    });
                    self.items = v.iter().cloned().map(Item::Dev).chain(old).collect();
                    self.found = v;
                    again = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.pending.bt = None;
                    self.items = std::mem::take(&mut self.found).into_iter().map(Item::Dev).collect();
                    again = true;
                }
            }
        }
        if let Some(c) = self.pending.code.as_ref().and_then(|c| c.try_recv().ok()) {
            let (text, ask) = c;
            match (ask, self.pending.answer.take()) {
                (true, Some(answer)) => self.pin = Some(Pin { number: text, answer, focus: 1 }),
                (_, answer) => {
                    self.pending.answer = answer;
                    self.message = text;
                }
            }
            again = true;
        }
        if let Some(r) = self.pending.op.as_ref().and_then(|c| c.try_recv().ok()) {
            self.pending.op = None;
            self.pending.code = None;
            self.pending.answer = None;
            self.pin = None;
            let name = self.busy.take().map(|b| b.0);
            self.changes += 1;
            self.message = r.err().unwrap_or_default();
            self.failed = name.filter(|_| !self.message.is_empty()).map(|n| (n, self.message.clone()));
            self.reload(false);
            again = true;
        }
        if let Some(ok) = self.pending.location.as_ref().and_then(|c| c.try_recv().ok()) {
            self.pending.location = None;
            if ok {
                self.loaded = false;
                self.reload(true);
            } else {
                self.message = "O Windows negou a localização ao PrismHub. Dá para usar as redes salvas.".into();
            }
            again = true;
        }
        // Mantém os aparelhos em dia enquanto aberta. As redes não: cada leitura conta como acesso
        // à localização no Windows, então só ao abrir, ao atualizar e depois de conectar.
        let idle = self.pending.wifi.is_none() && self.pending.bt.is_none() && self.pending.op.is_none();
        if self.open && self.which == RadioWhich::Bluetooth && idle && self.pass.is_none() && self.refreshed.elapsed() > Duration::from_secs(6) {
            self.reload(false);
        }
        // Com algo no ar basta olhar os canais de vez em quando: o Windows leva segundos numa procura.
        if self.open && (!self.loaded || !idle || self.pending.radios.is_some() || self.pending.switch.is_some() || self.pending.location.is_some()) {
            super::fx::slow_frame();
        }
        again
    }

    fn start(&mut self, name: String, verb: &'static str, op: Receiver<Result<(), String>>) {
        self.busy = Some((name, verb));
        self.message.clear();
        self.failed = None;
        self.pending.op = Some(op);
    }

    /// Ação principal do item: conectar ou desconectar (e parear o que é novo).
    pub fn primary(&mut self, i: usize) {
        if self.pending.op.is_some() {
            return;
        }
        match self.items.get(i) {
            Some(Item::Net(n)) => {
                let n = n.clone();
                if n.connected {
                    self.start(n.ssid.clone(), "Desconectando", wlan::disconnect());
                } else if n.profile.is_some() || n.security == Security::Open {
                    self.start(n.ssid.clone(), "Conectando", wlan::connect(n, None));
                } else if n.security == Security::Other {
                    self.message = "Esta rede usa login de empresa (usuário e certificado), que o PrismHub ainda não faz".into();
                } else {
                    self.message.clear();
                    self.pass = Some(Password { net: n, text: String::new(), show: false, focus: 0 });
                }
            }
            Some(Item::Dev(d)) => {
                let d = d.clone();
                let name = d.name.clone();
                if !d.paired {
                    let (op, code, answer) = bt::pair(d);
                    self.pending.code = Some(code);
                    self.pending.answer = Some(answer);
                    self.start(name, "Pareando", op);
                } else if d.connected {
                    self.start(name, "Desconectando", bt::disconnect(d));
                } else {
                    self.start(name, "Conectando", bt::connect(d));
                }
            }
            None => {}
        }
    }

    /// Esquecer a rede salva ou remover o aparelho pareado.
    pub fn forget(&mut self, i: usize) {
        if self.pending.op.is_some() {
            return;
        }
        match self.items.get(i) {
            Some(Item::Net(Network { ssid, profile: Some(p), .. })) => {
                let (name, op) = (ssid.clone(), wlan::forget(p.clone()));
                self.start(name, "Esquecendo", op);
            }
            Some(Item::Dev(d)) if d.paired => {
                let (name, op) = (d.name.clone(), bt::unpair(d.clone()));
                self.start(name, "Removendo", op);
            }
            _ => {}
        }
    }

    pub fn toggle_radio(&mut self) {
        if let (Some(on), None) = (self.on, &self.pending.switch) {
            self.message.clear();
            self.pending.switch = Some(radios::set(self.which, !on));
            self.on = Some(!on);
            if on {
                self.items.clear();
            }
        }
    }

    pub fn join(&mut self) {
        let Some(p) = &self.pass else { return };
        if p.text.chars().count() < 8 {
            self.message = "A senha tem pelo menos 8 caracteres".into();
            return;
        }
        let (net, text) = (p.net.clone(), p.text.clone());
        self.pass = None;
        self.start(net.ssid.clone(), "Conectando", wlan::connect(net, Some(text)));
    }

    pub fn answer(&mut self, same: bool) {
        if let Some(p) = self.pin.take() {
            let _ = p.answer.send(same);
        }
    }

    /// Comandos da pergunta do pareamento e do cartão da senha. `false` = nenhum dos dois aberto.
    pub fn nav_dialog(&mut self, a: NavAction) -> bool {
        if let Some(p) = &mut self.pin {
            match a {
                NavAction::Move(Direction::Left) => p.focus = 0,
                NavAction::Move(Direction::Right) => p.focus = 1,
                NavAction::Confirm => {
                    let same = p.focus == 0;
                    self.answer(same);
                }
                NavAction::Back | NavAction::Home => self.answer(false),
                _ => {}
            }
            return true;
        }
        if let Some(p) = &mut self.pass {
            match a {
                NavAction::Back | NavAction::Home => self.cancel_password(),
                NavAction::Move(Direction::Down) => p.focus = if p.focus == 0 { 1 } else { p.focus },
                NavAction::Move(Direction::Up) => p.focus = 0,
                NavAction::Move(Direction::Left) if p.focus == 2 => p.focus = 1,
                NavAction::Move(Direction::Right) if p.focus == 1 => p.focus = 2,
                NavAction::Favorite => p.show = !p.show,
                NavAction::Start => self.join(),
                NavAction::Confirm => match p.focus {
                    0 | 1 => self.join(),
                    _ => self.cancel_password(),
                },
                _ => {}
            }
            return true;
        }
        false
    }

    pub fn cancel_password(&mut self) {
        self.pass = None;
        self.message.clear();
    }

    pub fn click_dialog(&mut self, what: u8) {
        if self.pin.is_some() {
            match what {
                dialog::ACCEPT => self.answer(true),
                dialog::CANCEL => self.answer(false),
                _ => {}
            }
        } else if let Some(p) = &mut self.pass {
            match what {
                dialog::FIELD => p.focus = 0,
                dialog::EYE => p.show = !p.show,
                dialog::ACCEPT => self.join(),
                _ => self.cancel_password(),
            }
        }
    }

    pub fn char_in(&mut self, c: char, hwnd: isize) {
        let Some(p) = &mut self.pass else { return };
        p.focus = 0;
        if c == '\u{16}' {
            if let Some(t) = super::dialogs::clipboard_text(hwnd) {
                p.text.extend(t.chars().filter(|c| !c.is_control()));
            }
        } else if c == '\r' {
            self.join();
        } else if !c.is_control() && p.text.chars().count() < 63 {
            p.text.push(c);
        }
    }

    pub fn backspace(&mut self, word: bool) {
        if let Some(p) = &mut self.pass {
            if word {
                p.text.clear();
            } else {
                p.text.pop();
            }
        }
    }

    /// O motivo da falha deste item, se foi ele que falhou.
    pub fn failure(&self, name: &str) -> Option<&str> {
        self.failed.as_ref().filter(|(n, _)| n == name).map(|(_, why)| why.as_str())
    }

    /// A segunda linha de um item: o que ele é, o que está sendo feito ou por que não deu certo.
    pub fn line(&self, item: &Item) -> (String, bool) {
        let name = item.name();
        if let Some((_, verb)) = self.busy.as_ref().filter(|(n, _)| n == name) {
            (format!("{verb}…"), false)
        } else if let Some(why) = self.failure(name) {
            (why.to_string(), true)
        } else {
            (item.detail(), false)
        }
    }

    /// Uma linha sobre o que está acontecendo.
    pub fn status(&self) -> String {
        let wifi = self.which == RadioWhich::Wifi;
        if let Some((name, verb)) = &self.busy {
            format!("{verb} {name}…")
        } else if !self.message.is_empty() {
            self.message.clone()
        } else if self.on == Some(false) {
            "Desligado".into()
        } else if self.needs_location {
            "O Windows só mostra as redes por perto com a localização permitida. As salvas continuam aqui.".into()
        } else if self.searching() {
            if wifi { "Procurando redes…".into() } else { "Procurando aparelhos…".into() }
        } else if self.items.is_empty() {
            if wifi { "Nenhuma rede à vista".into() } else { "Nenhum aparelho ainda. Procure um novo.".into() }
        } else if wifi {
            "Escolha uma rede".into()
        } else if self.discovering() {
            "Pareados e encontrados por perto".into()
        } else {
            "Seus aparelhos".into()
        }
    }
}

/// Numa releitura sozinha, as redes que já estavam na tela não trocam de lugar com o sinal.
fn keep_order(new: &mut [Network], shown: &[Item]) {
    let at = |n: &Network| shown.iter().position(|i| i.name() == n.ssid).unwrap_or(usize::MAX);
    new.sort_by_key(|n| (!n.connected, n.profile.is_none(), at(n)));
}

impl Item {
    pub fn name(&self) -> &str {
        match self {
            Item::Net(n) => &n.ssid,
            Item::Dev(d) => &d.name,
        }
    }

    pub fn connected(&self) -> bool {
        match self {
            Item::Net(n) => n.connected,
            Item::Dev(d) => d.connected,
        }
    }

    /// Já conhecido do PC: rede salva ou aparelho pareado.
    pub fn known(&self) -> bool {
        match self {
            Item::Net(n) => n.profile.is_some(),
            Item::Dev(d) => d.paired,
        }
    }

    pub fn glyph(&self) -> char {
        match self {
            Item::Net(net) => match net.signal {
                Some(0..=25) => '\u{E872}',
                Some(26..=50) => '\u{E873}',
                Some(51..=75) => '\u{E874}',
                _ => '\u{E701}',
            },
            Item::Dev(d) => match d.kind {
                Kind::Audio => '\u{E7F6}',
                Kind::Controller => ic::PAD,
                Kind::Keyboard => ic::KEYBOARD,
                Kind::Mouse => '\u{E962}',
                Kind::Phone => '\u{E8EA}',
                Kind::Computer => '\u{E7F8}',
                Kind::Other => '\u{E702}',
            },
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Item::Net(net) => {
                let state = if net.connected {
                    "Conectado"
                } else if net.profile.is_some() {
                    "Salva"
                } else {
                    ""
                };
                let signal = net.signal.map(|s| format!("{s}%")).unwrap_or_default();
                [state, net.security.label(), &signal].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
            }
            Item::Dev(d) => {
                let state = if d.connected {
                    "Conectado"
                } else if d.paired {
                    "Pareado"
                } else {
                    "Novo"
                };
                match d.kind.label() {
                    "" => state.to_string(),
                    kind => format!("{kind} · {state}"),
                }
            }
        }
    }

    pub fn action(&self) -> &'static str {
        match self {
            Item::Dev(d) if !d.paired => "Parear",
            i if i.connected() => "Desconectar",
            _ => "Conectar",
        }
    }
}
