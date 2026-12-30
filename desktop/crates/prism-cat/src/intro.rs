//! Entrada do PrismHub no PC: a mesma sequência do app Android (`PrismHeroIntro`), refeita com o
//! gato vivo e mais fluida.
//!
//! Linha do tempo (2 s, a mesma do Android e do som da intro), sem botão: ao terminar, o portal
//! abre sozinho para o hub. Clique ou qualquer botão pula direto para o portal.
//!
//! 1. Quatro holofotes coloridos saem dos cantos e se juntam no centro (0–0,44 s).
//! 2. No ponto de encontro o gato acende: estica, amassa e assenta, com uma onda de luz e o halo,
//!    e abre os olhos (0,26–0,5 s).
//! 3. Pisca o olho direito e desliza para a esquerda num pequeno arco, inclinando no movimento,
//!    enquanto "PrismHub" aparece à direita, saindo do desfoque com o degradê de cor (0,76–1,28 s).
//!    Ao pousar, amassa de leve e reabre o olho.
//! 4. Luzes coloridas passam a girar em volta do nome e surge a frase logo abaixo (1–1,44 s).
//!
//! O texto ("PrismHub" e a frase) é do app, com o motor de texto: [`HeroFrame`] diz onde, com que
//! tamanho, opacidade, desfoque e degradê.

use nivra::compositor::Canvas;

use crate::motion::{Bez, Xf};
use crate::pose::{Cat, CatMode, HeroDrive};
use crate::render::{CatAssets, CatPlacement};

/// Duração da entrada (s), igual ao Android (`PrismMotion.Duration.INTRO`).
pub const HERO_SECS: f32 = 2.0;
/// Abertura do portal ao entrar (s), igual ao Android (`Duration.HERO`).
pub const PORTAL_SECS: f32 = 0.65;

/// Marcos da linha do tempo, em fração de [`HERO_SECS`] (os mesmos do Android).
pub mod timeline {
    pub const CAT_IGNITE_START: f32 = 0.13;
    pub const CAT_READY: f32 = 0.22;
    pub const SLIDE_START: f32 = 0.38;
    /// Mesma fração da linha do tempo de quando a entrada durava 6,4 s.
    pub const WINK_LENGTH: f32 = 0.62 / 6.4;
    pub const SLIDE_END: f32 = 0.64;
    pub const SWEEP_START: f32 = 0.50;
    pub const SWEEP_END: f32 = 0.84;
    pub const PHRASE_START: f32 = 0.50;
    pub const PHRASE_END: f32 = 0.72;
    /// Onde o conjunto gato + nome para (fração da altura); a frase fica logo abaixo.
    pub const TITLE_Y: f32 = 0.44;
}
use timeline::*;

/// Frases sob o nome (uma por abertura, em ordem), as mesmas do Android.
pub const PHRASES: [(&str, &str); 18] = [
    ("You are the light of the world.", "JESUS"),
    ("Luminous beings are we, not this crude matter.", "YODA"),
    ("All we have to decide is what to do with the time that is given us.", "GANDALF"),
    ("There's some good in this world, and it's worth fighting for.", "SAMWISE GAMGEE"),
    (
        "Hope is like the sun. If you only believe in it when you can see it, you'll never make it through the night.",
        "LEIA ORGANA",
    ),
    (
        "Happiness can be found even in the darkest of times, if one only remembers to turn on the light.",
        "ALBUS DUMBLEDORE",
    ),
    ("Even the smallest person can change the course of the future.", "GALADRIEL"),
    ("There is always hope.", "ARAGORN"),
    ("Courage, dear heart.", "ASLAN"),
    ("I am Alpha and Omega, the beginning and the end, the first and the last.", "REV 22:13"),
    ("They only lack the light to show the way.", "JOR-EL"),
    ("In the darkest times, hope is something you give yourself.", "UNCLE IROH"),
    ("Only love will truly save the world.", "DIANA PRINCE"),
    ("Freedom is the right of all sentient beings.", "OPTIMUS PRIME"),
    ("You are who you choose to be.", "THE IRON GIANT"),
    ("Anyone can wear the mask.", "MILES MORALES"),
    ("If we're kind and polite, the world will be right.", "PADDINGTON"),
    ("Remember who you are.", "MUFASA"),
];
/// Degradê que revela "PrismHub": posições (0..1 entre `reveal_x`) e cores RGBA.
pub const REVEAL_STOPS: [(f32, [f32; 4]); 5] = [
    (0.00, [1.0, 1.0, 1.0, 1.0]),
    (0.28, [0.0, 0.898, 1.0, 1.0]),
    (0.56, [0.545, 0.361, 0.965, 1.0]),
    (0.80, [0.957, 0.247, 0.369, 1.0]),
    (1.00, [1.0, 1.0, 1.0, 0.0]),
];

