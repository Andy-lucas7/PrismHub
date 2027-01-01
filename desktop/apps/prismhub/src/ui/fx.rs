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
    texts: HashMap<u64, Line>,
    /// Último texto de cada lugar que pode esvaziar (`linger`), e o quadro em que foi pedido.
    kept: HashMap<u64, (String, u64)>,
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
        c.texts.retain(|_, v| v.seen >= prev);
        c.kept.retain(|_, v| v.1 >= prev);
        c.focus = None;
        c.busy = false;
    });
}

/// Página nova: as chaves e seleções dela nascem no lugar, sem animar da página anterior.
pub fn reset() {
    with(CUR.with(|c| c.get()), |c| {
        c.values.clear();
        c.texts.clear();
        c.kept.clear();
    });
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

/// Texto que pode sumir: chame em todo quadro, com `None` quando não há o que dizer. Devolve o que
/// desenhar e a opacidade; ao sumir, o último texto ainda sai em fade.
pub fn linger(id: impl Hash, text: Option<&str>) -> Option<(String, f32)> {
    let k = key(("linger", key(id)));
    let a = anim(k, if text.is_some() && !still() { 1.0 } else { 0.0 });
    with(CUR.with(|c| c.get()), |c| {
        let frame = c.frame;
        if let Some(t) = text {
            c.kept.insert(k, (t.to_string(), frame));
            return Some((t.to_string(), if still() { 1.0 } else { a }));
        }
        if a <= 0.004 {
            c.kept.remove(&k);
        }
        c.kept.get_mut(&k).map(|v| {
            v.1 = frame;
            (v.0.clone(), a)
        })
    })
}

/// A cor com a opacidade multiplicada.
pub fn fade(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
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

/// O texto que um lugar da tela mostrou no último quadro.
struct Line {
    cur: String,
    old: Option<String>,
    /// Começo da troca (ou da entrada) em curso.
    t0: Option<Instant>,
    changed: Option<Instant>,
    seen: u64,
}

/// Como desenhar um texto neste quadro: o anterior que ainda sai (com a opacidade) e a opacidade
/// do atual.
pub struct Morph {
    pub old: Option<(String, f32)>,
    pub a: f32,
}

/// Digitar e apagar não anima, nem contadores que correm (CPU, porcentagem arrastada).
fn instant(old: &str, new: &str, since: Option<f32>) -> bool {
    let typing = old.starts_with(new.trim_end_matches('…')) || new.starts_with(old.trim_end_matches('…'));
    let words = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    typing || since.is_some_and(|t| t < 0.25 || (t < 2.0 && words(old) == words(new)))
}

/// Troca animada de qualquer texto (o mesmo tempo da `Swap`): `key` é o lugar dele na tela. Com
/// `appear`, um lugar que não existia no quadro anterior entra em fade; só para chaves que não
/// mudam quando o texto se move.
pub fn morph(key: u64, text: &str, appear: bool) -> Morph {
    let still = still();
    with(CUR.with(|c| c.get()), |c| {
        let (now, frame) = (Instant::now(), c.frame);
        let mut key = key;
        // Dois textos diferentes no mesmo lugar e no mesmo quadro: cada um tem o seu.
        while c.texts.get(&key).is_some_and(|l| l.seen == frame && l.cur != text) {
            key = key.wrapping_mul(0x100_0000_01b3).wrapping_add(1);
        }
        let l = c.texts.entry(key).or_insert_with(|| Line { cur: text.to_string(), old: None, t0: (appear && !still).then_some(now), changed: None, seen: frame });
        if l.cur != text {
            let quiet = still || instant(&l.cur, text, l.changed.map(|t| now.duration_since(t).as_secs_f32()));
            let old = std::mem::replace(&mut l.cur, text.to_string());
            if !quiet {
                l.old = Some(old);
                l.t0 = Some(now);
            } else {
                l.old = None;
            }
            l.changed = Some(now);
        }
        l.seen = frame;
        let Some(spent) = l.t0.map(|t| now.duration_since(t).as_secs_f32()) else { return Morph { old: None, a: 1.0 } };
        let ease = |secs: f32| Ease::Emphasized.curve().ease((spent / secs).min(1.0));
        let out = Morph { old: l.old.as_ref().filter(|_| spent < Swap::OUT).map(|o| (o.clone(), 1.0 - ease(Swap::OUT))), a: ease(Swap::IN) };
        if spent >= Swap::IN {
            l.t0 = None;
            l.old = None;
        } else {
            c.busy = true;
        }
        out
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_que_muda_troca_em_fade_e_digitar_nao() {
        frame(0);
        assert!(morph(1, "Ligado", false).old.is_none());
        frame(0);
        let m = morph(1, "Desligado", false);
        assert_eq!(m.old.map(|o| o.0).as_deref(), Some("Ligado"));
        assert!(m.a < 1.0);
        frame(0);
        morph(2, "zel", false);
        frame(0);
        let m = morph(2, "zeld", false);
        assert!(m.old.is_none() && m.a == 1.0);
        // Contador: a primeira mudança anima, as seguidas não.
        frame(0);
        morph(3, "CPU 10%", false);
        frame(0);
        morph(3, "CPU 11%", false);
        std::thread::sleep(Duration::from_millis(300));
        frame(0);
        assert!(morph(3, "CPU 12%", false).old.is_none());
    }

    #[test]
    fn texto_que_some_sai_em_fade() {
        frame(0);
        assert_eq!(linger("v", Some("Nada aqui")).map(|t| t.1), Some(1.0));
        frame(0);
        let (t, a) = linger("v", None).expect("ainda à vista");
        assert!(t == "Nada aqui" && a > 0.0);
        std::thread::sleep(Duration::from_millis(250));
        frame(0);
        assert!(linger("v", None).is_none());
        frame(0);
        assert!(linger("w", None).is_none(), "o que nunca apareceu não pisca");
    }

    #[test]
    fn dois_textos_no_mesmo_lugar_nao_brigam() {
        for _ in 0..2 {
            frame(0);
            assert!(morph(7, "a", false).old.is_none());
            assert!(morph(7, "b", false).old.is_none());
        }
    }
}
