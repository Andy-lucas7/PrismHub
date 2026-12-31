//! Logos dos consoles (os mesmos do app Android) e ícones das lojas para as etiquetas.

use std::path::PathBuf;
use std::sync::OnceLock;

use super::later::Later;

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
    ("switch2", "switch_2", include_bytes!("../../assets/consoles/switch_2.webp")),
    ("vita", "vita", include_bytes!("../../assets/consoles/vita.webp")),
    ("wii", "wii", include_bytes!("../../assets/consoles/wii.webp")),
    ("wiiu", "wii_u", include_bytes!("../../assets/consoles/wii_u.webp")),
];

fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PrismHub").join("consolelogos")
}

/// Caminho do logo do console (extraído do executável na primeira vez). O disco só é consultado uma
/// vez por logo: cada card pede o dele a cada quadro.
pub fn logo(platform_key: &str) -> Option<PathBuf> {
    static PATHS: [OnceLock<Option<PathBuf>>; LOGOS.len()] = [const { OnceLock::new() }; LOGOS.len()];
    let i = LOGOS.iter().position(|(k, _, _)| *k == platform_key)?;
    let (_, name, bytes) = LOGOS[i];
    PATHS[i]
        .get_or_init(|| {
            let p = dir().join(format!("{name}.webp"));
            if !p.is_file() {
                std::fs::create_dir_all(dir()).ok()?;
                std::fs::write(&p, bytes).ok()?;
            }
            Some(p)
        })
        .clone()
}

/// Deixa os logos prontos fora da thread de desenho, ao abrir.
pub fn warm() {
    for (key, _, _) in LOGOS {
        logo(key);
    }
}

/// Ícone do iniciador da loja (do exe instalado), em cache. `None` também enquanto é extraído.
pub fn store_icon(source_key: &str) -> Option<PathBuf> {
    static STORE: Later<String, PathBuf> = Later::new();
    STORE.get(source_key, |key| {
        let exe = prism_library::sources::launcher_exe(key)?;
        let art = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?.join("PrismHub").join("art");
        let icon = prism_library::art::icon::exe_icon(&exe, &art)?;
        white_silhouette(&icon, key)
    })
}

/// Ícone branco vazado: a silhueta (canal alfa) do ícone da loja, sem cor nem fundo.
/// Ícones opacos (quadrado cheio) não têm silhueta útil: devolve `None` e a etiqueta usa o nome.
fn white_silhouette(src: &std::path::Path, key: &str) -> Option<PathBuf> {
    let out = dir().join(format!("store_{key}_white3.png"));
    if out.is_file() {
        return Some(out);
    }
    let mut img = image::open(src).ok()?.to_rgba8();
    let total = (img.width() * img.height()) as usize;
    let lum = |p: &image::Rgba<u8>| (0.2126 * p.0[0] as f32 + 0.7152 * p.0[1] as f32 + 0.0722 * p.0[2] as f32) / 255.0;
    let opaque: Vec<f32> = img.pixels().filter(|p| p.0[3] > 240).map(lum).collect();
    if opaque.len() * 100 > total * 85 && opaque.iter().sum::<f32>() / opaque.len().max(1) as f32 > 0.6 {
        return None; // quadrado claro e cheio: nada a vazar
    }
    // Ícone opaco de fundo escuro (Steam, Epic): o desenho claro vira a máscara.
    let by_lum = opaque.len() * 100 > total * 60;
    for p in img.pixels_mut() {
        let m = if by_lum { ((lum(p) - 0.72) / 0.2).clamp(0.0, 1.0) * (p.0[3] as f32 / 255.0) } else { p.0[3] as f32 / 255.0 };
        p.0 = [255, 255, 255, (m * 255.0) as u8];
    }
    std::fs::create_dir_all(dir()).ok()?;
    img.save_with_format(&out, image::ImageFormat::Png).ok()?;
    Some(out)
}

/// Jogo nativo do PC sem origem conhecida: avulso, atalho da Steam, importado ou manual
/// (fora lojas, ports e emuladores). A etiqueta vira o logo do Windows.
pub fn is_native_unknown(g: &prism_library::Game) -> bool {
    use prism_library::SourceKind::*;
    g.platform.key() == "pc" && matches!(g.source, Loose | SteamShortcut | HubImport | Manual)
}
