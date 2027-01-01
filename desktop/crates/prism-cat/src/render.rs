//! Desenho do gato no `Canvas` da Nivra: texturas assadas uma vez ([`CatAssets`]) e, por
//! frame, só quads (sem alocação).

use nivra::compositor::{
    BlendKind, Canvas, Compositor2D, QuadInstance, QuadKind, TextureId,
};

use crate::motion::{cycle, sample, Affine, Bez, Key};
use crate::pose::CatPose;
use crate::raster::{self, Frame, Image};
use crate::shape::{
    BODY, BODY_BOX, EAR, EAR_BOX, EYE_COLOR, EYE_HALF, EYE_L, EYE_R, WINK, WINK_WIDTH,
};

/// Onde o gato fica na tela: posição do ponto (0, 0) do desenho e px por unidade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatPlacement {
    pub origin: [f32; 2],
    pub unit: f32,
}

impl CatPlacement {
    /// Gato com `height` px de altura (corpo), centrado em `center`.
    pub fn centered(center: [f32; 2], height: f32) -> Self {
        let unit = height / 100.0;
        Self {
            origin: [center[0] - 50.0 * unit, center[1] - 50.0 * unit],
            unit,
        }
    }

    /// Tamanho do carregamento do canvas (1,8 px por unidade a 1080p), centrado em `center`.
    pub fn loading(center: [f32; 2], viewport_h: u32) -> Self {
        Self::centered(center, 180.0 * viewport_h as f32 / 1080.0)
    }

    /// Tamanho do guia do tutorial do canvas (2,5 px por unidade a 1080p).
    pub fn guide(center: [f32; 2], viewport_h: u32) -> Self {
        Self::centered(center, 250.0 * viewport_h as f32 / 1080.0)
    }

    pub fn affine(&self) -> Affine {
        Affine {
            a: self.unit,
            b: 0.0,
            c: 0.0,
            d: self.unit,
            e: self.origin[0],
            f: self.origin[1],
        }
    }

    pub fn to_screen(&self, p: [f32; 2]) -> [f32; 2] {
        [
            self.origin[0] + p[0] * self.unit,
            self.origin[1] + p[1] * self.unit,
        ]
    }

    pub fn to_units(&self, p: [f32; 2]) -> [f32; 2] {
        let u = self.unit.max(1e-6);
        [(p[0] - self.origin[0]) / u, (p[1] - self.origin[1]) / u]
    }
}

/// Texturas do gato (assadas uma vez por `Compositor2D`).
#[derive(Clone)]
pub struct CatAssets {
    body: TextureId,
    body_box: [f32; 4],
    ear: TextureId,
    ear_box: [f32; 4],
    glow: TextureId,
    glow_box: [f32; 4],
    ellipse: TextureId,
    halo: TextureId,
    blob: TextureId,
    gloss: TextureId,
    gloss_box: [f32; 4],
}

/// Inclinação do reflexo que passa pela logo e pelo gato no verso das cartas (px na horizontal
/// por px na vertical).
pub const GLOSS_SLANT: f32 = 0.45;
/// A silhueta do reflexo é só máscara de luz: 3 px por unidade, sem mips (o reflexo passa da
/// figura, e nos mips a beirada deixaria de ser transparente).
const GLOSS_RES: f32 = 3.0;

/// Resolução das texturas nítidas (px por unidade), com mips para baixo. Até 1440p o gato não passa de
/// 1000 px de altura, e a de 10 é o primeiro mip da de 20: a mesma imagem com um quarto da memória.
fn sharp_res(output_height: u32) -> f32 {
    if output_height > 1440 { 20.0 } else { 10.0 }
}
/// O brilho é desfocado: 2 px por unidade bastam.
const GLOW_RES: f32 = 2.0;
/// Desvio do brilho no canvas (`feGaussianBlur stdDeviation=7`), em unidades.
const GLOW_SIGMA: f32 = 7.0;

