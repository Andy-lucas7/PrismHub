//! O easter egg das cartas: o analógico esquerdo inclina a carta em foco e, num toque seco para
//! cima ou para baixo, vira para um verso holográfico de carta colecionável. O verso (textura, logo
//! e gato) só é pedido quando a carta começa a virar.

use std::f32::consts::PI;

use nivra::compositor::{GradientKind, QuadInstance, QuadKind};
use nivra::Need;
use prism_library::Game;
use prism_ui::motion::Spring;

use super::paint::{Painter, IDENTITY};
use super::{cover_art, is_image};

/// Inclinação máxima (rad) com o analógico no fim do curso.
const TILT: f32 = 0.22;
const BLINK_SECS: f32 = 0.28;

/// Giro e inclinação da carta em foco.
pub(super) struct CardMotion {
    /// Em meias-voltas: par = frente, ímpar = verso. Negativo = virou para cima.
    turn: Spring,
    /// Jogo (posição na fileira) que está girando.
    k: usize,
    dir: f32,
    tilt: [Spring; 2],
    /// O gato ainda não piscou nesta virada.
    wink: bool,
    blink: Option<f32>,
}

impl Default for CardMotion {
    fn default() -> Self {
        Self {
            turn: Spring::expand(0.0),
            k: 0,
            dir: 1.0,
            tilt: [Spring::tactile(0.0), Spring::tactile(0.0)],
            wink: false,
            blink: None,
        }
    }
}

fn odd(v: f32) -> bool {
    (v.round() as i32).rem_euclid(2) == 1
}

impl CardMotion {
    /// Vira a carta `k` meia-volta: `dir` -1 = para cima, 1 = para baixo.
    pub fn flick(&mut self, dir: f32, k: usize) {
        if k != self.k {
            self.turn.snap(0.0);
            self.k = k;
        }
        self.dir = dir;
        self.turn.set_target(self.turn.target + dir);
        self.wink = odd(self.turn.target);
        self.blink = None;
    }

    /// Há uma carta virada (ou indo virar)?
    pub fn turned(&self) -> bool {
        odd(self.turn.target)
    }

    /// Volta a frente, pelo mesmo caminho.
    pub fn unturn(&mut self) {
        if self.turned() {
            self.turn.set_target(self.turn.target - self.dir);
            self.wink = false;
        }
    }

    pub fn reset(&mut self) {
        self.turn.snap(0.0);
        self.wink = false;
        self.blink = None;
    }

    /// Analógico em -1..1 (y para baixo).
    pub fn lean(&mut self, x: f32, y: f32) {
        self.tilt[0].set_target(x.clamp(-1.0, 1.0));
        self.tilt[1].set_target(y.clamp(-1.0, 1.0));
    }

