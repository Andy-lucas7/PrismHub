//! A caixa 3D da Estante: um paralelepípedo de verdade (capa na frente, lombada à esquerda,
//! contracapa atrás) em perspectiva. Cada face é um plano, e a GPU interpola imagem e texto com
//! correção de perspectiva (`QuadInstance::perspective` da Nivra), sem malha nem z-buffer: a caixa
//! é convexa, então basta não desenhar as faces de costas. Em foco a frente fica reta e a lombada
//! aparece pela projeção oblíqua de sempre (o fundo puxado para a esquerda e para baixo), somada à
//! perspectiva. O mesmo modelo existe no Android
//! (`GameCase.kt`).

use nivra::compositor::GradientKind;
use prism_library::{Game, Launch};

use super::library::{card_label, placeholder};
use super::paint::{Font, Painter, Rect, DISPLAY};
use super::{cover_art, is_image, wide_art};

/// Quanto o fundo da caixa em foco aparece à esquerda e embaixo da frente (px do canvas).
pub(super) const DEPTH_X: f32 = 58.0;
pub(super) const DEPTH_Y: f32 = 22.0;
/// Distância da câmera (px do canvas). Longe o bastante para as lombadas das pontas não se
/// abrirem demais.
const CAMERA: f32 = 2600.0;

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
    /// Ponto de fuga.
    pub vanish: [f32; 2],
    /// px de tela por px do canvas.
    pub u: f32,
}

