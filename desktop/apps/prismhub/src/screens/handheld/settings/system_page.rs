//! A aba Sistema das configurações: rede, som, tela, energia e o PrismHub no Windows. As leituras
//! e as mudanças rodam numa thread própria; a tela só mostra a última fotografia. As listas
//! longas (resoluções, saídas de som, planos) abrem como uma subpágina.

use std::sync::mpsc::{Receiver, TryRecvError};

use windows::core::GUID;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use super::{Outcome, Row};
use crate::overlay::sys;
use crate::system::audio::{self, Endpoints};
use crate::system::display::{self, Mode, Screen};
use crate::system::power::{self, Idle, Plan};
use crate::system::radios::{RadioWhich, Radios};
use crate::system::trial::{self, Trial};
use crate::system::{controls, DeviceStatus, PowerMode};

const PROJECTIONS: [(&str, &str); 4] = [("Só PC", "/internal"), ("Duplicar", "/clone"), ("Estender", "/extend"), ("Só TV", "/external")];
/// Linha que sai da subpágina.
pub const BACK: &str = "pg_back";
/// Opções de tempo sem uso, em minutos (0 = nunca).
const IDLE_MINUTES: [u32; 8] = [0, 2, 5, 10, 15, 30, 60, 120];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Resolution,
    Rate,
    Scale,
    Output,
    Input,
    Plan,
    ScreenOff,
    Sleep,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Resolution => "Resolução",
            Page::Rate => "Taxa de atualização",
            Page::Scale => "Escala",
            Page::Output => "Saída de áudio",
            Page::Input => "Microfone",
            Page::Plan => "Plano de energia",
            Page::ScreenOff => "Desligar a tela após",
            Page::Sleep => "Suspender após",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Page::Resolution => "pg_res",
            Page::Rate => "pg_rate",
            Page::Scale => "pg_scale",
            Page::Output => "pg_out",
            Page::Input => "pg_in",
            Page::Plan => "pg_plan",
            Page::ScreenOff => "pg_off",
            Page::Sleep => "pg_sleep",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        [Page::Resolution, Page::Rate, Page::Scale, Page::Output, Page::Input, Page::Plan, Page::ScreenOff, Page::Sleep]
            .into_iter()
            .find(|p| p.id() == id)
    }
}

/// Mudanças nos estados que a sobreposição guarda (microfone e luz noturna): quem aplica é ela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SysCmd {
    MicToggle,
    Night(bool),
    /// Em centésimos.
    Warmth(u8),
}

/// O que o app mantém e a aba só mostra.
#[derive(Clone, Debug, Default)]
pub struct Shared {
    /// `None` = sem microfone.
    pub mic_muted: Option<bool>,
    pub night: bool,
    pub warmth: f32,
    pub pads: Vec<String>,
}

#[derive(Default)]
struct Snapshot {
    outputs: Endpoints,
    inputs: Endpoints,
    screen: Option<Screen>,
    projection: Option<usize>,
    virtual_screen: bool,
    plans: Vec<Plan>,
    plan: Option<GUID>,
    screen_off: Option<u32>,
    sleep: Option<u32>,
    hibernate: bool,
}

impl Snapshot {
    fn read(hwnd: isize) -> Self {
        Self {
            outputs: audio::outputs(),
            inputs: audio::inputs(),
            screen: display::screen_of(hwnd),
            projection: display::projection(),
            virtual_screen: display::virtual_active(),
            plans: power::plans(),
            plan: power::active_plan(),
            screen_off: power::idle_timeout(Idle::ScreenOff),
            sleep: power::idle_timeout(Idle::Sleep),
            hibernate: power::can_hibernate(),
        }
    }
}

struct Done {
    snap: Snapshot,
    trial: Option<(Trial, String)>,
    error: Option<&'static str>,
}

/// Mudança esperando "Manter".
pub struct Pending {
    trial: Trial,
    pub what: String,
    /// 0 = voltar, 1 = manter. Nasce no voltar, contra o botão apertado sem ver.
    pub focus: usize,
}

impl Pending {
    pub fn left(&self) -> f32 {
        self.trial.left()
    }
}