    /// O jogo em foco é `focus`: a carta que ficou para trás desvira. `true` = ainda animando.
    pub fn step(&mut self, dt: f32, reduced: bool, focus: usize) -> bool {
        if self.k != focus {
            self.unturn();
        }
        let mut moving = false;
        for s in std::iter::once(&mut self.turn).chain(&mut self.tilt) {
            if reduced {
                s.snap(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        if self.wink && (self.turn.target - self.turn.value).abs() < 0.03 {
            self.wink = false;
            self.blink = (!reduced).then_some(0.0);
        }
        if let Some(t) = &mut self.blink {
            *t += dt.min(0.05);
            if *t >= BLINK_SECS {
                self.blink = None;
            }
            moving = true;
        }
        if !moving && !self.turned() && self.turn.value != 0.0 {
            self.turn.snap(0.0);
        }
        moving
    }

    /// (guinada, arfagem) a somar na carta em foco, com peso `w` (0..1).
    pub fn tilt(&self, w: f32) -> [f32; 2] {
        [self.tilt[0].value * TILT * w, self.tilt[1].value * TILT * w]
    }

    /// Ângulo do giro (rad) da carta `k`.
    pub fn angle(&self, k: usize) -> f32 {
        if k == self.k {
            self.turn.value * PI
        } else {
            0.0
        }
    }

    /// A carta `k` está girando para mostrar o verso, ou já mostra.
    pub fn wants_back(&self, k: usize) -> bool {
        k == self.k && (self.turned() || self.turn.value.abs() > 0.01)
    }

    /// Olhos do gato: 1 abertos, perto de 0 fechados.
    fn eyes(&self) -> f32 {
        self.blink.map_or(1.0, |t| 1.0 - (PI * t / BLINK_SECS).sin() * 0.95)
    }
}

/// O plano de uma carta girada: a base e a perspectiva com que desenhar o lado que está à vista.
pub(super) struct Plane {
    pub xf: [f32; 4],
    persp: Option<([f32; 2], [f32; 2])>,
    pub back: bool,
}

impl Plane {
    /// `yaw` (positivo afasta a borda direita) e `pitch` (negativo afasta o topo), escala `sc`,
    /// câmera a `cam` px. `None` = de perfil, nada a desenhar.
    pub fn new(center: [f32; 2], sc: f32, yaw: f32, pitch: f32, cam: f32) -> Option<Self> {
        let turns = (pitch / PI).round();
        // O verso é o mesmo plano meia-volta antes: assim o conteúdo dele sai em pé.
        let a = pitch - turns * PI;
        let ((sy, cy), (sa, ca)) = (yaw.sin_cos(), a.sin_cos());
        let b = [cy * sc, 0.0, -sa * sy * sc, ca * sc];
        let k = [sy * sc / cam, sa * cy * sc / cam];
        let det = b[0] * b[3] - b[2] * b[1];
        if det < 0.02 * sc * sc {
            return None;
        }
        let flat = k[0].abs() < 1e-7 && k[1].abs() < 1e-7;
        let kv = [(b[3] * k[0] - b[1] * k[1]) / det, (b[0] * k[1] - b[2] * k[0]) / det];
        Some(Self { xf: b, persp: (!flat).then_some((kv, center)), back: odd(turns) })
    }

    /// Tudo o que for desenhado até `end_card` cai neste plano.
    pub fn begin(&self, p: &mut Painter<'_>) {
        p.persp = self.persp;
    }
}

/// Cores do verso sem logo (o padrão do PrismHub): violeta com holograma azul-claro.
const OWN: crate::ui::card_color::Colors = [[0.55, 0.42, 1.0], [0.45, 0.85, 1.0]];

/// O verso de um jogo: o fundo e a cor do holograma (quando as cores já foram calculadas) e a logo.
struct BackArt<'g> {
    sheet: Option<Sheet>,
    logo: Option<&'g std::path::Path>,
}

/// O que o verso usa de imagens assadas e cores.
struct Sheet {
    base: std::path::PathBuf,
    ring: std::path::PathBuf,
    main: [f32; 3],
    accent: [f32; 3],
}

/// Número fixo do jogo (FNV-1a), que varia a estampa e o caminho da luz.
fn seed(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn art<'g>(g: &'g Game, size: (f32, f32), half: [f32; 2], radius: f32) -> BackArt<'g> {
    let logo = g.art.logo.as_deref().filter(|l| is_image(l));
    let colors = match logo {
        Some(l) => crate::ui::card_color::of(cover_art(g).as_deref(), l),
        None => Some(OWN),
    };
    let px = ((size.0 * 1.4) as u32, (size.1 * 1.4) as u32);
    // Em passos de 5%: o zoom do foco não pode pedir uma borda nova a cada quadro.
    let round = (radius / half[0].min(half[1]) * 20.0).round() / 20.0;
    let corner = (round * px.0.min(px.1) as f32 * 0.5) as u32;
    let sheet = colors.map(|[main, accent]| Sheet { base: crate::ui::baked::card_back_path(main, px), ring: crate::ui::baked::card_ring_path(px, corner), main, accent });
    BackArt { sheet, logo }
}

/// Pede o verso enquanto a frente ainda está à vista, para ele chegar pronto na metade do giro.
pub(super) fn prefetch(p: &mut Painter<'_>, g: &Game, size: (f32, f32), half: [f32; 2], radius: f32) {
    let a = art(g, size, half, radius);
    if let Some(s) = &a.sheet {
        p.image_for(&s.base, Need::Full);
        p.image_for(&s.ring, Need::Full);
    }
    if let Some(l) = a.logo {
        p.image_for(l, Need::Contain(half[0] * 1.6, half[1] * 0.6));
        p.image_for(&crate::ui::baked::gloss_path(l), Need::Full);
    }
}

// A estampa: tudo o que se ajusta nela está aqui.
/// Tamanho da silhueta em relação à logo do centro.
const STAMP: f32 = 0.5;
/// Passo entre silhuetas, em larguras e alturas de silhueta.
const PITCH: [f32; 2] = [1.75, 2.35];
/// Passo mínimo, em frações da meia-carta: logo muito baixa ou estreita não vira papel de presente.
const MIN_PITCH: [f32; 2] = [0.9, 0.32];
/// Quanto cada fileira recua para a esquerda em relação à de cima, em passos.
const SLANT: f32 = 0.34;
/// Opacidade da silhueta apagada e onde a luz passa.
const REST: f32 = 0.035;
const LIT: f32 = 0.95;
/// Fundo parado, em fração do tom da carta inclinada.
const REST_BACK: f32 = 0.47;

/// Quanto o reflexo anda, em meias logos, com os dois eixos no fim do curso.
const GLOSS_TRAVEL: f32 = 1.15;

// O reflexo na logo, faixa a faixa: (posição e meia largura em meias logos, cor). A sombra ao lado
// é o que faz o brilho aparecer também numa logo branca.
const GLINT: [(f32, f32, [f32; 4]); 4] =
    [(-0.27, 0.22, [0.0, 0.0, 0.0, 0.32]), (0.0, 0.2, [1.0, 1.0, 1.0, 0.6]), (0.0, 0.065, [1.0, 1.0, 1.0, 1.0]), (0.29, 0.04, [1.0, 1.0, 1.0, 0.75])];

/// Quanto a inclinação acorda o fundo, a borda e os brilhos (0 parada, 1 inclinada).
fn wake(lean: [f32; 2]) -> f32 {
    (lean[0].hypot(lean[1]) / TILT * 1.5).min(1.0)
}

/// A cor da borda metálica num ponto da carta (-1..1): faixas claras e escuras da própria cor, que
/// correm com a inclinação. Parada, é a cor lisa.
fn metal(at: [f32; 2], lean: [f32; 2], main: [f32; 3]) -> [f32; 3] {
    let t = at[0] * 0.6 + at[1] * 0.4 + (lean[0] + lean[1]) / TILT * 0.9;
    let v = 0.5 + 0.5 * (t * 2.0 * PI * 1.25).cos();
    let (body, spark) = (v * v * (3.0 - 2.0 * v), v.powi(6) * 0.85);
    let w = wake(lean);
    std::array::from_fn(|i| {
        let shade = main[i] * (0.35 + 0.65 * body);
        main[i] + (shade + (1.0 - shade) * spark - main[i]) * w
    })
}

/// Estampa em diagonal: fileiras com o mesmo espaçamento, cada uma mais à esquerda que a de cima, cada figura com metade do tamanho da logo
/// do centro (`logo` = meio tamanho dela). Devolve os centros; nenhuma entra atrás da logo.
fn stamps(half: [f32; 2], logo: [f32; 2]) -> Vec<[f32; 2]> {
    let [w, h] = [logo[0] * STAMP, logo[1] * STAMP];
    let step = step(half, [w, h]);
    let mut out = Vec::new();
    for row in -6i32..=6 {
        let y = row as f32 * step[1];
        for col in -9i32..=9 {
            let x = (col as f32 - row as f32 * SLANT) * step[0];
            let inside = x.abs() < half[0] + w && y.abs() < half[1] + h;
            let behind = x.abs() < logo[0] + w && y.abs() < logo[1] + h;
            if inside && !behind {
                out.push([x, y]);
            }
        }
    }
    out
}

/// Distância entre os centros de duas silhuetas (`stamp` = meio tamanho delas).
fn step(half: [f32; 2], stamp: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| (stamp[i] * 2.0 * PITCH[i]).max(half[i] * MIN_PITCH[i]))
}