impl CatAssets {
    /// Assa as texturas na CPU (alguns ms) e as envia, para uma saída de `output_height` px. `None` se a GPU recusar alguma textura.
    pub fn new(
        compositor: &mut Compositor2D,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output_height: u32,
    ) -> Option<Self> {
        let res = sharp_res(output_height);
        let body_frame = Frame::new(BODY_BOX, 1.0, res);
        let ear_frame = Frame::new(EAR_BOX, 1.5, res);
        let glow_frame = Frame::new(BODY_BOX, 3.5 * GLOW_SIGMA, GLOW_RES);
        let body_poly = raster::smooth_polygon(&BODY, 8);
        let ear_poly = raster::smooth_polygon(&EAR, 8);
        let mid = (BODY_BOX[1] + BODY_BOX[3]) * 0.5;
        let reach = (BODY_BOX[3] - BODY_BOX[1]) * 0.5 * GLOSS_SLANT;
        let gloss_frame = Frame::new([BODY_BOX[0] - reach, BODY_BOX[1], BODY_BOX[2] + reach, BODY_BOX[3]], 1.0, GLOSS_RES);
        let shear = |poly: &[[f32; 2]]| poly.iter().map(|p| [p[0] + GLOSS_SLANT * (p[1] - mid), p[1]]).collect::<Vec<_>>();
        // Em paralelo: o PrismHub refaz as texturas a cada vez que acorda, e isso entra no tempo
        // de abrir a sobreposição.
        let (body, ear, glow, gloss) = std::thread::scope(|t| {
            let gloss = t.spawn(|| raster::bake_silhouette(&shear(&body_poly), &shear(&ear_poly), gloss_frame));
            let body = t.spawn(|| raster::bake_body(&body_poly, BODY_BOX, body_frame));
            let ear = t.spawn(|| raster::bake_ear(&ear_poly, EAR_BOX, ear_frame, 1.3));
            let silhouette = raster::bake_silhouette(&body_poly, &ear_poly, glow_frame);
            let glow = raster::kawase_blur(&silhouette, &raster::kawase_passes(GLOW_SIGMA * GLOW_RES));
            (body.join(), ear.join(), glow, gloss.join())
        });
        let (body, ear, gloss) = (body.ok()?, ear.ok()?, gloss.ok()?);
        let mut upload = |img: &Image, mipped: bool| {
            let rgba = img.to_rgba8();
            if mipped {
                compositor.create_texture_rgba_mipped(device, queue, img.width, img.height, &rgba)
            } else {
                compositor.create_texture_rgba(device, queue, img.width, img.height, &rgba)
            }
        };
        Some(Self {
            body: upload(&body, true)?,
            body_box: body_frame.covered(),
            ear: upload(&ear, true)?,
            ear_box: ear_frame.covered(),
            glow: upload(&glow, false)?,
            glow_box: glow_frame.covered(),
            ellipse: upload(&raster::bake_ellipse(128), true)?,
            halo: upload(&raster::bake_halo(256), false)?,
            blob: upload(&raster::bake_gaussian(128), false)?,
            gloss: upload(&gloss, false)?,
            gloss_box: gloss_frame.covered(),
        })
    }

    /// Libera as texturas (ao destruir o compositor não é preciso).
    pub fn release(&self, compositor: &mut Compositor2D) {
        for id in [
            self.body,
            self.ear,
            self.glow,
            self.ellipse,
            self.halo,
            self.blob,
            self.gloss,
        ] {
            compositor.release_texture(id);
        }
    }

    /// Silhueta inclinada do gato parado, para o reflexo: a textura, o centro (px, a partir do
    /// centro do gato em `place`) e o meio tamanho. Vai na base cisalhada por [`GLOSS_SLANT`].
    pub fn gloss(&self, place: CatPlacement) -> (TextureId, [f32; 2], [f32; 2]) {
        let [x0, y0, x1, y1] = self.gloss_box;
        let u = place.unit;
        (self.gloss, [((x0 + x1) * 0.5 - 50.0) * u, ((y0 + y1) * 0.5 - 50.0) * u], [(x1 - x0) * 0.5 * u, (y1 - y0) * 0.5 * u])
    }

    /// Desenha a pose em `z..=z+3` (halo, brilho, corpo, olhos).
    pub fn draw(&self, canvas: &mut Canvas, z: u32, place: CatPlacement, pose: &CatPose) {
        self.draw_to(&mut |z, tex, q| canvas.push(z, BlendKind::Normal, tex, q), z, place, pose);
    }

