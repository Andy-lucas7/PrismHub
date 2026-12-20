//! Perfil de quadros (só com `PRISM_PROF=1`): a cada segundo imprime quadros, intervalo
//! médio/máximo entre quadros, e o tempo de CPU de montar o quadro e de enviar à GPU.
use std::cell::RefCell;
use std::time::Instant;

struct P {
    on: bool,
    t0: Instant,
    last: Option<Instant>,
    start: Instant,
    built: Instant,
    frames: u32,
    gap_sum: f32,
    gap_max: f32,
    build_sum: f32,
    build_max: f32,
    gpu_sum: f32,
    gpu_max: f32,
    slow: u32,
}

thread_local! {
    static P: RefCell<P> = RefCell::new(P {
        on: std::env::var_os("PRISM_PROF").is_some(),
        t0: Instant::now(), last: None, start: Instant::now(), built: Instant::now(),
        frames: 0, gap_sum: 0.0, gap_max: 0.0, build_sum: 0.0, build_max: 0.0, gpu_sum: 0.0, gpu_max: 0.0, slow: 0,
    });
}

pub fn frame_start(now: Instant) {
    P.with(|p| {
        let mut p = p.borrow_mut();
        if !p.on {
            return;
        }
        if let Some(l) = p.last {
            let g = now.duration_since(l).as_secs_f32() * 1000.0;
            // Pausas longas (nada animando) não contam como quadro lento.
            if g < 250.0 {
                p.gap_sum += g;
                p.gap_max = p.gap_max.max(g);
                if g > 25.0 {
                    p.slow += 1;
                }
            }
        }
        p.last = Some(now);
        p.start = now;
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
        p.frames += 1;
        p.build_sum += b;
        p.build_max = p.build_max.max(b);
        p.gpu_sum += g;
        p.gpu_max = p.gpu_max.max(g);
        if now.duration_since(p.t0).as_secs_f32() >= 1.0 {
            let n = p.frames.max(1) as f32;
            eprintln!(
                "[prof] {} quadros/s | intervalo médio {:.1} ms máx {:.1} ms (>25ms: {}) | montar {:.1}/{:.1} ms | gpu+present {:.1}/{:.1} ms",
                p.frames, p.gap_sum / n, p.gap_max, p.slow, p.build_sum / n, p.build_max, p.gpu_sum / n, p.gpu_max
            );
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
