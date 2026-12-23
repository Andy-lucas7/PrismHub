//! Arte procedural para jogo de console sem capa, como o `ProceduralConsoleBackdrop` do Android.
//! O desenho é do motor, na GPU (`fs_console` em `bake.wgsl`); aqui só as cores e o pedido.

use std::path::PathBuf;

use prism_library::Game;

/// Cores de identidade de cada console (as mesmas do Android; Xbox ganhou o verde da marca).
fn accents(key: &str) -> (u32, u32) {
    match key {
        "switch" => (0xE60012, 0x00B4D8),
        "switch2" => (0xFF3B30, 0x38BDF8),
        "ps4" => (0x3B82F6, 0x6366F1),
        "ps3" => (0x2563EB, 0x1E40AF),
        "ps2" => (0x1D4ED8, 0x0EA5E9),
        "ps1" => (0x6B7280, 0x2563EB),
        "vita" => (0x1E3A8A, 0x0EA5E9),
        "psp" => (0x111827, 0x3B82F6),
        "wiiu" => (0x009AC7, 0x2B2B2B),
        "wii" => (0x8FA3B8, 0x38BDF8),
        "gc" => (0x6A5ACD, 0x4338CA),
        "n64" => (0x16A34A, 0xDC2626),
        "snes" => (0x7C3AED, 0x9CA3AF),
        "nes" => (0xDC2626, 0x6B7280),
        "3ds" => (0xE11D48, 0x0EA5E9),
        "nds" => (0x64748B, 0x94A3B8),
        "gba" => (0x4F46E5, 0x7C3AED),
        "gbc" => (0xF59E0B, 0x10B981),
        "gb" => (0x65A30D, 0x4D7C0F),
        "dreamcast" => (0xEA580C, 0x2563EB),
        "saturn" => (0x1F2937, 0x6366F1),
        "genesis" => (0x111111, 0xDC2626),
        "sms" => (0x991B1B, 0x1F2937),
        "arcade" => (0xDB2777, 0x7C3AED),
        "xbox" | "x360" => (0x107C10, 0x5DC21E),
        _ => (0xA855F7, 0xEC4899),
    }
}

/// O jogo pede arte procedural? Só console (emulado ou port), e só sem nenhuma imagem própria.
pub fn applies(g: &Game) -> bool {
    if g.platform.key() == "pc" {
        return false;
    }
    let a = &g.art;
    ![&a.cover, &a.wide, &a.hero, &a.icon].into_iter().flatten().any(|p| prism_library::art::is_image(p))
}

/// Arte vertical (2:3) do console do jogo, quando ele não tem nenhuma.
pub fn cover(g: &Game) -> Option<PathBuf> {
    applies(g).then(|| get(g.platform.key(), false)).flatten()
}

/// Arte larga (16:9) do console do jogo, quando ele não tem nenhuma.
pub fn wide(g: &Game) -> Option<PathBuf> {
    applies(g).then(|| get(g.platform.key(), true)).flatten()
}

fn get(key: &str, wide: bool) -> Option<PathBuf> {
    let size = if wide { (960, 540) } else { (400, 600) };
    Some(super::baked::console_path(accents(key), size, crate::ui::consoles::logo(key).as_deref()))
}
