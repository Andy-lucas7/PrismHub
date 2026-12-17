//! O mascote do PrismHub: o gato vivo, nativo no prism-engine.
//!
//! Branco, com a orelha da nossa direita em vidro translúcido, squash & stretch, olhos em
//! pseudo-3D, brilho desfocado (Kawase) e piscadela só do olho direito. Fiel ao canvas de design
//! (seção Mascote), keyframe a keyframe.
//!
//! Uso (por frame, sem alocação):
//!
//! ```ignore
//! // Uma vez, depois de criar o compositor:
//! let assets = CatAssets::new(&mut compositor, device, queue)?;
//! let mut cat = Cat::new(CatMode::Intro);
//!
//! // A cada frame:
//! cat.update(dt);
//! let place = CatPlacement::intro(viewport);
//! if let Some(title) = assets.draw(&mut canvas, 40, place, &cat.pose()) {
//!     // desenhar "PrismHub" (Outfit 700, branco) em title.baseline_center, z 43
//! }
//! if cat.intro_finished() { /* ir para a biblioteca */ }
//! ```
//!
//! * Entrada: [`CatMode::Intro`] + [`CatPlacement::intro`].
//! * Carregamento: [`CatMode::Loading`] + [`CatPlacement::loading`] + [`draw_loading_grid`].
//! * Tutorial: [`CatMode::Guide`] + [`CatPlacement::guide`] + [`Tutorial`]; [`Cat::poke`] ao
//!   tocar no gato ([`CatAssets::hit`]).
//! * "Reduzir movimento": [`Cat::set_reduced_motion`] deixa tudo parado.

pub mod motion;
pub mod pose;
pub mod raster;
pub mod render;
pub mod shape;
pub mod tutorial;

pub use pose::{Cat, CatMode, CatPose, INTRO_SECS};
pub use render::{draw_loading_grid, CatAssets, CatPlacement, IntroTitle};
pub use tutorial::{Tutorial, TutorialTarget};