const CYAN: [f32; 3] = [0.0, 0.88, 1.0];
const VIOLET: [f32; 3] = [0.55, 0.36, 0.96];
const BLUE: [f32; 3] = [0.23, 0.51, 0.96];
const MAGENTA: [f32; 3] = [0.95, 0.25, 0.48];

/// Corpo do título para a altura da tela (Outfit ExtraLight 200, espaçamento −1,2% do corpo).
pub fn title_font_px(viewport_h: u32) -> f32 {
    viewport_h as f32 * 0.085
}

/// Onde e como o app desenha "PrismHub".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleLayout {
    /// Canto superior esquerdo da caixa do texto já escalada (px de tela).
    pub left: f32,
    pub top: f32,
    /// Escala do conjunto (0,92 → 1 ao subir).
    pub scale: f32,
    pub opacity: f32,
    /// Desfoque (px) do texto ao surgir.
    pub blur_px: f32,
    /// Faixa do degradê [`REVEAL_STOPS`] em px a partir da esquerda do texto (sem escala). À
    /// esquerda de `reveal_x[0]` o texto é branco; à direita de `reveal_x[1]`, invisível.
    pub reveal_x: [f32; 2],
    /// Brilho branco atrás das letras (sombra sem deslocamento).
    pub glow_opacity: f32,
}

/// Frase sob o nome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaglineLayout {
    pub center: [f32; 2],
    pub opacity: f32,
    /// Índice em [`PHRASES`].
    pub phrase: usize,
}

/// Tudo o que o app precisa para este quadro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeroFrame {
    pub cat: CatPlacement,
    pub title: TitleLayout,
    pub tagline: TaglineLayout,
    /// Dica "Qualquer botão pula", só enquanto a frase não entrou.
    pub skip_hint_opacity: f32,
    /// Raio (px) do portal circular que revela o hub ao entrar, a partir de `portal_center`;
    /// `None` enquanto não entrou.
    pub portal: Option<f32>,
    pub portal_center: [f32; 2],
    /// Centro do nome (as luzes giram em volta dele).
    pub title_center: [f32; 2],
}

/// Estado da entrada.
#[derive(Clone, Debug)]
pub struct HeroIntro {
    t: f32,
    ambient: f32,
    cat: Cat,
    reduced_motion: bool,
    /// Luzes puxadas pelo mouse/analógico (brincadeira do Android), com mola.
    light_target: [f32; 2],
    light_pos: [f32; 2],
    light_vel: [f32; 2],
    portal_t: Option<f32>,
    phrase: usize,
    last_slide: f32,
    slide_speed: f32,
    landed_at: Option<f32>,
}

impl Default for HeroIntro {
    fn default() -> Self {
        Self::new()
    }
}

impl HeroIntro {
    pub fn new() -> Self {
        Self {
            t: 0.0,
            ambient: 0.0,
            cat: Cat::new(CatMode::Hero),
            reduced_motion: false,
            light_target: [0.0; 2],
            light_pos: [0.0; 2],
            light_vel: [0.0; 2],
            portal_t: None,
            phrase: 0,
            last_slide: 0.0,
            slide_speed: 0.0,
            landed_at: None,
        }
    }

