//! Micro-animações do Android (`PrismMicroInteractions.kt` e `PrismGlass.kt`) para o desenho
//! imediato: pressão de botão (`pressScale` 0,97 com a mola tátil e o vidro `Pressed`), troca de
//! chave/aba/seleção (`invertTween`, 180 ms "emphasized") e o foco que confirma pelo controle.
//! Canal 0 = janela principal, 1 = sobreposição. Parado, nada pede quadro.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use prism_ui::motion::{Ease, Spring};
use nivra::Rect;

const PRESS_SCALE: f32 = 0.97;
/// Toque rápido: a pressão dura ao menos isto, para ser vista.
const PRESS_MIN: f32 = 0.09;
/// `Pressed` menos `Focused`/`Idle` do vidro do Android, como véu sobre o botão.
const PRESS_VEIL: f32 = 0.12;
const SELECT_SECS: f32 = 0.18;

struct Press {
    key: u64,
    spring: Spring,
    up: bool,
    since: Instant,
    last: Instant,
}

struct Value {
    from: f32,
    to: f32,
    t0: Instant,
    seen: u64,
}

#[derive(Default)]
struct Channel {
    frame: u64,
    values: HashMap<u64, Value>,
    press: Option<Press>,
    focus: Option<Rect>,
    busy: bool,
}

