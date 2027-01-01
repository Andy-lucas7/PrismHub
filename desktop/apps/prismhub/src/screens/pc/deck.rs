//! Apps abertos em cartas: um baralho em profundidade. A carta da frente é o app escolhido; passar,
//! arrastar ou lançar manda ela para o fundo. A lista, o foco e o fechar são os da aba Apps da
//! sobreposição (`overlay::tasks`). Nada troca sozinho.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use nivra::compositor::TextureId;
use nivra::geom::cover_uv;
use nivra::Font;
use prism_ui::motion::Spring;
use prism_ui::tokens::SpringSpec;

use super::pen::{grow, stagger, white, At, Pen, HEAD, R};
use super::Cell;
use crate::overlay::sys::Frame;
use crate::overlay::tasks::{self, Shot, Task};
use crate::ui::fx;

/// Tamanho da carta da frente (tela de 1920×1080).
const CARD: [f32; 2] = [800.0, 500.0];
/// Passo entre as cartas empilhadas, e o quanto cada uma recua.
const STEP: [f32; 2] = [96.0, 70.0];
const DEPTH: f32 = 90.0;
const PERSPECTIVE: f32 = 900.0;
const SKEW: f32 = 0.07;
const DOWN: [f32; 2] = [0.0, 1.0];
/// Cartas à vista; as outras esperam escondidas no fundo.
const VISIBLE: f32 = 5.0;
/// Miniatura pedida: a carta da frente numa tela 1440p.
const SHOT: (u32, u32) = (1064, 640);
/// Intervalo entre duas passadas quando se pula várias cartas.
const GAP: Duration = Duration::from_millis(90);
/// De quanto em quanto a lista é relida (mais rápido enquanto algo fecha).
const REFRESH: Duration = Duration::from_millis(1000);
const REFRESH_CLOSING: Duration = Duration::from_millis(200);
/// Arrasto que já manda a carta para o fundo: distância, ou velocidade do lançamento.
const THROW_AT: f32 = CARD[1] * 0.3;
const FLING: f32 = 700.0;

/// Quanto a carta precisa andar em `d` para sair de cima da pilha.
fn clearance(d: [f32; 2]) -> f32 {
    d[0].abs() * CARD[0] + d[1].abs() * CARD[1] + 12.0
}

fn spring(stiffness: f32, damping: f32, v: f32) -> Spring {
    Spring::new(SpringSpec { stiffness, damping, mass: 1.0 }, v)
}

/// Assentar com um pouco de sobra.
fn rest_spring(v: f32) -> Spring {
    spring(114.0, 16.0, v)
}

/// Sair e entrar: sem sobra.
fn fly_spring(v: f32) -> Spring {
    spring(143.0, 24.0, v)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Rest,
    /// Saindo da frente na direção dada, por cima das outras.
    Exit([f32; 2]),
    /// Descendo por baixo das outras para voltar à frente.
    Enter,
    Drag,
}

struct Card {
    task: Task,
    icon: Option<std::path::PathBuf>,
    thumb: Option<(TextureId, u32, u32)>,
    phase: Phase,
    /// Posição no baralho (0 = frente), e o deslocamento e o giro por cima dela.
    at: Spring,
    off: [Spring; 2],
    rot: Spring,
    /// Só começa a andar depois disto (a fila sai uma atrás da outra).
    hold: Instant,
}

impl Card {
    fn new(task: Task, at: f32, hold: Instant) -> Self {
        let z = || rest_spring(0.0).with_rest(0.3, 2.0);
        Self { task, icon: None, thumb: None, phase: Phase::Rest, at: rest_spring(at).with_rest(0.002, 0.01), off: [z(), z()], rot: rest_spring(0.0).with_rest(0.0005, 0.005), hold }
    }
}

struct Drag {
    hwnd: isize,
    start: [f32; 2],
    active: bool,
    samples: VecDeque<([f32; 2], Instant)>,
}

