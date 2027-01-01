//! Vida do gato da marca no topo: depois de 20 s parado ele olha para o lado, para baixo e
//! pisca; também pisca quando o foco muda (seta, joystick ou o mouse saindo de um item),
//! com pelo menos 5 s entre piscadas.

use prism_cat::{Cat, CatMode, CatPose};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const IDLE_SECS: f32 = 20.0;
const BLINK_GAP: f32 = 5.0;
const BLINK_SECS: f32 = 0.2;
/// A olhada, em segundos desde o começo: para o lado, para baixo, pisca e volta.
const LOOK_DOWN: f32 = 1.2;
const LOOK_BLINK: f32 = 2.2;
const LOOK_END: f32 = 2.6;

struct Anim {
    cat: Cat,
    last: Instant,
    idle: f32,
    since_blink: f32,
    blink: Option<f32>,
    seq: Option<f32>,
    rect: [f32; 4],
    over: bool,
    /// Piscadinha marcada para daqui a alguns instantes (o painel PrismHub abrindo).
    wink_in: Option<f32>,
    /// Foi desenhado desde a última pergunta de [`animating`].
    drawn: bool,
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
        rect: [0.0; 4],
        over: false,
        wink_in: None,
        drawn: false,
    });
    Some(f(a))
}

fn advance(a: &mut Anim) {
    let now = Instant::now();
    let real = now.duration_since(a.last).as_secs_f32().min(10.0);
    a.last = now;
    a.cat.update(real.min(0.25));
    a.since_blink += real;
    if let Some(w) = a.wink_in.as_mut() {
        *w -= real;
        if *w <= 0.0 {
            a.wink_in = None;
            a.blink = Some(0.0);
            a.since_blink = 0.0;
        }
    }
    if let Some(b) = a.blink.as_mut() {
        *b += real;
        if *b >= BLINK_SECS {
            a.blink = None;
        }
    }
    if let Some(t) = a.seq {
        let t = t + real;
        if t > LOOK_END {
            a.cat.look_forward();
            a.seq = None;
            a.idle = 0.0;
        } else {
            if t > LOOK_DOWN {
                a.cat.look_toward(0.0, 40.0);
            }
            if t > LOOK_BLINK && a.blink.is_none() && a.since_blink >= 1.0 {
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

fn start_blink(a: &mut Anim) {
    if a.since_blink >= BLINK_GAP && a.blink.is_none() {
        a.blink = Some(0.0);
        a.since_blink = 0.0;
    }
}

/// Onde o gato foi desenhado (pixels da janela), para o hover do mouse.
pub fn set_rect(cx: f32, cy: f32, half: f32) {
    with(|a| a.rect = [cx - half, cy - half, cx + half, cy + half]);
}

/// Mouse em (x, y): ao sair de cima do gato ele pisca (com a espera de 5 s).
pub fn pointer(x: f32, y: f32) {
    with(|a| {
        advance(a);
        let r = a.rect;
        let over = x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3];
        if a.over && !over {
            start_blink(a);
        }
        a.over = over;
    });
}

/// O painel PrismHub abriu: o gato dá uma piscadinha quando ele termina de entrar.
pub fn wink() {
    with(|a| {
        advance(a);
        a.wink_in = Some(0.26);
    });
}

/// Foco (seta/joystick) saiu do botão do gato: pisca.
pub fn focus_left() {
    with(|a| {
        advance(a);
        start_blink(a);
    });
}

/// A cada quadro: `home` é falso quando outra tela cobre a inicial (zera a espera de 20 s).
/// Mexer ou trocar de estilo na inicial não zera.
pub fn home(on: bool) {
    with(|a| {
        if !on {
            a.idle = 0.0;
            if a.seq.take().is_some() {
                a.cat.look_forward();
            }
        }
    });
}

/// Há movimento em curso (pede quadros). Entre um gesto e outro o gato está parado: aí só fica marcada
/// a hora do próximo. Fora da tela ele não pede nada: o gesto, que só anda ao desenhar, ficava no meio
/// e a tela se redesenhava sem parar.
pub fn animating() -> bool {
    with(|a| {
        if !std::mem::take(&mut a.drawn) {
            return false;
        }
        let step = a.seq.and_then(|t| [LOOK_DOWN, LOOK_BLINK, LOOK_END].into_iter().find(|s| *s >= t).map(|s| s - t));
        for wait in step.into_iter().chain(a.wink_in) {
            super::fx::frame_at(a.last + Duration::from_secs_f32(wait.max(0.0) + 0.002));
        }
        a.blink.is_some() || a.cat.looking()
    })
    .unwrap_or(false)
}

/// Pose atual (avança o relógio).
pub fn pose(op: f32) -> CatPose {
    with(|a| {
        advance(a);
        a.drawn = true;
        let blink = a.blink.map_or(1.0, |t| 1.0 - (std::f32::consts::PI * t / BLINK_SECS).sin() * 0.95);
        let mut p = a.cat.mark_pose(blink);
        p.opacity = op;
        p
    })
    .unwrap_or_else(|| Cat::new(CatMode::Hero).pose())
}