    /// Como `draw`, entregando cada quad a `out`: quem chama pode pô-lo em outro plano.
    pub fn draw_to(&self, out: &mut dyn FnMut(u32, TextureId, QuadInstance), z: u32, place: CatPlacement, pose: &CatPose) {
        let screen = place.affine();
        let body = screen.then_local(pose.body);
        let o = pose.opacity.clamp(0.0, 1.0);
        if body.mean_scale() < 1e-3 || o <= 0.0 {
            return;
        }
        if pose.halo_opacity > 0.0 {
            // Halo da cabeça: 1,9× o corpo, centrado no rosto.
            let c = pose.body.apply([50.0, 58.0]);
            let r = 95.0 * pose.body.mean_scale();
            let b = [c[0] - r, c[1] - r, c[0] + r, c[1] + r];
            self.tex(
                out,
                z,
                self.halo,
                screen,
                b,
                [1.0, 1.0, 1.0, pose.halo_opacity * o],
            );
        }
        if pose.glow_opacity > 0.0 {
            self.tex(
                out,
                z + 1,
                self.glow,
                body,
                self.glow_box,
                [1.0, 1.0, 1.0, pose.glow_opacity * o],
            );
        }
        self.tex(
            out,
            z + 2,
            self.body,
            body,
            self.body_box,
            [1.0, 1.0, 1.0, o],
        );
        self.tex(
            out,
            z + 2,
            self.ear,
            body,
            self.ear_box,
            [1.0, 1.0, 1.0, o],
        );

        let eye_box = |c: [f32; 2]| {
            [
                c[0] - EYE_HALF[0],
                c[1] - EYE_HALF[1],
                c[0] + EYE_HALF[0],
                c[1] + EYE_HALF[1],
            ]
        };
        let left = screen.then_local(pose.eye_left);
        self.tex(
            out,
            z + 3,
            self.ellipse,
            left,
            eye_box(EYE_L),
            [EYE_COLOR[0], EYE_COLOR[1], EYE_COLOR[2], o],
        );
        if pose.eye_right_opacity > 0.0 {
            let right = screen.then_local(pose.eye_right);
            let c = [
                EYE_COLOR[0],
                EYE_COLOR[1],
                EYE_COLOR[2],
                pose.eye_right_opacity * o,
            ];
            self.tex(out, z + 3, self.ellipse, right, eye_box(EYE_R), c);
        }
        if pose.wink_opacity > 0.0 {
            let eyes = screen.then_local(pose.eyes);
            let c = [
                EYE_COLOR[0],
                EYE_COLOR[1],
                EYE_COLOR[2],
                pose.wink_opacity * o,
            ];
            capsule(out, z + 3, eyes, WINK[0], WINK[1], WINK_WIDTH * 0.5, c);
            capsule(out, z + 3, eyes, WINK[1], WINK[2], WINK_WIDTH * 0.5, c);
        }
    }

    /// Luz macia (gaussiana) somada à cena: centro e desvios em px, girada `angle` rad.
    pub fn light(
        &self,
        canvas: &mut Canvas,
        z: u32,
        center: [f32; 2],
        sigma: [f32; 2],
        angle: f32,
        rgb: [f32; 3],
        strength: f32,
    ) {
        if strength <= 0.0 || sigma[0] <= 0.0 || sigma[1] <= 0.0 {
            return;
        }
        let (c, s) = (angle.cos(), angle.sin());
        // A textura cobre ±3σ.
        let half = [3.0 * sigma[0], 3.0 * sigma[1]];
        let q = QuadInstance::new(center, half, [c, s, -s, c], 1.0)
            .kind(QuadKind::Texture)
            .color([rgb[0], rgb[1], rgb[2], strength.min(1.0)]);
        canvas.push(z, BlendKind::Plus, self.blob, q);
    }

    /// Anel de luz (onda) centrado em `center`, raio e traço em px.
    pub fn ring(
        canvas: &mut Canvas,
        z: u32,
        center: [f32; 2],
        radius: f32,
        stroke: f32,
        opacity: f32,
    ) {
        if opacity <= 0.0 || radius <= 0.0 {
            return;
        }
        let r = radius + stroke * 0.5;
        let q = QuadInstance::new(center, [r; 2], [1.0, 0.0, 0.0, 1.0], 1.0)
            .radius(r)
            .color([1.0, 1.0, 1.0, 0.0])
            .border(stroke, [1.0, 1.0, 1.0, opacity]);
        canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }

    /// Textura pré-multiplicada cobrindo `box_units` (unidades do desenho) sob a afim `m`.
    fn tex(
        &self,
        out: &mut dyn FnMut(u32, TextureId, QuadInstance),
        z: u32,
        tex: TextureId,
        m: Affine,
        box_units: [f32; 4],
        color: [f32; 4],
    ) {
        let center = [
            (box_units[0] + box_units[2]) * 0.5,
            (box_units[1] + box_units[3]) * 0.5,
        ];
        let half = [
            (box_units[2] - box_units[0]) * 0.5,
            (box_units[3] - box_units[1]) * 0.5,
        ];
        let q = QuadInstance::new(m.apply(center), half, m.basis(), m.mean_scale())
            .kind(QuadKind::Texture)
            .color(color);
        out(z, tex, q);
    }

    /// O ponto (px de tela) está sobre o gato? Para o toque que faz ele pular.
    pub fn hit(place: CatPlacement, pose: &CatPose, point: [f32; 2]) -> bool {
        let m = place.affine().then_local(pose.body);
        let Some(inv) = m.inverse() else {
            return false;
        };
        let p = inv.apply(point);
        p[0] >= BODY_BOX[0] && p[0] <= BODY_BOX[2] && p[1] >= BODY_BOX[1] && p[1] <= BODY_BOX[3]
    }
}

/// Traço com pontas redondas de `a` a `b` (unidades), meia espessura `r`.
fn capsule(
    out: &mut dyn FnMut(u32, TextureId, QuadInstance),
    z: u32,
    m: Affine,
    a: [f32; 2],
    b: [f32; 2],
    r: f32,
    color: [f32; 4],
) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt().max(1e-4);
    let (cos, sin) = (dx / len, dy / len);
    let local = m.then_local(Affine {
        a: cos,
        b: sin,
        c: -sin,
        d: cos,
        e: 0.0,
        f: 0.0,
    });
    let center = m.apply([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]);
    let q = QuadInstance::new(
        center,
        [len * 0.5 + r, r],
        local.basis(),
        local.mean_scale(),
    )
    .radius(r)
    .color(color);
    out(z, TextureId::WHITE, q);
}

// ───────────────────────── Grade 3×3 de luzes (carregamento) ─────────────────────────

const LIGHT: [Key<f32>; 3] = [
    crate::motion::k(0.0, 0.1),
    crate::motion::k(0.4, 1.0),
    crate::motion::k(1.0, 0.1),
];
const LIGHT_EASE: Bez = Bez(0.05, 0.7, 0.1, 1.0);
const LIGHT_SECS: f32 = 2.43;
/// Atraso (s, negativo adianta) de cada luz, linha a linha: acende em ondas.
const LIGHT_DELAYS: [f32; 9] = [0.0, -1.35, -0.54, -1.89, -1.08, -2.16, -0.27, -1.62, -0.81];

/// Grade 3×3 de luzes sob o gato no carregamento (56 px a 1080p).
pub fn draw_loading_grid(
    canvas: &mut Canvas,
    z: u32,
    center: [f32; 2],
    size_px: f32,
    t: f32,
    reduced_motion: bool,
) {
    let s = size_px / 100.0;
    for (i, delay) in LIGHT_DELAYS.iter().enumerate() {
        let (col, row) = ((i % 3) as f32, (i / 3) as f32);
        let c = [
            center[0] + (20.0 + 30.0 * col - 50.0) * s,
            center[1] + (20.0 + 30.0 * row - 50.0) * s,
        ];
        let op = if reduced_motion {
            0.6
        } else {
            cycle(t, LIGHT_SECS, *delay)
                .and_then(|p| sample(&LIGHT, LIGHT_EASE, p))
                .unwrap_or(0.1)
        };
        let q = QuadInstance::new(c, [9.0 * s; 2], [1.0, 0.0, 0.0, 1.0], 1.0)
            .radius(6.0 * s)
            .color([1.0, 1.0, 1.0, op]);
        canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }
}