/// A próxima carta vem para a frente; devolve a que foi para o fundo.
fn forward<T: Copy>(order: &mut [T]) -> Option<T> {
    let first = *order.first().filter(|_| order.len() > 1)?;
    order.rotate_left(1);
    Some(first)
}

/// A carta do fundo volta para a frente; devolve qual.
fn backward<T: Copy>(order: &mut [T]) -> Option<T> {
    let last = *order.last().filter(|_| order.len() > 1)?;
    order.rotate_right(1);
    Some(last)
}

/// Quem continua fica na mesma ordem; quem é novo entra no fim.
fn merge(order: &mut Vec<isize>, now: &[isize]) {
    order.retain(|h| now.contains(h));
    for h in now {
        if !order.contains(h) {
            order.push(*h);
        }
    }
}

#[derive(Default)]
struct Feed {
    ask: Option<mpsc::Sender<()>>,
    got: Option<mpsc::Receiver<Vec<Task>>>,
    waiting: bool,
    at: Option<Instant>,
}

impl Feed {
    /// Uma thread só, viva enquanto o baralho está aberto: listar lê o disco (nome de cada exe).
    fn start() -> Self {
        let (ask, asked) = mpsc::channel::<()>();
        let (tx, got) = mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-cartas".into()).spawn(move || {
            while asked.recv().is_ok() {
                if tx.send(tasks::list()).is_err() {
                    break;
                }
            }
        });
        Self { ask: Some(ask), got: Some(got), waiting: false, at: None }
    }
}

#[derive(Default)]
pub struct Deck {
    cards: HashMap<isize, Card>,
    /// Da frente para o fundo.
    order: Vec<isize>,
    /// Fechadas: sobem e somem.
    gone: Vec<(Card, Spring)>,
    /// A última que saiu da frente passa por cima das anteriores.
    flying: Vec<isize>,
    queue: u32,
    queued_at: Option<Instant>,
    drag: Option<Drag>,
    feed: Feed,
    shots: Option<mpsc::Receiver<Shot>>,
    new_thumbs: VecDeque<(isize, Frame)>,
    dead: Vec<TextureId>,
    closing: Vec<(isize, mpsc::Receiver<Result<(), String>>)>,
    errors: Vec<String>,
    /// Abertura das cartas com o ponteiro em cima, e o leve deslocamento que o segue.
    spread: Option<Spring>,
    lean: Option<[Spring; 2]>,
    over: bool,
    pointer: [f32; 2],
    listed: bool,
    /// Quantas cartas há atrás da primeira (até 4): o baralho inteiro fica no meio da tela.
    behind: Option<Spring>,
}

impl Deck {
    pub fn open(&mut self) {
        self.close();
        self.feed = Feed::start();
        self.spread = Some(rest_spring(0.0));
        self.lean = Some([rest_spring(0.0), rest_spring(0.0)].map(|s| s.with_rest(0.1, 1.0)));
        self.behind = Some(rest_spring(0.0).with_rest(0.002, 0.01));
        self.ask();
    }

    /// Onde fica o meio da carta da frente: com poucas, o baralho não pende para um lado.
    fn home(&self) -> [f32; 2] {
        let b = self.behind.map_or(0.0, |s| s.value);
        [960.0 - b * 30.0, 556.0 + b * 12.0]
    }

    /// Solta tudo: fora da tela nada é listado nem fica na GPU.
    pub fn close(&mut self) {
        let thumbs = self.cards.drain().map(|c| c.1).chain(self.gone.drain(..).map(|g| g.0)).filter_map(|c| c.thumb.map(|t| t.0));
        self.dead.extend(thumbs);
        self.order.clear();
        self.flying.clear();
        self.new_thumbs.clear();
        self.closing.clear();
        self.feed = Feed::default();
        self.shots = None;
        self.drag = None;
        self.queue = 0;
        self.over = false;
        self.listed = false;
    }

