//! Vidro em camadas: uma placa de vidro dentro de outra borra o que está logo atrás dela (o painel
//! de baixo já desenhado), e não o fundo cru.
//!
//! [`GlassStages::assign`] dá um nível a cada vidro (0 = sobre o fundo; +1 para cada vidro maior que
//! o contém por baixo). [`GlassStages::render`] desenha o canvas em trechos: a cada nível novo,
//! copia o que já está pronto e prepara o blur daquele nível contra a cópia.

use crate::compositor::{Canvas, Compositor2D, TextureId};
use crate::glass::{GlassBackdrop, GlassLayer, GlassRenderer};

/// Nível máximo de aninhamento; daí em diante os vidros dividem a mesma cópia.
const MAX_LEVEL: u32 = 3;

/// Níveis dos vidros de um canvas. Guarde um por canvas e chame `assign` a cada quadro.
#[derive(Default)]
pub struct GlassStages {
    level: Vec<u32>,
    by_level: [Vec<u32>; MAX_LEVEL as usize + 1],
}

/// Onde [`GlassStages::render`] desenha: a textura do canvas e a cópia usada como fundo dos vidros
/// aninhados, do mesmo tamanho e formato (`COPY_SRC` na primeira, `COPY_DST` na segunda).
#[derive(Clone, Copy)]
pub struct StageTarget<'a> {
    pub texture: &'a wgpu::Texture,
    pub view: &'a wgpu::TextureView,
    pub snapshot: &'a wgpu::Texture,
    pub size: (u32, u32),
    pub clear: [f32; 4],
}

/// O que o blur precisa para rodar neste quadro.
#[derive(Clone, Copy)]
pub struct StageGpu<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub frame_token: u64,
}

impl GlassStages {
    pub fn new() -> Self {
        Self::default()
    }

    /// Calcula os níveis dos vidros de `canvas` (depois de `Canvas::flush`) e troca o fundo dos
    /// aninhados por `snapshot(nível)`. Chamar antes de `GlassRenderer::flush`.
    pub fn assign(&mut self, layer: &mut GlassLayer, canvas: &Canvas, snapshot: impl Fn(u32) -> GlassBackdrop) {
        let order = &canvas.stage_markers;
        let upright = |b: [f32; 4]| (b[0] - 1.0).abs() < 1e-3 && (b[3] - 1.0).abs() < 1e-3 && b[1].abs() < 1e-3 && b[2].abs() < 1e-3;
        self.level.clear();
        self.level.resize(layer.len(), 0);
        for (j, &m) in order.iter().enumerate() {
            let Some((c, h, b)) = layer.extent(m as usize) else { continue };
            if !upright(b) {
                continue;
            }
            let mut lv = 0u32;
            for &e in &order[..j] {
                let Some((ec, eh, eb)) = layer.extent(e as usize) else { continue };
                let inside = (c[0] - ec[0]).abs() + h[0] <= eh[0] + 1.5 && (c[1] - ec[1]).abs() + h[1] <= eh[1] + 1.5;
                let smaller = h[0] + 2.0 < eh[0] || h[1] + 2.0 < eh[1];
                if upright(eb) && inside && smaller {
                    lv = lv.max(self.level_of(e) + 1);
                }
            }
            if let Some(slot) = self.level.get_mut(m as usize) {
                *slot = lv.min(MAX_LEVEL);
            }
        }
        for list in &mut self.by_level {
            list.clear();
        }
        for &m in order {
            let l = self.level_of(m);
            if l >= 1 {
                layer.set_backdrop(m as usize, snapshot(l));
            }
            self.by_level[l as usize].push(m);
        }
    }

    fn level_of(&self, marker: u32) -> u32 {
        self.level.get(marker as usize).copied().unwrap_or(0)
    }

    /// Há vidro dentro de vidro neste canvas?
    pub fn nested(&self) -> bool {
        self.by_level.iter().skip(1).any(|l| !l.is_empty())
    }

    /// Prepara o blur dos vidros que ficam direto sobre o fundo. Entre
    /// `GlassRenderer::begin_prepare` e `finish_prepare`.
    pub fn prepare_base<'v, B>(&self, glass: &mut GlassRenderer, layer: &mut GlassLayer, encoder: &mut wgpu::CommandEncoder, gpu: StageGpu<'_>, backdrop: &B)
    where
        B: Fn(TextureId) -> Option<(&'v wgpu::TextureView, u64)>,
    {
        glass.prepare_markers(gpu.device, gpu.queue, encoder, layer, &self.by_level[0], gpu.frame_token, backdrop, |_| None);
    }

    /// Desenha `canvas` em `target`, nível por nível. Chamar depois de `prepare_base`.
    #[allow(clippy::too_many_arguments)]
    pub fn render<'v, B>(
        &self,
        compositor: &Compositor2D,
        glass: &mut GlassRenderer,
        layer: &mut GlassLayer,
        encoder: &mut wgpu::CommandEncoder,
        gpu: StageGpu<'_>,
        canvas: &Canvas,
        target: StageTarget<'_>,
        backdrop: &B,
    ) where
        B: Fn(TextureId) -> Option<(&'v wgpu::TextureView, u64)>,
    {
        let cuts = compositor.level_cuts(canvas, |m| self.level_of(m));
        let mut start = 0usize;
        let mut clear = Some(target.clear);
        let mut prepared = 0u32;
        for (cut, level) in cuts {
            {
                let (g, l) = (&*glass, &*layer);
                compositor.render_range_with(encoder, target.view, clear.take(), canvas, start..cut, |pass, m| g.draw(l, pass, m));
            }
            encoder.copy_texture_to_texture(
                target.texture.as_image_copy(),
                target.snapshot.as_image_copy(),
                wgpu::Extent3d { width: target.size.0, height: target.size.1, depth_or_array_layers: 1 },
            );
            for l in (prepared + 1)..=level {
                if let Some(list) = self.by_level.get(l as usize) {
                    glass.prepare_markers(gpu.device, gpu.queue, encoder, layer, list, gpu.frame_token, backdrop, |_| None);
                }
            }
            prepared = level;
            start = cut;
        }
        let total = compositor.batch_count(canvas);
        let (g, l) = (&*glass, &*layer);
        compositor.render_range_with(encoder, target.view, clear.take(), canvas, start..total, |pass, m| g.draw(l, pass, m));
    }
}
