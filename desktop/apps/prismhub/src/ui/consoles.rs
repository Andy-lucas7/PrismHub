//! Logos dos consoles (os mesmos do app Android) e ícones das lojas para as etiquetas.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

const LOGOS: &[(&str, &str, &[u8])] = &[
    ("gc", "gamecube", include_bytes!("../../assets/consoles/gamecube.webp")),
    ("gb", "gb", include_bytes!("../../assets/consoles/gb.webp")),
    ("gba", "gba", include_bytes!("../../assets/consoles/gba.webp")),
    ("gbc", "gbc", include_bytes!("../../assets/consoles/gbc.webp")),
    ("3ds", "n3ds", include_bytes!("../../assets/consoles/n3ds.webp")),
    ("n64", "n64", include_bytes!("../../assets/consoles/n64.webp")),
    ("ps1", "ps1", include_bytes!("../../assets/consoles/ps1.webp")),
    ("ps2", "ps2", include_bytes!("../../assets/consoles/ps2.webp")),
    ("ps3", "ps3", include_bytes!("../../assets/consoles/ps3.webp")),
    ("ps4", "ps4", include_bytes!("../../assets/consoles/ps4.webp")),
    ("psp", "psp", include_bytes!("../../assets/consoles/psp.webp")),
    ("snes", "snes", include_bytes!("../../assets/consoles/snes.webp")),
    ("switch", "switch_1", include_bytes!("../../assets/consoles/switch_1.webp")),
    ("vita", "vita", include_bytes!("../../assets/consoles/vita.webp")),
    ("wii", "wii", include_bytes!("../../assets/consoles/wii.webp")),
    ("wiiu", "wii_u", include_bytes!("../../assets/consoles/wii_u.webp")),
];

fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PrismHub").join("consolelogos")
}

/// Caminho do logo do console (extraído do executável na primeira vez).
pub fn logo(platform_key: &str) -> Option<PathBuf> {
    let (_, name, bytes) = LOGOS.iter().find(|(k, _, _)| *k == platform_key)?;
    let p = dir().join(format!("{name}.webp"));
    if !p.is_file() {
        std::fs::create_dir_all(dir()).ok()?;
        std::fs::write(&p, bytes).ok()?;
    }
    Some(p)
}

static STORE: Mutex<Option<HashMap<String, Option<PathBuf>>>> = Mutex::new(None);

/// Ícone do iniciador da loja (do exe instalado), em cache.
pub fn store_icon(source_key: &str) -> Option<PathBuf> {
    let mut g = STORE.lock().ok()?;
    let m = g.get_or_insert_with(HashMap::new);
    m.entry(source_key.to_string())
        .or_insert_with(|| {
            let exe = prism_library::sources::launcher_exe(source_key)?;
            let art = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?.join("PrismHub").join("art");
            prism_library::art::icon::exe_icon(&exe, &art)
        })
        .clone()
}
