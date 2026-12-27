//! Navegação espacial: a seta vai ao controle mais perto naquele lado, como se vê na tela.

use prism_ui::Direction;

use crate::ui::paint::Rect;

/// Índice do vizinho de `rects[from]` na direção pedida. Sem vizinho, `None` (não dá a volta).
pub fn spatial(rects: &[Rect], from: usize, dir: Direction) -> Option<usize> {
    let cur = *rects.get(from)?;
    // Tudo vira "andar para frente" num eixo `a`, com `p` o eixo perpendicular.
    let axes = |r: &Rect| match dir {
        Direction::Down => (r.y, r.h, r.x, r.w),
        Direction::Up => (-(r.y + r.h), r.h, r.x, r.w),
        Direction::Right => (r.x, r.w, r.y, r.h),
        Direction::Left => (-(r.x + r.w), r.w, r.y, r.h),
    };
    let (a0, len0, p0, side0) = axes(&cur);
    rects
        .iter()
        .enumerate()
        .filter(|&(i, r)| i != from && r.w > 0.0 && r.h > 0.0)
        .filter_map(|(i, r)| {
            let (a, len, p, side) = axes(r);
            // Precisa começar depois do meio do atual e terminar depois dele.
            if a < a0 + len0 * 0.5 || a + len <= a0 + len0 {
                return None;
            }
            let gap = (a - (a0 + len0)).max(0.0);
            let apart = (p - (p0 + side0)).max(p0 - (p + side)).max(0.0);
            let center = ((p + side * 0.5) - (p0 + side0 * 0.5)).abs();
            Some((i, gap + apart * 3.0 + center * 0.1))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x, y, w, h)
    }

    #[test]
    fn down_goes_down_not_sideways() {
        // Duas colunas, três linhas: descer fica na coluna.
        let g: Vec<Rect> = (0..6).map(|i| r((i % 2) as f32 * 110.0, (i / 2) as f32 * 60.0, 100.0, 50.0)).collect();
        assert_eq!(spatial(&g, 0, Direction::Down), Some(2));
        assert_eq!(spatial(&g, 3, Direction::Down), Some(5));
        assert_eq!(spatial(&g, 3, Direction::Up), Some(1));
        assert_eq!(spatial(&g, 2, Direction::Right), Some(3));
        assert_eq!(spatial(&g, 4, Direction::Down), None);
        assert_eq!(spatial(&g, 0, Direction::Left), None);
    }

    #[test]
    fn wide_button_over_two_columns() {
        let g = [r(0.0, 0.0, 210.0, 80.0), r(0.0, 90.0, 100.0, 50.0), r(110.0, 90.0, 100.0, 50.0), r(400.0, 40.0, 100.0, 50.0)];
        assert_eq!(spatial(&g, 0, Direction::Down), Some(1));
        assert_eq!(spatial(&g, 2, Direction::Up), Some(0));
        assert_eq!(spatial(&g, 0, Direction::Right), Some(3));
    }
}
