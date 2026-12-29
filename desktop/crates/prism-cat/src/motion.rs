//! Matemática de animação do gato: curvas `cubic-bezier` do CSS, transformações 2D e trilhas de
//! keyframes com a mesma semântica das animações do canvas de design (`@keyframes`).
//!
//! Tudo aqui é puro (sem GPU), sem alocação e testável.

/// Curva `cubic-bezier(x1, y1, x2, y2)` do CSS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bez(pub f32, pub f32, pub f32, pub f32);

impl Bez {
    pub const LINEAR: Self = Self(0.0, 0.0, 1.0, 1.0);
    pub const EASE_IN_OUT: Self = Self(0.42, 0.0, 0.58, 1.0);

    /// Progresso suavizado para `x` em 0..1 (pode passar de 0..1 em curvas com mola).
    pub fn y(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        if self == Self::LINEAR {
            return x;
        }
        let Self(x1, y1, x2, y2) = self;
        let bx = |t: f32| {
            3.0 * (1.0 - t) * (1.0 - t) * t * x1 + 3.0 * (1.0 - t) * t * t * x2 + t * t * t
        };
        let by = |t: f32| {
            3.0 * (1.0 - t) * (1.0 - t) * t * y1 + 3.0 * (1.0 - t) * t * t * y2 + t * t * t
        };
        let dx = |t: f32| {
            3.0 * (1.0 - t) * (1.0 - t) * x1
                + 6.0 * (1.0 - t) * t * (x2 - x1)
                + 3.0 * t * t * (1.0 - x2)
        };
        // Newton a partir de t = x; cai para bisseção se a derivada some.
        let mut t = x;
        for _ in 0..8 {
            let err = bx(t) - x;
            if err.abs() < 1e-5 {
                return by(t);
            }
            let d = dx(t);
            if d.abs() < 1e-6 {
                break;
            }
            t = (t - err / d).clamp(0.0, 1.0);
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        t = x;
        for _ in 0..24 {
            let v = bx(t);
            if (v - x).abs() < 1e-5 {
                break;
            }
            if v < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        by(t)
    }
}

/// Transformação no estilo CSS, aplicada na ordem `translate · skewX · scale · skewY` (a ordem de
/// todas as listas do canvas). Ângulos em graus, translações em unidades do desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub tx: f32,
    pub ty: f32,
    pub sx: f32,
    pub sy: f32,
    pub skx: f32,
    pub sky: f32,
}

impl Xf {
    pub const I: Self = Self {
        tx: 0.0,
        ty: 0.0,
        sx: 1.0,
        sy: 1.0,
        skx: 0.0,
        sky: 0.0,
    };

    pub const fn tr(tx: f32, ty: f32) -> Self {
        Self { tx, ty, ..Self::I }
    }
    pub const fn s(sx: f32, sy: f32) -> Self {
        Self { sx, sy, ..Self::I }
    }
    pub const fn u(s: f32) -> Self {
        Self::s(s, s)
    }
    #[must_use]
    pub const fn scale(mut self, sx: f32, sy: f32) -> Self {
        self.sx = sx;
        self.sy = sy;
        self
    }
    #[must_use]
    pub const fn skew_x(mut self, deg: f32) -> Self {
        self.skx = deg;
        self
    }
    #[must_use]
    pub const fn skew_y(mut self, deg: f32) -> Self {
        self.sky = deg;
        self
    }

    pub fn lerp(a: Self, b: Self, t: f32) -> Self {
        let l = |x: f32, y: f32| x + (y - x) * t;
        Self {
            tx: l(a.tx, b.tx),
            ty: l(a.ty, b.ty),
            sx: l(a.sx, b.sx),
            sy: l(a.sy, b.sy),
            skx: l(a.skx, b.skx),
            sky: l(a.sky, b.sky),
        }
    }

    /// Matriz desta transformação em torno de `origin` (o `transform-origin` do CSS).
    pub fn about(self, origin: [f32; 2]) -> Affine {
        let tan = |deg: f32| deg.to_radians().tan();
        let m = Affine::translate(origin[0] + self.tx, origin[1] + self.ty)
            .then_local(Affine {
                a: 1.0,
                b: 0.0,
                c: tan(self.skx),
                d: 1.0,
                e: 0.0,
                f: 0.0,
            })
            .then_local(Affine {
                a: self.sx,
                b: 0.0,
                c: 0.0,
                d: self.sy,
                e: 0.0,
                f: 0.0,
            })
            .then_local(Affine {
                a: 1.0,
                b: tan(self.sky),
                c: 0.0,
                d: 1.0,
                e: 0.0,
                f: 0.0,
            });
        m.then_local(Affine::translate(-origin[0], -origin[1]))
    }
}

/// Afim 2D: `(x, y) → (a·x + c·y + e, b·x + d·y + f)`. Colunas X = (a, b), Y = (c, d).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub const fn translate(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }
    pub const fn scale(s: f32) -> Self {
        Self {
            a: s,
            d: s,
            ..Self::IDENTITY
        }
    }