    pub fn front(&self) -> Option<isize> {
        self.order.first().copied()
    }

    fn ask(&mut self) {
        if let Some(a) = &self.feed.ask {
            self.feed.waiting = a.send(()).is_ok();
            self.feed.at = Some(Instant::now());
        }
    }

    fn take_list(&mut self, list: Vec<Task>) {
        let now: Vec<isize> = list.iter().map(|t| t.hwnd).collect();
        let dead: Vec<isize> = self.cards.keys().copied().filter(|h| !now.contains(h)).collect();
        for h in dead {
            let Some(c) = self.cards.remove(&h) else { continue };
            let mut up = fly_spring(0.0).with_rest(0.01, 0.05);
            up.set_target(1.0);
            self.gone.push((c, up));
        }
        let first = !self.listed;
        self.listed = true;
        merge(&mut self.order, &now);
        let mut fresh = Vec::new();
        for t in list {
            if let Some(c) = self.cards.get_mut(&t.hwnd) {
                c.task = t;
                continue;
            }
            let pos = self.order.iter().position(|h| *h == t.hwnd).unwrap_or(0);
            // Na abertura todas saem de trás da primeira, em leque.
            let (from, wait) = if first { (0.0, Duration::from_millis(70 * pos.min(6) as u64)) } else { (pos as f32, Duration::ZERO) };
            fresh.push(t.clone());
            self.cards.insert(t.hwnd, Card::new(t, from, Instant::now() + wait));
        }
        if !fresh.is_empty() {
            // Uma leitura por vez: a que ainda corre é refeita com o que falta.
            let missing: Vec<Task> = self.order.iter().filter_map(|h| self.cards.get(h)).filter(|c| c.thumb.is_none()).map(|c| c.task.clone()).collect();
            self.shots = Some(tasks::shots_sized(&missing, SHOT));
        }
    }

    /// Respostas das threads e molas. `true` = redesenhar.
    pub fn step(&mut self, dt: f32, front: bool) -> bool {
        if self.feed.ask.is_none() {
            return false;
        }
        let mut moving = false;
        if let Some(list) = self.feed.got.as_ref().and_then(|g| g.try_recv().ok()) {
            self.feed.waiting = false;
            self.take_list(list);
            moving = true;
        }
        while let Some(rx) = &self.shots {
            match rx.try_recv() {
                Ok(shot) => {
                    if let Some(c) = self.cards.get_mut(&shot.hwnd) {
                        c.icon = shot.icon;
                        self.new_thumbs.extend(shot.thumb.map(|f| (shot.hwnd, f)));
                    }
                    moving = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => self.shots = None,
            }
        }
        let errors = &mut self.errors;
        self.closing.retain(|c| match c.1.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Ok(Err(e)) => {
                errors.push(e);
                false
            }
            _ => false,
        });
        if front && !self.feed.waiting {
            let wait = if self.closing.is_empty() { REFRESH } else { REFRESH_CLOSING };
            let due = self.feed.at.map_or_else(Instant::now, |t| t + wait);
            if Instant::now() >= due {
                self.ask();
            } else {
                fx::frame_at(due);
            }
        }
        // Há resposta a caminho: meia taxa de quadros basta para buscá-la.
        if self.feed.waiting || self.shots.is_some() || !self.new_thumbs.is_empty() {
            fx::slow_frame();
        }
        if self.queue > 0 {
            if self.queued_at.is_none_or(|t| t.elapsed() >= GAP) {
                self.queue -= 1;
                self.queued_at = Some(Instant::now());
                self.throw(DOWN);
            }
            moving = true;
        }
        moving | self.animate(dt)
    }