/// Corta a figura em `at` (meio tamanho `size`) pela área `inner` da carta: (centro, meio tamanho,
/// recorte da textura) do que aparece.
fn cut(at: [f32; 2], size: [f32; 2], inner: [f32; 2]) -> Option<([f32; 2], [f32; 2], [f32; 4])> {
    let lo = [(at[0] - size[0]).max(-inner[0]), (at[1] - size[1]).max(-inner[1])];
    let hi = [(at[0] + size[0]).min(inner[0]), (at[1] + size[1]).min(inner[1])];
    if hi[0] - lo[0] < 1.0 || hi[1] - lo[1] < 1.0 {
        return None;
    }
    let u = |v: f32, i: usize| (v - at[i] + size[i]) / (size[i] * 2.0);
    let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
    Some((center, [(hi[0] - lo[0]) * 0.5, (hi[1] - lo[1]) * 0.5], [u(lo[0], 0), u(lo[1], 1), u(hi[0], 0), u(hi[1], 1)]))
}

/// A holografia num ponto da carta (`at` em -1..1): a cor e o alfa. Parada, a estampa fica discreta;
/// inclinando, uma faixa de luz na cor `accent` (puxando para o arco-íris) passa por ela.
fn holo(at: [f32; 2], lean: [f32; 2], accent: [f32; 3], vary: f32) -> [f32; 4] {
    let (sin, cos) = (0.55 + vary * 0.9).sin_cos();
    let t = (at[0] * cos + at[1] * sin) * 0.55 + (lean[0] * cos + lean[1] * sin) / TILT * 0.85 + vary;
    let band = (0.5 + 0.5 * (t * 2.0 * PI).cos()).powi(2);
    let lit = band * wake(lean);
    let color: [f32; 3] = std::array::from_fn(|i| {
        let rainbow = 0.5 + 0.5 * (2.0 * PI * (t * 0.8 + [0.0, 0.67, 0.33][i])).cos();
        let shifted = accent[i] + (rainbow - accent[i]) * 0.3 * lit;
        shifted + (1.0 - shifted) * 0.3 * lit * lit
    });
    [color[0], color[1], color[2], REST + (LIT - REST) * lit]
}