    /// "Reduzir movimento": vai direto ao quadro final, sem luzes girando.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        self.cat.set_reduced_motion(reduced);
        if reduced {
            self.t = HERO_SECS;
        }
    }

    /// Progresso 0..1.
    pub fn progress(&self) -> f32 {
        (self.t / HERO_SECS).clamp(0.0, 1.0)
    }

    /// Qual frase de [`PHRASES`] mostrar nesta abertura.
    pub fn set_phrase(&mut self, phrase: usize) {
        self.phrase = phrase % PHRASES.len();
    }

    /// Entrar no hub: abre o portal. Devolve falso se já estava entrando.
    pub fn enter(&mut self) -> bool {
        if self.portal_t.is_some() {
            return false;
        }
        self.portal_t = Some(if self.reduced_motion {
            PORTAL_SECS
        } else {
            0.0
        });
        true
    }

    /// O portal terminou: troque para o hub.
    pub fn entered(&self) -> bool {
        self.portal_t.is_some_and(|p| p >= PORTAL_SECS)
    }

    /// Puxa as luzes (−1..1 por eixo, do analógico ou do arrasto do mouse).
    pub fn pull_lights(&mut self, x: f32, y: f32) {
        self.light_target = [x.clamp(-1.0, 1.0) * 0.48, y.clamp(-1.0, 1.0) * 0.48];
    }

    /// Toque no gato: um pulinho.
    pub fn poke_cat(&mut self) {
        self.cat.poke();
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.t = (self.t + dt).min(HERO_SECS);
        // Sem botão: terminou a animação, entra sozinho.
        if self.t >= HERO_SECS {
            self.enter();
        }
        self.ambient = (self.ambient + dt) % AMBIENT_SECS;
        if let Some(p) = self.portal_t.as_mut() {
            *p = (*p + dt).min(PORTAL_SECS);
        }
        // Mola levemente subamortecida (mesmos k e amortecimento do Android).
        let k = 90.0f32;
        let c = 2.0 * k.sqrt() * 0.72;
        for i in 0..2 {
            let acc = (self.light_target[i] - self.light_pos[i]) * k - self.light_vel[i] * c;
            self.light_vel[i] += acc * dt;
            self.light_pos[i] += self.light_vel[i] * dt;
        }
        // Velocidade do deslize (para inclinar o gato) e o pouso.
        let slide = self.slide();
        if dt > 0.0 {
            let v = (slide - self.last_slide) / dt;
            self.slide_speed += (v - self.slide_speed) * (dt * 18.0).min(1.0);
        }
        self.last_slide = slide;
        if self.landed_at.is_none() && self.progress() >= SLIDE_END {
            self.landed_at = Some(self.t);
        }
        self.cat.update(dt);
        let drive = self.drive();
        self.cat.set_hero_drive(drive);
    }

    fn slide(&self) -> f32 {
        smooth_phase(self.progress(), SLIDE_START, SLIDE_END)
    }

    fn drive(&self) -> HeroDrive {
        let p = self.progress();
        if self.reduced_motion {
            return HeroDrive {
                halo: 0.35 * 0.5,
                ..HeroDrive::default()
            };
        }
        // Acender: estica ao nascer, amassa e assenta com um passo além (mola).
        let ig = ((p - CAT_IGNITE_START) / (CAT_READY - CAT_IGNITE_START)).clamp(0.0, 1.0);
        let grow = Bez(0.34, 1.45, 0.64, 1.0).y(ig);
        let ignite_squash = if ig < 1.0 {
            let s = (ig * std::f32::consts::PI).sin();
            Xf::s(1.0 - 0.14 * s * (1.0 - ig), 1.0 + 0.2 * s * (1.0 - ig))
        } else {
            Xf::I
        };
        let scale = 0.35 + 0.65 * grow;

        // Deslize: arco, inclinação conforme a velocidade e alongamento no sentido do movimento.
        let slide = self.slide();
        let peak = 1.5 / ((SLIDE_END - SLIDE_START) * HERO_SECS);
        let v = (self.slide_speed / peak).clamp(0.0, 1.0);
        let arc = -9.0 * (slide * std::f32::consts::PI).sin();
        let mut squash = Xf::s(scale * (1.0 + 0.07 * v), scale * (1.0 - 0.05 * v)).skew_x(-9.0 * v);
        squash.sx *= ignite_squash.sx;
        squash.sy *= ignite_squash.sy;
        // Pouso: amassa e balança até parar.
        if let Some(at) = self.landed_at {
            let tau = (self.t - at).max(0.0);
            let a = 0.11 * (-6.5 * tau).exp() * (15.0 * tau).cos();
            squash.sx *= 1.0 + a;
            squash.sy *= 1.0 - a;
        }

        // Olhos: fechados até acender, abrem com um leve passo além.
        let open_p = ((p - (CAT_READY - 0.015)) / 0.04).clamp(0.0, 1.0);
        let eyes_open = Bez(0.34, 1.5, 0.64, 1.0).y(open_p);
        // Piscadela no começo do deslize (620 ms), reabre depois de pousar.
        let wink_in = smooth_phase(p, SLIDE_START, SLIDE_START + WINK_LENGTH);
        let wink_out = smooth_phase(p, SLIDE_END + 0.06, SLIDE_END + 0.06 + 0.04);
        let wink = wink_in * (1.0 - wink_out);

        let idle =
            (0.4 * smooth_phase(p, CAT_READY, 0.32) * (1.0 - smooth_phase(p, 0.34, SLIDE_START)))
                .max(smooth_phase(p, 0.70, 0.88));
        let glow = 0.4
            + 0.6
                * (1.0 - smooth_phase(p, CAT_READY, 0.34))
                * smooth_phase(p, CAT_IGNITE_START, CAT_READY);
        let halo = ig.min(1.0) * lerp(0.85, 0.35, slide) * 0.35;
        HeroDrive {
            squash,
            offset: [0.0, arc],
            eyes_open,
            wink,
            idle,
            glow,
            halo,
            opacity: smooth_phase(p, CAT_IGNITE_START, CAT_IGNITE_START + 0.045),
        }
    }

    /// Quadro atual. `title_size` = largura e altura (px) de "PrismHub" medidas pelo app em
    /// [`title_font_px`].
    pub fn frame(&self, viewport: (u32, u32), title_size: [f32; 2]) -> HeroFrame {
        let (w, h) = (viewport.0 as f32, viewport.1 as f32);
        let p = self.progress();
        let font = title_font_px(viewport.1);
        let (full_w, full_h) = (title_size[0].max(1.0), title_size[1].max(1.0));
        let slide = self.slide();
        let sweep = smooth_phase(p, SWEEP_START, SWEEP_END);
        let phrase = smooth_phase(p, PHRASE_START, PHRASE_END);

        let word_scale = lerp(0.92, 1.0, sweep);
        let title_cy = lerp(h * 0.42, h * TITLE_Y, sweep);
        let cat_lock = full_h * 1.02;
        let gap = cat_lock * 0.16;
        let lock_left = (w - (cat_lock + gap + full_w)) * 0.5;
        let word_final = lock_left + cat_lock + gap;
        let word_left = lerp(word_final + 0.45 * font, word_final, slide);
        let scale_x = |x: f32| w * 0.5 + (x - w * 0.5) * word_scale;
        let scale_y = |y: f32| title_cy + (y - title_cy) * word_scale;

        let cat_x = scale_x(lerp(w * 0.5, lock_left + cat_lock * 0.5, slide));
        let cat_y = scale_y(title_cy - full_h * 0.03);
        // O corpo inteiro (com a orelha de vidro) um pouco maior que a cabeça do Android.
        let cat = CatPlacement::centered([cat_x, cat_y], cat_lock * 1.08 * word_scale);

        let feather = full_w * 0.65;
        let reveal_end = lerp(0.0, full_w + feather * 1.15, slide);
        let title = TitleLayout {
            left: scale_x(word_left),
            top: scale_y(title_cy - full_h * 0.5),
            scale: word_scale,
            opacity: slide,
            blur_px: 0.25 * font * (1.0 - slide),
            reveal_x: [reveal_end - feather, reveal_end],
            glow_opacity: 0.35 * slide,
        };

        let tagline = TaglineLayout {
            center: [w * 0.5, title_cy + full_h * 0.5 + font * 0.65],
            opacity: phrase,
            phrase: self.phrase,
        };
        let portal = self.portal_t.map(|pt| {
            let rp = Bez(0.4, 0.0, 0.2, 1.0).y(pt / PORTAL_SECS);
            lerp(-120.0, (w * w + h * h).sqrt() * 1.25, rp)
        });
        HeroFrame {
            cat,
            title,
            tagline,
            skip_hint_opacity: if phrase < 0.35 { 0.75 } else { 0.0 },
            portal,
            portal_center: [w * 0.5, title_cy],
            title_center: [w * 0.5, title_cy],
        }
    }

    /// Desenha o fundo de luzes (z), o gato (`z+1..=z+4`) e a onda ao acender. O texto fica com o
    /// app, por cima (`z+5` em diante).
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        assets: &CatAssets,
        z: u32,
        viewport: (u32, u32),
        frame: &HeroFrame,
    ) {
        let (w, h) = (viewport.0 as f32, viewport.1 as f32);
        let min_dim = w.min(h).max(1.0);
        let p = self.progress();
        if !self.reduced_motion {
            self.draw_beams(canvas, assets, z, (w, h), min_dim, p);
        }
        self.draw_ambient(canvas, assets, z, frame, min_dim, p);

        // Onda de luz quando o gato acende.
        let wave_p = ((p - (CAT_READY - 0.02)) / 0.11).clamp(0.0, 1.0);
        if wave_p > 0.0 && wave_p < 1.0 && !self.reduced_motion {
            let e = Bez(0.05, 0.7, 0.1, 1.0).y(wave_p);
            let c = frame.cat.to_screen([50.0, 58.0]);
            let r = frame.cat.unit * lerp(18.0, 170.0, e);
            let op = 0.6 * (1.0 - wave_p).powf(1.4);
            CatAssets::ring(canvas, z, c, r, (2.0 * h / 1080.0).max(1.0), op);
            CatAssets::ring(
                canvas,
                z,
                c,
                r * 0.82,
                (1.2 * h / 1080.0).max(1.0),
                op * 0.6,
            );
        }
        assets.draw(canvas, z + 1, frame.cat, &self.cat.pose());
    }

    /// Holofotes dos quatro cantos convergindo (o shader `HERO_BEAM_AGSL` do Android, em luzes
    /// gaussianas somadas).
    fn draw_beams(
        &self,
        canvas: &mut Canvas,
        assets: &CatAssets,
        z: u32,
        (w, h): (f32, f32),
        min_dim: f32,
        p: f32,
    ) {
        // Os feixes cedem quando o gato acende (o Android os deixava estourar em branco por cima dele).
        let fade = 1.0 - smoothstep(0.17, 0.33, p);
        let calm = 1.0 - 0.45 * smoothstep(CAT_IGNITE_START, CAT_READY, p);
        if fade <= 0.0 {
            return;
        }
        let target = [w * 0.5, h * 0.42];
        let conv = (p / 0.22).clamp(0.0, 1.0);
        let ec = conv * conv * (3.0 - 2.0 * conv);
        let corners = [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]];
        let ends = [[-0.02, -0.02], [0.03, -0.02], [-0.02, 0.03], [0.03, 0.02]];
        let colors = [CYAN, VIOLET, BLUE, MAGENTA];
        let start_sig = lerp(0.22, 0.16, ec);
        let end_sig = lerp(0.18, 0.105, ec);
        let to_px = |u: [f32; 2]| [target[0] + u[0] * min_dim, target[1] + u[1] * min_dim];
        for i in 0..4 {
            let c = [
                (corners[i][0] - target[0]) / min_dim * 1.05,
                (corners[i][1] - target[1]) / min_dim * 1.05,
            ];
            let aim = [
                lerp(c[0] * 0.42, ends[i][0], ec),
                lerp(c[1] * 0.42, ends[i][1], ec),
            ];
            let seg = [aim[0] - c[0], aim[1] - c[1]];
            let len = (seg[0] * seg[0] + seg[1] * seg[1]).sqrt().max(1e-4);
            let dir = [seg[0] / len, seg[1] / len];
            let angle = dir[1].atan2(dir[0]);
            const N: usize = 22;
            let dh = 1.18 / N as f32;
            for j in 0..N {
                let hh = (j as f32 + 0.5) * dh;
                let sigma = lerp(start_sig, end_sig, hh.min(1.0));
                let axial = smoothstep(-0.08, 0.22, hh) * (0.28 + 0.72 * smoothstep(0.0, 1.0, hh));
                // Soma contínua de gaussianas: pico de cada uma = A · passo / (σ√2π).
                let step = len * dh;
                let amp = axial * 0.75 * 0.56 * fade * calm * step / (sigma * 2.5066);
                let pos = to_px([c[0] + dir[0] * hh * len, c[1] + dir[1] * hh * len]);
                // Gaussianas um pouco alongadas no eixo do feixe deixam a soma mais lisa.
                let s = sigma * min_dim;
                assets.light(canvas, z, pos, [s * 1.15, s], angle, colors[i], amp);
            }
            let pool = end_sig * 1.0488 * min_dim;
            assets.light(
                canvas,
                z,
                to_px(aim),
                [pool, pool],
                0.0,
                colors[i],
                0.55 * 0.56 * fade * calm * 0.6,
            );
        }
        let unite = smoothstep(0.15, 0.24, p);
        let s = 0.15 * min_dim;
        assets.light(
            canvas,
            z,
            target,
            [s, s],
            0.0,
            [0.65, 0.82, 1.0],
            0.40 * unite * fade * calm,
        );
    }

    /// Luzes coloridas girando em volta do nome (36 s por volta, sem emenda).
    fn draw_ambient(
        &self,
        canvas: &mut Canvas,
        assets: &CatAssets,
        z: u32,
        frame: &HeroFrame,
        min_dim: f32,
        p: f32,
    ) {
        let fade = smoothstep(0.30, 0.65, p);
        if fade <= 0.0 {
            return;
        }
        let secs = if self.reduced_motion { 0.0 } else { self.ambient };
        let center = frame.title_center;
        let off = self.light_pos;
        for l in ambient_lights(secs) {
            let pos = [
                center[0] + (l.pos[0] + off[0]) * min_dim,
                center[1] + (l.pos[1] + off[1]) * min_dim,
            ];
            let sigma = [l.sigma[0] * min_dim, l.sigma[1] * min_dim];
            assets.light(canvas, z, pos, sigma, l.angle, l.color, l.strength * fade);
        }
    }
}

