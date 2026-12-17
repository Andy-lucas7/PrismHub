//! OS-specific paths. Kept out of prismhub-core by rule.

use std::{env, path::PathBuf};

const APP_DIR: &str = "PrismHub";
const LIBRARY_FILE: &str = "prism_library.json";

/// `PRISMHUB_DATA_DIR` overrides the platform default (useful for tests and portable installs).
pub fn library_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join(LIBRARY_FILE))
}

fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("PRISMHUB_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    platform_data_dir().map(|d| d.join(APP_DIR))
}

#[cfg(target_os = "windows")]
fn platform_data_dir() -> Option<PathBuf> {
    env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn platform_data_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_data_dir() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}