impl Pose {
    fn yaw(&self) -> f32 {
        FACING_YAW * (1.0 - self.open) + std::f32::consts::PI * self.flip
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

    /// Escurecido pelo ângulo (a luz vem da câmera).
    fn shade(&self, p: &mut Painter<'_>, z: u32, radius: f32, extra: f32) {
        let a = (0.45 * (1.0 - self.facing) + extra).clamp(0.0, 0.85);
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

/// Projeta as faces visíveis (`None` = de costas).
fn faces(pose: &Pose) -> [Option<Face>; 6] {
    let [w, h, d] = pose.size;
    let (sy, cy) = pose.yaw().sin_cos();
    let rot = |[x, y, z]: [f32; 3]| [x * cy - z * sy, y, x * sy + z * cy];
    let (hw, hh, hd) = (w * 0.5, h * 0.5, d * 0.5);
    // A parte mais próxima da caixa fica no plano da tela: a face principal sai no tamanho exato.
    let near = rot([1.0, 0.0, 0.0])[2].abs() * hw + rot([0.0, 0.0, 1.0])[2].abs() * hd;
    // Oblíqua: cada px de profundidade anda para a esquerda e para baixo.
    let (ox, oy) = if d > 0.0 { (-DEPTH_X * pose.u / d * pose.open, DEPTH_Y * pose.u / d * pose.open) } else { (0.0, 0.0) };
    let shear = |[x, y, z]: [f32; 3]| [x + ox * z, y + oy * z, z];
    let cam = CAMERA * pose.u;
    let world = [pose.center[0] - pose.vanish[0], pose.center[1] - pose.vanish[1]];
    // (centro, eixo x, eixo y, meio tamanho)
    let planes: [([f32; 3], [f32; 3], [f32; 3], [f32; 2]); 6] = [
        ([0.0, 0.0, -hd], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [hw, hh]),
        ([-hw, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [hd, hh]),
        ([hw, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [hd, hh]),
        ([0.0, 0.0, hd], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [hw, hh]),
        ([0.0, -hh, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [hw, hd]),
        ([0.0, hh, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [hw, hd]),
    ];
    planes.map(|(o, u, v, half)| {
        let (o, u, v) = (rot(o), rot(u), rot(v));
        // z da normal (u×v aponta para dentro da caixa: para o fundo, na face virada para nós).
        let facing = (u[0] * v[1] - u[1] * v[0]).clamp(0.0, 1.0);
        let o = shear([o[0], o[1], o[2] + near]);
        let (u, v) = (shear(u), shear(v));
        let o = [o[0] + world[0], o[1] + world[1], o[2]];
        let w0 = (cam + o[2]) / cam;
        let s = [o[0] / w0, o[1] / w0];
        let k = [u[2] / (cam + o[2]), v[2] / (cam + o[2])];
        let b = [u[0] / w0 - s[0] * k[0], u[1] / w0 - s[1] * k[0], v[0] / w0 - s[0] * k[1], v[1] / w0 - s[1] * k[1]];
        let f = Face { pivot: [pose.vanish[0] + s[0], pose.vanish[1] + s[1]], b, k, half, facing };
        // De costas (base espelhada) ou fina demais para aparecer (menos de meio px).
        (f.det() * half[0].min(half[1]) > 0.25).then_some(f)
    })
}

/// Caixa envolvente na tela (para o clique).
fn bounds(faces: &[Option<Face>; 6]) -> Rect {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for f in faces.iter().flatten() {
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

/// Desenha a caixa em `z` e devolve a área dela na tela. `slot` separa as texturas de texto.
pub(super) fn draw(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, pose: &Pose) -> Rect {
    let u = pose.u;
    let faces = faces(pose);
    let area = bounds(&faces);
    let cover = cover_art(g);
    let base = cover.as_deref().and_then(prism_library::art::base_color).unwrap_or([0.12, 0.12, 0.16]);
    let blur = blurred_art(g);
    let radius = 4.0 * u;

    // Lados desfocados primeiro; frente, contracapa e lombada por cima (cobrem as emendas).
    for i in [TOP, BOTTOM, RIGHT] {
        if let Some(f) = &faces[i] {
            blurred_face(p, z, f, blur.as_deref(), base, radius * 0.5, 0.3);
        }
    }
    if let Some(f) = &faces[BACK] {
        // De lado, na prateleira, a contracapa é só o borrão: a ficha só entra quando ela vira.
        if pose.flip > 0.01 {
            back(p, z, slot, g, f, blur.as_deref(), base, u);
        } else {
            blurred_face(p, z, f, blur.as_deref(), base, radius, 0.3);
        }
    }
    if let Some(f) = &faces[SPINE] {
        spine(p, z, slot, g, f, base, u);
    }
    if let Some(f) = &faces[FRONT] {
        front(p, z, slot, g, f, cover.as_deref(), u);
    }
    area
}

/// Frente: a capa de sempre, com a logo por cima quando a capa é limpa.
fn front(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, f: &Face, cover: Option<&std::path::Path>, u: f32) {
    let r = 5.0 * u;
    f.begin(p);
    p.rect_xf(z, f.pivot, f.half, f.b, r, [0.09, 0.09, 0.11, 1.0]);
    let drawn = cover.is_some_and(|c| p.image_cover_xf(z, c, f.pivot, f.half, f.b, r, [1.0; 4]));
    if !drawn {
        placeholder(p, z, &format!("hh.c.{slot}"), &g.title, f.pivot, f.half, f.b, r, 1.0, u);
    } else {
        card_label(p, z, &format!("hh.l.{slot}"), g, f.pivot, f.half, f.b, r, 1.0, u * 0.8);
    }
    f.shade(p, z + 1, r, 0.0);
    // Fio claro na borda.
    p.stroke_xf(z + 1, f.pivot, f.half, f.b, r, 1.5 * u, 0.0, [1.0, 1.0, 1.0, 0.4]);
    p.end_card();
}

/// Lombada: a arte larga deitada, o ícone do console no alto e a logo (ou o nome) de baixo para cima.
fn spine(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, f: &Face, base: [f32; 3], u: f32) {
    let r = 6.0 * u;
    let [hw, hh] = f.half;
    f.begin(p);
    p.rect_xf(z, f.pivot, f.half, f.b, r, [base[0] * 0.7, base[1] * 0.7, base[2] * 0.7, 1.0]);
    // Base girada -90°: o x do desenho sobe pela lombada.
    let turned = [-f.b[2], -f.b[3], f.b[0], f.b[1]];
    if let Some(path) = wide_art(g) {
        p.image_cover_xf(z, &path, f.pivot, [hh, hw], turned, r, [1.0; 4]);
    }
    p.gradient_xf(z, f.pivot, f.half, f.b, r, GradientKind::Linear, [1.0, 1.0, 1.0, 0.14], [0.0, 0.0, 0.0, 0.5], [1.0, 0.0]);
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
    f.shade(p, z, r, 0.0);
    p.end_card();
}

/// Linhas de informação da contracapa: só o que a biblioteca realmente sabe.
fn facts(g: &Game) -> Vec<(&'static str, String)> {
    let mut v = vec![("Plataforma", g.platform.label().to_string()), ("Origem", g.source.label().to_string())];
    if let Launch::Emulator { emulator, .. } = &g.launch {
        v.push(("Emulador", emulator.clone()));
    }
    if let Some(e) = &g.engine {
        v.push(("Motor", e.clone()));
    }
    if let Some(b) = g.size {
        v.push(("Tamanho", format!("{:.1} GB", b as f64 / 1e9)));
    }
    if let Some(dir) = g.install_dir.as_deref().and_then(|d| d.file_name()) {
        v.push(("Pasta", dir.to_string_lossy().into_owned()));
    }
    v
}

/// Contracapa, como a de um DVD: arte desfocada ao fundo, a logo no alto, uma cena do jogo, a
/// ficha e o rodapé com o console.
#[allow(clippy::too_many_arguments)]
fn back(p: &mut Painter<'_>, z: u32, slot: usize, g: &Game, f: &Face, blur: Option<&std::path::Path>, base: [f32; 3], u: f32) {
    let r = 5.0 * u;
    let [hw, hh] = f.half;
    let xf = f.b;
    f.begin(p);
    p.rect_xf(z, f.pivot, f.half, xf, r, [base[0], base[1], base[2], 1.0]);
    if let Some(a) = blur {
        p.image_cover_xf(z, a, f.pivot, f.half, xf, r, [1.0; 4]);
    }
    p.gradient_xf(z, f.pivot, f.half, xf, r, GradientKind::Linear, [0.0, 0.0, 0.0, 0.45], [0.0, 0.0, 0.0, 0.82], [0.0, 1.0]);

    let pad = 24.0 * u;
    let width = (hw - pad) * 2.0;
    // Título: a logo do jogo, ou o nome.
    let title_h = 64.0 * u;
    let mut y = -hh + pad;
    let logo = g.art.logo.as_deref().filter(|l| is_image(l));
    let drawn = logo.is_some_and(|l| p.image_contain_xf(z, l, f.at([0.0, y + title_h * 0.5]), [width * 0.5, title_h * 0.5], xf, [1.0; 4]).is_some());
    if !drawn {
        let font = Font::new(DISPLAY, 30.0 * u, 800);
        line(p, z, &format!("hh.b.{slot}.t"), &g.title, font, f, [0.0, y + title_h * 0.5], width, Align::Center, [1.0; 4]);
    }
    y += title_h + 16.0 * u;

    // Cena do jogo: o hero nítido numa janela 16:9.
    if let Some(shot) = g.art.hero.as_deref().filter(|h| is_image(h)) {
        let half = [width * 0.5, width * 9.0 / 32.0];
        let c = f.at([0.0, y + half[1]]);
        p.image_cover_xf(z, shot, c, half, xf, 8.0 * u, [1.0; 4]);
        p.stroke_xf(z, c, half, xf, 8.0 * u, 1.0 * u, 0.0, [1.0, 1.0, 1.0, 0.35]);
        y += half[1] * 2.0 + 18.0 * u;
    }

    // Ficha.
    let key_font = Font::new(DISPLAY, 15.0 * u, 500);
    let val_font = Font::new(DISPLAY, 16.0 * u, 700);
    let row = 30.0 * u;
    let foot = hh - pad - 30.0 * u;
    for (i, (key, value)) in facts(g).iter().enumerate() {
        if y + row > foot {
            break;
        }
        let cy = y + row * 0.5;
        line(p, z, &format!("hh.b.{slot}.k{i}"), key, key_font, f, [-width * 0.5, cy], width * 0.36, Align::Left, [1.0, 1.0, 1.0, 0.62]);
        line(p, z, &format!("hh.b.{slot}.v{i}"), value, val_font, f, [width * 0.5, cy], width * 0.62, Align::Right, [1.0; 4]);
        p.rect_xf(z, f.at([0.0, y + row]), [width * 0.5, 0.5 * u], xf, 0.0, [1.0, 1.0, 1.0, 0.14]);
        y += row;
    }

    // Rodapé: o console (ou o nome da plataforma).
    let fy = hh - pad - 10.0 * u;
    let icon = if g.platform.key() == "pc" { None } else { crate::ui::consoles::logo(g.platform.key()) };
    let drawn = icon.is_some_and(|ic| p.image_contain_xf(z, &ic, f.at([0.0, fy]), [width * 0.3, 11.0 * u], xf, [1.0, 1.0, 1.0, 0.9]).is_some());
    if !drawn {
        let font = Font::new(DISPLAY, 13.0 * u, 800).caps(0.14);
        line(p, z, &format!("hh.b.{slot}.f"), g.platform.label(), font, f, [0.0, fy], width, Align::Center, [1.0, 1.0, 1.0, 0.7]);
    }
    f.shade(p, z, r, 0.0);
    p.stroke_xf(z, f.pivot, f.half, xf, r, 1.5 * u, 0.0, [1.0, 1.0, 1.0, 0.35]);
    p.end_card();
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

/// Uma linha de texto no plano da face, encolhida se passar de `max_w`. `anchor` é a borda
/// esquerda, o centro ou a borda direita (conforme o alinhamento), na altura do meio da linha.
#[allow(clippy::too_many_arguments)]
fn line(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, f: &Face, anchor: [f32; 2], max_w: f32, align: Align, color: [f32; 4]) {
    let l = p.measure(slot, text, font, 0.0);
    if l.width <= 0.0 {
        return;
    }
    let fit = (max_w / l.width).min(1.0);
    let half_w = l.width * fit * 0.5;
    let x = match align {
        Align::Left => anchor[0] + half_w,
        Align::Center => anchor[0],
        Align::Right => anchor[0] - half_w,
    };
    p.text_xf(z, slot, text, font, 0.0, f.at([x, anchor[1]]), f.b.map(|v| v * fit), color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(open: f32, flip: f32) -> Pose {
        Pose { center: [900.0, 400.0], size: [358.0, 538.0, 64.0], open, flip, vanish: [640.0, 390.0], u: 1.0 }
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
    fn faces_vizinhas_dividem_a_mesma_aresta() {
        let f = faces(&pose(1.0, 0.0));
        let (front, spine) = (f[FRONT].expect("frente"), f[SPINE].expect("lombada"));
        for y in [-1.0, 1.0] {
            let a = front.project([-front.half[0], y * front.half[1]]);
            let b = spine.project([spine.half[0], y * spine.half[1]]);
            assert!((a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1, "{a:?} {b:?}");
        }
    }
}
