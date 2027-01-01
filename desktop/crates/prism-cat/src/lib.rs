//! O mascote do PrismHub: o gato vivo, nativo no Nivra.
//!
//! Branco, com a orelha da nossa direita em vidro translúcido, squash & stretch, olhos em
//! pseudo-3D, brilho desfocado (Kawase) e piscadela só do olho direito. Fiel ao canvas de design
//! (seção Mascote), keyframe a keyframe.
//!
//! Uso (por frame, sem alocação):
//!
//! ```ignore
//! // Uma vez, depois de criar o compositor:
//! let assets = CatAssets::new(&mut compositor, device, queue, 1080)?;
//! std::thread::spawn(|| { prism_cat::sound::intro_wav(); }); // prepara o som
//!
//! // Entrada (igual à do Android, mais fluida):
//! let mut hero = HeroIntro::new();
//! prism_cat::sound::play_intro();
//! // a cada frame:
//! hero.update(dt);
//! let frame = hero.frame(viewport, [title_w, title_h]); // "PrismHub" medido em title_font_px
//! hero.draw(&mut canvas, &assets, 10, viewport, &frame);
//! // o app desenha "PrismHub", a frase e o botão com frame.title / tagline / cta (z ≥ 15)
//! ```
//!
//! * Entrada: [`HeroIntro`] + [`sound`].
//! * Carregamento: [`CatMode::Loading`] + [`CatPlacement::loading`] + [`draw_loading_grid`].
//! * Tutorial: [`CatMode::Guide`] + [`CatPlacement::guide`] + [`Tutorial`]; [`Cat::poke`] ao
//!   tocar no gato ([`CatAssets::hit`]).
//! * "Reduzir movimento": `set_reduced_motion(true)` deixa tudo parado.

pub mod intro;
pub mod motion;
pub mod pose;
pub mod raster;
pub mod render;
pub mod shape;
pub mod sound;
pub mod tutorial;

pub use intro::{ambient_lights, title_font_px, AmbientLight, HeroFrame, HeroIntro, AMBIENT_LIGHTS, AMBIENT_SECS, HERO_SECS};
pub use pose::{Cat, CatMode, CatPose, HeroDrive};
pub use render::{draw_loading_grid, CatAssets, CatPlacement, GLOSS_SLANT};
pub use tutorial::Tutorial;