/// O verso, no plano já aberto. `size` é o tamanho da carta no canvas; `lean` é quanto ela está
/// inclinada (rad), que acende o holograma.
#[allow(clippy::too_many_arguments)]
pub(super) fn back(p: &mut Painter<'_>, z: u32, g: &Game, size: (f32, f32), center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, lean: [f32; 2], motion: &CardMotion) {
    let a = art(g, size, half, radius);
    p.rect_xf(z, center, half, xf, radius, [0.035 * op, 0.037 * op, 0.055 * op, 1.0]);
    let Some(sheet) = &a.sheet else { return };
    let tone = (REST_BACK + (1.0 - REST_BACK) * wake(lean)) * op;
    p.image_cover_xf(z, &sheet.base, center, half, xf, radius, [tone, tone, tone, 1.0]);
    let vary = a.logo.map_or(0.3, |_| (seed(&g.id) % 997) as f32 / 997.0);
    let [m0, m1, m2, m3] = xf;
    let place = |l: [f32; 2]| [center[0] + m0 * l[0] + m2 * l[1], center[1] + m1 * l[0] + m3 * l[1]];
    let tint = |x: f32, y: f32| {
        let c = holo([x / half[0], y / half[1]], lean, sheet.accent, vary);
        [c[0], c[1], c[2], c[3] * op]
    };
    // A estampa para antes da borda.
    let rim = half[0].min(half[1]) * 0.036;
    let inner = [half[0] - rim, half[1] - rim];
    match a.logo {
        Some(l) => {
            let area = [half[0] * 0.74, half[1] * 0.3];
            let Some(img) = p.image_for(l, Need::Contain(area[0] * 2.0, area[1] * 2.0)) else { return };
            let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
            let fit = (area[0] / iw).min(area[1] / ih);
            let mark = [iw * fit, ih * fit];
            for at in stamps(half, mark) {
                let Some((c, size, uv)) = cut(at, [mark[0] * STAMP, mark[1] * STAMP], inner) else { continue };
                let q = QuadInstance::new(place(c), size, xf, 1.0)
                    .kind(QuadKind::Mask)
                    .uv(uv)
                    .color(tint(c[0] - size[0], c[1]))
                    .gradient(GradientKind::Linear, tint(c[0] + size[0], c[1]), [1.0, 0.0]);
                p.push(z, img.id, q);
            }
            // A logo com a própria sombra, para se soltar do fundo.
            let below = place([0.0, half[1] * 0.018]);
            p.image_contain_xf(z + 1, l, below, area, xf, [0.0, 0.0, 0.0, 0.6 * op]);
            p.image_contain_xf(z + 1, l, center, area, xf, [op, op, op, op]);
            if wake(lean) > 0.0 {
                if let Some(img) = p.image_for(&crate::ui::baked::gloss_path(l), Need::Full) {
                    // A silhueta assada tem a figura, a inclinação e 8 px de folga de cada lado.
                    let scale = mark[1] * 2.0 / (img.h.max(17) - 16) as f32;
                    let tex = (img.id, [0.0, 0.0], [img.w as f32 * scale * 0.5, img.h as f32 * scale * 0.5]);
                    gloss(p, z + 1, tex, center, xf, mark, lean, op);
                }
            }
        }
        None => {
            let height = half[0].min(half[1]) * 0.72;
            let mark = [height * 0.66, height * 0.5];
            for at in stamps(half, mark) {
                cat(p, z, center, height * STAMP, xf, Some(Stamp { at, inner, color: tint(at[0], at[1]) }), 1.0);
            }
            cat(p, z + 1, center, height, xf, None, motion.eyes());
            if let Some(assets) = crate::screens::tv::MARK.get().filter(|_| wake(lean) > 0.0) {
                let tex = assets.gloss(prism_cat::CatPlacement::centered([0.0, 0.0], height));
                // Por cima do corpo e dos olhos.
                gloss(p, z + 3, tex, center, xf, mark, lean, op);
            }
        }
    }
    if let Some(img) = p.image_for(&sheet.ring, Need::Full) {
        for (at, size, uv, along) in edges(half, radius) {
            let color = |s: f32| {
                let q = [at[0] + along[0] * size[0] * s, at[1] + along[1] * size[1] * s];
                let [r, g, b] = metal([q[0] / half[0], q[1] / half[1]], lean, sheet.main);
                [r, g, b, op]
            };
            let q = QuadInstance::new(place(at), size, xf, 1.0).kind(QuadKind::Mask).uv(uv).color(color(-1.0)).gradient(GradientKind::Linear, color(1.0), along);
            p.push(z + 1, img.id, q);
        }
    }
}