    /// `self · inner`: aplica `inner` primeiro (como grupos SVG aninhados).
    #[must_use]
    pub fn then_local(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(self, p: [f32; 2]) -> [f32; 2] {
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    /// Parte linear como `basis` do `QuadInstance` (colunas X e Y).
    pub fn basis(self) -> [f32; 4] {
        [self.a, self.b, self.c, self.d]
    }

    /// Escala média (raiz do determinante), para o antialiasing.
    pub fn mean_scale(self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    pub fn inverse(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-9 {
            return None;
        }
        let inv = 1.0 / det;
        let (a, b, c, d) = (self.d * inv, -self.b * inv, -self.c * inv, self.a * inv);
        Some(Self {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }
}

/// Um keyframe: posição (0..1), valor e, opcionalmente, a curva do trecho que começa nele
/// (`animation-timing-function` dentro do keyframe).
#[derive(Clone, Copy, Debug)]
pub struct Key<V> {
    pub at: f32,
    pub v: V,
    pub ease: Option<Bez>,
}

pub const fn k<V>(at: f32, v: V) -> Key<V> {
    Key { at, v, ease: None }
}
pub const fn ke<V>(at: f32, v: V, ease: Bez) -> Key<V> {
    Key {
        at,
        v,
        ease: Some(ease),
    }
}

/// Valor interpolável.
pub trait Lerp: Copy {
    fn lerp(a: Self, b: Self, t: f32) -> Self;
}
impl Lerp for f32 {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        a + (b - a) * t
    }
}
impl Lerp for Xf {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        Xf::lerp(a, b, t)
    }
}

/// Amostra `keys` (ordenados por `at`, primeiro em 0 e último em 1) no progresso `p`.
pub fn sample<V: Lerp>(keys: &[Key<V>], default: Bez, p: f32) -> Option<V> {
    let first = keys.first()?;
    if p <= first.at {
        return Some(first.v);
    }
    for w in keys.windows(2) {
        let (k0, k1) = (&w[0], &w[1]);
        if p <= k1.at {
            let span = k1.at - k0.at;
            if span <= 0.0 {
                return Some(k1.v);
            }
            let ease = k0.ease.unwrap_or(default);
            return Some(V::lerp(k0.v, k1.v, ease.y((p - k0.at) / span)));
        }
    }
    keys.last().map(|k| k.v)
}

/// Progresso de uma animação infinita de `dur` s no tempo `t` (s), com `delay` (negativo adianta).
/// `None` antes do atraso positivo (o estilo base vale nesse intervalo).
pub fn cycle(t: f32, dur: f32, delay: f32) -> Option<f32> {
    let local = t - delay;
    if local < 0.0 || dur <= 0.0 {
        return None;
    }
    Some((local / dur).fract())
}

/// Como `cycle`, para `animation-direction: alternate` (vai e volta).
pub fn cycle_alternate(t: f32, dur: f32) -> f32 {
    if dur <= 0.0 {
        return 0.0;
    }
    let n = (t / dur).max(0.0);
    let p = n.fract();
    if (n as u64).is_multiple_of(2) {
        p
    } else {
        1.0 - p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_endpoints_and_linear() {
        let e = Bez(0.45, 0.0, 0.2, 1.0);
        assert!(e.y(0.0).abs() < 1e-4);
        assert!((e.y(1.0) - 1.0).abs() < 1e-4);
        assert!((Bez::LINEAR.y(0.3) - 0.3).abs() < 1e-6);
        // Curva com mola passa de 1.
        assert!(Bez(0.34, 1.56, 0.64, 1.0).y(0.6) > 1.0);
    }

    #[test]
    fn affine_compose_and_inverse() {
        let m = Xf::tr(3.0, -2.0)
            .scale(2.0, 0.5)
            .skew_y(10.0)
            .about([5.0, 5.0]);
        let p = [7.0, 1.0];
        let q = m.inverse().map(|i| i.apply(m.apply(p)));
        let q = q.unwrap_or([f32::NAN; 2]);
        assert!((q[0] - p[0]).abs() < 1e-4 && (q[1] - p[1]).abs() < 1e-4);
        // A origem só se move pela translação.
        let o = Xf::s(3.0, 3.0).about([5.0, 5.0]).apply([5.0, 5.0]);
        assert!((o[0] - 5.0).abs() < 1e-5 && (o[1] - 5.0).abs() < 1e-5);
    }

    #[test]
    fn keyframes_hold_and_interpolate() {
        let keys = [k(0.0, 0.0f32), k(0.5, 1.0), k(1.0, 1.0)];
        assert_eq!(sample(&keys, Bez::LINEAR, 0.25), Some(0.5));
        assert_eq!(sample(&keys, Bez::LINEAR, 0.75), Some(1.0));
        assert_eq!(cycle(1.0, 2.0, 1.5), None);
        assert_eq!(cycle(2.5, 2.0, -0.5), Some(0.5));
        assert!((cycle_alternate(1.5, 1.0) - 0.5).abs() < 1e-6);
        assert!((cycle_alternate(1.25, 1.0) - 0.75).abs() < 1e-6);
    }
}