#[derive(Default)]
pub struct SystemPage {
    /// Janela do hub: a tela ajustada é a dela.
    pub hwnd: isize,
    pub shared: Shared,
    pub page: Option<Page>,
    pub pending: Option<Pending>,
    snap: Option<Snapshot>,
    busy: Option<Receiver<Done>>,
    /// Ação de energia esperando o segundo aperto.
    pub armed: Option<&'static str>,
    error: Option<&'static str>,
}

fn minutes_label(seconds: u32) -> String {
    match seconds / 60 {
        0 if seconds == 0 => "Nunca".into(),
        0 => format!("{seconds} segundos"),
        1 => "1 minuto".into(),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{m} minutos"),
    }
}

fn action(id: &'static str, title: &'static str, desc: impl Into<String>, button: &'static str) -> Row {
    Row::Action { id, title, desc: desc.into(), button }
}

impl SystemPage {
    /// Roda `job` fora do quadro e relê tudo depois. Uma mudança de cada vez.
    fn run(&mut self, job: impl FnOnce() -> (Option<(Trial, String)>, Option<&'static str>) + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let hwnd = self.hwnd;
        let _ = std::thread::Builder::new().name("prismhub-system".into()).spawn(move || {
            // SAFETY: COM desta thread.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let (trial, error) = job();
            // Sem ninguém esperando, o `Done` é largado e a mudança em teste volta.
            let _ = tx.send(Done { snap: Snapshot::read(hwnd), trial, error });
        });
        self.busy = Some(rx);
    }

    /// Só escrita simples: sem erro, sem teste.
    fn write(&mut self, job: impl FnOnce() -> bool + Send + 'static, error: &'static str) {
        self.run(move || (None, (!job()).then_some(error)));
    }

    pub fn load(&mut self) {
        if self.snap.is_none() {
            self.run(|| (None, None));
        }
    }

    pub fn refresh(&mut self) {
        self.run(|| (None, None));
    }

    /// `true` = redesenhar.
    pub fn step(&mut self) -> bool {
        let mut moving = false;
        if let Some(rx) = &self.busy {
            crate::ui::fx::slow_frame();
            match rx.try_recv() {
                Ok(done) => {
                    self.busy = None;
                    self.snap = Some(done.snap);
                    self.error = done.error;
                    if let Some((trial, what)) = done.trial {
                        self.pending = Some(Pending { trial, what, focus: 0 });
                    }
                    moving = true;
                }
                Err(TryRecvError::Disconnected) => self.busy = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(p) = &self.pending {
            moving = true;
            if p.left() <= 0.0 {
                self.answer(false);
            }
        }
        moving
    }

    /// O que não deu certo, para o aviso do app (uma vez).
    pub fn take_error(&mut self) -> Option<&'static str> {
        self.error.take()
    }

    /// Manter ou voltar a mudança em teste.
    pub fn answer(&mut self, keep: bool) {
        if self.busy.is_some() {
            return;
        }
        if let Some(p) = self.pending.take() {
            self.run(move || {
                p.trial.finish(keep);
                (None, None)
            });
        }
    }

    pub(super) fn rows(&self, dev: &DeviceStatus, radios: Radios, volume: Option<f32>, brightness: Option<u8>, autostart: (bool, bool)) -> Vec<Row> {
        match self.page {
            Some(page) => self.page_rows(page),
            None => self.main_rows(dev, radios, volume, brightness, autostart),
        }
    }

    fn main_rows(&self, dev: &DeviceStatus, radios: Radios, volume: Option<f32>, brightness: Option<u8>, (autostart, minimized): (bool, bool)) -> Vec<Row> {
        let snap = self.snap.as_ref();
        let screen = snap.and_then(|s| s.screen.as_ref());
        let mut v = vec![Row::Header("Rede e aparelhos")];
        match radios.wifi {
            Some(on) => {
                v.push(Row::Toggle { id: "wifi", title: "Wi-Fi", desc: dev.network.describe(), on });
                v.push(action("net_wifi", "Redes Wi-Fi", "Conectar, ver o sinal e esquecer", "Abrir"));
            }
            None => v.push(Row::Info { title: "Rede", value: dev.network.describe() }),
        }
        if let Some(on) = radios.bluetooth {
            v.push(Row::Toggle { id: "bluetooth", title: "Bluetooth", desc: "Controles, fones e outros aparelhos".into(), on });
            v.push(action("net_bt", "Aparelhos Bluetooth", "Parear, conectar e esquecer", "Abrir"));
        }
        let pads = if self.shared.pads.is_empty() { "Nenhum".into() } else { self.shared.pads.join(" · ") };
        v.push(Row::Info { title: "Controles conectados", value: pads });

        v.push(Row::Header("Som"));
        if let Some(vol) = volume {
            v.push(Row::Slider { id: "volume", title: "Volume", value: vol });
        }
        if let Some(name) = snap.and_then(|s| s.outputs.name()) {
            v.push(action(Page::Output.id(), "Saída de áudio", name, "Trocar"));
        }
        if let Some(name) = snap.and_then(|s| s.inputs.name()) {
            v.push(action(Page::Input.id(), "Microfone", name, "Trocar"));
        }
        if let Some(muted) = self.shared.mic_muted {
            v.push(Row::Toggle { id: "mic", title: "Microfone mudo", desc: "Silencia todos os microfones do PC".into(), on: muted });
        }

        v.push(Row::Header("Tela"));
        if let Some(b) = brightness {
            v.push(Row::Slider { id: "brightness", title: "Brilho", value: b as f32 / 100.0 });
        }
        if let Some(s) = screen {
            v.push(action(Page::Resolution.id(), "Resolução", format!("{} × {}", s.mode.width, s.mode.height), "Trocar"));
            v.push(action(Page::Rate.id(), "Taxa de atualização", format!("{} Hz", s.mode.hz), "Trocar"));
            if let Some(sc) = &s.scale {
                v.push(action(Page::Scale.id(), "Escala", format!("{}%", sc.current), "Trocar"));
            }
            if let Some(on) = s.hdr {
                v.push(Row::Toggle { id: "hdr", title: "HDR", desc: "Mais brilho e cor em jogos e vídeos compatíveis".into(), on });
            }
        }
        v.push(Row::Toggle { id: "night", title: "Luz noturna", desc: "Deixa a tela mais quente".into(), on: self.shared.night });
        if self.shared.night {
            v.push(Row::Slider { id: "warmth", title: "Calor da luz noturna", value: self.shared.warmth });
        }
        if let Some(sel) = snap.filter(|s| !s.virtual_screen).and_then(|s| s.projection) {
            v.push(Row::Choice {
                id: "projection",
                title: "Projetar (Win+P)",
                options: PROJECTIONS.iter().map(|p| p.0.to_string()).collect(),
                sel,
                note: "Como o PC usa uma segunda tela".into(),
            });
        }

        v.push(Row::Header("Energia"));
        if let Some(mode) = dev.power_mode {
            v.push(Row::Power { sel: PowerMode::ALL.iter().position(|m| *m == mode).unwrap_or(1), note: mode.windows_label().to_string() });
        }
        if let Some(s) = snap {
            let plan = s.plans.iter().find(|p| Some(p.id) == s.plan);
            if let (Some(p), true) = (plan, s.plans.len() > 1) {
                v.push(action(Page::Plan.id(), "Plano de energia", p.name.clone(), "Trocar"));
            }
            if let Some(t) = s.screen_off {
                v.push(action(Page::ScreenOff.id(), "Desligar a tela após", minutes_label(t), "Trocar"));
            }
            if let Some(t) = s.sleep {
                v.push(action(Page::Sleep.id(), "Suspender após", minutes_label(t), "Trocar"));
            }
        }
        let armed = |id: &str, button: &'static str| if self.armed == Some(id) { "Confirmar" } else { button };
        v.push(action("suspend", "Suspender", "O PC dorme e volta de onde parou", "Suspender"));
        if snap.is_some_and(|s| s.hibernate) {
            v.push(action("hibernate", "Hibernar", "Salva tudo no disco e desliga", "Hibernar"));
        }
        v.push(action("lock", "Bloquear", "Volta para a tela de bloqueio do Windows", "Bloquear"));
        v.push(action("restart", "Reiniciar", "Os apps abertos serão fechados", armed("restart", "Reiniciar")));
        v.push(action("shutdown", "Desligar", "Os apps abertos serão fechados", armed("shutdown", "Desligar")));

        v.push(Row::Header("PrismHub no Windows"));
        v.push(Row::Toggle { id: "autostart", title: "Abrir com o Windows", desc: "O PrismHub abre sozinho ao entrar".into(), on: autostart });
        if autostart {
            v.push(Row::Toggle { id: "autostart_min", title: "Iniciar minimizado", desc: "Ao ligar o PC, fica só no ícone perto do relógio".into(), on: minimized });
        }
        v
    }

    fn page_rows(&self, page: Page) -> Vec<Row> {
        let Some(s) = &self.snap else { return Vec::new() };
        let pick = |index: usize, title: String, desc: &str, current: bool| Row::Pick { index, title, desc: desc.into(), current };
        let screen = s.screen.as_ref();
        // Primeiro a volta, para o mouse e o toque.
        let mut v = vec![action(BACK, "Voltar", "Sistema", "Voltar")];
        v.extend(match page {
            Page::Resolution => screen.map_or_else(Vec::new, |sc| {
                sc.resolutions()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (w, h))| pick(i, format!("{w} × {h}"), "", (w, h) == (sc.mode.width, sc.mode.height)))
                    .collect()
            }),
            Page::Rate => screen.map_or_else(Vec::new, |sc| {
                sc.rates().into_iter().enumerate().map(|(i, hz)| pick(i, format!("{hz} Hz"), "", hz == sc.mode.hz)).collect()
            }),
            Page::Scale => screen.and_then(|sc| sc.scale.as_ref()).map_or_else(Vec::new, |sc| {
                sc.options
                    .iter()
                    .enumerate()
                    .map(|(i, p)| pick(i, format!("{p}%"), if *p == sc.recommended { "Recomendada" } else { "" }, *p == sc.current))
                    .collect()
            }),
            Page::Output | Page::Input => {
                let e = if page == Page::Output { &s.outputs } else { &s.inputs };
                e.list.iter().enumerate().map(|(i, d)| pick(i, d.1.clone(), "", i == e.current)).collect()
            }
            Page::Plan => s.plans.iter().enumerate().map(|(i, p)| pick(i, p.name.clone(), "", Some(p.id) == s.plan)).collect(),
            Page::ScreenOff | Page::Sleep => {
                let now = if page == Page::ScreenOff { s.screen_off } else { s.sleep };
                IDLE_MINUTES.iter().enumerate().map(|(i, m)| pick(i, minutes_label(m * 60), "", now == Some(m * 60))).collect()
            }
        });
        v
    }

