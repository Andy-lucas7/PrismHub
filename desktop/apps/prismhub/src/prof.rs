//! Perfil de quadros (só com `PRISM_PROF=1`): a cada segundo imprime quadros, intervalo
//! médio/máximo entre quadros, e o tempo de CPU de montar o quadro e de enviar à GPU.
use std::cell::RefCell;
use std::time::Instant;

/// Escreve fora da thread da janela: direto daqui, cada linha segurava o quadro por alguns ms, e o
/// próprio registro aparecia como engasgo.
fn write_line(line: String) {
    static OUT: std::sync::OnceLock<std::sync::mpsc::Sender<String>> = std::sync::OnceLock::new();
    let out = OUT.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || rx.into_iter().for_each(|l| eprintln!("{l}")));
        tx
    });
    let _ = out.send(line);
}

macro_rules! say {
    ($($t:tt)*) => { write_line(format!($($t)*)) };
}

struct P {
    on: bool,
    t0: Instant,
    last: Option<Instant>,
    start: Instant,
    built: Instant,
    marked: Instant,
    frames: u32,
    gap_sum: f32,
    gap_max: f32,
    build_sum: f32,
    build_max: f32,
    gpu_sum: f32,
    gpu_max: f32,
    slow: u32,
    /// Intervalos do segundo atual, para os percentis (a média esconde a irregularidade).
    gaps: Vec<f32>,
    /// Quadros que faltam registrar um a um depois de uma pausa.
    wake: u8,
    wake_gaps: String,
    /// Trechos demorados desde o quadro anterior (sai junto do engasgo).
    notes: String,
    /// `montar` e `gpu+present` do quadro anterior.
    last_cost: (f32, f32),
    /// Quem pediu quadro neste segundo, e quantas vezes.
    asked: Vec<(&'static str, u32)>,
}

thread_local! {
    static P: RefCell<P> = RefCell::new(P {
        on: std::env::var_os("PRISM_PROF").is_some(),
        t0: Instant::now(), last: None, start: Instant::now(), built: Instant::now(), marked: Instant::now(),
        frames: 0, gap_sum: 0.0, gap_max: 0.0, build_sum: 0.0, build_max: 0.0, gpu_sum: 0.0, gpu_max: 0.0, slow: 0, gaps: Vec::new(), wake: 0, wake_gaps: String::new(), notes: String::new(), last_cost: (0.0, 0.0), asked: Vec::new(),
    });
}

/// `rested`: o quadro anterior não pediu outro, então o intervalo até este é descanso, não atraso.
pub fn frame_start(now: Instant, rested: bool) {
    P.with(|p| {
        let mut p = p.borrow_mut();
        if !p.on {
            return;
        }
        if let Some(l) = p.last {
            let g = now.duration_since(l).as_secs_f32() * 1000.0;
            if !rested {
                p.gap_sum += g;
                p.gaps.push(g);
                p.gap_max = p.gap_max.max(g);
                if g > 25.0 {
                    p.slow += 1;
                }
                // Passou de um quadro da tela mais rápida que se usa (120 Hz), com a folga do relógio.
                if g > 8.5 {
                    say!("[prof] engasgo {g:.1} ms: montar {:.1}; gpu+present {:.1};{}", p.last_cost.0, p.last_cost.1, p.notes);
                }
                if p.wake > 0 {
                    p.wake -= 1;
                    let _ = std::fmt::Write::write_fmt(&mut p.wake_gaps, format_args!(" {g:.1}"));
                    if p.wake == 0 {
                        say!("[prof] retomada, intervalos em ms:{}", p.wake_gaps);
                    }
                }
            } else {
                p.wake = 10;
                p.wake_gaps.clear();
            }
        }
        p.notes.clear();
        p.last = Some(now);
        p.start = now;
    });
}

/// Mede um trecho da thread da janela; só o que passa de 1 ms é guardado.
pub fn span<R>(what: impl std::fmt::Display, f: impl FnOnce() -> R) -> R {
    if !P.with(|p| p.borrow().on) {
        return f();
    }
    let t = Instant::now();
    let r = f();
    note(what, t.elapsed().as_secs_f32() * 1000.0);
    r
}

fn note(what: impl std::fmt::Display, ms: f32) {
    if ms > 1.0 {
        P.with(|p| {
            let _ = std::fmt::Write::write_fmt(&mut p.borrow_mut().notes, format_args!(" {what} {ms:.1};"));
        });
    }
}

/// Diagnóstico: um instante nomeado no registro (só com `PRISM_PROF`).
pub fn event(what: &str) {
    P.with(|p| {
        let p = p.borrow();
        if p.on {
            say!("[prof] {what} em {:.3} s", p.t0.elapsed().as_secs_f32());
        }
    });
}

/// A thread que desenha.
static WINDOW: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

/// Junta às notas as partes que a Nivra mede.
pub fn listen() {
    if P.with(|p| p.borrow().on) {
        WINDOW.get_or_init(|| std::thread::current().id());
        nivra::trace::listen(|what, ms| {
            if WINDOW.get() == Some(&std::thread::current().id()) {
                note(what, ms);
            } else if ms > 1.0 {
                // Sai na ordem dos engasgos: mostra se um trecho de outra thread caiu em cima do quadro.
                say!("[prof] em outra thread: {what} {ms:.1} ms");
            }
        });
    }
}

/// Repassa `on` e conta quem pediu o quadro: com a tela parada, a lista diz o que a mantém desenhando.
pub fn why(who: &'static str, on: bool) -> bool {
    if on {
        P.with(|p| {
            let mut p = p.borrow_mut();
            if !p.on {
                return;
            }
            match p.asked.iter_mut().find(|a| a.0 == who) {
                Some(a) => a.1 += 1,
                None => p.asked.push((who, 1)),
            }
        });
    }
    on
}

fn print_asked(p: &mut P) {
    let mut asked = std::mem::take(&mut p.asked);
    asked.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
    let list: Vec<String> = asked.iter().map(|(who, n)| format!("{who} {n}")).collect();
    say!("[prof] quem pediu quadro: {}", list.join(", "));
}

/// Fecha o trecho do quadro que veio desde a marca anterior e o anota se passou de 1 ms.
pub fn mark(what: &str) {
    P.with(|p| {
        let mut p = p.borrow_mut();
        if !p.on {
            return;
        }
        let now = Instant::now();
        let ms = now.duration_since(p.marked).as_secs_f32() * 1000.0;
        p.marked = now;
        if ms > 1.0 && !what.is_empty() {
            let _ = std::fmt::Write::write_fmt(&mut p.notes, format_args!(" {what} {ms:.1};"));
        }
    });
}

pub fn mark_built() {
    P.with(|p| {
        let mut p = p.borrow_mut();
        if p.on {
            p.built = Instant::now();
        }
    });
}

pub fn frame_end() {
    P.with(|p| {
        let mut p = p.borrow_mut();
        if !p.on {
            return;
        }
        let now = Instant::now();
        let b = p.built.duration_since(p.start).as_secs_f32() * 1000.0;
        let g = now.duration_since(p.built).as_secs_f32() * 1000.0;
        p.last_cost = (b, g);
        p.frames += 1;
        p.build_sum += b;
        p.build_max = p.build_max.max(b);
        p.gpu_sum += g;
        p.gpu_max = p.gpu_max.max(g);
        if now.duration_since(p.t0).as_secs_f32() >= 1.0 {
            let n = p.frames.max(1) as f32;
            p.gaps.sort_unstable_by(f32::total_cmp);
            let at = |q: f32| p.gaps.get(((p.gaps.len().saturating_sub(1)) as f32 * q) as usize).copied().unwrap_or(0.0);
            say!("[prof] ritmo: p5 {:.1} | p50 {:.1} | p95 {:.1} | p99 {:.1} ms", at(0.05), at(0.5), at(0.95), at(0.99));
            p.gaps.clear();
            say!(
                "[prof] {} quadros/s | intervalo médio {:.1} ms máx {:.1} ms (>25ms: {}) | montar {:.1}/{:.1} ms | gpu+present {:.1}/{:.1} ms",
                p.frames, p.gap_sum / n, p.gap_max, p.slow, p.build_sum / n, p.build_max, p.gpu_sum / n, p.gpu_max
            );
            print_asked(&mut p);
            p.t0 = now;
            p.frames = 0;
            p.gap_sum = 0.0;
            p.gap_max = 0.0;
            p.build_sum = 0.0;
            p.build_max = 0.0;
            p.gpu_sum = 0.0;
            p.gpu_max = 0.0;
            p.slow = 0;
        }
    });
}

/// Quadro novo do fundo ao vivo (`upload` = tempo de mandar as texturas).
pub fn live_frame(upload: std::time::Duration) {
    thread_local!(static N: RefCell<(u32, f32, Option<Instant>)> = const { RefCell::new((0, 0.0, None)) });
    if !P.with(|p| p.borrow().on) {
        return;
    }
    N.with(|n| {
        let mut n = n.borrow_mut();
        let t0 = *n.2.get_or_insert_with(Instant::now);
        n.0 += 1;
        n.1 += upload.as_secs_f32() * 1000.0;
        if t0.elapsed().as_secs_f32() >= 1.0 {
            say!("[prof] fundo ao vivo {} quadros/s | envio {:.2} ms", n.0, n.1 / n.0 as f32);
            *n = (0, 0.0, None);
        }
    });
}

thread_local!(static OV_START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) });

