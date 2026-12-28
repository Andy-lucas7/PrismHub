//! Menu rápido de Wi-Fi e de Bluetooth: lista de redes ou de aparelhos, conectar, desconectar,
//! parear e esquecer, tudo pelo controle. É um só, desenhado por cima do hub ou da sobreposição.

use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::paint::*;
use crate::system::bt::{self, Device, Kind};
use crate::system::radios::{self, RadioWhich, Radios};
use crate::system::wlan::{self, Network, ScanError, Security};

/// Ids de clique (não colidem com os das telas, que param bem antes).
const HOT: u32 = 900_000;
const HOT_SCRIM: u32 = HOT;
const HOT_PANEL: u32 = HOT + 1;
const HOT_CLOSE: u32 = HOT + 2;
const HOT_SWITCH: u32 = HOT + 3;
const HOT_REFRESH: u32 = HOT + 4;
const HOT_SETTINGS: u32 = HOT + 5;
const HOT_EYE: u32 = HOT + 6;
const HOT_JOIN: u32 = HOT + 7;
const HOT_CANCEL: u32 = HOT + 8;
const HOT_FIELD: u32 = HOT + 9;
const HOT_ROW: u32 = HOT + 100;
const HOT_FORGET: u32 = HOT + 500;

enum Item {
    Net(Network),
    Dev(Device),
}

struct Pin {
    number: String,
    answer: Sender<bool>,
    /// 0 = é o mesmo, 1 = cancelar. Nasce no Cancelar, contra o Enter repetido.
    focus: usize,
}

/// Senha de uma rede nova.
struct Password {
    net: Network,
    text: String,
    show: bool,
    /// 0 = campo, 1 = Conectar, 2 = Cancelar.
    focus: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Switch,
    Refresh,
    Close,
    Row(usize),
    Settings,
}

#[derive(Default)]
struct Pending {
    wifi: Option<Receiver<Result<Vec<Network>, ScanError>>>,
    bt: Option<Receiver<Vec<Device>>>,
    op: Option<Receiver<Result<(), String>>>,
    code: Option<Receiver<(String, bool)>>,
    answer: Option<Sender<bool>>,
    radios: Option<Receiver<Radios>>,
    switch: Option<Receiver<(Radios, bool)>>,
}

pub struct NetMenu {
    which: Option<RadioWhich>,
    /// Última aberta: o desenho continua enquanto some.
    shown: RadioWhich,
    appear: Spring,
    items: Vec<Item>,
    loaded: bool,
    focus: Focus,
    first_row: usize,
    visible_rows: usize,
    pass: Option<Password>,
    /// Número a conferir no pareamento: nada é aceito sem a resposta.
    pin: Option<Pin>,
    /// Linha cuja lixeira está sob o mouse.
    bin: Option<usize>,
    on: Option<bool>,
    /// O que está sendo feito agora (nome e verbo).
    busy: Option<(String, &'static str)>,
    message: String,
    needs_location: bool,
    /// Procurando aparelhos novos.
    discovering: bool,
    pending: Pending,
    refreshed: Instant,
    pub pad: bool,
}

impl Default for NetMenu {
    fn default() -> Self {
        Self {
            which: None,
            shown: RadioWhich::Wifi,
            appear: Spring::expand(0.0),
            items: Vec::new(),
            loaded: false,
            focus: Focus::Switch,
            first_row: 0,
            visible_rows: 6,
            pass: None,
            pin: None,
            bin: None,
            on: None,
            busy: None,
            message: String::new(),
            needs_location: false,
            discovering: false,
            pending: Pending::default(),
            refreshed: Instant::now(),
            pad: false,
        }
    }
}

impl NetMenu {
    pub fn open(&mut self, which: RadioWhich) {
        *self = Self { which: Some(which), shown: which, pad: self.pad, ..Self::default() };
        self.appear.set_target(1.0);
        self.pending.radios = Some(radios::read());
        self.reload(which == RadioWhich::Wifi);
    }

    pub fn close(&mut self) {
        self.which = None;
        self.pass = None;
        // Largar o canal sem responder recusa o pareamento.
        self.pin = None;
        self.appear.set_target(0.0);
    }

    pub fn is_open(&self) -> bool {
        self.which.is_some()
    }

    /// Aberto ou ainda sumindo (precisa desenhar).
    pub fn visible(&self) -> bool {
        self.is_open() || self.appear.value > 0.02
    }