    /// Item escolhido numa subpágina.
    pub fn pick(&mut self, index: usize) {
        let (Some(page), Some(s), None) = (self.page, &self.snap, &self.busy) else { return };
        match page {
            Page::Resolution | Page::Rate => {
                let Some(screen) = s.screen.clone() else { return };
                let mode = if page == Page::Resolution {
                    screen.resolutions().get(index).and_then(|&(w, h)| screen.with_resolution(w, h))
                } else {
                    screen.rates().get(index).map(|&hz| Mode { hz, ..screen.mode })
                };
                let Some(mode) = mode.filter(|m| *m != screen.mode) else { return };
                let what = format!("{} × {} · {} Hz", mode.width, mode.height, mode.hz);
                self.run(move || {
                    if !display::try_mode(&screen, mode) {
                        return (None, Some("A tela recusou este modo"));
                    }
                    let (keep, old) = (screen.clone(), screen.mode);
                    let trial = Trial::start(move || display::keep_mode(&keep, mode), move || display::restore_mode(&screen, old));
                    (Some((trial, what)), None)
                });
            }
            Page::Scale => {
                let Some(screen) = s.screen.clone() else { return };
                let Some(sc) = screen.scale.clone() else { return };
                let Some(&want) = sc.options.get(index).filter(|p| **p != sc.current) else { return };
                let hwnd = self.hwnd;
                self.run(move || {
                    if !display::set_scale(&screen, want) {
                        return (None, Some("O Windows não deixou mudar a escala"));
                    }
                    let old = sc.current;
                    // Desfazer relê a tela: os passos são relativos ao recomendado de agora.
                    let trial = Trial::start(|| {}, move || {
                        if let Some(now) = display::screen_of(hwnd) {
                            display::set_scale(&now, old);
                        }
                    });
                    (Some((trial, format!("Escala {want}%"))), None)
                });
            }
            Page::Output | Page::Input => {
                let e = if page == Page::Output { &s.outputs } else { &s.inputs };
                let Some(id) = e.list.get(index).map(|d| d.0.clone()) else { return };
                self.write(move || audio::set_default(&id), "O Windows não deixou trocar o aparelho");
            }
            Page::Plan => {
                let Some(id) = s.plans.get(index).map(|p| p.id) else { return };
                self.write(move || power::set_plan(&id), "O Windows não deixou trocar o plano");
            }
            Page::ScreenOff | Page::Sleep => {
                let Some(&m) = IDLE_MINUTES.get(index) else { return };
                let what = if page == Page::ScreenOff { Idle::ScreenOff } else { Idle::Sleep };
                self.write(move || power::set_idle_timeout(what, m * 60), "O Windows não deixou mudar o tempo");
            }
        }
    }

