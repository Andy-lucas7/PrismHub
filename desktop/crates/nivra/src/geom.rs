//! Geometria do pincel: retângulo, base afim e recorte de imagem.

/// Sem rotação nem escala.
pub const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

/// Retângulo (canto superior esquerdo + tamanho).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn center(&self) -> [f32; 2] {
        [self.x + self.w * 0.5, self.y + self.h * 0.5]
    }
    pub fn half(&self) -> [f32; 2] {
        [self.w * 0.5, self.h * 0.5]
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn outset(&self, d: f32) -> Self {
        self.inset(-d)
    }
    /// Escala em torno do centro.
    pub fn scaled(&self, k: f32) -> Self {
        let c = self.center();
        Self::new(c[0] - self.w * k * 0.5, c[1] - self.h * k * 0.5, self.w * k, self.h * k)
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn lerp(a: Self, b: Self, t: f32) -> Self {
        Self::new(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.w, b.w, t), lerp(a.h, b.h, t))
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Base afim `[m00, m10, m01, m11]` com escala `sx`/`sy` e rotação `angle` (rad).
pub fn basis(sx: f32, sy: f32, angle: f32) -> [f32; 4] {
    let (s, c) = angle.sin_cos();
    [c * sx, s * sx, -s * sy, c * sy]
}

/// UV que corta a imagem para cobrir `dst` sem esticar (`object-fit: cover`). `focus` diz que
/// parte fica: `(0.5, 0.5)` = centro, `(0.0, 0.0)` = canto superior esquerdo.
pub fn cover_uv(img: (f32, f32), dst: (f32, f32), focus: (f32, f32)) -> [f32; 4] {
    let ia = img.0.max(1.0) / img.1.max(1.0);
    let da = dst.0.max(1e-3) / dst.1.max(1e-3);
    if ia > da {
        let u = da / ia;
        let x0 = (1.0 - u) * focus.0;
        [x0, 0.0, x0 + u, 1.0]
    } else {
        let v = ia / da;
        let y0 = (1.0 - v) * focus.1;
        [0.0, y0, 1.0, y0 + v]
    }
}

/// Imagem inteira dentro de `area` (`contain`). `align` encosta a sobra: `[0, 0]` = em cima à
/// esquerda, `[0.5, 0.5]` = centro, `[0, 1]` = embaixo à esquerda.
pub fn contain(img: (f32, f32), area: Rect, align: [f32; 2]) -> Rect {
    let (iw, ih) = (img.0.max(1.0), img.1.max(1.0));
    let k = (area.w / iw).min(area.h / ih);
    let (w, h) = (iw * k, ih * k);
    Rect::new(area.x + (area.w - w) * align[0], area.y + (area.h - h) * align[1], w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crops_only_the_long_side() {
        assert_eq!(cover_uv((200.0, 100.0), (100.0, 100.0), (0.5, 0.5)), [0.25, 0.0, 0.75, 1.0]);
        assert_eq!(cover_uv((100.0, 200.0), (100.0, 100.0), (0.5, 0.0)), [0.0, 0.0, 1.0, 0.5]);
        assert_eq!(cover_uv((160.0, 90.0), (320.0, 180.0), (0.5, 0.5)), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn contain_keeps_aspect_and_aligns() {
        let area = Rect::new(10.0, 10.0, 100.0, 100.0);
        assert_eq!(contain((200.0, 100.0), area, [0.0, 1.0]), Rect::new(10.0, 60.0, 100.0, 50.0));
        assert_eq!(contain((200.0, 100.0), area, [0.5, 0.5]), Rect::new(10.0, 35.0, 100.0, 50.0));
        assert_eq!(contain((50.0, 100.0), area, [0.5, 1.0]), Rect::new(35.0, 10.0, 50.0, 100.0));
    }
}
