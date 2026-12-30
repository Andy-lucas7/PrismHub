//! Leitor de jogos do PrismHub para PC.
//!
//! - Lojas e serviços: Steam (e atalhos não Steam), Epic, GOG, Xbox/Game Pass, EA, Ubisoft,
//!   Battle.net, itch, Amazon, Riot, Rockstar, HoYoPlay.
//! - Emuladores (perfis em `emu/profiles.json`): pastas e listas que cada emulador já conhece,
//!   mais pastas de ROM do usuário.
//! - Jogos fora de loja: repacks, cópias piratas, jogos do GitHub/itch e ports, por heurística
//!   com nota (engine, crack/emulador de Steam, APIs gráficas, entradas de desinstalação, atalhos).
//! - Outros hubs (LaunchBox, Heroic) só por importação manual.
//!
//! Uso típico pela UI:
//! ```no_run
//! let mut lib = prism_library::Library::open(&prism_library::Library::default_dir());
//! let first_frame = lib.games().len();      // do snapshot, na hora
//! let report = lib.refresh();               // numa thread: só relê o que mudou
//! let hits = lib.search("gta 5 steam:");
//! let menu = lib.add_menu();
//! # let _ = (first_frame, report, hits, menu);
//! ```

pub mod art;
pub mod backup;
pub mod config;
pub mod emu;
pub mod hubs;
pub mod info;
pub mod library;
pub mod menu;
pub mod model;
mod par;
pub mod running;
pub mod search;
pub mod sources;
pub mod store;
pub mod text;
pub mod util;

pub use art::{ArtKind, ArtMatch};
pub use config::{Config, RomDir};
pub use hubs::Hub;
pub use library::{Library, ScanReport};
pub use menu::{AddMenu, BrowseTarget, Candidate, MenuAction, MenuItem, MenuSection, SectionKind};
pub use model::{Art, Game, GameId, Launch, Picture, Platform, SourceKind};