    /// Botão de uma linha da aba. `None` = não é daqui.
    pub fn action(&mut self, id: &'static str) -> Option<Outcome> {
        let armed = self.armed.take();
        if let Some(page) = Page::from_id(id) {
            self.page = Some(page);
            return Some(Outcome::Stay);
        }
        match id {
            "net_wifi" => return Some(Outcome::Net(RadioWhich::Wifi)),
            "net_bt" => return Some(Outcome::Net(RadioWhich::Bluetooth)),
            "suspend" => controls::suspend(),
            "hibernate" => controls::hibernate(),
            "lock" => controls::lock(),
            "restart" | "shutdown" if armed != Some(id) => self.armed = Some(id),
            "restart" => controls::restart(),
            "shutdown" => controls::shutdown(),
            _ => return None,
        }
        Some(Outcome::Stay)
    }

    /// Interruptor da aba. `None` = não é daqui.
    pub fn toggle(&mut self, id: &str, on: bool) -> Option<Outcome> {
        Some(match id {
            "mic" => {
                self.shared.mic_muted = Some(on);
                Outcome::System(SysCmd::MicToggle)
            }
            "night" => {
                self.shared.night = on;
                Outcome::System(SysCmd::Night(on))
            }
            "hdr" => {
                if let Some(screen) = self.snap.as_ref().and_then(|s| s.screen.clone()) {
                    self.write(move || display::set_hdr(&screen, on), "O Windows não deixou mudar o HDR");
                }
                Outcome::Stay
            }
            _ => return None,
        })
    }

    /// Projeção: pode apagar esta tela, então também fica em teste.
    pub fn project(&mut self, sel: usize) {
        let Some(old) = self.snap.as_ref().and_then(|s| s.projection) else { return };
        if sel == old || sel >= PROJECTIONS.len() {
            return;
        }
        self.run(move || {
            if crate::system::test_copy() || !sys::project(PROJECTIONS[sel].1) {
                return (None, Some("O Windows não deixou projetar"));
            }
            // O DisplaySwitch só pede a troca; espera ela acontecer antes de conferir.
            std::thread::sleep(std::time::Duration::from_secs(2));
            if display::projection() != Some(sel) {
                return (None, Some("Este PC não conseguiu usar esse modo. Há uma segunda tela ligada?"));
            }
            let undo = move || {
                sys::project(PROJECTIONS[old].1);
            };
            (Some((Trial::start(|| {}, undo), PROJECTIONS[sel].0.to_string())), None)
        });
    }

    pub const SECONDS: f32 = trial::SECONDS;
}
