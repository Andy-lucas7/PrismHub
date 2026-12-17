//! Motor de UI do PrismHub, copiado do `prismview-engine` do PrismView e reduzido ao que o hub usa:
//! contexto GPU (wgpu/DX12), compositor 2D de quads SDF, texto (glyphon + cosmic-text), vidro
//! óptico com blur Kawase, governor de FPS/energia e cache de imagens.
//!
//! Regra herdada do PrismView: `core/` nunca importa código de SO; fala com a plataforma só por
//! handles brutos (`raw-window-handle`) e injeções (ex.: `text::FontResolver`). O que é de SO fica
//! em `platform/`.

#[path = "core/mod.rs"]
pub mod engine_core;
pub mod platform;

pub use crate::engine_core::{compositor, glass, governor, gpu, images, text};