    fn animate(&mut self, dt: f32) -> bool {
        let still = fx::still();
        let now = Instant::now();
        let go = |s: &mut Spring| {
            if still {
                s.snap(s.target);
                return false;
            }
            s.step(dt)
        };
        let mut moving = false;
        if let Some(s) = &mut self.behind {
            s.set_target(self.order.len().saturating_sub(1).min(4) as f32);
            moving |= go(s);
        }
        if let Some(s) = &mut self.spread {
            s.set_target(if self.over && !still { 0.12 } else { 0.0 });
            moving |= go(s);
        }
        if let Some(l) = &mut self.lean {
            for (i, (s, half)) in l.iter_mut().zip([960.0, 540.0]).enumerate() {
                let to = if self.over && !still { ((self.pointer[i] - half) / half).clamp(-1.0, 1.0) * 18.0 } else { 0.0 };
                s.set_target(to);
                moving |= go(s);
            }
        }
        for (pos, h) in self.order.iter().enumerate() {
            let Some(c) = self.cards.get_mut(h) else { continue };
            if c.phase == Phase::Drag {
                continue;
            }
            let (at, off) = match c.phase {
                Phase::Exit(d) => (0.0, [d[0] * clearance(d) * 1.3, d[1] * clearance(d) * 1.3]),
                Phase::Enter => (0.0, [0.0, clearance(DOWN) * 1.3]),
                _ => (pos as f32, [0.0, 0.0]),
            };
            if now >= c.hold {
                c.at.set_target(at);
            } else {
                moving = true;
            }
            for (s, t) in c.off.iter_mut().zip(off) {
                s.set_target(t);
                moving |= go(s);
            }
            c.rot.set_target(0.0);
            moving |= go(&mut c.at) | go(&mut c.rot);
            // Longe o bastante da frente: troca de lado sem atravessar ninguém.
            let away = match c.phase {
                Phase::Exit(d) => c.off[0].value * d[0] + c.off[1].value * d[1] >= clearance(d),
                Phase::Enter => c.off[1].value >= clearance(DOWN),
                _ => false,
            };
            if away || (still && c.phase != Phase::Rest) {
                c.phase = Phase::Rest;
                for s in &mut c.off {
                    s.spec = rest_spring(0.0).spec;
                }
                self.flying.retain(|f| f != h);
                moving = true;
            }
        }
        self.gone.retain_mut(|(c, up)| {
            let on = go(up);
            if !on {
                self.dead.extend(c.thumb.take().map(|t| t.0));
            }
            moving |= on;
            on
        });
        moving
    }

    fn throw(&mut self, dir: [f32; 2]) {
        let Some(h) = forward(&mut self.order) else { return };
        self.retarget_after(h);
        if let Some(c) = self.cards.get_mut(&h) {
            c.phase = Phase::Exit(dir);
            for s in &mut c.off {
                s.spec = fly_spring(0.0).spec;
            }
            c.hold = Instant::now();
            self.flying.retain(|f| *f != h);
            self.flying.push(h);
        }
    }

    /// As outras andam uma atrás da outra.
    fn retarget_after(&mut self, moved: isize) {
        let now = Instant::now();
        for (pos, h) in self.order.iter().enumerate() {
            if let Some(c) = self.cards.get_mut(h).filter(|_| *h != moved) {
                c.hold = now + Duration::from_millis(40 * pos.min(6) as u64);
            }
        }
    }

    pub fn next(&mut self) {
        self.queue = 0;
        self.throw(DOWN);
    }

    pub fn prev(&mut self) {
        self.queue = 0;
        let Some(h) = backward(&mut self.order) else { return };
        self.retarget_after(h);
        if let Some(c) = self.cards.get_mut(&h) {
            c.phase = Phase::Enter;
            for s in &mut c.off {
                s.spec = fly_spring(0.0).spec;
            }
            c.hold = Instant::now();
            self.flying.retain(|f| *f != h);
        }
    }

    /// Traz a carta `h` para a frente, passando as que estão antes dela.
    pub fn bring(&mut self, h: isize) {
        self.queue = self.order.iter().position(|o| *o == h).unwrap_or(0) as u32;
        self.queued_at = None;
    }