/// Os pedaços da borda: (centro, meio tamanho, recorte da máscara, direção do degradê). Cortada em
/// pedaços, cada um com o próprio degradê, ela leva várias faixas de luz; as emendas se sobrepõem.
fn edges(half: [f32; 2], radius: f32) -> impl Iterator<Item = ([f32; 2], [f32; 2], [f32; 4], [f32; 2])> {
    const ACROSS: usize = 16;
    const DOWN: usize = 20;
    let [w, h] = half;
    let deep = (radius + 2.0).min(w.min(h));
    let strip = move |lo: [f32; 2], hi: [f32; 2], along: [f32; 2]| {
        let uv = [(lo[0] + w) / (2.0 * w), (lo[1] + h) / (2.0 * h), (hi[0] + w) / (2.0 * w), (hi[1] + h) / (2.0 * h)];
        ([(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5], [(hi[0] - lo[0]) * 0.5, (hi[1] - lo[1]) * 0.5], uv, along)
    };
    let cut = |from: f32, to: f32, i: usize, n: usize| {
        let step = (to - from) / n as f32;
        ((from + step * i as f32 - 0.6).max(from), (from + step * (i + 1) as f32 + 0.6).min(to))
    };
    let across = (0..ACROSS).flat_map(move |i| {
        let (x0, x1) = cut(-w, w, i, ACROSS);
        [strip([x0, -h], [x1, -h + deep], [1.0, 0.0]), strip([x0, h - deep], [x1, h], [1.0, 0.0])]
    });
    let down = (0..DOWN).flat_map(move |i| {
        let (y0, y1) = cut(-h + deep - 0.6, h - deep + 0.6, i, DOWN);
        [strip([-w, y0], [-w + deep, y1], [0.0, 1.0]), strip([w - deep, y0], [w, y1], [0.0, 1.0])]
    });
    across.chain(down)
}

/// Onde o reflexo está, em meias logos. Os dois eixos no fim do curso somam o dobro de um só: a
/// divisão por dois deixa a diagonal inteira dentro do curso, sem o reflexo parar com a carta andando.
fn gloss_slide(lean: [f32; 2]) -> f32 {
    (lean[0] + lean[1]) / (2.0 * TILT) * GLOSS_TRAVEL
}

/// Reflexo especular numa figura (logo ou gato) de meio tamanho `mark`: faixas estreitas que deslizam
/// com a inclinação. `tex` = a silhueta já inclinada: (textura, centro, meio tamanho).
#[allow(clippy::too_many_arguments)]
fn gloss(p: &mut Painter<'_>, z: u32, tex: (nivra::compositor::TextureId, [f32; 2], [f32; 2]), center: [f32; 2], xf: [f32; 4], mark: [f32; 2], lean: [f32; 2], op: f32) {
    let (id, off, th) = tex;
    let [a, b, c, d] = xf;
    let k = prism_cat::GLOSS_SLANT;
    let sheared = [a, b, c - a * k, d - b * k];
    let slide = gloss_slide(lean) * mark[0];
    for (at, width, color) in GLINT {
        let local = [slide + at * mark[0], 0.0];
        // Alta o bastante para a faixa atravessar a figura quase sem perder força.
        let half = [width * mark[0], mark[1] * 3.0];
        let uv = |x: f32, y: f32| [(x - off[0] + th[0]) / (2.0 * th[0]), (y - off[1] + th[1]) / (2.0 * th[1])];
        let ([u0, v0], [u1, v1]) = (uv(local[0] - half[0], -half[1]), uv(local[0] + half[0], half[1]));
        let place = [center[0] + a * local[0], center[1] + b * local[0]];
        let [r, g, bl, alpha] = color;
        let q = QuadInstance::new(place, half, sheared, 1.0)
            .kind(QuadKind::Mask)
            .uv([u0, v0, u1, v1])
            .color([r, g, bl, alpha * wake(lean) * op])
            .gradient(GradientKind::Radial, [r, g, bl, 0.0], [1.0, 0.0]);
        p.push(z, id, q);
    }
}

/// Uma silhueta da estampa: onde fica na carta, até onde aparece e a cor.
struct Stamp {
    at: [f32; 2],
    inner: [f32; 2],
    color: [f32; 4],
}

/// O gato branco do PrismHub deitado no plano da carta, com `height` px de corpo. Com `silhouette`,
/// só o contorno (corpo e orelhas) daquela cor, cortado pela borda.
fn cat(p: &mut Painter<'_>, z: u32, center: [f32; 2], height: f32, xf: [f32; 4], silhouette: Option<Stamp>, eyes: f32) {
    let Some(assets) = crate::screens::tv::MARK.get() else { return };
    let mut pose = prism_cat::Cat::new(prism_cat::CatMode::Guide).mark_pose(eyes);
    pose.opacity = 1.0;
    let place = prism_cat::CatPlacement::centered([0.0, 0.0], height);
    let [a, b, c, d] = xf;
    // `draw_to` usa z+2 no corpo e z+3 nos olhos.
    let base = z - 1;
    assets.draw_to(
        &mut |layer, tex, mut q| {
            let [mut x, mut y, mut w, mut h] = q.center_half;
            if let Some(s) = &silhouette {
                if layer != base + 2 {
                    return;
                }
                // Os quads do corpo e das orelhas vêm retos: dá para cortar no plano da carta.
                let (kx, ky) = (q.basis[0], q.basis[3]);
                let Some((c, size, uv)) = cut([s.at[0] + x, s.at[1] + y], [w * kx, h * ky], s.inner) else { return };
                (x, y, w, h) = (c[0], c[1], size[0] / kx, size[1] / ky);
                let [u0, v0, u1, v1] = q.uv_rect;
                let (du, dv) = (u1 - u0, v1 - v0);
                q = q.kind(QuadKind::Mask).color(s.color).uv([u0 + du * uv[0], v0 + dv * uv[1], u0 + du * uv[2], v0 + dv * uv[3]]);
            }
            q.center_half = [center[0] + a * x + c * y, center[1] + b * x + d * y, w, h];
            let m = if q.basis == [0.0; 4] { IDENTITY } else { q.basis };
            q.basis = [a * m[0] + c * m[1], b * m[0] + d * m[1], a * m[2] + c * m[3], b * m[2] + d * m[3]];
            // No mesmo z da carta: a ordem de chegada já empilha corpo e olhos.
            p.push(if silhouette.is_some() { z } else { layer }, tex, q);
        },
        base,
        place,
        &pose,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meia_volta_mostra_o_verso_e_a_volta_inteira_a_frente() {
        let at = |pitch| Plane::new([0.0, 0.0], 1.0, 0.0, pitch, 1200.0);
        assert!(!at(0.0).unwrap().back);
        assert!(at(PI / 2.0 - 0.001).is_none(), "de perfil");
        assert!(at(-PI).unwrap().back);
        assert!(at(PI).unwrap().back);
        assert!(!at(2.0 * PI).unwrap().back);
        assert_eq!(at(PI).unwrap().xf, [1.0, 0.0, -0.0, 1.0]);
    }

    #[test]
    fn a_estampa_tem_o_meio_livre_e_so_acende_inclinando() {
        let half = [190.0, 270.0];
        for logo in [[81.0, 81.0], [140.0, 70.0], [140.0, 25.0]] {
            let all = stamps(half, logo);
            assert!((4..=60).contains(&all.len()), "{logo:?}: {}", all.len());
            // A fileira de baixo recua para a esquerda.
            let row = |y: f32| all.iter().filter(move |a| (a[1] - y).abs() < 1.0).map(|a| a[0]);
            let low = all.iter().map(|a| a[1]).fold(f32::MIN, f32::max);
            let above = all.iter().map(|a| a[1]).filter(|y| *y < low - 1.0).fold(f32::MIN, f32::max);
            let step = step(half, [logo[0] * STAMP, logo[1] * STAMP])[0];
            assert!(row(low).all(|x| row(above).any(|a| (a - x - SLANT * step).rem_euclid(step).min((x - a + SLANT * step).rem_euclid(step)) < 1.0)));
            assert!(all.iter().all(|at| at[0].abs() >= logo[0] * 1.5 || at[1].abs() >= logo[1] * 1.5), "nada atrás da logo");
        }
        let (at, size, uv) = cut([180.0, 0.0], [40.0, 20.0], [170.0, 250.0]).unwrap();
        assert_eq!((at, size, uv), ([155.0, 0.0], [15.0, 20.0], [0.0, 0.0, 0.375, 1.0]));
        let gold = [1.0, 0.76, 0.28];
        assert!(holo([0.0, 0.0], [0.0, 0.0], gold, 0.3)[3] < 0.05);
        let brightest = (0..40).map(|i| holo([0.0, 0.0], [TILT * (i as f32 / 40.0), TILT * 0.3], gold, 0.3)[3]).fold(0.0, f32::max);
        assert!(brightest > 0.8);
    }

    #[test]
    fn o_reflexo_da_logo_nao_para_enquanto_a_carta_inclina() {
        for dir in [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [-1.0, -1.0]] {
            let at = |i: i32| gloss_slide(dir.map(|d| d * TILT * i as f32 / 20.0));
            assert!((1..=20).all(|i| (at(i) - at(i - 1)).abs() > 0.02), "{dir:?}");
        }
    }

    #[test]
    fn a_carta_que_perde_o_foco_desvira() {
        let mut m = CardMotion::default();
        m.flick(-1.0, 3);
        assert!(m.turned() && m.wants_back(3) && !m.wants_back(4));
        for _ in 0..200 {
            m.step(0.016, false, 3);
        }
        assert!((m.angle(3) + PI).abs() < 0.01);
        for _ in 0..200 {
            m.step(0.016, false, 4);
        }
        assert!(!m.turned() && m.angle(3).abs() < 0.01);
    }

    #[test]
    fn o_giro_anda_quadro_a_quadro_e_o_gato_pisca_no_fim() {
        let mut m = CardMotion::default();
        m.flick(1.0, 0);
        let (mut last, mut arrived, mut blink) = (0.0_f32, None, None);
        for frame in 0..180 {
            m.step(1.0 / 60.0, false, 0);
            let a = m.angle(0);
            assert!((a - last).abs() < 0.45, "salto no quadro {frame}: {last} → {a}");
            last = a;
            if arrived.is_none() && (a - PI).abs() < 0.1 {
                arrived = Some(frame);
            }
            if blink.is_none() && m.eyes() < 0.3 {
                blink = Some(frame);
            }
        }
        let (arrived, blink) = (arrived.expect("chega ao verso"), blink.expect("pisca"));
        println!("giro: {arrived} quadros; piscada no quadro {blink}");
        assert!(blink > arrived && m.eyes() > 0.99);
    }
}