thread_local! {
    static CH: RefCell<[Channel; 2]> = RefCell::new(Default::default());
    static CUR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn with<T>(ch: usize, f: impl FnOnce(&mut Channel) -> T) -> T {
    CH.with(|c| f(&mut c.borrow_mut()[ch.min(1)]))
}

/// Um tique do temporizador de entrada (~15,6 ms) a menos que dois: sai ~30 fps, como no Android.
const SLOW_FRAME: Duration = Duration::from_millis(30);

thread_local! {
    /// Quando o último `slow_frame` foi pedido, se ninguém o atendeu ainda.
    static SLOW: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Pede um quadro daqui a ~30 ms, e não já: para o que anda devagar (onda da bateria, seta que pisca)
/// ou só espera uma resposta do Windows. Vale uma vez: quem sai da tela para de pedir.
pub fn slow_frame() {
    SLOW.with(|s| s.set(Some(Instant::now())));
}

thread_local! {
    static DUE: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Pede um quadro só em `at`, com o hub na frente ou não: para o que fica parado até a hora de sair.
pub fn frame_at(at: Instant) {
    DUE.with(|d| d.set(Some(d.get().map_or(at, |old| old.min(at)))));
}

/// Está na hora do quadro pedido em `frame_at`?
pub fn take_due_frame() -> bool {
    DUE.with(|d| {
        let due = d.get().is_some_and(|t| Instant::now() >= t);
        if due {
            d.set(None);
        }
        due
    })
}

/// Está na hora do quadro pedido em `slow_frame`?
pub fn take_slow_frame() -> bool {
    SLOW.with(|s| {
        let due = s.get().is_some_and(|t| t.elapsed() >= SLOW_FRAME);
        if due {
            s.set(None);
        }
        due
    })
}

pub fn key(v: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Começa um quadro do canal: quem não foi desenhado no anterior é esquecido.
pub fn frame(ch: usize) {
    CUR.with(|c| c.set(ch.min(1)));
    with(ch, |c| {
        c.frame += 1;
        let prev = c.frame - 1;
        c.values.retain(|_, v| v.seen >= prev);
        c.focus = None;
        c.busy = false;
    });
}

/// Página nova: as chaves e seleções dela nascem no lugar, sem animar da página anterior.
pub fn reset() {
    with(CUR.with(|c| c.get()), |c| c.values.clear());
}

/// Valor que persegue `target` (0 ou 1) em 180 ms. Novo = já nasce no alvo.
pub fn anim(id: impl Hash, target: f32) -> f32 {
    let k = key(id);
    with(CUR.with(|c| c.get()), |c| {
        let (now, frame) = (Instant::now(), c.frame);
        let v = c.values.entry(k).or_insert(Value { from: target, to: target, t0: now, seen: frame });
        let at = |v: &Value| {
            let p = (now.duration_since(v.t0).as_secs_f32() / SELECT_SECS).min(1.0);
            (v.from + (v.to - v.from) * Ease::Emphasized.curve().ease(p), p)
        };
        if v.to != target {
            v.from = at(v).0;
            v.to = target;
            v.t0 = now;
        }
        v.seen = frame;
        let (value, p) = at(v);
        c.busy |= p < 1.0 && v.from != v.to;
        value
    })
}

pub fn on(id: impl Hash, on: bool) -> f32 {
    anim(id, if on { 1.0 } else { 0.0 })
}

pub fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

thread_local! {
    static STILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// "Reduzir movimento" ligado?
pub fn still() -> bool {
    STILL.get()
}

pub fn set_still(on: bool) {
    STILL.set(on);
}

/// Troca de conteúdo do Android (`AnimatedContent`): o novo entra em 280 ms e o antigo sai em 160 ms,
/// a partir da opacidade em que estava.
#[derive(Default)]
pub struct Swap {
    cur: String,
    old: Option<(String, f32)>,
    at: Option<Instant>,
    side: bool,
}

/// Um dos dois conteúdos de uma troca: de quem é, em que lado (para os textos dos dois não
/// disputarem o mesmo slot) e a opacidade.
pub struct Part {
    pub id: String,
    pub side: usize,
    pub a: f32,
}

impl Swap {
    const IN: f32 = 0.28;
    const OUT: f32 = 0.16;

    fn level(&self) -> f32 {
        self.at.map_or(1.0, |t| Ease::Emphasized.curve().ease((t.elapsed().as_secs_f32() / Self::IN).min(1.0)))
    }

    /// Mostra `id` e devolve o que desenhar agora, o que sai primeiro.
    pub fn show(&mut self, id: &str) -> impl Iterator<Item = Part> {
        if self.cur != id {
            let a = self.level();
            let old = std::mem::replace(&mut self.cur, id.to_string());
            let fresh = old.is_empty() || still();
            self.old = (!fresh).then_some((old, a));
            self.at = (!fresh).then(Instant::now);
            self.side = !self.side;
        }
        let spent = self.at.map_or(f32::MAX, |t| t.elapsed().as_secs_f32());
        if spent < Self::IN {
            mark_busy();
        } else {
            self.at = None;
        }
        if spent >= Self::OUT {
            self.old = None;
        }
        let side = usize::from(self.side);
        let out = Ease::Emphasized.curve().ease((spent / Self::OUT).min(1.0));
        let old = self.old.as_ref().map(|(id, a)| Part { id: id.clone(), side: 1 - side, a: a * (1.0 - out) });
        old.into_iter().chain([Part { id: self.cur.clone(), side, a: self.level() }])
    }
}

thread_local! {
    static TEXTS: std::cell::RefCell<std::collections::HashMap<u64, Swap>> = Default::default();
}

/// `Swap` para um texto solto, guardado por `id`: o novo entra e o antigo sai, sem que a tela
/// precise carregar o estado.
pub fn text(id: impl Hash, now: &str) -> Vec<Part> {
    TEXTS.with(|t| t.borrow_mut().entry(key(id)).or_default().show(now).collect())
}

/// Há uma animação própria andando neste quadro (pede o próximo).
pub fn mark_busy() {
    with(CUR.with(|c| c.get()), |c| c.busy = true);
}

/// Alguma troca ainda andando neste quadro?
pub fn busy(ch: usize) -> bool {
    with(ch, |c| c.busy)
}

/// O controle com o foco do teclado neste quadro (é o que o Confirmar aperta).
pub fn mark_focus(r: Rect) {
    with(CUR.with(|c| c.get()), |c| c.focus = Some(r));
}

pub fn focus(ch: usize) -> Option<Rect> {
    with(ch, |c| c.focus)
}

/// Ponteiro apertou o alvo `key`.
pub fn press(ch: usize, key: u64) {
    let now = Instant::now();
    with(ch, |c| {
        c.press = Some(Press { key, spring: Spring::tactile(1.0).with_rest(0.0005, 0.005), up: false, since: now, last: now })
    });
}

/// Ponteiro soltou (ou virou arrasto).
pub fn release(ch: usize) {
    with(ch, |c| {
        if let Some(p) = &mut c.press {
            p.up = true;
        }
    });
}

/// Aperta e solta sozinho (Enter / A do controle).
pub fn tap(ch: usize, key: u64) {
    press(ch, key);
    release(ch);
}

pub fn pressed_key(ch: usize) -> Option<u64> {
    with(ch, |c| c.press.as_ref().map(|p| p.key))
}

/// Anda a pressão do canal: (escala, véu, ainda animando). `None` = nada apertado.
pub fn press_step(ch: usize) -> Option<(f32, f32, bool)> {
    with(ch, |c| {
        let p = c.press.as_mut()?;
        let now = Instant::now();
        let dt = now.duration_since(p.last).as_secs_f32().min(1.0 / 30.0);
        p.last = now;
        let held = now.duration_since(p.since).as_secs_f32() < PRESS_MIN;
        p.spring.set_target(if !p.up || held { PRESS_SCALE } else { 1.0 });
        let moving = p.spring.step(dt) || (p.up && held);
        let scale = p.spring.value;
        if p.up && !moving {
            c.press = None;
            return Some((1.0, 0.0, true));
        }
        let amt = ((1.0 - scale) / (1.0 - PRESS_SCALE)).clamp(0.0, 1.0);
        Some((scale, PRESS_VEIL * amt, moving))
    })
}

/// O alvo sumiu da tela (o clique trocou de tela).
pub fn drop_press(ch: usize) {
    with(ch, |c| c.press = None);
}
