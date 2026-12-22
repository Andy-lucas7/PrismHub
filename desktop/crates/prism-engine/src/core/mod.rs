//! Núcleo independente de SO do motor.
//! Regra: nada aqui importa `windows`/Win32; só fala com a plataforma via handles brutos
//! (`raw-window-handle`) e injeções como `text::FontResolver`.

mod bake;
pub mod compositor;
pub mod glass;
pub mod governor;
pub mod gpu;
pub mod images;
mod mipgen;
pub mod text;