/// A tela liberou o quadro da sobreposição: é daqui que se conta o intervalo, como na janela principal.
pub fn overlay_start() {
    OV_START.set(Some(Instant::now()));
    mark("");
}

/// Quadro da janela da sobreposição ou do teclado (`cpu` = montar e apresentar, com a espera
/// pela tela; `again` = este pediu outro).
pub fn overlay_frame(cpu: std::time::Duration, again: bool) {
    thread_local!(static ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let asked = ASKED.replace(again);
    thread_local!(static BEFORE: RefCell<String> = const { RefCell::new(String::new()) });
    thread_local!(static N: RefCell<(u32, f32, f32, f32, Option<Instant>, Option<Instant>)> = const { RefCell::new((0, 0.0, 0.0, 0.0, None, None)) });
    if !P.with(|p| p.borrow().on) {
        return;
    }
    N.with(|n| {
        let mut n = n.borrow_mut();
        let now = OV_START.take().unwrap_or_else(Instant::now);
        let t0 = *n.4.get_or_insert(now);
        if let Some(gap) = n.5.map(|l| now.duration_since(l).as_secs_f32() * 1000.0).filter(|g| *g < 250.0) {
            n.3 = n.3.max(gap);
            if gap > 8.5 && asked {
                BEFORE.with(|b| say!("[prof] engasgo na sobreposição {gap:.1} ms:{}", b.borrow()));
            }
        }
        n.5 = Some(now);
        // O intervalo até o próximo quadro é o custo deste.
        BEFORE.set(P.with(|p| std::mem::take(&mut p.borrow_mut().notes)));
        let ms = cpu.as_secs_f32() * 1000.0;
        n.0 += 1;
        n.1 += ms;
        n.2 = n.2.max(ms);
        if now.duration_since(t0).as_secs_f32() >= 0.25 {
            let secs = now.duration_since(t0).as_secs_f32();
            say!("[prof] sobreposição {:.0} quadros/s | quadro {:.1}/{:.1} ms | maior intervalo {:.1} ms", n.0 as f32 / secs, n.1 / n.0 as f32, n.2, n.3);
            *n = (0, 0.0, 0.0, 0.0, None, n.5);
            P.with(|p| print_asked(&mut p.borrow_mut()));
        }
    });
}
