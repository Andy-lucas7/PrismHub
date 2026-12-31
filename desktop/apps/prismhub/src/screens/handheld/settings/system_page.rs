//! As páginas Som, Tela, Energia e Sistema das configurações. As leituras e as mudanças rodam
//! numa thread própria; a tela só mostra a última fotografia. Tudo se escolhe na própria página;
//! resolução, taxa, escala, segunda tela e
//! fuso abrem a lista de valores como subpágina, e escolher já aplica.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use super::{action, Outcome, Row};
use crate::overlay::sys;
use crate::system::audio::{self, Endpoints};
use crate::system::display::{self, Mode, Screen};
use crate::system::power::{self, Idle, Plan};
use crate::system::trial::{self, Trial};
use crate::system::clock::{self, Zones};
use crate::system::{controls, DeviceStatus, PowerMode};

const PROJECTIONS: [(&str, &str); 4] = [("Só PC", "/internal"), ("Duplicar", "/clone"), ("Estender", "/extend"), ("Só TV", "/external")];
/// Linha que sai da subpágina.
pub const BACK: &str = "pg_back";
/// Opções de tempo sem uso, em minutos (0 = nunca, depois do maior).
const IDLE_MINUTES: [u32; 8] = [2, 5, 10, 15, 30, 60, 120, 0];

/// Um ajuste com lista de valores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Resolution,
    Rate,
    Scale,
    Output,
    Input,
    Plan,
    ScreenOff,
    Sleep,
    Zone,
    Projection,
}

impl Field {
    /// Nome da linha que abre a lista e título dela.
    pub fn title(self) -> &'static str {
        match self {
            Field::Resolution => "Resolução",
            Field::Rate => "Taxa de atualização",
            Field::Scale => "Escala do Windows",
            Field::Output => "Saída de áudio",
            Field::Input => "Microfone",
            Field::Plan => "Plano de energia",
            Field::ScreenOff => "Desligar a tela",
            Field::Sleep => "Suspender o PC",
            Field::Zone => "Fuso horário",
            Field::Projection => "Segunda tela",
        }
    }

    /// Id da linha que abre a lista deste ajuste.
    pub fn row_id(self) -> &'static str {
        match self {
            Field::Resolution => "list_resolution",
            Field::Rate => "list_rate",
            Field::Scale => "list_scale",
            Field::Zone => "list_zone",
            Field::Projection => "list_projection",
            Field::Output | Field::Input | Field::Plan | Field::ScreenOff | Field::Sleep => "",
        }
    }
}

/// Valor passado com as setas e ainda não aplicado.
struct Draft {
    field: Field,
    index: usize,
    at: Instant,
    sent: bool,
}

