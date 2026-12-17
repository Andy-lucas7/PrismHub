//! PrismHub core. Platform-neutral by rule: nothing here may import OS-specific code,
//! so the same crate backs every desktop target.

pub mod library;

/// Motion tokens generated from `shared/design/motion.tokens.json`.
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
pub mod tokens {
    include!(concat!(env!("OUT_DIR"), "/motion_tokens.rs"));
}

pub use library::{ConsolePlatform, HubEntry, HubSection, Library, LibraryError, SourceOrigin};
