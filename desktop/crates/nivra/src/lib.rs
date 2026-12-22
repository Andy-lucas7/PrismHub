//! # Nivra
//!
//! Lib gráfica 2D em Rust, extraída do PrismView e refinada no PrismHub. Desenha formas, texto,
//! imagens e vidro na GPU; não tem botões, foco nem layout (isso é da lib de UI de cada app), nem
//! cena 3D, áudio ou vídeo (isso é do motor do PrismView).
//!
//! | Módulo | O que faz |
//! |---|---|
//! | [`renderer`] | O quadro inteiro pronto: comece por aqui |
//! | [`gpu`] | Contexto wgpu (DX12), superfícies de janela, perda de device |
//! | [`compositor`] | Quads SDF instanciados: cantos, bordas, gradientes, sombras, perspectiva |
//! | [`painter`] | Pincel de alto nível: retângulo, imagem, texto e vidro num só lugar |
//! | [`text`] | Texto (cosmic-text + glyphon) com um slot em cache por rótulo |
//! | [`glass`] | Vidro com blur Dual Kawase real |
//! | [`stages`] | Vidro dentro de vidro: cada placa borra o que está logo atrás dela |
//! | [`images`] | Decodificação em threads, mips e teto de memória |
//! | [`bake`] | Desenhos feitos uma vez na GPU e guardados numa textura |
//! | [`mipgen`] | Geração de mips |
//! | [`governor`] | fps dinâmico e economia de energia |
//!
//! Caminho de um quadro: [`Renderer::begin`] → desenhar com o [`Painter`] → [`Renderer::finish`] →
//! [`Renderer::present`].
//!
//! Regras: nada de `unwrap`/`expect` no caminho do quadro, nada de alocar por quadro quando nada
//! mudou, e nenhum código de sistema operacional fora de [`system_fonts`]. Cores são RGBA com alpha
//! **direto** (o shader pré-multiplica).

pub mod bake;
pub mod compositor;
pub mod geom;
pub mod glass;
pub mod governor;
pub mod gpu;
pub mod images;
pub mod mipgen;
pub mod painter;
pub mod renderer;
pub mod stages;
#[cfg(windows)]
pub mod system_fonts;
pub mod text;

pub use geom::Rect;
pub use painter::{Font, GlassLook, Painter, TextTextures, Tools};
pub use renderer::Renderer;