    pub fn close_app(&mut self, h: isize) {
        let Some(c) = self.cards.get(&h) else { return };
        if !self.closing.iter().any(|c| c.0 == h) {
            self.closing.push((h, tasks::close(&c.task)));
        }
    }

    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    /// Uma miniatura por quadro: subir várias de uma vez atrasaria o quadro.
    pub fn take_thumb(&mut self) -> Option<(isize, Frame)> {
        self.new_thumbs.pop_front()
    }

    pub fn put_thumb(&mut self, h: isize, id: TextureId, w: u32, hh: u32) {
        match self.cards.get_mut(&h) {
            Some(c) => self.dead.extend(c.thumb.replace((id, w, hh)).map(|t| t.0)),
            None => self.dead.push(id),
        }
    }

    pub fn take_dead(&mut self) -> Vec<TextureId> {
        std::mem::take(&mut self.dead)
    }

    // ───────────────────────── Ponteiro (em unidades da tela de 1920×1080) ─────────────────────────

    pub fn press(&mut self, at: [f32; 2], on: Option<isize>) {
        let front = self.front().filter(|f| on == Some(*f));
        let rest = front.and_then(|h| self.cards.get(&h)).is_some_and(|c| c.phase == Phase::Rest);
        self.drag = front.filter(|_| rest).map(|hwnd| Drag { hwnd, start: at, active: false, samples: VecDeque::new() });
    }

    pub fn hover(&mut self, at: [f32; 2], over_card: bool) {
        self.pointer = at;
        self.over = over_card || self.drag.is_some();
        let Some(d) = &mut self.drag else { return };
        let by = [at[0] - d.start[0], at[1] - d.start[1]];
        d.active |= by[0].hypot(by[1]) >= 8.0;
        if !d.active {
            return;
        }
        let now = Instant::now();
        d.samples.push_back((by, now));
        while d.samples.len() > 2 && d.samples.front().is_some_and(|s| now.duration_since(s.1) > Duration::from_millis(90)) {
            d.samples.pop_front();
        }
        if let Some(c) = self.cards.get_mut(&d.hwnd) {
            c.phase = Phase::Drag;
            for (s, v) in c.off.iter_mut().zip(by) {
                s.snap(v);
            }
            c.rot.snap((by[0] * 0.035).clamp(-9.0, 9.0).to_radians());
        }
    }

    /// `true` = era um arrasto (não conta como clique).
    pub fn release(&mut self) -> bool {
        let Some(d) = self.drag.take() else { return false };
        if !d.active {
            return false;
        }
        let (Some(first), Some(last)) = (d.samples.front(), d.samples.back()) else { return true };
        let span = last.1.duration_since(first.1).as_secs_f32().max(0.016);
        let v = [(last.0[0] - first.0[0]) / span, (last.0[1] - first.0[1]) / span];
        let off = last.0;
        let Some(c) = self.cards.get_mut(&d.hwnd) else { return true };
        c.phase = Phase::Rest;
        for (s, v) in c.off.iter_mut().zip(v) {
            s.velocity = v;
        }
        if self.order.len() > 1 && (off[0].hypot(off[1]) > THROW_AT || v[0].hypot(v[1]) > FLING) {
            let aim = [off[0] + v[0] * 0.12, off[1] + v[1] * 0.12];
            let len = aim[0].hypot(aim[1]).max(1.0);
            self.queue = 0;
            self.throw([aim[0] / len, aim[1] / len]);
        }
        true
    }

    pub fn cancel_drag(&mut self) {
        if let Some(c) = self.drag.take().and_then(|d| self.cards.get_mut(&d.hwnd)) {
            c.phase = Phase::Rest;
        }
    }

    // ───────────────────────── Desenho ─────────────────────────

