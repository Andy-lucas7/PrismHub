//! PrismHub para PC: a janela Win32 com o motor Nivra (DX12), as telas e a sobreposição.
//! O leitor de jogos, o gato, a transmissão e a base de interface são crates próprios (`crates/`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod cast;
#[cfg(windows)]
mod cover;
mod wave;
#[cfg(windows)]
mod launch;
mod launch_wait;
mod prof;
#[cfg(windows)]
mod saber;
#[cfg(windows)]
mod sfx;
#[cfg(windows)]
mod screens;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod textwatch;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod window;

/// Grava ao lado e troca pelo arquivo final: uma queda no meio não deixa preferências pela metade.
fn write_whole(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(windows)]
fn main() {
    if let Err(err) = window::run() {
        eprintln!("[prismhub] {err}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("[prismhub] por enquanto só há a janela Win32; o backend Linux vem depois.");
    std::process::exit(1);
}
