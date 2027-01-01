//! Pincel da Home PC: o do modo tela com uma transformação por cima (escala, giro, deslocamento),
//! para a página, a pasta e os ícones se mexerem sem refazer nenhum texto.

use std::path::Path;

use nivra::compositor::{GradientKind, QuadInstance, QuadKind, TextureId};
use nivra::geom::cover_uv;
use nivra::text::TextAlignment;
use nivra::{Font, GlassLook, Need};
use prism_ui::input::NavAction;

use super::layout::Plate;
use super::walls;
use crate::screens::tv::paint::{Painter, HEAD_FONT};
pub use crate::screens::tv::paint::{white, R};

pub const HEAD: &str = HEAD_FONT;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    Left,
    Mid,
    Right,
}

#[derive(Clone, Copy)]
pub struct Xf {
    m: [f32; 4],
    t: [f32; 2],
}

pub struct Pen<'a> {
    pub p: Painter<'a>,
    /// Camada em que tudo é desenhado; dentro dela vale a ordem das chamadas.
    pub z: u32,
    xf: Xf,
    /// Escala fixa em que os textos são desenhados dentro de [`Pen::zoomed`].
    ink: f32,
    /// Fundo desfocado para os widgets, e como o fundo está ampliado e deslocado.
    pub frost: Option<TextureId>,
    pub wall: (f32, [f32; 2]),
    /// Quanto de branco o vidro leva.
    pub milk: f32,
    /// O que vai atrás dos ícones dos apps.
    pub plate_of: Plate,
    pub icons: Option<super::icons::Icons>,
    /// Textos e símbolos só aparecem dentro deste retângulo.
    pub within: Option<R>,
    /// Onde cada item ficou na tela, para o ponteiro.
    pub hits: Vec<(R, super::Cell)>,
}

pub const fn grow(r: R, by: f32) -> R {
    R { x: r.x - by, y: r.y - by, w: r.w + by * 2.0, h: r.h + by * 2.0 }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp_r(a: R, b: R, t: f32) -> R {
    R::new(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.w, b.w, t), lerp(a.h, b.h, t))
}