    /// `v` é a entrada da folha (0 a 1); `lit` diz se o baralho tem o foco.
    pub fn draw(&self, c: &mut Pen, v: f32, live: bool) {
        let empty = self.cards.is_empty() && self.gone.is_empty();
        let none = if self.listed { "Nenhum outro app aberto" } else { "Lendo os apps abertos…" };
        if let Some((t, a)) = crate::ui::fx::linger("pc.deck.none", empty.then_some(none)) {
            c.text(&t, Font::new(HEAD, 34.0, 500), 960.0, 560.0, At::Mid, white(0.8 * v * a));
        }
        if empty {
            return;
        }
        let spread = 1.0 + self.spread.map_or(0.0, |s| s.value);
        let lean = self.lean.map_or([0.0; 2], |l| [l[0].value, l[1].value]);
        let home = self.home();
        // Do fundo para a frente: quem entra por baixo primeiro, quem sai por cima por último.
        let mut list: Vec<isize> = self.order.iter().rev().copied().collect();
        list.sort_by_key(|h| match self.cards.get(h).map(|c| c.phase) {
            Some(Phase::Enter) => 0,
            Some(Phase::Exit(_)) => 2 + self.flying.iter().position(|f| f == h).unwrap_or(0),
            Some(Phase::Drag) => usize::MAX,
            _ => 1,
        });
        for h in list {
            let Some(card) = self.cards.get(&h) else { continue };
            let p = card.at.value.max(0.0);
            let fade = (VISIBLE - p).clamp(0.0, 1.0);
            if fade <= 0.004 {
                continue;
            }
            let k = PERSPECTIVE / (PERSPECTIVE + p * DEPTH);
            let depth = k * (1.0 - 0.6 * (p / (VISIBLE - 1.0)).min(1.0)).max(0.0);
            let by = [
                p * STEP[0] * k * spread + card.off[0].value + lean[0] * (0.4 + depth),
                -p * STEP[1] * k * spread + card.off[1].value + lean[1] * (0.4 + depth),
            ];
            let e = stagger(v, p.round() as usize, 0.04);
            let centre = [home[0] + by[0], home[1] + by[1] + (1.0 - e) * 60.0];
            let front = self.front() == Some(h);
            let closing = self.closing.iter().any(|c| c.0 == h);
            let r = R::new(centre[0] - CARD[0] * 0.5, centre[1] - CARD[1] * 0.5, CARD[0], CARD[1]);
            c.skewed(centre, k, card.rot.value, SKEW, e * fade, |c| {
                if live {
                    c.hits.push((c.on_screen(r), Cell::Card(h)));
                }
                self.face(c, card, r, front, closing);
                // As de trás escurecem.
                let shade = 0.34 * (p / (VISIBLE - 1.0)).clamp(0.0, 1.0);
                c.rect(r, 30.0, [0.04, 0.035, 0.06, shade]);
                if front && live && !closing {
                    let x = close_button(r);
                    c.hits.push((c.on_screen(x), Cell::CardClose(h)));
                    let (s, k, [px, py]) = (c.on_screen(x), c.p.k, self.pointer);
                    let over = self.over && px >= s.x && px <= s.x + s.w && py >= s.y && py <= s.y + s.h;
                    crate::ui::tip::offer(("pc.card.x", h), over, [s.x * k, s.y * k, s.w * k, s.h * k], "Fechar app");
                }
            });
        }
        for (card, up) in &self.gone {
            let t = up.value.clamp(0.0, 1.0);
            let r = R::new(home[0] - CARD[0] * 0.5, home[1] - CARD[1] * 0.5, CARD[0], CARD[1]);
            c.skewed(home, 1.0 - 0.1 * t, 0.0, SKEW, (1.0 - t) * v, |c| {
                c.with(home, 1.0, 0.0, [0.0, -260.0 * t], 1.0, |c| self.face(c, card, r, false, false));
            });
        }
        if let Some(card) = self.front().and_then(|h| self.cards.get(&h)) {
            let title = c.fit(&card.task.title, Font::new(HEAD, 26.0, 500), 900.0);
            c.label(&title, Font::new(HEAD, 26.0, 500), home[0], 938.0, At::Mid, 0.9 * v);
        }
    }

