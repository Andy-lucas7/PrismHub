//! A caixa 3D da Estante: o retângulo arredondado da capa extrudado até o verso (capa na frente,
//! lombada à esquerda, contracapa atrás), fechado e em perspectiva. A curva dos cantos segue por
//! toda a espessura em tiras planas; vista de frente, a lombada tem cantos retos. Cada face é um plano, e a GPU interpola imagem e texto com
//! correção de perspectiva (`QuadInstance::perspective` da Nivra), sem malha nem z-buffer: a caixa
//! é convexa, então basta não desenhar as faces de costas. Em foco a frente fica reta e a lombada
//! aparece pela projeção oblíqua de sempre (o fundo puxado para a esquerda e para baixo), somada à
//! perspectiva. O mesmo modelo existe no Android
//! (`GameCase.kt`).

use nivra::compositor::{GradientKind, QuadInstance, QuadKind};
use nivra::geom::cover_uv;
use nivra::Need;
use prism_library::Game;

use super::library::{card_label, placeholder};
use super::paint::{Font, Painter, Rect, DISPLAY};
use super::{cover_art, is_image, wide_art};

/// Quanto o fundo da caixa em foco aparece à esquerda e embaixo da frente (px do canvas).
pub(super) const DEPTH_X: f32 = 52.0;
pub(super) const DEPTH_Y: f32 = 12.0;
/// Micro curva dos cantos da capa (px do canvas); a mesma curva segue pela espessura.
const RADIUS: f32 = 9.0;
/// Tiras planas por canto: com 9 px de raio o desvio do arco fica abaixo de 0,1 px.
const ARC: usize = 3;
/// Distância da câmera (px do canvas). Longe o bastante para as lombadas das pontas não se
/// abrirem demais.
const CAMERA: f32 = 6000.0;

const FACING_YAW: f32 = std::f32::consts::FRAC_PI_2;

/// Onde e como a caixa está neste quadro (px de tela).
pub(super) struct Pose {
    /// Centro da caixa na tela.
    pub center: [f32; 2],
    /// Largura, altura e espessura.
    pub size: [f32; 3],
    /// 0 = só a lombada de frente (na prateleira); 1 = em foco.
    pub open: f32,
    /// 0 = capa; 1 = contracapa.
    pub flip: f32,
    /// Balanço com o analógico: (guinada, arfagem) em rad.
    pub tilt: [f32; 2],
    /// Ponto de fuga.
    pub vanish: [f32; 2],
    /// px de tela por px do canvas.
    pub u: f32,
}

impl Pose {
    fn yaw(&self) -> f32 {
        FACING_YAW * (1.0 - self.open) + std::f32::consts::PI * self.flip + self.tilt[0]
    }
}

/// Uma face projetada: transforma coordenadas locais da face (origem no centro, x para a direita e
/// y para baixo de quem olha) em tela.
#[derive(Clone, Copy)]
struct Face {
    pivot: [f32; 2],
    /// Base [ux, uy, vx, vy].
    b: [f32; 4],
    /// Profundidade relativa por px local.
    k: [f32; 2],
    half: [f32; 2],
    /// Quanto a face está virada para a câmera (1 = de frente), para a luz.
    facing: f32,
}

impl Face {
    fn det(&self) -> f32 {
        self.b[0] * self.b[3] - self.b[2] * self.b[1]
    }

    /// Posição do ponto local na base afim (é a que os desenhos recebem; a perspectiva entra no
    /// `persp` do pincel).
    fn at(&self, l: [f32; 2]) -> [f32; 2] {
        [self.pivot[0] + self.b[0] * l[0] + self.b[2] * l[1], self.pivot[1] + self.b[1] * l[0] + self.b[3] * l[1]]
    }

    /// Posição na tela já com a perspectiva.
    fn project(&self, l: [f32; 2]) -> [f32; 2] {
        let w = 1.0 + self.k[0] * l[0] + self.k[1] * l[1];
        [
            self.pivot[0] + (self.b[0] * l[0] + self.b[2] * l[1]) / w,
            self.pivot[1] + (self.b[1] * l[0] + self.b[3] * l[1]) / w,
        ]
    }