/// Os tempos se aplicam sozinhos quando a pessoa para de mexer.
const SETTLE: Duration = Duration::from_millis(700);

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
    mic_level: Option<f32>,
    zones: Zones,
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
            mic_level: controls::mic_level(),
            zones: clock::zones(),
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
    /// Ajuste com a lista de valores aberta.
    pub list_open: Option<Field>,
    draft: Option<Draft>,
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
                    if self.draft.as_ref().is_some_and(|d| d.sent) {
                        self.draft = None;
                    }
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
        if let Some(d) = &self.draft {
            moving = true;
            if !d.sent && d.at.elapsed() > SETTLE {
                self.apply();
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

    /// Valores de um ajuste e qual está em uso (o mais perto, se o de agora não está na lista).
    fn values(&self, f: Field) -> Option<(Vec<String>, usize)> {
        let s = self.snap.as_ref()?;
        let screen = s.screen.as_ref();
        let (list, at): (Vec<String>, Option<usize>) = match f {
            Field::Resolution => {
                let sc = screen?;
                let all = sc.resolutions();
                (all.iter().map(|(w, h)| format!("{w} × {h}")).collect(), all.iter().position(|r| *r == (sc.mode.width, sc.mode.height)))
            }
            Field::Rate => {
                let sc = screen?;
                let all = sc.rates();
                (all.iter().map(|hz| format!("{hz} Hz")).collect(), all.iter().position(|hz| *hz == sc.mode.hz))
            }
            Field::Scale => {
                let sc = screen?.scale.as_ref()?;
                (sc.options.iter().map(|p| format!("{p}%")).collect(), sc.options.iter().position(|p| *p == sc.current))
            }
            Field::Output | Field::Input => {
                let e = if f == Field::Output { &s.outputs } else { &s.inputs };
                (e.list.iter().map(|d| d.1.clone()).collect(), Some(e.current))
            }
            Field::Plan => (s.plans.iter().map(|p| p.name.clone()).collect(), s.plans.iter().position(|p| Some(p.id) == s.plan)),
            Field::ScreenOff | Field::Sleep => {
                let now = if f == Field::ScreenOff { s.screen_off } else { s.sleep }?;
                let near = IDLE_MINUTES.iter().enumerate().min_by_key(|(_, m)| match (now, **m) {
                    (0, 0) => 0,
                    (0, _) | (_, 0) => u32::MAX,
                    (n, m) => n.abs_diff(m * 60),
                });
                (IDLE_MINUTES.iter().map(|m| minutes_label(m * 60)).collect(), near.map(|n| n.0))
            }
            Field::Zone => (s.zones.list.iter().map(|z| z.1.clone()).collect(), s.zones.current),
            // Com a tela virtual ligada, quem cuida da projeção é a transmissão.
            Field::Projection => {
                let at = s.projection.filter(|_| !s.virtual_screen)?;
                (PROJECTIONS.iter().map(|p| p.0.to_string()).collect(), Some(at))
            }
        };
        (!list.is_empty()).then(|| (list, at.unwrap_or(0)))
    }

    /// Linha com ‹ valor ›.
    fn stepper(&self, field: Field, title: &'static str, desc: &str) -> Option<Row> {
        let (list, now) = self.values(field)?;
        let at = self.draft.as_ref().filter(|d| d.field == field).map_or(now, |d| d.index).min(list.len() - 1);
        Some(Row::Step {
            field,
            title,
            desc: desc.into(),
            value: list[at].clone(),
            prev: at > 0,
            next: at + 1 < list.len(),
        })
    }

    /// Linha que abre a lista de valores, com o valor em uso na descrição.
    fn opener(&self, field: Field, note: &str) -> Option<Row> {
        let (list, now) = self.values(field)?;
        let desc = if note.is_empty() { list[now].clone() } else { format!("{} · {note}", list[now]) };
        Some(action(field.row_id(), field.title(), desc, "Escolher"))
    }

    /// Uma linha por valor, com o em uso marcado.
    fn picks(&self, field: Field) -> Vec<Row> {
        let Some((list, now)) = self.values(field) else { return Vec::new() };
        list.into_iter().enumerate().map(|(index, title)| Row::Pick { field, index, title, current: index == now }).collect()
    }

    /// Anda um valor; ele se aplica quando a pessoa para de mexer.
    pub fn nudge(&mut self, field: Field, d: i32) {
        let Some((list, now)) = self.values(field) else { return };
        let at = self.draft.as_ref().filter(|x| x.field == field).map_or(now, |x| x.index);
        let index = (at as i32 + d).clamp(0, list.len() as i32 - 1) as usize;
        if index != at {
            // Trocar de ajuste não perde o tempo que ainda ia se aplicar.
            if self.draft.as_ref().is_some_and(|x| x.field != field) {
                self.flush();
            }
            self.draft = (index != now).then(|| Draft { field, index, at: Instant::now(), sent: false });
        }
    }

    /// Aplica o valor passado com as setas.
    pub fn apply(&mut self) {
        if self.busy.is_some() {
            return;
        }
        if let Some(d) = &mut self.draft {
            d.sent = true;
            let (f, i) = (d.field, d.index);
            self.pick(f, i);
            if self.busy.is_none() {
                self.draft = None;
            }
        }
    }

    /// Saiu da linha: o tempo pendente se aplica.
    pub fn flush(&mut self) {
        if self.draft.as_ref().is_some_and(|d| !d.sent) {
            self.apply();
        }
    }

    pub(super) fn sound_rows(&self, volume: Option<f32>) -> Vec<Row> {
        let mut v = vec![Row::Header("Saída de áudio")];
        if let Some(vol) = volume {
            v.push(Row::Slider { id: "volume", title: "Volume", value: vol });
        }
        v.extend(self.picks(Field::Output));
        if v.len() == 1 {
            v.push(self.empty("Nenhuma saída de áudio"));
        }
        let mics = self.picks(Field::Input);
        v.push(Row::Header("Microfone"));
        if mics.is_empty() {
            v.push(self.empty("Nenhum microfone"));
        }
        if let Some(muted) = self.shared.mic_muted.filter(|_| !mics.is_empty()) {
            v.push(Row::Toggle { id: "mic", title: "Microfone mudo", desc: "Silencia todos os microfones do PC".into(), on: muted });
        }
        if let Some(l) = self.snap.as_ref().and_then(|s| s.mic_level).filter(|_| !mics.is_empty()) {
            v.push(Row::Slider { id: "mic_level", title: "Volume do microfone", value: l });
        }
        v.extend(mics);
        v
    }

    fn empty(&self, what: &str) -> Row {
        Row::Info { title: if self.snap.is_some() { what.into() } else { "Lendo…".into() }, value: String::new() }
    }

    pub(super) fn screen_rows(&self, brightness: Option<u8>) -> Vec<Row> {
        let snap = self.snap.as_ref();
        let mut v = vec![Row::Header("Imagem")];
        if let Some(b) = brightness {
            v.push(Row::Slider { id: "brightness", title: "Brilho", value: b as f32 / 100.0 });
        }
        v.push(Row::Toggle { id: "night", title: "Luz noturna", desc: "Deixa a tela mais quente, para descansar a vista".into(), on: self.shared.night });
        if self.shared.night {
            v.push(Row::Slider { id: "warmth", title: "Calor da luz noturna", value: self.shared.warmth });
        }
        if let Some(on) = snap.and_then(|s| s.screen.as_ref()).and_then(|s| s.hdr) {
            v.push(Row::Toggle { id: "hdr", title: "HDR", desc: "Mais brilho e cor em jogos e vídeos compatíveis".into(), on });
        }
        let recommended = snap.and_then(|s| s.screen.as_ref()).and_then(|s| s.scale.as_ref()).map(|s| format!("recomendada {}%", s.recommended));
        let modes = [
            self.opener(Field::Resolution, ""),
            self.opener(Field::Rate, ""),
            self.opener(Field::Scale, recommended.as_deref().unwrap_or("")),
        ];
        v.push(Row::Header("Modo da tela"));
        let before = v.len();
        v.extend(modes.into_iter().flatten());
        if v.len() == before {
            v.push(self.empty("O Windows não informou os modos desta tela"));
        }
        v.extend(self.opener(Field::Projection, "como o PC usa a TV ou outro monitor"));
        v
    }

    pub(super) fn energy_rows(&self, dev: &DeviceStatus) -> Vec<Row> {
        let mut v = Vec::new();
        if let Some(b) = dev.battery {
            v.push(Row::Info { title: "Bateria".into(), value: if b.charging { format!("{}% · carregando", b.percent) } else { format!("{}%", b.percent) } });
        }
        if let Some(mode) = dev.power_mode {
            v.push(Row::Power { sel: PowerMode::ALL.iter().position(|m| *m == mode).unwrap_or(1), note: mode.windows_label().to_string() });
        }
        let plans = self.picks(Field::Plan);
        if plans.len() > 1 {
            v.push(Row::Header("Plano de energia"));
            v.extend(plans);
        }
        v.push(Row::Header("Sem uso"));
        let idle = [
            self.stepper(Field::ScreenOff, "Desligar a tela", "Depois deste tempo sem mexer no PC"),
            self.stepper(Field::Sleep, "Suspender o PC", "Depois deste tempo sem mexer no PC"),
        ];
        let before = v.len();
        v.extend(idle.into_iter().flatten());
        if v.len() == before {
            v.push(self.empty("O Windows não informou estes tempos"));
        }
        let armed = |id: &str, button: &'static str| if self.armed == Some(id) { "Confirmar" } else { button };
        v.push(Row::Header("Agora"));
        v.push(action("lock", "Bloquear", "Volta para a tela de bloqueio do Windows", "Bloquear"));
        v.push(action("suspend", "Suspender", "O PC dorme e volta de onde parou", "Suspender"));
        if self.snap.as_ref().is_some_and(|s| s.hibernate) {
            v.push(action("hibernate", "Hibernar", "Salva tudo no disco e desliga", "Hibernar"));
        }
        v.push(action("restart", "Reiniciar", "Os apps abertos serão fechados", armed("restart", "Reiniciar")));
        v.push(action("shutdown", "Desligar", "Os apps abertos serão fechados", armed("shutdown", "Desligar")));
        v
    }

    /// Taxa atual, para o trilho.
    pub fn mode_label(&self) -> String {
        self.snap.as_ref().and_then(|s| s.screen.as_ref()).map_or_else(String::new, |s| format!("{} Hz", s.mode.hz))
    }

    /// Data, hora e fuso (parte da página Sistema).
    pub(super) fn clock_rows(&self) -> Vec<Row> {
        let mut v = vec![Row::Header("Data e hora"), Row::Info { title: "Agora".into(), value: clock::now() }];
        v.extend(self.opener(Field::Zone, ""));
        v
    }

    /// A lista aberta; `page` é o nome da página de onde ela saiu.
    pub(super) fn list_rows(&self, field: Field, page: &str) -> Vec<Row> {
        // Primeiro a volta, para o mouse e o toque.
        let mut v = vec![action(BACK, "Voltar", page, "Voltar")];
        v.extend(self.picks(field));
        v
    }

    /// Aplica o valor `index` de um ajuste. `false` = ocupado com outra mudança, nada foi feito.
    pub fn pick(&mut self, field: Field, index: usize) -> bool {
        let (Some(s), None) = (&self.snap, &self.busy) else { return false };
        match field {
            Field::Projection => self.project(index),
            Field::Resolution | Field::Rate => {
                let Some(screen) = s.screen.clone() else { return false };
                let mode = if field == Field::Resolution {
                    screen.resolutions().get(index).and_then(|&(w, h)| screen.with_resolution(w, h))
                } else {
                    screen.rates().get(index).map(|&hz| Mode { hz, ..screen.mode })
                };
                let Some(mode) = mode.filter(|m| *m != screen.mode) else { return true };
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
            Field::Scale => {
                let Some(screen) = s.screen.clone() else { return false };
                let Some(sc) = screen.scale.clone() else { return false };
                let Some(&want) = sc.options.get(index).filter(|p| **p != sc.current) else { return true };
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
            Field::Output | Field::Input => {
                let e = if field == Field::Output { &s.outputs } else { &s.inputs };
                let Some(id) = e.list.get(index).map(|d| d.0.clone()) else { return false };
                self.write(move || audio::set_default(&id), "O Windows não deixou trocar o aparelho");
            }
            Field::Plan => {
                let Some(id) = s.plans.get(index).map(|p| p.id) else { return false };
                self.write(move || power::set_plan(&id), "O Windows não deixou trocar o plano");
            }
            Field::ScreenOff | Field::Sleep => {
                let Some(&m) = IDLE_MINUTES.get(index) else { return false };
                let what = if field == Field::ScreenOff { Idle::ScreenOff } else { Idle::Sleep };
                self.write(move || power::set_idle_timeout(what, m * 60), "O Windows não deixou mudar o tempo");
            }
            Field::Zone => {
                let Some(key) = s.zones.list.get(index).map(|z| z.0.clone()) else { return false };
                self.write(move || clock::set_zone(&key), "O Windows não deixou trocar o fuso");
            }
        }
        true
    }

    /// Botão de uma linha da aba. `None` = não é daqui.
    pub fn action(&mut self, id: &'static str) -> Option<Outcome> {
        let armed = self.armed.take();
        if let Some(field) = [Field::Resolution, Field::Rate, Field::Scale, Field::Zone, Field::Projection].into_iter().find(|f| f.row_id() == id) {
            self.list_open = Some(field);
            return Some(Outcome::Stay);
        }
        match id {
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

    pub fn set_mic_level(&mut self, v: f32) {
        if let Some(s) = &mut self.snap {
            if s.mic_level.is_some() {
                controls::mic_to(v);
                s.mic_level = Some(v);
            }
        }
    }

    /// Projeção: pode apagar esta tela, então também fica em teste.
    fn project(&mut self, sel: usize) {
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