/// Entrada escalonada: o item `i` começa um pouco depois do anterior.
pub fn stagger(level: f32, i: usize, step: f32) -> f32 {
    let t = (level * (1.0 + step * 12.0) - i.min(12) as f32 * step).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl<'a> Pen<'a> {
    pub fn new(p: Painter<'a>, z: u32) -> Self {
        let t = [(p.w - 1920.0) * 0.5, (p.h - 1080.0) * 0.5];
        Self { p, z, xf: Xf { m: [1.0, 0.0, 0.0, 1.0], t }, ink: 1.0, frost: None, wall: (1.0, [0.0; 2]), milk: 0.14, plate_of: Plate::Bare, icons: None, within: None, hits: Vec::new() }
    }

    /// A tela inteira nas coordenadas de agora (sem escala): passa de 1920×1080 no ultrawide.
    pub fn full(&self) -> R {
        R::new((1920.0 - self.p.w) * 0.5, (1080.0 - self.p.h) * 0.5, self.p.w, self.p.h)
    }

    fn map(&self, x: f32, y: f32) -> [f32; 2] {
        let (m, t) = (self.xf.m, self.xf.t);
        [m[0] * x + m[2] * y + t[0], m[1] * x + m[3] * y + t[1]]
    }

    /// Desenha com escala `sc` e giro `rot` em torno de `pivot`, deslocado por `by`, com a
    /// opacidade multiplicada por `alpha`.
    pub fn with<T>(&mut self, pivot: [f32; 2], sc: f32, rot: f32, by: [f32; 2], alpha: f32, f: impl FnOnce(&mut Self) -> T) -> T {
        let (old, o) = (self.xf, self.p.opacity);
        let c = self.map(pivot[0] + by[0], pivot[1] + by[1]);
        let (s, k) = rot.sin_cos();
        let l = [k * sc, s * sc, -s * sc, k * sc];
        let m = [
            old.m[0] * l[0] + old.m[2] * l[1],
            old.m[1] * l[0] + old.m[3] * l[1],
            old.m[0] * l[2] + old.m[2] * l[3],
            old.m[1] * l[2] + old.m[3] * l[3],
        ];
        self.xf = Xf { m, t: [c[0] - m[0] * pivot[0] - m[2] * pivot[1], c[1] - m[1] * pivot[0] - m[3] * pivot[1]] };
        self.p.opacity = o * alpha.clamp(0.0, 1.0);
        let out = f(self);
        self.xf = old;
        self.p.opacity = o;
        out
    }

    /// Como [`Pen::with`] só com a escala `sc`, para um tamanho que fica: os textos são feitos já em
    /// `ink` (a escala de chegada) e saem nítidos, sem refazer a cada quadro da passagem.
    pub fn zoomed<T>(&mut self, pivot: [f32; 2], sc: f32, ink: f32, f: impl FnOnce(&mut Self) -> T) -> T {
        let old = std::mem::replace(&mut self.ink, ink);
        let out = self.with(pivot, sc, 0.0, [0.0; 2], 1.0, f);
        self.ink = old;
        out
    }

    /// Como [`Pen::with`], com o lado direito caído `skew` (tangente do ângulo), como uma carta.
    pub fn skewed<T>(&mut self, pivot: [f32; 2], sc: f32, rot: f32, skew: f32, alpha: f32, f: impl FnOnce(&mut Self) -> T) -> T {
        self.with(pivot, sc, rot, [0.0; 2], alpha, |p| {
            let (old, m) = (p.xf, p.xf.m);
            let c = p.map(pivot[0], pivot[1]);
            let m = [m[0] + m[2] * skew, m[1] + m[3] * skew, m[2], m[3]];
            p.xf = Xf { m, t: [c[0] - m[0] * pivot[0] - m[2] * pivot[1], c[1] - m[1] * pivot[0] - m[3] * pivot[1]] };
            let out = f(p);
            p.xf = old;
            out
        })
    }

    /// Face do cubo: gira `angle` em volta da linha vertical `hinge`, em perspectiva de verdade.
    pub fn face(&mut self, hinge: f32, by: f32, angle: f32, alpha: f32, f: impl FnOnce(&mut Self)) {
        let (old, o) = (self.xf, self.p.opacity);
        let c = self.map(hinge + by, 540.0);
        let m = [old.m[0] * angle.cos(), old.m[1] * angle.cos(), old.m[2], old.m[3]];
        self.xf = Xf { m, t: [c[0] - m[0] * hinge - m[2] * 540.0, c[1] - m[1] * hinge - m[3] * 540.0] };
        self.p.opacity = o * alpha.clamp(0.0, 1.0);
        let k = self.p.k;
        self.p.begin_card([c[0] * k, c[1] * k], m, 1.0, angle, 2600.0 * k);
        f(self);
        self.p.end_card();
        self.xf = old;
        self.p.opacity = o;
    }

    /// Arco de `share` da volta, a partir do topo, com `width` de espessura.
    pub fn arc(&mut self, c: [f32; 2], radius: f32, width: f32, share: f32, color: [f32; 4]) {
        const STEPS: usize = 72;
        let n = (share.clamp(0.0, 1.0) * STEPS as f32).round() as usize;
        let len = std::f32::consts::TAU * radius / STEPS as f32;
        let seg = R::new(c[0] - len * 0.54, c[1] - radius - width * 0.5, len * 1.08, width);
        for i in 0..n {
            self.with(c, 1.0, (i as f32 + 0.5) / STEPS as f32 * std::f32::consts::TAU, [0.0; 2], 1.0, |p| p.rect(seg, 0.0, color));
        }
    }

    pub fn fade<T>(&mut self, alpha: f32, f: impl FnOnce(&mut Self) -> T) -> T {
        self.with([0.0; 2], 1.0, 0.0, [0.0; 2], alpha, f)
    }

    /// Onde `r` cai na tela, nas unidades do pincel (para o ponteiro e o recorte do vidro).
    pub fn on_screen(&self, r: R) -> R {
        let c = self.map(r.x + r.w * 0.5, r.y + r.h * 0.5);
        let s = self.xf.m[0].hypot(self.xf.m[1]);
        R::new(c[0] - r.w * s * 0.5, c[1] - r.h * s * 0.5, r.w * s, r.h * s)
    }

    pub fn px(&self, x: f32, y: f32) -> [f32; 2] {
        let c = self.map(x, y);
        [c[0] * self.p.k, c[1] * self.p.k]
    }

    pub fn scale(&self) -> f32 {
        self.xf.m[0].hypot(self.xf.m[1])
    }

    fn quad(&self, r: R) -> QuadInstance {
        let k = self.p.k;
        QuadInstance::new(self.px(r.x + r.w * 0.5, r.y + r.h * 0.5), [r.w * 0.5 * k, r.h * 0.5 * k], self.xf.m, 1.0)
    }

    fn push(&mut self, id: TextureId, q: QuadInstance) {
        if self.p.opacity > 0.002 {
            self.p.push(self.z, id, q);
        }
    }

    pub fn rect(&mut self, r: R, radius: f32, color: [f32; 4]) {
        if color[3] > 0.002 {
            let q = self.quad(r).radius(radius * self.p.k).color(color);
            self.push(TextureId::WHITE, q);
        }
    }

    pub fn circle(&mut self, c: [f32; 2], radius: f32, color: [f32; 4]) {
        self.rect(R::new(c[0] - radius, c[1] - radius, radius * 2.0, radius * 2.0), radius, color);
    }

    pub fn gradient(&mut self, r: R, radius: f32, a: [f32; 4], b: [f32; 4], dir: [f32; 2]) {
        let q = self.quad(r).radius(radius * self.p.k).color(a).gradient(GradientKind::Linear, b, dir);
        self.push(TextureId::WHITE, q);
    }

    pub fn stroke(&mut self, r: R, radius: f32, width: f32, color: [f32; 4]) {
        if color[3] > 0.002 {
            let k = self.p.k;
            let q = self.quad(r).radius(radius * k).color([0.0; 4]).border(width * k, color);
            self.push(TextureId::WHITE, q);
        }
    }

    pub fn shadow(&mut self, r: R, radius: f32, blur: f32, dy: f32, a: f32) {
        let k = self.p.k;
        let q = self.quad(R::new(r.x, r.y + dy, r.w, r.h)).radius(radius * k).color([0.0, 0.0, 0.0, a]).shadow(blur * k);
        self.push(TextureId::WHITE, q);
    }

    pub fn texture(&mut self, id: TextureId, r: R, uv: [f32; 4], radius: f32, tint: [f32; 4]) {
        let q = self.quad(r).kind(QuadKind::Texture).uv(uv).radius(radius * self.p.k).color(tint);
        self.push(id, q);
    }

    /// Preenche só a parte de `r` que está dentro de `mask` (de cantos `radius`).
    pub fn rect_in(&mut self, r: R, mask: R, radius: f32, color: [f32; 4]) {
        let (k, s) = (self.p.k, self.scale());
        let m = self.on_screen(mask);
        let q = self.quad(r).color(color).clip([(m.x + m.w * 0.5) * k, (m.y + m.h * 0.5) * k], [m.w * 0.5 * k, m.h * 0.5 * k], radius * s * k);
        self.push(TextureId::WHITE, q);
    }

    /// Escurecido da seta de um botão dividido: o `arrow_shade` do pincel comum, aqui.
    pub fn arrow_shade(&mut self, button: R, radius: f32, zone: R, k: f32) {
        if k <= 0.0 {
            return;
        }
        let (px, s) = (self.p.k, self.scale());
        let b = self.on_screen(button);
        let q = self
            .quad(zone)
            .color([0.0; 4])
            .gradient(GradientKind::Linear, [0.0, 0.0, 0.0, crate::ui::paint::ARROW_SHADE * k], [1.0, 0.0])
            .clip([(b.x + b.w * 0.5) * px, (b.y + b.h * 0.5) * px], [b.w * 0.5 * px, b.h * 0.5 * px], radius * s * px);
        self.push(TextureId::WHITE, q);
    }

    /// Imagem cobrindo `r`. `false` enquanto decodifica.
    pub fn cover(&mut self, path: &Path, r: R, radius: f32, tint: [f32; 4]) -> bool {
        let k = self.p.k * self.scale().max(1.0);
        let Some(img) = self.p.image_for(path, Need::Cover(r.w * k, r.h * k)) else { return false };
        let uv = cover_uv((img.w as f32, img.h as f32), (r.w, r.h), (0.5, 0.3));
        self.texture(img.id, r, uv, radius, tint);
        true
    }

    // ───────────────────────── Vidro ─────────────────────────

    /// Ponto do fundo que aparece em (`x`, `y`) da tela, de 0 a 1.
    fn wall_uv(&self, x: f32, y: f32) -> [f32; 2] {
        let (zoom, by) = self.wall;
        [0.5 + (x / self.p.w - 0.5) / zoom + by[0], 0.5 + (y / self.p.h - 0.5) / zoom + by[1]]
    }

    pub fn wallpaper(&mut self, id: TextureId, tint: f32) {
        let (a, b) = (self.wall_uv(0.0, 0.0), self.wall_uv(self.p.w, self.p.h));
        let full = self.full();
        self.texture(id, full, [a[0], a[1], b[0], b[1]], 0.0, [tint, tint, tint, 1.0]);
    }

    /// Vidro fosco sobre o fundo: o recorte já desfocado dele, um véu claro e a borda fina.
    pub fn tile(&mut self, r: R, radius: f32) {
        self.shadow(r, radius, 34.0, 16.0, 0.2);
        let milk = self.milk;
        if let Some(id) = self.frost {
            let s = self.on_screen(r);
            let (a, b) = (self.wall_uv(s.x, s.y), self.wall_uv(s.x + s.w, s.y + s.h));
            self.texture(id, r, [a[0], a[1], b[0], b[1]], radius, white(1.0));
            self.gradient(r, radius, white(milk * 1.25), white(milk * 0.75), [0.0, 1.0]);
        } else {
            self.rect(r, radius, [0.16, 0.16, 0.2, 0.9]);
        }
        self.stroke(r, radius, 1.5, white(0.16));
    }

    /// Vidro pequeno, sem sombra, para as teclas das dicas: o fundo desfocado com um pouco de branco.
    /// Sobre uma folha aberta, que já é a página desfocada, basta o branco.
    pub fn key(&mut self, r: R, radius: f32) {
        if let Some(id) = self.frost {
            let s = self.on_screen(r);
            let (a, b) = (self.wall_uv(s.x, s.y), self.wall_uv(s.x + s.w, s.y + s.h));
            self.texture(id, r, [a[0], a[1], b[0], b[1]], radius, white(1.0));
        }
        self.gradient(r, radius, white(0.3), white(0.2), [0.0, 1.0]);
        self.stroke(r, radius, 1.5, white(0.2));
    }

    /// Vidro de verdade sobre a cena deste quadro: o que está atrás (ícones, widgets, fundo) aparece
    /// desfocado através dele. Só na camada da frente.
    pub fn plate(&mut self, r: R, radius: f32, blur: f32, dark: f32, a: f32) {
        let a = a.clamp(0.0, 1.0) * self.p.opacity;
        if a <= 0.004 {
            return;
        }
        let s = self.on_screen(r);
        let look = GlassLook { blur: blur * a, saturation: 1.0 + 0.5 * a, opacity: (a * 4.0).min(1.0), ..GlassLook::default() };
        let radius_on = radius * self.scale();
        let z = self.z;
        let glass = self.p.glass_plate(z, s, radius_on, look);
        self.rect(r, radius, [0.02, 0.02, 0.035, if glass { dark * a } else { 0.9 * a }]);
    }

    /// Painel solto de vidro (menu, pasta, aparência).
    pub fn panel(&mut self, r: R, radius: f32, a: f32) {
        self.fade(a, |p| p.shadow(r, radius, 60.0, 30.0, 0.34));
        self.plate(r, radius, 68.0, 0.16, a);
        let milk = self.milk;
        self.fade(a, |p| {
            p.gradient(r, radius, white(milk * 0.8), white(milk * 0.4), [0.0, 1.0]);
            p.stroke(r, radius, 1.5, white(0.18));
        });
    }

    // ───────────────────────── Texto ─────────────────────────

    /// A textura de um texto é a mesma onde quer que ele apareça igual.
    fn slot(s: &str, f: Font) -> String {
        format!("pc|{}|{}|{:.1}|{:.2}|{s}", f.family, f.weight, f.size, f.letter_em)
    }

    pub fn measure(&mut self, s: &str, mut f: Font) -> [f32; 2] {
        f.size *= self.ink;
        let l = self.p.layout(&Self::slot(s, f), s, f, 0.0, TextAlignment::Start);
        let k = self.p.k * self.ink;
        [l.width / k, l.height / k]
    }

    /// Texto numa linha com o meio da altura em `y`. Devolve a largura.
    pub fn text(&mut self, s: &str, f: Font, x: f32, y: f32, at: At, color: [f32; 4]) -> f32 {
        if color[3] * self.p.opacity <= 0.002 {
            return self.put(s, f, x, y, at, color);
        }
        // O lugar é o ponto nas coordenadas de antes da transformação: a página pode girar e
        // deslizar sem o texto parecer outro. Sem entrada em fade: o que é arrastado muda de lugar.
        let place = ("pc", f.family, f.weight, f.size.to_bits(), at as u8, x.round() as i32, y.round() as i32, self.z);
        let m = crate::ui::fx::morph(crate::ui::fx::key(place), s, false);
        let faded = |a: f32| [color[0], color[1], color[2], color[3] * a];
        if let Some((old, a)) = m.old {
            self.put(&old, f, x, y, at, faded(a));
        }
        self.put(s, f, x, y, at, faded(m.a))
    }

    fn put(&mut self, s: &str, mut f: Font, x: f32, y: f32, at: At, color: [f32; 4]) -> f32 {
        let ink = self.ink;
        f.size *= ink;
        let slot = Self::slot(s, f);
        let k = self.p.k;
        let l = self.p.layout(&slot, s, f, 0.0, TextAlignment::Start);
        // Pixels do texto por unidade de desenho.
        let per = k * ink;
        let w = l.width / per;
        if l.empty || color[3] * self.p.opacity <= 0.002 {
            return w;
        }
        let left = match at {
            At::Left => x,
            At::Mid => x - w * 0.5,
            At::Right => x - w,
        };
        let [dx, dy] = crate::ui::ink::shift(f, s, &l, k, at == At::Mid);
        let top = y - l.height / per * 0.5;
        let c = self.px(left + (dx + l.quad_width * 0.5) / per, top + (dy + l.quad_height * 0.5) / per);
        let (z, m) = (self.z, self.xf.m.map(|v| v / ink));
        let Some(clip) = self.within else {
            self.p.text_quad(z, &slot, &l, c, m, color);
            return w;
        };
        if let Some(id) = self.p.text_texture(&slot, &l) {
            let r = self.on_screen(clip);
            let q = QuadInstance::new(c, [l.quad_width * 0.5, l.quad_height * 0.5], m, 1.0)
                .kind(QuadKind::Mask)
                .color(color)
                .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]])
                .clip([(r.x + r.w * 0.5) * k, (r.y + r.h * 0.5) * k], [r.w * 0.5 * k, r.h * 0.5 * k], 0.0);
            self.p.push(z, id, q);
        }
        w
    }

    /// O texto encurtado com reticências até caber em `max`.
    pub fn fit(&mut self, s: &str, f: Font, max: f32) -> String {
        let w = self.measure(s, f)[0];
        let n = s.chars().count();
        if w <= max || n < 4 {
            return s.to_string();
        }
        let keep = (n as f32 * max / w * 0.94) as usize;
        s.chars().take(keep.saturating_sub(1).max(1)).collect::<String>().trim_end().to_string() + "…"
    }

    /// Rótulo sobre o fundo: branco com uma sombra curta, legível em qualquer cor.
    pub fn label(&mut self, s: &str, f: Font, x: f32, y: f32, at: At, a: f32) {
        self.text(s, f, x, y + 2.0, at, [0.0, 0.0, 0.0, 0.45 * a]);
        self.text(s, f, x, y, at, white(a));
    }

    /// Símbolo da fonte de ícones do Windows, centrado.
    pub fn glyph(&mut self, g: char, size: f32, c: [f32; 2], color: [f32; 4]) {
        let mut b = [0u8; 4];
        self.text(g.encode_utf8(&mut b), Font::new(crate::ui::paint::icon_font(), size, 400), c[0], c[1], At::Mid, color);
    }

    // ───────────────────────── Peças ─────────────────────────

    /// Anel do foco: aceso `t` em volta de `r`, sempre no lugar do próprio item.
    pub fn ring(&mut self, r: R, radius: f32, t: f32) {
        self.stroke(r, radius, 4.0, white(t));
    }

    /// Dicas de botão no canto de baixo, da direita para a esquerda.
    pub fn hints(&mut self, list: &[(&[NavAction], &str)], a: f32) {
        let mut x = 1824.0;
        let (words, cap) = (Font::new(HEAD, 21.0, 500), Font::new(HEAD, 18.0, 600));
        self.fade(a, |p| {
            for (keys, what) in list.iter().rev() {
                let caps: Vec<&str> = keys.iter().map(|k| prism_ui::input::hint(*k)).filter(|g| !g.is_empty()).collect();
                if caps.is_empty() {
                    continue;
                }
                x -= p.measure(what, words)[0];
                p.label(what, words, x, 1028.0, At::Left, 0.8);
                x -= 10.0;
                for g in caps.iter().rev() {
                    let w = (p.measure(g, cap)[0] + 20.0).max(32.0);
                    x -= w;
                    p.key(R::new(x, 1012.0, w, 32.0), 16.0);
                    p.text(g, cap, x + w * 0.5, 1028.0, At::Mid, white(1.0));
                    x -= 6.0;
                }
                x -= 28.0;
            }
        });
    }

    /// Quadro novo do fundo com a mesma textura: a cena guardada só é refeita se algo nela mudar.
    pub fn wall_frame(&mut self, layers: Vec<walls::Layer>) -> Option<walls::Ready> {
        walls::frame(&mut self.p, layers)
    }
}