    /// Tudo o que for desenhado com a base `b` daqui em diante cai neste plano.
    fn begin(&self, p: &mut Painter<'_>) {
        let (b, det) = (self.b, self.det());
        // O pincel quer a profundidade por px de tela: kv = B⁻ᵀ·k.
        let kv = [(b[3] * self.k[0] - b[1] * self.k[1]) / det, (b[0] * self.k[1] - b[2] * self.k[0]) / det];
        p.persp = Some((kv, self.pivot));
    }

    /// Quanto sobra da cor depois de escurecida pelo ângulo (a luz vem da câmera).
    fn light(&self, extra: f32) -> f32 {
        1.0 - (0.45 * (1.0 - self.facing) + extra).clamp(0.0, 0.85)
    }

    /// Véu escuro por cima de uma face já desenhada.
    fn shade(&self, p: &mut Painter<'_>, z: u32, radius: f32, extra: f32) {
        let a = 1.0 - self.light(extra);
        p.rect_xf(z, self.pivot, self.half, self.b, radius, [0.0, 0.0, 0.0, a]);
    }
}

/// As seis faces, na ordem: frente, lombada (esquerda), direita, atrás, cima, baixo.
const FRONT: usize = 0;
const SPINE: usize = 1;
const RIGHT: usize = 2;
const BACK: usize = 3;
const TOP: usize = 4;
const BOTTOM: usize = 5;

/// Projeta um plano da caixa (`None` = de costas).
struct Lens {
    sin: f32,
    cos: f32,
    /// Seno e cosseno da arfagem, aplicada depois da guinada.
    pitch: (f32, f32),
    near: f32,
    shear: [f32; 2],
    cam: f32,
    world: [f32; 2],
    vanish: [f32; 2],
}

impl Lens {
    fn new(pose: &Pose) -> Self {
        let [w, _, d] = pose.size;
        let (sin, cos) = pose.yaw().sin_cos();
        // A parte mais próxima da caixa fica no plano da tela: a face principal sai no tamanho exato.
        let near = sin.abs() * w * 0.5 + cos.abs() * d * 0.5;
        // Oblíqua: cada px de profundidade anda para a esquerda e para baixo.
        let k = if d > 0.0 { pose.u / d * pose.open } else { 0.0 };
        let world = [pose.center[0] - pose.vanish[0], pose.center[1] - pose.vanish[1]];
        Self { sin, cos, pitch: pose.tilt[1].sin_cos(), near, shear: [-DEPTH_X * k, DEPTH_Y * k], cam: CAMERA * pose.u, world, vanish: pose.vanish }
    }

    /// Plano de centro `o`, eixos `u` e `v` e meio tamanho `half`, no espaço da caixa.
    fn plane(&self, o: [f32; 3], u: [f32; 3], v: [f32; 3], half: [f32; 2]) -> Option<Face> {
        let (sa, ca) = self.pitch;
        let rot = |[x, y, z]: [f32; 3]| {
            let (x, z) = (x * self.cos - z * self.sin, x * self.sin + z * self.cos);
            [x, y * ca - z * sa, y * sa + z * ca]
        };
        let shear = |[x, y, z]: [f32; 3]| [x + self.shear[0] * z, y + self.shear[1] * z, z];
        let (o, u, v) = (rot(o), rot(u), rot(v));
        // z da normal (u×v aponta para dentro da caixa: para o fundo, na face virada para nós).
        let facing = (u[0] * v[1] - u[1] * v[0]).clamp(0.0, 1.0);
        let o = shear([o[0], o[1], o[2] + self.near]);
        let (u, v) = (shear(u), shear(v));
        let o = [o[0] + self.world[0], o[1] + self.world[1], o[2]];
        let w0 = (self.cam + o[2]) / self.cam;
        let s = [o[0] / w0, o[1] / w0];
        let k = [u[2] / (self.cam + o[2]), v[2] / (self.cam + o[2])];
        let b = [u[0] / w0 - s[0] * k[0], u[1] / w0 - s[1] * k[0], v[0] / w0 - s[0] * k[1], v[1] / w0 - s[1] * k[1]];
        let f = Face { pivot: [self.vanish[0] + s[0], self.vanish[1] + s[1]], b, k, half, facing };
        // De costas (base espelhada) ou fina demais para aparecer (menos de meio px).
        (f.det() * half[0].min(half[1]) > 0.25).then_some(f)
    }
}