/// Uma luz do fundo num instante: centro (a partir do nome) e desvios da gaussiana em frações do
/// menor lado da tela, rotação em radianos, cor e força somada à cena.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AmbientLight {
    pub pos: [f32; 2],
    pub sigma: [f32; 2],
    pub angle: f32,
    pub color: [f32; 3],
    pub strength: f32,
}

/// Segundos de uma volta completa das luzes (sem emenda).
pub const AMBIENT_SECS: f32 = 36.0;

/// Quatro feixes, o halo de cada um e o miolo.
pub const AMBIENT_LIGHTS: usize = 9;

/// A dança das luzes da entrada no instante `secs`: a mesma na entrada e na cobertura de privacidade.
pub fn ambient_lights(secs: f32) -> [AmbientLight; AMBIENT_LIGHTS] {
    let a = secs / AMBIENT_SECS * std::f32::consts::TAU;
    let drift = a.sin();
    let mix3 = |x: [f32; 3], y: [f32; 3], t: f32| {
        [
            lerp(x[0], y[0], t),
            lerp(x[1], y[1], t),
            lerp(x[2], y[2], t),
        ]
    };
    let cyan = mix3([0.0, 0.84, 1.0], [0.10, 0.70, 1.0], 0.5 + 0.5 * drift);
    let violet = mix3([0.56, 0.34, 0.96], [0.70, 0.30, 0.95], 0.5 - 0.5 * drift);
    let magenta = mix3(
        [0.92, 0.24, 0.50],
        [0.98, 0.32, 0.62],
        0.5 + 0.5 * (a * 2.0).sin(),
    );
    let blue = mix3(
        [0.22, 0.48, 0.98],
        [0.30, 0.40, 1.00],
        0.5 - 0.5 * (a * 2.0).sin(),
    );
    // (ângulo, eixos da órbita, σ longo, σ cruzado, cor, peso, pulso)
    let lights = [
        (
            a * 4.0,
            [
                0.32 * (1.0 + 0.14 * (a * 2.0).sin()),
                0.13 * (1.0 + 0.14 * (a * 2.0).sin()),
            ],
            0.36,
            0.16,
            cyan,
            0.32,
            0.80 + 0.28 * (a * 6.0).sin(),
        ),
        (
            -a * 3.0 + 2.1,
            [
                0.36 * (1.0 + 0.12 * (a * 3.0 + 1.3).sin()),
                0.15 * (1.0 + 0.12 * (a * 3.0 + 1.3).sin()),
            ],
            0.40,
            0.18,
            violet,
            0.32,
            0.80 + 0.28 * (a * 5.0 + 1.7).sin(),
        ),
        (
            a * 5.0 + 4.2,
            [
                0.28 * (1.0 + 0.16 * (a * 2.0 + 2.6).sin()),
                0.11 * (1.0 + 0.16 * (a * 2.0 + 2.6).sin()),
            ],
            0.34,
            0.15,
            magenta,
            0.28,
            0.80 + 0.28 * (a * 7.0 + 3.1).sin(),
        ),
        (
            -a * 2.0 + 5.2,
            [
                0.38 * (1.0 + 0.10 * (a + 4.0).sin()),
                0.16 * (1.0 + 0.10 * (a + 4.0).sin()),
            ],
            0.42,
            0.19,
            blue,
            0.28,
            0.80 + 0.28 * (a * 4.0 + 4.6).sin(),
        ),
    ];
    let mut out = [AmbientLight::default(); AMBIENT_LIGHTS];
    for (i, (ang, axis, sl, sc, color, weight, pulse)) in lights.into_iter().enumerate() {
        let (c, s) = (ang.cos(), ang.sin());
        let orb = [c * axis[0], s * axis[1]];
        let bd = [-orb[0] + s * 0.14, -orb[1] - c * 0.14];
        let bl = (bd[0] * bd[0] + bd[1] * bd[1]).sqrt().max(1e-4);
        let beam_angle = (bd[1] / bl).atan2(bd[0] / bl);
        let k = weight * pulse;
        out[i * 2] = AmbientLight {
            pos: orb,
            sigma: [sl, sc],
            angle: beam_angle,
            color,
            strength: 0.85 * k,
        };
        let hs = sc * 1.3416;
        out[i * 2 + 1] = AmbientLight {
            pos: orb,
            sigma: [hs, hs],
            angle: 0.0,
            color,
            strength: 0.40 * k,
        };
    }
    out[AMBIENT_LIGHTS - 1] = AmbientLight {
        pos: [0.0, 0.0],
        sigma: [0.1225, 0.1225],
        angle: 0.0,
        color: [0.62, 0.70, 1.0],
        strength: 0.10 + 0.07 * (a * 3.0 + 0.5).sin(),
    };
    out
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `smoothPhase` do Android.
fn smooth_phase(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start).max(1e-5)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(h: &mut HeroIntro, secs: f32) {
        let mut left = secs;
        while left > 0.0 {
            let dt = left.min(1.0 / 120.0);
            h.update(dt);
            left -= dt;
        }
    }

    #[test]
    fn cat_lights_up_then_slides_into_the_lockup() {
        let mut hero = HeroIntro::new();
        let view = (1920, 1080);
        let size = [title_font_px(1080) * 4.3, title_font_px(1080) * 1.26];
        run(&mut hero, 0.15);
        assert!(hero.cat.pose().body.mean_scale() < 0.5, "ainda não acendeu");
        run(&mut hero, 0.5);
        let f = hero.frame(view, size);
        assert!(
            (f.cat.to_screen([50.0, 50.0])[0] - 960.0).abs() < 2.0,
            "aceso no centro"
        );
        assert_eq!(f.title.opacity, 0.0);
        run(&mut hero, HERO_SECS);
        let f = hero.frame(view, size);
        let cat_x = f.cat.to_screen([50.0, 50.0])[0];
        assert!(cat_x < f.title.left, "gato à esquerda do nome");
        assert!((f.title.opacity - 1.0).abs() < 1e-4 && f.tagline.opacity > 0.99);
        assert!((f.title_center[1] - TITLE_Y * 1080.0).abs() < 1.0, "perto do meio");
        assert!(f.tagline.center[1] > f.title_center[1], "frase abaixo");
    }

    #[test]
    fn winks_while_sliding_and_reopens() {
        let mut hero = HeroIntro::new();
        run(&mut hero, (SLIDE_START + WINK_LENGTH) * HERO_SECS + 0.05);
        assert!(hero.cat.pose().wink_opacity > 0.9);
        run(&mut hero, 1.6);
        assert!(hero.cat.pose().wink_opacity < 0.1);
    }

    #[test]
    fn portal_opens_and_finishes() {
        let mut hero = HeroIntro::new();
        assert!(hero.enter() && !hero.enter());
        run(&mut hero, PORTAL_SECS + 0.01);
        assert!(hero.entered());
    }

    #[test]
    fn enters_by_itself_when_the_animation_ends() {
        let mut hero = HeroIntro::new();
        run(&mut hero, HERO_SECS - 0.1);
        assert!(!hero.entered());
        run(&mut hero, 0.1 + PORTAL_SECS + 0.02);
        assert!(hero.entered());
    }
}