    /// O campo da senha está em foco: o teclado virtual abre sozinho.
    pub fn wants_text(&self) -> bool {
        self.is_open() && self.pass.as_ref().is_some_and(|p| p.focus == 0)
    }

    pub fn focus_key(&self) -> u64 {
        let f = match self.focus {
            Focus::Switch => 1,
            Focus::Refresh => 2,
            Focus::Settings => 3,
            Focus::Close => 4,
            Focus::Row(i) => 10 + i,
        };
        (f + self.pass.as_ref().map_or(0, |p| 1000 * (p.focus + 1)) + self.pin.as_ref().map_or(0, |p| 10_000 * (p.focus + 1))) as u64
    }

    /// Lê a lista em segundo plano. `fresh` varre de novo (Wi-Fi) ou procura novos (Bluetooth).
    fn reload(&mut self, fresh: bool) {
        self.refreshed = Instant::now();
        match self.shown {
            RadioWhich::Wifi => self.pending.wifi = Some(wlan::list(fresh)),
            RadioWhich::Bluetooth => {
                self.discovering |= fresh;
                self.pending.bt = Some(bt::list(self.discovering));
            }
        }
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        let mut again = self.appear.step(dt);
        if let Some(r) = self.pending.radios.as_ref().and_then(|c| c.try_recv().ok()) {
            self.pending.radios = None;
            self.on = if self.shown == RadioWhich::Wifi { r.wifi } else { r.bluetooth };
            again = true;
        }
        if let Some((r, ok)) = self.pending.switch.as_ref().and_then(|c| c.try_recv().ok()) {
            self.pending.switch = None;
            self.on = if self.shown == RadioWhich::Wifi { r.wifi } else { r.bluetooth };
            if ok {
                self.loaded = false;
                self.reload(true);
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
                    self.needs_location = matches!(r, Err(ScanError::NeedsLocation));
                    let keep = self.focused_name();
                    self.items = match r {
                        Ok(v) => v.into_iter().map(Item::Net).collect(),
                        Err(_) => Vec::new(),
                    };
                    self.keep_focus(keep);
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
                    let keep = self.focused_name();
                    self.items = v.into_iter().map(Item::Dev).collect();
                    self.keep_focus(keep);
                    again = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.pending.bt = None;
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
            self.busy = None;
            self.message = r.err().unwrap_or_default();
            self.reload(false);
            again = true;
        }
        // Mantém os aparelhos em dia enquanto aberta. As redes não: cada leitura conta como acesso
        // à localização no Windows, então só ao abrir, ao atualizar e depois de conectar.
        let idle = self.pending.wifi.is_none() && self.pending.bt.is_none() && self.pending.op.is_none();
        if self.is_open() && self.shown == RadioWhich::Bluetooth && idle && self.pass.is_none() && self.refreshed.elapsed() > Duration::from_secs(6) {
            self.reload(false);
        }
        // Enquanto há algo no ar, o quadro continua (os resultados chegam por canal).
        again || (self.is_open() && (!self.loaded || !idle || self.pending.radios.is_some() || self.pending.switch.is_some()))
    }

    fn name(item: &Item) -> &str {
        match item {
            Item::Net(n) => &n.ssid,
            Item::Dev(d) => &d.name,
        }
    }

    fn focused_name(&self) -> Option<String> {
        match self.focus {
            Focus::Row(i) => self.items.get(i).map(|x| Self::name(x).to_string()),
            _ => None,
        }
    }

    /// A lista muda sozinha: o foco segue o mesmo item, não a mesma posição.
    fn keep_focus(&mut self, name: Option<String>) {
        if let Focus::Row(i) = self.focus {
            let at = name.and_then(|n| self.items.iter().position(|x| Self::name(x) == n));
            self.focus = match at {
                Some(j) => Focus::Row(j),
                None if self.items.is_empty() => Focus::Switch,
                None => Focus::Row(i.min(self.items.len() - 1)),
            };
        } else if self.focus == Focus::Switch && self.pad && !self.items.is_empty() {
            self.focus = Focus::Row(0);
        }
    }

    fn start(&mut self, name: String, verb: &'static str, op: Receiver<Result<(), String>>) {
        self.busy = Some((name, verb));
        self.message.clear();
        self.pending.op = Some(op);
    }

    /// Ação principal do item: conectar ou desconectar (e parear o que é novo).
    fn primary(&mut self, i: usize) {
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
                    self.message = "Esta rede pede um tipo de login que só as configurações do Windows fazem".into();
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
    fn forget(&mut self, i: usize) {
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

    fn can_forget(item: &Item) -> bool {
        match item {
            Item::Net(n) => n.profile.is_some(),
            Item::Dev(d) => d.paired,
        }
    }

    fn toggle_radio(&mut self) {
        if let (Some(on), None) = (self.on, &self.pending.switch) {
            self.message.clear();
            self.pending.switch = Some(radios::set(self.shown, !on));
            self.on = Some(!on);
            if on {
                self.items.clear();
                self.focus = Focus::Switch;
            }
        }
    }

    fn join(&mut self) {
        let Some(p) = &self.pass else { return };
        if p.text.chars().count() < 8 {
            self.message = "A senha tem pelo menos 8 caracteres".into();
            return;
        }
        let (net, text) = (p.net.clone(), p.text.clone());
        self.pass = None;
        self.start(net.ssid.clone(), "Conectando", wlan::connect(net, Some(text)));
    }

    fn open_settings(&self) {
        let page = if self.needs_location {
            "privacy-location"
        } else if self.shown == RadioWhich::Wifi {
            "network-wifi"
        } else {
            "bluetooth"
        };
        super::super::system::controls::open_windows_settings(page);
    }

    fn answer(&mut self, same: bool) {
        if let Some(p) = self.pin.take() {
            let _ = p.answer.send(same);
        }
    }

    /// O mouse saiu de qualquer área clicável.
    pub fn unhover(&mut self) {
        self.bin = None;
    }

    pub fn nav(&mut self, a: NavAction) {
        self.bin = None;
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
            return;
        }
        if let Some(p) = &mut self.pass {
            match a {
                NavAction::Back | NavAction::Home => self.pass = None,
                NavAction::Move(Direction::Down) => p.focus = if p.focus == 0 { 1 } else { p.focus },
                NavAction::Move(Direction::Up) => p.focus = 0,
                NavAction::Move(Direction::Left) if p.focus == 2 => p.focus = 1,
                NavAction::Move(Direction::Right) if p.focus == 1 => p.focus = 2,
                NavAction::Favorite => p.show = !p.show,
                NavAction::Start => self.join(),
                NavAction::Confirm => match p.focus {
                    0 | 1 => self.join(),
                    _ => self.pass = None,
                },
                _ => {}
            }
            return;
        }
        let n = self.items.len();
        match a {
            NavAction::Back | NavAction::Home => self.close(),
            NavAction::Move(Direction::Up) => {
                self.focus = match self.focus {
                    Focus::Row(0) => Focus::Switch,
                    Focus::Row(i) => Focus::Row(i - 1),
                    Focus::Settings if n > 0 => Focus::Row(n - 1),
                    Focus::Settings => Focus::Switch,
                    f => f,
                }
            }
            NavAction::Move(Direction::Down) => {
                self.focus = match self.focus {
                    Focus::Switch | Focus::Refresh | Focus::Close if n > 0 => Focus::Row(0),
                    Focus::Switch | Focus::Refresh | Focus::Close => Focus::Settings,
                    Focus::Row(i) if i + 1 < n => Focus::Row(i + 1),
                    Focus::Row(_) => Focus::Settings,
                    f => f,
                }
            }
            NavAction::Move(Direction::Right) if self.focus == Focus::Switch => self.focus = Focus::Refresh,
            NavAction::Move(Direction::Right) if self.focus == Focus::Refresh => self.focus = Focus::Close,
            NavAction::Move(Direction::Left) if self.focus == Focus::Close => self.focus = Focus::Refresh,
            NavAction::Move(Direction::Left) if self.focus == Focus::Refresh => self.focus = Focus::Switch,
            NavAction::PagePrev => self.scroll(-(self.visible_rows as isize)),
            NavAction::PageNext => self.scroll(self.visible_rows as isize),
            NavAction::Favorite => self.reload(true),
            NavAction::Options => {
                if let Focus::Row(i) = self.focus {
                    self.forget(i);
                }
            }
            NavAction::Confirm => match self.focus {
                Focus::Switch => self.toggle_radio(),
                Focus::Refresh => self.reload(true),
                Focus::Close => self.close(),
                Focus::Row(i) => self.primary(i),
                Focus::Settings => {
                    self.open_settings();
                    self.close();
                }
            },
            _ => {}
        }
    }

    fn scroll(&mut self, rows: isize) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        let at = match self.focus {
            Focus::Row(i) => i as isize,
            _ => self.first_row as isize,
        };
        self.focus = Focus::Row((at + rows).clamp(0, n as isize - 1) as usize);
    }

    /// Roda do mouse (`rows` positivo = descer).
    pub fn wheel(&mut self, rows: isize) {
        if self.pass.is_none() && self.pin.is_none() {
            self.scroll(rows);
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

    /// Clique ou passar do mouse (`act = false`). `false` = o id não é daqui.
    pub fn click(&mut self, id: u32, act: bool) -> bool {
        if id < HOT {
            return false;
        }
        if self.pin.is_some() {
            match id {
                HOT_JOIN if act => self.answer(true),
                HOT_CANCEL | HOT_CLOSE if act => self.answer(false),
                _ => {}
            }
            return true;
        }
        self.bin = (id >= HOT_FORGET && !act).then(|| (id - HOT_FORGET) as usize);
        if id == HOT_CLOSE {
            self.focus = Focus::Close;
        }
        if id >= HOT_FORGET {
            let i = (id - HOT_FORGET) as usize;
            self.focus = Focus::Row(i);
            if act {
                self.forget(i);
            }
        } else if id >= HOT_ROW {
            let i = (id - HOT_ROW) as usize;
            self.focus = Focus::Row(i);
            if act {
                self.primary(i);
            }
        } else if let Some(p) = &mut self.pass {
            match id {
                HOT_FIELD => p.focus = 0,
                HOT_EYE if act => p.show = !p.show,
                HOT_JOIN if act => self.join(),
                HOT_CANCEL | HOT_SCRIM | HOT_CLOSE if act => self.pass = None,
                _ => {}
            }
        } else {
            match id {
                HOT_SWITCH => self.focus = Focus::Switch,
                HOT_REFRESH => self.focus = Focus::Refresh,
                HOT_SETTINGS => self.focus = Focus::Settings,
                HOT_CLOSE => self.focus = Focus::Close,
                _ => {}
            }
            if act {
                match id {
                    HOT_SWITCH => self.toggle_radio(),
                    HOT_REFRESH => self.reload(true),
                    HOT_SETTINGS => {
                        self.open_settings();
                        self.close();
                    }
                    HOT_CLOSE | HOT_SCRIM => self.close(),
                    _ => {}
                }
            }
        }
        true
    }

    // ───────────────────────── Desenho ─────────────────────────

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        if !self.visible() {
            return;
        }
        let k = self.appear.value.clamp(0.0, 1.0);
        let (w, h) = (p.w(), p.h());
        let s = p.s * (h / (1080.0 * p.s)).clamp(0.6, 1.4);
        p.set_opacity(k);
        let full = Rect::new(0.0, 0.0, w, h);
        p.rect(z, full, 0.0, [0.0, 0.0, 0.0, 0.55]);
        p.hot(z, full, HOT_SCRIM);
        let pw = (640.0 * s).min(w - 32.0 * s);
        let ph = (760.0 * s).min(h - 32.0 * s);
        let r = Rect::new((w - pw) * 0.5, (h - ph) * 0.5 + (1.0 - k) * 24.0 * s, pw, ph);
        // Com o teclado aberto embaixo, o cartão da senha sobe.
        let r = if self.pass.is_some() && self.pad { Rect::new(r.x, 24.0 * s, r.w, (h * 0.5).max(360.0 * s).min(ph)) } else { r };
        p.glass_alpha(z + 1, r, 32.0 * s, 0.92);
        p.hot(z + 1, r, HOT_PANEL);
        let x = r.x + 28.0 * s;
        let iw = r.w - 56.0 * s;
        let wifi = self.shown == RadioWhich::Wifi;
        p.text(z + 2, "nm.title", if wifi { "Wi-Fi" } else { "Bluetooth" }, Txt::new(30.0 * s, 700, TEXT), x, r.y + 24.0 * s);
        let close = Rect::new(r.right() - 72.0 * s, r.y + 22.0 * s, 44.0 * s, 44.0 * s);
        self.round(p, z + 2, "nm.close", ic::CLOSE, close, self.focus == Focus::Close, s);
        p.hot(z + 3, close, HOT_CLOSE);
        if self.pass.is_some() {
            self.draw_password(p, z + 2, s, r);
            p.set_opacity(1.0);
            return;
        }
        if let Some(pin) = &self.pin {
            self.draw_pin(p, z + 2, s, r, pin);
            p.set_opacity(1.0);
            return;
        }
        // Atualizar e liga/desliga.
        let refresh = Rect::new(close.x - 56.0 * s, close.y, 44.0 * s, 44.0 * s);
        self.round(p, z + 2, "nm.refresh", '\u{E72C}', refresh, self.focus == Focus::Refresh, s);
        p.hot(z + 3, refresh, HOT_REFRESH);
        if let Some(on) = self.on {
            let sw = p.switch(z + 2, refresh.x - 84.0 * s, close.y + 6.0 * s, on, self.focus == Focus::Switch);
            p.hot(z + 3, sw.outset(8.0 * s), HOT_SWITCH);
        }
        let status = if let Some((name, verb)) = &self.busy {
            format!("{verb} {name}…")
        } else if !self.message.is_empty() {
            self.message.clone()
        } else if self.on == Some(false) {
            "Desligado. Ligue no interruptor.".into()
        } else if self.needs_location {
            "O Windows só mostra as redes com a localização ligada.".into()
        } else if !self.loaded || self.pending.wifi.is_some() || (self.discovering && self.pending.bt.is_some()) {
            if wifi { "Procurando redes…".into() } else { "Procurando aparelhos…".into() }
        } else if self.items.is_empty() {
            if wifi { "Nenhuma rede à vista".into() } else { "Nenhum aparelho. Aperte atualizar para procurar.".into() }
        } else if wifi {
            "Escolha uma rede".into()
        } else if self.discovering {
            "Pareados e encontrados por perto".into()
        } else {
            "Seus aparelhos. Atualizar procura novos.".into()
        };
        p.text_ellipsis(z + 2, "nm.status", &status, nivra::Font::new(FONT, 14.0 * s, 500), iw, [x, r.y + 76.0 * s], TEXT2);

        let top = r.y + 108.0 * s;
        let bottom = r.bottom() - 108.0 * s;
        let rh = 70.0 * s;
        let gap = 8.0 * s;
        let rows = (((bottom - top + gap) / (rh + gap)) as usize).max(1);
        self.visible_rows = rows;
        let n = self.items.len();
        if let Focus::Row(i) = self.focus {
            self.first_row = self.first_row.clamp((i + 1).saturating_sub(rows), i);
        }
        self.first_row = self.first_row.min(n.saturating_sub(rows));
        for (slot, i) in (self.first_row..n.min(self.first_row + rows)).enumerate() {
            let row = Rect::new(x - 8.0 * s, top + slot as f32 * (rh + gap), iw + 16.0 * s, rh);
            // Com o mouse na lixeira, quem acende é ela, não a linha.
            let on = self.focus == Focus::Row(i) && self.bin != Some(i);
            let lit = super::fx::on(("nm.row", i), on);
            p.rect(z + 2, row, 18.0 * s, white(0.06 + 0.94 * lit));
            if on {
                super::fx::mark_focus(row);
            }
            let fg = super::fx::mix(TEXT, BLACK, lit);
            let fg2 = super::fx::mix(TEXT2, gray(0.0, 0.65), lit);
            let item = &self.items[i];
            let (glyph, name, sub, action) = match item {
                Item::Net(net) => {
                    let glyph = match net.signal {
                        0..=25 => '\u{E872}',
                        26..=50 => '\u{E873}',
                        51..=75 => '\u{E874}',
                        _ => '\u{E701}',
                    };
                    let lock = match net.security {
                        Security::Open => "Aberta",
                        Security::Wpa3 => "WPA3",
                        Security::Wpa2 => "WPA2",
                        Security::Other => "Protegida",
                    };
                    let sub = if net.connected {
                        format!("Conectado · {}%", net.signal)
                    } else if net.profile.is_some() {
                        format!("Salva · {lock} · {}%", net.signal)
                    } else {
                        format!("{lock} · {}%", net.signal)
                    };
                    (glyph, net.ssid.as_str(), sub, if net.connected { "Desconectar" } else { "Conectar" })
                }
                Item::Dev(d) => {
                    let glyph = match d.kind {
                        Kind::Audio => '\u{E7F6}',
                        Kind::Controller => ic::PAD,
                        Kind::Keyboard => ic::KEYBOARD,
                        Kind::Mouse => '\u{E962}',
                        Kind::Phone => '\u{E8EA}',
                        Kind::Computer => '\u{E7F8}',
                        Kind::Other => '\u{E702}',
                    };
                    let sub = if d.connected {
                        "Conectado".to_string()
                    } else if d.paired {
                        "Pareado".into()
                    } else {
                        "Novo".into()
                    };
                    let action = if !d.paired { "Parear" } else if d.connected { "Desconectar" } else { "Conectar" };
                    (glyph, d.name.as_str(), sub, action)
                }
            };
            p.icon(z + 3, &format!("nm.{slot}.g"), glyph, 24.0 * s, fg, row.x + 34.0 * s, row.y + rh * 0.5);
            let tw = row.w - 280.0 * s;
            p.text_ellipsis(z + 3, &format!("nm.{slot}.n"), name, nivra::Font::new(FONT, 17.0 * s, 600), tw, [row.x + 64.0 * s, row.y + 13.0 * s], fg);
            p.text_ellipsis(z + 3, &format!("nm.{slot}.s"), &sub, nivra::Font::new(FONT, 13.0 * s, 500), tw, [row.x + 64.0 * s, row.y + 39.0 * s], fg2);
            p.hot(z + 3, row, HOT_ROW + i as u32);
            let forget = Self::can_forget(item);
            let right = row.right() - if forget { 58.0 * s } else { 16.0 * s };
            p.text(z + 3, &format!("nm.{slot}.a"), action, Txt::new(14.0 * s, 700, fg).align(Align::End), right, row.y + rh * 0.5 - 9.0 * s);
            if forget {
                let b = Rect::new(row.right() - 48.0 * s, row.y + rh * 0.5 - 18.0 * s, 36.0 * s, 36.0 * s);
                // Só o ícone; vira botão branco, sem borda, sob o mouse.
                let h = super::fx::on(("nm.bin", i), self.bin == Some(i));
                if h > 0.0 {
                    p.rect(z + 4, b, 18.0 * s, white(h));
                }
                p.icon(z + 5, &format!("nm.{slot}.x"), '\u{E74D}', 16.0 * s, super::fx::mix(fg, BLACK, h), b.x + b.w * 0.5, b.y + b.h * 0.5);
                p.hot(z + 5, b, HOT_FORGET + i as u32);
            }
        }
        if n > rows {
            let track = Rect::new(r.right() - 12.0 * s, top, 4.0 * s, bottom - top);
            p.rect(z + 2, track, 2.0 * s, white(0.1));
            let th = track.h * rows as f32 / n as f32;
            let ty = track.y + (track.h - th) * self.first_row as f32 / (n - rows) as f32;
            p.rect(z + 3, Rect::new(track.x, ty, track.w, th), 2.0 * s, white(0.5));
        }
        let b = Rect::new(x, r.bottom() - 92.0 * s, iw, 48.0 * s);
        let label = if self.needs_location { "Ligar a localização" } else { "Mais opções no Windows" };
        p.pill(z + 2, "nm.settings", label, Some(ic::SETTINGS), b, false, self.focus == Focus::Settings, 15.0 * s);
        p.hot(z + 3, b, HOT_SETTINGS);
        let hint = if self.pad {
            use prism_ui::input::hint;
            format!("{} conectar    {} esquecer    {} procurar    {} fechar", hint(NavAction::Confirm), hint(NavAction::Options), hint(NavAction::Favorite), hint(NavAction::Back))
        } else {
            "Clique para conectar · Esc fecha".into()
        };
        p.text(z + 2, "nm.hint", &hint, Txt::new(12.0 * s, 600, TEXT3).align(Align::Center), r.x + r.w * 0.5, r.bottom() - 30.0 * s);
        p.set_opacity(1.0);
    }

    fn round(&self, p: &mut Painter, z: u32, slot: &str, glyph: char, r: Rect, focus: bool, s: f32) {
        let t = super::fx::on(("nm.round", r.x as i32), focus);
        p.rect(z, r, r.h * 0.5, white(0.1 + 0.9 * t));
        if focus {
            super::fx::mark_focus(r);
        }
        p.icon(z + 1, slot, glyph, 18.0 * s, super::fx::mix(TEXT, BLACK, t), r.x + r.w * 0.5, r.y + r.h * 0.5);
    }

    fn draw_pin(&self, p: &mut Painter, z: u32, s: f32, r: Rect, pin: &Pin) {
        let x = r.x + 28.0 * s;
        let iw = r.w - 56.0 * s;
        let mid = r.x + r.w * 0.5;
        p.text(z, "nm.pin.t", "O aparelho mostra este número?", Txt::new(18.0 * s, 600, TEXT).align(Align::Center), mid, r.y + 150.0 * s);
        p.text(z, "nm.pin.n", &pin.number, Txt::new(56.0 * s, 700, TEXT).align(Align::Center), mid, r.y + 200.0 * s);
        let bw = (iw - 12.0 * s) / 2.0;
        let same = Rect::new(x, r.y + 320.0 * s, bw, 56.0 * s);
        p.pill(z, "nm.pin.ok", "É o mesmo", Some(ic::ACCEPT), same, false, pin.focus == 0, 17.0 * s);
        p.hot(z + 3, same, HOT_JOIN);
        let cancel = Rect::new(same.right() + 12.0 * s, same.y, bw, 56.0 * s);
        p.pill(z, "nm.pin.no", "Cancelar", None, cancel, false, pin.focus == 1, 17.0 * s);
        p.hot(z + 3, cancel, HOT_CANCEL);
    }

    fn draw_password(&self, p: &mut Painter, z: u32, s: f32, r: Rect) {
        let Some(pw) = &self.pass else { return };
        let x = r.x + 28.0 * s;
        let iw = r.w - 56.0 * s;
        p.text_ellipsis(z, "nm.pw.t", &format!("Senha de {}", pw.net.ssid), nivra::Font::new(FONT, 18.0 * s, 600), iw, [x, r.y + 92.0 * s], TEXT);
        let field = Rect::new(x, r.y + 132.0 * s, iw, 60.0 * s);
        p.panel(z, field, 16.0 * s, white(0.06), 1.0 * s, white(if pw.focus == 0 { 0.6 } else { 0.14 }));
        p.hot(z + 1, field, HOT_FIELD);
        let shown = if pw.show { pw.text.clone() } else { "•".repeat(pw.text.chars().count()) };
        let (shown, color) = if shown.is_empty() { ("Digite a senha".to_string(), TEXT3) } else { (format!("{shown}|"), TEXT) };
        p.text_ellipsis(z + 1, "nm.pw.v", &shown, nivra::Font::new(FONT, 20.0 * s, 500), iw - 80.0 * s, [field.x + 18.0 * s, field.y + 17.0 * s], color);
        let eye = Rect::new(field.right() - 52.0 * s, field.y + 10.0 * s, 40.0 * s, 40.0 * s);
        self.round(p, z + 1, "nm.pw.eye", if pw.show { '\u{ED1A}' } else { '\u{E7B3}' }, eye, false, s);
        p.hot(z + 3, eye, HOT_EYE);
        if !self.message.is_empty() {
            p.text(z, "nm.pw.m", &self.message, Txt::new(14.0 * s, 500, TEXT2), x, field.bottom() + 10.0 * s);
        }
        let bw = (iw - 12.0 * s) / 2.0;
        let join = Rect::new(x, field.bottom() + 40.0 * s, bw, 56.0 * s);
        p.pill(z, "nm.pw.join", "Conectar", Some(ic::ACCEPT), join, false, pw.focus == 1, 17.0 * s);
        p.hot(z + 3, join, HOT_JOIN);
        let cancel = Rect::new(join.right() + 12.0 * s, join.y, bw, 56.0 * s);
        p.pill(z, "nm.pw.cancel", "Cancelar", None, cancel, false, pw.focus == 2, 17.0 * s);
        p.hot(z + 3, cancel, HOT_CANCEL);
        if self.pad {
            use prism_ui::input::hint;
            let t = format!("{} mostrar a senha    {} voltar", hint(NavAction::Favorite), hint(NavAction::Back));
            p.text(z, "nm.pw.hint", &t, Txt::new(12.0 * s, 600, TEXT3), x, join.bottom() + 14.0 * s);
        }
    }
}