    fn face(&self, c: &mut Pen, card: &Card, r: R, front: bool, closing: bool) {
        c.shadow(r, 30.0, 56.0, 26.0, 0.42);
        c.gradient(r, 30.0, [0.2, 0.2, 0.245, 1.0], [0.115, 0.115, 0.145, 1.0], [0.0, 1.0]);
        let head = r.y + 40.0;
        let icon = R::new(r.x + 22.0, head - 22.0, 44.0, 44.0);
        if !card.icon.as_ref().is_some_and(|i| c.cover(i, icon, 8.0, white(1.0))) {
            c.rect(icon, 22.0, white(0.1));
        }
        let name = c.fit(&card.task.name, Font::new(HEAD, 28.0, 600), r.w - 180.0);
        c.text(&name, Font::new(HEAD, 28.0, 600), r.x + 82.0, head, At::Left, white(1.0));
        let media = R::new(r.x + 10.0, r.y + 80.0, r.w - 20.0, r.h - 90.0);
        c.rect(media, 22.0, [0.06, 0.06, 0.08, 1.0]);
        match card.thumb {
            Some((id, w, h)) => {
                let (img, area) = (w as f32 / h.max(1) as f32, media.w / media.h);
                // Janela muito estreita ou muito larga aparece inteira; as outras preenchem a carta.
                if img < area * 0.7 || img > area * 1.4 {
                    let (tw, th) = if img < area { (media.h * img, media.h) } else { (media.w, media.w / img) };
                    c.texture(id, R::new(media.x + (media.w - tw) * 0.5, media.y + (media.h - th) * 0.5, tw, th), [0.0, 0.0, 1.0, 1.0], 8.0, white(1.0));
                } else {
                    c.texture(id, media, cover_uv((w as f32, h as f32), (media.w, media.h), (0.5, 0.0)), 22.0, white(1.0));
                }
            }
            // Minimizada ou sem imagem: o ícone grande.
            None => {
                let big = R::new(media.x + media.w * 0.5 - 70.0, media.y + media.h * 0.5 - 70.0, 140.0, 140.0);
                if !card.icon.as_ref().is_some_and(|i| c.cover(i, big, 20.0, white(1.0))) {
                    c.glyph('\u{E737}', 110.0, [big.x + 70.0, big.y + 70.0], white(0.5));
                }
            }
        }
        c.stroke(media, 22.0, 1.5, white(0.07));
        if closing {
            c.rect(media, 22.0, [0.0, 0.0, 0.0, 0.6]);
            c.text("Fechando…", Font::new(HEAD, 30.0, 600), media.x + media.w * 0.5, media.y + media.h * 0.5, At::Mid, white(1.0));
        } else if front {
            let x = close_button(r);
            c.rect(x, 26.0, white(0.12));
            c.glyph('\u{E8BB}', 20.0, [x.x + 26.0, x.y + 26.0], white(0.95));
        }
        c.stroke(r, 30.0, 1.5, white(0.14));
        if front {
            c.stroke(grow(r, 5.0), 35.0, 3.0, white(0.85));
        }
    }
}

fn close_button(r: R) -> R {
    R::new(r.x + r.w - 68.0, r.y + 14.0, 52.0, 52.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_turns_both_ways() {
        let mut o = vec![1, 2, 3];
        assert_eq!(forward(&mut o), Some(1));
        assert_eq!(o, [2, 3, 1]);
        assert_eq!(backward(&mut o), Some(1));
        assert_eq!(o, [1, 2, 3]);
        assert_eq!(forward(&mut [7]), None);
    }

    #[test]
    fn refresh_keeps_the_order_and_appends_new_windows() {
        let mut o = vec![3, 1, 2];
        merge(&mut o, &[4, 1, 3]);
        assert_eq!(o, [3, 1, 4]);
    }
}
