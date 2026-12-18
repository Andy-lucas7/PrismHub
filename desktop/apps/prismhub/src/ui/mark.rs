//! Vida do gato da marca no topo: depois de 20 s parado ele olha para o lado, para baixo e
//! pisca; também pisca quando o foco muda (seta, joystick ou o mouse saindo de um item),
//! com pelo menos 5 s entre piscadas.

use prism_cat::{Cat, CatMode, CatPose};
use std::sync::Mutex;
use std::time::Instant;

const IDLE_SECS: f32 = 20.0;
const BLINK_GAP: f32 = 5.0;
const BLINK_SECS: f32 = 0.2;

struct Anim {
    cat: Cat,
    last: Instant,
    idle: f32,
    since_blink: f32,
    blink: Option<f32>,
    seq: Option<f32>,
}

static M: Mutex<Option<Anim>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Anim) -> R) -> Option<R> {
    let mut g = M.lock().ok()?;
    let a = g.get_or_insert_with(|| Anim {
        cat: Cat::new(CatMode::Guide),
        last: Instant::now(),
        idle: 0.0,
        since_blink: BLINK_GAP,
        blink: None,
        seq: None,
    });
    Some(f(a))
}

fn advance(a: &mut Anim) {
    let now = Instant::now();
    let real = now.duration_since(a.last).as_secs_f32().min(10.0);
    a.last = now;
    a.cat.update(real.min(0.25));
    a.since_blink += real;
    if let Some(b) = a.blink.as_mut() {
        *b += real;
        if *b >= BLINK_SECS {
            a.blink = None;
        }
    }
    if let Some(t) = a.seq {
        let t = t + real;
        if t > 2.6 {
            a.cat.look_forward();
            a.seq = None;
            a.idle = 0.0;
        } else {
            if t > 1.2 {
                a.cat.look_toward(0.0, 40.0);
            }
            if t > 2.2 && a.blink.is_none() && a.since_blink >= 1.0 {
                a.blink = Some(0.0);
                a.since_blink = 0.0;
            }
            a.seq = Some(t);
        }
    } else {
        a.idle += real;
        if a.idle >= IDLE_SECS {
            a.cat.look_toward(110.0, 0.0);
            a.seq = Some(0.0);
        }
    }
}

/// Qualquer entrada do usuário: zera a espera de 20 s. Com `blink`, o foco mudou e ele pisca.
pub fn nudge(blink: bool) {
    with(|a| {
        advance(a);
        if a.seq.take().is_some() {
            a.cat.look_forward();
        }
        a.idle = 0.0;
        if blink && a.since_blink >= BLINK_GAP && a.blink.is_none() {
            a.blink = Some(0.0);
            a.since_blink = 0.0;
        }
    });
}

/// Há movimento em curso (pede quadros).
pub fn animating() -> bool {
    with(|a| a.blink.is_some() || a.seq.is_some()).unwrap_or(false)
}

/// Pose atual (avança o relógio).
pub fn pose(op: f32) -> CatPose {
    with(|a| {
        advance(a);
        let blink = a.blink.map_or(1.0, |t| 1.0 - (std::f32::consts::PI * t / BLINK_SECS).sin() * 0.95);
        let mut p = a.cat.mark_pose(blink);
        p.opacity = op;
        p
    })
    .unwrap_or_else(|| Cat::new(CatMode::Hero).pose())
}
