//! Desenho do gato no `Canvas` do prism-engine: texturas assadas uma vez ([`CatAssets`]) e, por
//! frame, só quads (sem alocação).

use prism_engine::compositor::{
    BlendKind, Canvas, Compositor2D, QuadInstance, QuadKind, TextureId,
};

use crate::motion::{cycle, sample, Affine, Bez, Key};
use crate::pose::{
    CatPose, IntroLayer, HALO_CENTER, HALO_RADIUS, SHADOW_CENTER, SHADOW_HALF, TITLE_ANCHOR,
    TITLE_SIZE, WAVE_RADIUS,
};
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

    /// Cena da entrada como no canvas: 1080 × 840 px numa tela de 1080 px de altura, no centro.
    pub fn intro(viewport: (u32, u32)) -> Self {
        let unit = 3.0 * viewport.1 as f32 / 1080.0;
        // Centro da cena do canvas (viewBox -130 -100 360 280) = (50, 40).
        Self {
            origin: [
                viewport.0 as f32 * 0.5 - 50.0 * unit,
                viewport.1 as f32 * 0.5 - 40.0 * unit,
            ],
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

/// Nome "PrismHub" da entrada, para o app desenhar com o motor de texto (Outfit 700, branco,
/// centrado na âncora, que é a linha de base).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntroTitle {
    pub baseline_center: [f32; 2],
    pub font_px: f32,
    pub opacity: f32,
}

/// Texturas do gato (assadas uma vez por `Compositor2D`).
pub struct CatAssets {
    body: TextureId,
    body_box: [f32; 4],
    ear: TextureId,
    ear_box: [f32; 4],
    glow: TextureId,
    glow_box: [f32; 4],
    ellipse: TextureId,
    halo: TextureId,
}

/// Resolução das texturas nítidas (px por unidade): ~3× a entrada a 1080p, com mips para baixo.
const SHARP_RES: f32 = 8.0;
/// O brilho é desfocado: 2 px por unidade bastam.
const GLOW_RES: f32 = 2.0;
/// Desvio do brilho no canvas (`feGaussianBlur stdDeviation=7`), em unidades.
const GLOW_SIGMA: f32 = 7.0;

impl CatAssets {
    /// Assa as texturas na CPU (alguns ms) e as envia. `None` se a GPU recusar alguma textura.
    pub fn new(
        compositor: &mut Compositor2D,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Self> {
        let body_frame = Frame::new(BODY_BOX, 1.0, SHARP_RES);
        let ear_frame = Frame::new(EAR_BOX, 1.5, SHARP_RES);
        let glow_frame = Frame::new(BODY_BOX, 3.5 * GLOW_SIGMA, GLOW_RES);
        let body = raster::bake_body(&BODY, BODY_BOX, body_frame);
        let ear = raster::bake_ear(&EAR, EAR_BOX, ear_frame, 1.3);
        let silhouette = raster::bake_silhouette(&BODY, &EAR, glow_frame);
        let glow = raster::kawase_blur(&silhouette, &raster::kawase_passes(GLOW_SIGMA * GLOW_RES));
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
        })
    }

    /// Libera as texturas (ao destruir o compositor não é preciso).
    pub fn release(&self, compositor: &mut Compositor2D) {
        for id in [self.body, self.ear, self.glow, self.ellipse, self.halo] {
            compositor.release_texture(id);
        }
    }

    /// Desenha a pose em `z..z+3` (fundo da entrada, brilho, corpo, olhos). Devolve o título da
    /// entrada, quando houver, para o app desenhar o texto em `z + 3`.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        z: u32,
        place: CatPlacement,
        pose: &CatPose,
    ) -> Option<IntroTitle> {
        let screen = place.affine();
        let mut title = None;
        if let Some(layer) = &pose.intro {
            self.draw_intro_back(canvas, z, place, layer);
            title = (layer.title_opacity > 0.0).then(|| IntroTitle {
                baseline_center: place
                    .to_screen([TITLE_ANCHOR[0], TITLE_ANCHOR[1] + layer.title_dy]),
                font_px: TITLE_SIZE * place.unit,
                opacity: layer.title_opacity,
            });
        }
        let body = screen.then_local(pose.body);
        if body.mean_scale() < 1e-3 {
            return title;
        }
        if pose.glow_opacity > 0.0 {
            self.tex(
                canvas,
                z + 1,
                self.glow,
                body,
                self.glow_box,
                [1.0, 1.0, 1.0, pose.glow_opacity],
            );
        }
        self.tex(canvas, z + 2, self.body, body, self.body_box, [1.0; 4]);
        self.tex(canvas, z + 2, self.ear, body, self.ear_box, [1.0; 4]);

        let eye_box = |c: [f32; 2]| {
            [
                c[0] - EYE_HALF[0],
                c[1] - EYE_HALF[1],
                c[0] + EYE_HALF[0],
                c[1] + EYE_HALF[1],
            ]
        };
        let left = screen.then_local(pose.eye_left);
        self.tex(canvas, z + 3, self.ellipse, left, eye_box(EYE_L), EYE_COLOR);
        if pose.eye_right_opacity > 0.0 {
            let right = screen.then_local(pose.eye_right);
            let c = [
                EYE_COLOR[0],
                EYE_COLOR[1],
                EYE_COLOR[2],
                pose.eye_right_opacity,
            ];
            self.tex(canvas, z + 3, self.ellipse, right, eye_box(EYE_R), c);
        }
        if pose.wink_opacity > 0.0 {
            let eyes = screen.then_local(pose.eyes);
            let c = [EYE_COLOR[0], EYE_COLOR[1], EYE_COLOR[2], pose.wink_opacity];
            capsule(canvas, z + 3, eyes, WINK[0], WINK[1], WINK_WIDTH * 0.5, c);
            capsule(canvas, z + 3, eyes, WINK[1], WINK[2], WINK_WIDTH * 0.5, c);
        }
        title
    }

    fn draw_intro_back(
        &self,
        canvas: &mut Canvas,
        z: u32,
        place: CatPlacement,
        layer: &IntroLayer,
    ) {
        let screen = place.affine();
        let u = place.unit;
        if layer.halo_opacity > 0.0 {
            let r = HALO_RADIUS * layer.halo_scale;
            let b = [
                HALO_CENTER[0] - r,
                HALO_CENTER[1] - r,
                HALO_CENTER[0] + r,
                HALO_CENTER[1] + r,
            ];
            self.tex(
                canvas,
                z,
                self.halo,
                screen,
                b,
                [1.0, 1.0, 1.0, layer.halo_opacity],
            );
        }
        // Ondas: traço que não escala (2 e 1,2 px a 1080p).
        for (i, (op, s)) in layer.waves.iter().enumerate() {
            if *op <= 0.0 {
                continue;
            }
            let r = WAVE_RADIUS * s * u;
            let stroke = if i == 0 { 2.0 } else { 1.2 } * u / 3.0;
            let c = place.to_screen(HALO_CENTER);
            let q = QuadInstance::new(c, [r + stroke * 0.5; 2], [1.0, 0.0, 0.0, 1.0], 1.0)
                .radius(r + stroke * 0.5)
                .color([1.0, 1.0, 1.0, 0.0])
                .border(stroke, [1.0, 1.0, 1.0, *op]);
            canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
        }
        // Fragmentos de luz: halo macio + núcleo (o "goo" do canvas).
        for f in layer.fragments.iter().chain(layer.sparks.iter()) {
            if f.opacity <= 0.0 || f.radius <= 0.0 {
                continue;
            }
            let c = place.to_screen(f.center);
            let r = f.radius * u;
            let soft = (r * 0.9).max(1.0);
            let halo = QuadInstance::new(c, [r; 2], [1.0, 0.0, 0.0, 1.0], 1.0)
                .radius(r)
                .color([1.0, 1.0, 1.0, 0.45 * f.opacity])
                .shadow(soft);
            canvas.push(z, BlendKind::Normal, TextureId::WHITE, halo);
            let core = QuadInstance::new(c, [r; 2], [1.0, 0.0, 0.0, 1.0], 1.0)
                .radius(r)
                .color([1.0, 1.0, 1.0, f.opacity]);
            canvas.push(z, BlendKind::Normal, TextureId::WHITE, core);
        }
        if layer.shadow_opacity > 0.0 {
            let (hx, hy) = (SHADOW_HALF[0] * layer.shadow_scale_x, SHADOW_HALF[1]);
            let b = [
                SHADOW_CENTER[0] - hx,
                SHADOW_CENTER[1] - hy,
                SHADOW_CENTER[0] + hx,
                SHADOW_CENTER[1] + hy,
            ];
            self.tex(
                canvas,
                z,
                self.ellipse,
                screen,
                b,
                [1.0, 1.0, 1.0, layer.shadow_opacity],
            );
        }
    }

    /// Textura pré-multiplicada cobrindo `box_units` (unidades do desenho) sob a afim `m`.
    fn tex(
        &self,
        canvas: &mut Canvas,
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
        canvas.push(z, BlendKind::Normal, tex, q);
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
    canvas: &mut Canvas,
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
    canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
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