/// Raio dos cantos desta caixa (px de tela).
fn corner(pose: &Pose) -> f32 {
    (RADIUS * pose.u).min(pose.size[0].min(pose.size[1]) * 0.5)
}

/// Projeta as faces planas visíveis (`None` = de costas). Capa e contracapa são o retângulo
/// inteiro (arredondado no desenho); os lados param onde a curva começa.
fn faces(pose: &Pose) -> [Option<Face>; 6] {
    let [w, h, d] = pose.size;
    let (hw, hh, hd, r) = (w * 0.5, h * 0.5, d * 0.5, corner(pose));
    let l = Lens::new(pose);
    [
        l.plane([0.0, 0.0, -hd], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [hw, hh]),
        l.plane([-hw, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [hd, hh - r]),
        l.plane([hw, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [hd, hh - r]),
        l.plane([0.0, 0.0, hd], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [hw, hh]),
        l.plane([0.0, -hh, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [hw - r, hd]),
        l.plane([0.0, hh, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [hw - r, hd]),
    ]
}

/// Uma tira da curva de um canto, do lado da lombada ou da direita.
struct Edge {
    face: Face,
    side: usize,
    /// Trecho da altura da caixa que a tira cobre (de cima para baixo).
    y: [f32; 2],
    /// A mesma tira com uma sobra nas pontas, desenhada por baixo para o antialias das emendas
    /// não deixar fresta.
    under: Face,
    under_y: [f32; 2],
}

/// As tiras visíveis dos quatro cantos: cada quarto de círculo vai da face de cima ou de baixo até
/// o lado, extrudado pela espessura.
fn edges(pose: &Pose) -> impl Iterator<Item = Edge> {
    let [w, h, d] = pose.size;
    let (hw, hh, hd, r) = (w * 0.5, h * 0.5, d * 0.5, corner(pose));
    let (l, u_px) = (Lens::new(pose), pose.u);
    [(SPINE, -1.0, -1.0), (SPINE, -1.0, 1.0), (RIGHT, 1.0, -1.0), (RIGHT, 1.0, 1.0)].into_iter().flat_map(move |(side, sx, sy): (usize, f32, f32)| {
        (0..ARC).map(move |i| (side, sx, sy, i))
    })
    .filter_map(move |(side, sx, sy, i)| {
        let at = |i: usize| {
            let (s, c) = (i as f32 / ARC as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            [sx * (hw - r + r * c), sy * (hh - r + r * s)]
        };
        // Sempre de cima para baixo, como o eixo y das faces.
        let (a, b) = if sy < 0.0 { (at(i + 1), at(i)) } else { (at(i), at(i + 1)) };
        // Nos cantos de cima o arco é percorrido do topo para o lado.
        let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len <= 0.0 {
            return None;
        }
        let v = [dx / len, dy / len, 0.0];
        let u = [0.0, 0.0, sx];
        let face = l.plane([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, 0.0], u, v, [hd, len * 0.5])?;
        // 1,2 px de tela: num plano quase de perfil isso são vários px locais.
        let lap = 1.2 * u_px / face.b[2].hypot(face.b[3]).max(0.2);
        let under = Face { half: [hd, len * 0.5 + lap], ..face };
        Some(Edge { face, side, y: [a[1], b[1]], under, under_y: [a[1] - v[1] * lap, b[1] + v[1] * lap] })
    })
}

/// Caixa envolvente na tela (para o clique).
fn bounds<'a>(faces: impl Iterator<Item = &'a Face>) -> Rect {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for f in faces {
        for c in [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]] {
            let q = f.project([c[0] * f.half[0], c[1] * f.half[1]]);
            lo = [lo[0].min(q[0]), lo[1].min(q[1])];
            hi = [hi[0].max(q[0]), hi[1].max(q[1])];
        }
    }
    Rect::new(lo[0], lo[1], (hi[0] - lo[0]).max(0.0), (hi[1] - lo[1]).max(0.0))
}

/// Arte sem logo para a contracapa e os lados: o hero; sem ele, o que houver (o desfoque esconde o
/// logo impresso).
fn blurred_art(g: &Game) -> Option<std::path::PathBuf> {
    wide_art(g).map(|p| crate::ui::baked::blur_path(&p))
}

/// Face lisa com a arte desfocada sobre a cor do jogo.
fn blurred_face(p: &mut Painter<'_>, z: u32, f: &Face, art: Option<&std::path::Path>, base: [f32; 3], radius: f32, dim: f32) {
    f.begin(p);
    p.rect_xf(z, f.pivot, f.half, f.b, radius, [base[0], base[1], base[2], 1.0]);
    if let Some(a) = art {
        p.image_cover_xf(z, a, f.pivot, f.half, f.b, radius, [1.0; 4]);
    }
    f.shade(p, z, radius, dim);
    p.end_card();
}

/// As tiras de um lado: primeiro todas com a sobra, depois todas no tamanho exato por cima. A
/// segunda passada é opaca, então da primeira só restam os pixels das emendas.
fn strips(edges: &[Edge], side: usize) -> impl Iterator<Item = (&Face, [f32; 2])> {
    let of = move || edges.iter().filter(move |e| e.side == side);
    of().map(|e| (&e.under, e.under_y)).chain(of().map(|e| (&e.face, e.y)))
}

/// A fatia da arte desfocada que cabe a uma tira do lado direito. A luz entra na própria cor: um
/// véu por cima somaria duas vezes nas emendas.
fn blurred_strip(p: &mut Painter<'_>, z: u32, f: &Face, art: Option<&std::path::Path>, base: [f32; 3], y: [f32; 2], height: f32, light: f32) {
    // A cor só sem arte: por baixo dela vazaria no antialias de cada emenda.
    let Some(img) = art.and_then(|a| p.image(a)) else {
        p.rect_xf(z, f.pivot, f.half, f.b, 0.0, [base[0] * light, base[1] * light, base[2] * light, 1.0]);
        return;
    };
    let uv = cover_uv((img.w as f32, img.h as f32), (f.half[0] * 2.0, height), (0.5, 0.5));
    let along = |y: f32| uv[1] + (uv[3] - uv[1]) * (0.5 + y / height);
    let q = QuadInstance::new(f.pivot, f.half, f.b, 1.0).kind(QuadKind::Texture).uv([uv[0], along(y[0]), uv[2], along(y[1])]).color([light, light, light, 1.0]);
    p.push(z, img.id, q);
}

/// Sombra em três camadas: a de ambiente (larga e fraca), a projetada e a de contato com a
/// prateleira (fina e escura), que é o que assenta a caixa no chão. Cresce quando ela sai do lugar.
fn shadow(p: &mut Painter<'_>, z: u32, area: Rect, pose: &Pose) {
    let (u, open) = (pose.u, pose.open);
    let lift = (std::f32::consts::PI * pose.flip.clamp(0.0, 1.0)).sin();
    let body = Rect::new(area.x + 4.0 * u, area.y + 8.0 * u, area.w - 8.0 * u, area.h - 10.0 * u);
    p.shadow(z, body, 12.0 * u, (34.0 + 38.0 * open) * u, (18.0 + 22.0 * open + 10.0 * lift) * u, [0.0, 0.0, 0.0, 0.34 + 0.12 * open]);
    p.shadow(z, body, 10.0 * u, (12.0 + 8.0 * open) * u, (8.0 + 6.0 * open) * u, [0.0, 0.0, 0.0, 0.38]);
    let contact = Rect::new(area.x - 2.0 * u, area.bottom() - 8.0 * u, area.w + 4.0 * u, 10.0 * u);
    p.shadow(z, contact, 5.0 * u, 9.0 * u, 3.0 * u, [0.0, 0.0, 0.0, 0.6 * (1.0 - 0.45 * lift)]);
}

/// Cor da caixa, tirada da capa: decodificar a capa custava quadros inteiros ao abrir a Estante.
fn base_color(cover: &std::path::Path) -> Option<[f32; 3]> {
    static COLORS: crate::ui::later::Later<std::path::PathBuf, [f32; 3]> = crate::ui::later::Later::new();
    COLORS.get(cover, |c| prism_library::art::base_color(c))
}

/// Desenha a caixa em `z` e devolve a área dela na tela. `slot` separa as texturas de texto.
pub(super) fn draw(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, pose: &Pose) -> Rect {
    let u = pose.u;
    let faces = faces(pose);
    let edges: Vec<Edge> = edges(pose).collect();
    let area = bounds(faces.iter().flatten().chain(edges.iter().map(|e| &e.face)));
    let cover = cover_art(g);
    let base = cover.as_deref().and_then(base_color).unwrap_or([0.12, 0.12, 0.16]);
    let blur = blurred_art(g);
    let radius = corner(pose);
    shadow(p, z, area, pose);

    // Lados desfocados primeiro; frente, contracapa e lombada por cima (cobrem as emendas).
    for i in [TOP, BOTTOM, RIGHT] {
        if let Some(f) = &faces[i] {
            blurred_face(p, z, f, blur.as_deref(), base, 0.0, 0.3);
        }
    }
    for (f, y) in strips(&edges, RIGHT) {
        f.begin(p);
        blurred_strip(p, z, f, blur.as_deref(), base, y, pose.size[1], f.light(0.3));
        p.end_card();
    }
    if let Some(f) = &faces[BACK] {
        // De lado, na prateleira, a contracapa é só o borrão: a ficha só entra quando ela vira.
        if pose.flip > 0.01 {
            back(p, z, slot, g, f, blur.as_deref(), base, u);
        } else {
            blurred_face(p, z, f, blur.as_deref(), base, radius, 0.3);
        }
    }
    // A lombada dá a volta nos cantos: a arte continua pelas tiras, e de frente os cantos são retos.
    let wide = wide_art(g);
    let height = pose.size[1];
    for (f, y) in strips(&edges, SPINE) {
        f.begin(p);
        spine_skin(p, z, f, wide.as_deref(), base, y, height, f.light(0.0));
        p.end_card();
    }
    if let Some(f) = &faces[SPINE] {
        let flat = height * 0.5 - radius;
        spine(p, z, slot, g, f, wide.as_deref(), base, [-flat, flat], height, u);
    }
    if let Some(f) = &faces[FRONT] {
        front(p, z, slot, g, f, cover.as_deref(), u);
    }
    area
}

/// Frente: a capa de sempre, com a logo por cima quando a capa é limpa.
fn front(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, f: &Face, cover: Option<&std::path::Path>, u: f32) {
    let r = RADIUS * u;
    f.begin(p);
    p.rect_xf(z, f.pivot, f.half, f.b, r, [0.09, 0.09, 0.11, 1.0]);
    let drawn = cover.is_some_and(|c| p.image_cover_xf(z, c, f.pivot, f.half, f.b, r, [1.0; 4]));
    if !drawn {
        placeholder(p, z, &format!("hh.c.{slot}"), g, f.pivot, f.half, f.b, r, 1.0, u);
    } else {
        card_label(p, z, &format!("hh.l.{slot}"), g, f.pivot, f.half, f.b, r, 1.0, u * 0.8);
    }
    super::library::fetching(p, z, slot, g, f.pivot, f.half, f.b, r, 1.0, u, false);
    f.shade(p, z + 1, r, 0.0);
    // Fio claro na borda.
    p.stroke_xf(z + 1, f.pivot, f.half, f.b, r, 1.5 * u, 0.0, [1.0, 1.0, 1.0, 0.4]);
    p.end_card();
}

/// O plástico da lombada entre as alturas `y` de uma caixa de altura `height`: a cor do jogo, a
/// fatia correspondente da arte larga deitada e o volume, já escurecidos por `light`.
fn spine_skin(p: &mut Painter<'_>, z: u32, f: &Face, art: Option<&std::path::Path>, base: [f32; 3], y: [f32; 2], height: f32, light: f32) {
    // A cor só sem arte: por baixo dela vazaria no antialias de cada emenda.
    if let Some(img) = art.and_then(|a| p.image_for(a, Need::Cover(height, f.half[0] * 2.0))) {
        // Base girada -90°: o x do desenho sobe pela lombada.
        let turned = [-f.b[2], -f.b[3], f.b[0], f.b[1]];
        let uv = cover_uv((img.w as f32, img.h as f32), (height, f.half[0] * 2.0), (0.5, 0.5));
        let along = |y: f32| uv[0] + (uv[2] - uv[0]) * (0.5 - y / height);
        let q = QuadInstance::new(f.pivot, [f.half[1], f.half[0]], turned, 1.0).kind(QuadKind::Texture).uv([along(y[1]), uv[1], along(y[0]), uv[3]]).color([light, light, light, 1.0]);
        p.push(z, img.id, q);
    } else {
        let k = 0.7 * light;
        p.rect_xf(z, f.pivot, f.half, f.b, 0.0, [base[0] * k, base[1] * k, base[2] * k, 1.0]);
    }
    p.gradient_xf(z, f.pivot, f.half, f.b, 0.0, GradientKind::Linear, [light, light, light, 0.14], [0.0, 0.0, 0.0, 0.5], [1.0, 0.0]);
}

/// Lombada de frente: a arte, o ícone do console no alto e a logo (ou o nome) de baixo para cima.
fn spine(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, f: &Face, art: Option<&std::path::Path>, base: [f32; 3], y: [f32; 2], height: f32, u: f32) {
    let [hw, hh] = f.half;
    f.begin(p);
    spine_skin(p, z, f, art, base, y, height, 1.0);
    let turned = [-f.b[2], -f.b[3], f.b[0], f.b[1]];
    let mut top = hh - 16.0 * u;
    if g.platform.key() != "pc" {
        if let Some(ic) = crate::ui::consoles::logo(g.platform.key()) {
            let ih = 22.0 * u;
            p.image_contain_xf(z, &ic, f.at([0.0, -hh + 16.0 * u + ih * 0.5]), [hw * 0.8, ih * 0.5], f.b, [1.0; 4]);
            top -= ih + 8.0 * u;
        }
    }
    let bottom = hh - 16.0 * u;
    let max_len = (top + bottom).max(10.0);
    let at = f.at([0.0, bottom - max_len * 0.5]);
    if let Some(l) = g.art.logo.as_deref().filter(|l| is_image(l)) {
        p.image_contain_xf(z, l, at, [max_len * 0.5, (hw - 7.0 * u).max(4.0)], turned, [1.0; 4]);
    } else {
        let font = Font::new(DISPLAY, 17.0 * u, 800).caps(0.05);
        let s = format!("hh.s.{slot}");
        let l = p.measure(&s, &g.title, font, 0.0);
        if l.width > 0.0 {
            let fit = (max_len / l.width).min(1.0);
            let c = f.at([0.0, bottom - l.width * fit * 0.5]);
            p.text_xf(z, &s, &g.title, font, 0.0, c, turned.map(|v| v * fit), [1.0; 4]);
        }
    }
    f.shade(p, z, 0.0, 0.0);
    p.end_card();
}

/// Ficha em uma linha: só o que se sabe, separado por pontos.
fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  ·  ")
}

/// Parágrafo centrado, cortado com reticências para caber em `max_h`. Devolve a altura usada.
fn paragraph(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, f: &Face, top: f32, width: f32, max_h: f32) -> f32 {
    if text.is_empty() || max_h < font.size {
        return 0.0;
    }
    // Dois slots: o do texto inteiro e o do cortado, cada um com o layout em cache.
    let full = p.measure(&format!("{slot}.full"), text, font, width);
    let cut;
    let shown = if full.height <= max_h {
        text
    } else {
        let keep = (text.chars().count() as f32 * max_h / full.height * 0.92) as usize;
        let head: String = text.chars().take(keep).collect();
        let head = head.rsplit_once(' ').map_or(head.as_str(), |(h, _)| h);
        cut = format!("{}…", head.trim_end_matches([',', '.', ';', ':']));
        cut.as_str()
    };
    let l = p.measure(slot, shown, font, width);
    let c = f.at([(l.width - width) * 0.5, top + l.height * 0.5]);
    p.text_xf(z, slot, shown, font, width, c, f.b, [1.0, 1.0, 1.0, 0.88]);
    l.height
}

/// Contracapa de jogo: a logo no alto ao centro, a sinopse, uma cena, a ficha corrida e o rodapé
/// com o console.
fn back(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, f: &Face, blur: Option<&std::path::Path>, base: [f32; 3], u: f32) {
    let r = RADIUS * u;
    let [hw, hh] = f.half;
    let xf = f.b;
    let info = prism_library::info::get(g, true).unwrap_or_default();
    f.begin(p);
    p.rect_xf(z, f.pivot, f.half, xf, r, [base[0], base[1], base[2], 1.0]);
    if let Some(a) = blur {
        p.image_cover_xf(z, a, f.pivot, f.half, xf, r, [1.0; 4]);
    }
    p.gradient_xf(z, f.pivot, f.half, xf, r, GradientKind::Linear, [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 0.84], [0.0, 1.0]);

    let pad = 24.0 * u;
    let width = (hw - pad) * 2.0;
    // Título: a logo do jogo, ou o nome.
    let title_h = 72.0 * u;
    let mut y = -hh + pad;
    let logo = g.art.logo.as_deref().filter(|l| is_image(l));
    let drawn = logo.is_some_and(|l| p.image_contain_xf(z, l, f.at([0.0, y + title_h * 0.5]), [width * 0.5, title_h * 0.5], xf, [1.0; 4]).is_some());
    if !drawn {
        let font = Font::new(DISPLAY, 30.0 * u, 800);
        line(p, z, &format!("hh.b.{slot}.t"), &g.title, font, f, [0.0, y + title_h * 0.5], width, [1.0; 4]);
    }
    y += title_h + 14.0 * u;

    // Rodapé medido de baixo para cima: console, ficha e estúdios. A sinopse usa o que sobra.
    let studios = if info.developer == info.publisher { info.developer.clone() } else { joined(&[&info.developer, &info.publisher]) };
    let size = g.size.map(|b| format!("{:.1} GB", b as f64 / 1e9)).unwrap_or_default();
    let meta = joined(&[g.platform.label(), g.source.label(), &size]);
    let release = joined(&[&info.released, &info.genres]);
    let fy = hh - pad - 10.0 * u;
    let icon = if g.platform.key() == "pc" { None } else { crate::ui::consoles::logo(g.platform.key()) };
    if let Some(ic) = icon {
        p.image_contain_xf(z, &ic, f.at([0.0, fy]), [width * 0.3, 11.0 * u], xf, [1.0, 1.0, 1.0, 0.9]);
    }
    let mut foot = fy - 22.0 * u;
    let small = Font::new(DISPLAY, 13.0 * u, 600);
    for (i, (text, alpha)) in [(&meta, 0.6), (&release, 0.75), (&studios, 0.95)].into_iter().enumerate() {
        if !text.is_empty() {
            line(p, z, &format!("hh.b.{slot}.m{i}"), text, small, f, [0.0, foot], width, [1.0, 1.0, 1.0, alpha]);
            foot -= 19.0 * u;
        }
    }
    p.rect_xf(z, f.at([0.0, foot]), [width * 0.2, 0.75 * u], xf, 0.0, [1.0, 1.0, 1.0, 0.3]);
    foot -= 12.0 * u;

    // Cena do jogo: o hero nítido numa janela 16:9, logo acima da ficha.
    if let Some(shot) = g.art.hero.as_deref().filter(|h| is_image(h)) {
        let half = [width * 0.5, width * 9.0 / 32.0];
        // Sem sinopse a cena fica no meio do espaço livre, sem buraco acima dela.
        let at = if info.about.is_empty() { (y + foot) * 0.5 } else { foot - half[1] };
        let c = f.at([0.0, at]);
        p.image_cover_xf(z, shot, c, half, xf, 8.0 * u, [1.0; 4]);
        p.stroke_xf(z, c, half, xf, 8.0 * u, 1.0 * u, 0.0, [1.0, 1.0, 1.0, 0.35]);
        foot -= half[1] * 2.0 + 14.0 * u;
    }

    // Sinopse.
    paragraph(p, z, &format!("hh.b.{slot}.s"), &info.about, Font::new(DISPLAY, 15.0 * u, 400), f, y, width, foot - y);
    f.shade(p, z, r, 0.0);
    p.stroke_xf(z, f.pivot, f.half, xf, r, 1.5 * u, 0.0, [1.0, 1.0, 1.0, 0.35]);
    p.end_card();
}

/// Uma linha de texto no plano da face, encolhida se passar de `max_w`. `anchor` é o centro
/// da linha.
fn line(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, f: &Face, anchor: [f32; 2], max_w: f32, color: [f32; 4]) {
    let l = p.measure(slot, text, font, 0.0);
    if l.width <= 0.0 {
        return;
    }
    let fit = (max_w / l.width).min(1.0);
    p.text_xf(z, slot, text, font, 0.0, f.at(anchor), f.b.map(|v| v * fit), color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(open: f32, flip: f32) -> Pose {
        Pose { center: [900.0, 400.0], size: [358.0, 538.0, 64.0], open, flip, tilt: [0.0; 2], vanish: [640.0, 390.0], u: 1.0 }
    }

    #[test]
    fn na_prateleira_a_lombada_fica_de_frente_no_tamanho_exato() {
        let mut p = pose(0.0, 0.0);
        p.center = [640.0, 390.0];
        let f = faces(&p);
        let spine = f[SPINE].expect("lombada visível");
        assert!(f[FRONT].is_none() && f[BACK].is_none());
        let a = spine.project([-32.0, 0.0]);
        let b = spine.project([32.0, 0.0]);
        assert!((b[0] - a[0] - 64.0).abs() < 0.1, "{a:?} {b:?}");
    }

    #[test]
    fn em_foco_mostra_capa_e_virada_mostra_a_contracapa() {
        let front = faces(&pose(1.0, 0.0));
        assert!(front[FRONT].is_some() && front[BACK].is_none());
        let back = faces(&pose(1.0, 1.0));
        assert!(back[BACK].is_some() && back[FRONT].is_none());
    }

    #[test]
    fn de_frente_a_lombada_com_a_curva_tem_a_altura_toda_e_cantos_retos() {
        let mut p = pose(0.0, 0.0);
        p.center = [640.0, 390.0];
        let tips: Vec<[f32; 2]> = edges(&p)
            .filter(|e| e.side == SPINE)
            .flat_map(|e| [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]].map(|c| e.face.project([c[0] * e.face.half[0], c[1] * e.face.half[1]])))
            .collect();
        for x in [-32.0, 32.0] {
            for y in [-269.0, 269.0] {
                let corner = [640.0 + x, 390.0 + y];
                assert!(tips.iter().any(|t| (t[0] - corner[0]).abs() < 1.0 && (t[1] - corner[1]).abs() < 1.0), "sem canto em {corner:?}");
            }
        }
    }

    #[test]
    fn faces_vizinhas_dividem_a_mesma_aresta() {
        let f = faces(&pose(1.0, 0.0));
        let (front, spine) = (f[FRONT].expect("frente"), f[SPINE].expect("lombada"));
        for y in [-1.0, 1.0] {
            let a = front.project([-front.half[0], y * spine.half[1]]);
            let b = spine.project([spine.half[0], y * spine.half[1]]);
            assert!((a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1, "{a:?} {b:?}");
        }
    }
}
