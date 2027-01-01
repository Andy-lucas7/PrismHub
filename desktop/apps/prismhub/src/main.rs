//! PrismHub para PC: a janela Win32 com o motor Nivra (DX12), as telas e a sobreposição.
//! O leitor de jogos, o gato, a transmissão e a base de interface são crates próprios (`crates/`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod cast;
#[cfg(windows)]
mod cover;
#[cfg(windows)]
mod elevation;
mod wave;
#[cfg(windows)]
mod launch;
mod launch_wait;
#[cfg(all(windows, feature = "medir-memoria"))]
mod mem;
#[cfg(windows)]
mod mouse;
#[cfg(windows)]
mod mouse_driver;
mod prof;
#[cfg(windows)]
mod saber;
mod saver;
#[cfg(windows)]
mod sfx;
#[cfg(windows)]
mod startlog;
#[cfg(windows)]
mod screens;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod saves;
#[cfg(windows)]
mod textwatch;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod vdriver_job;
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
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(a) if a == launch::OPEN_ARG => std::process::exit(launch::open_requested(&args.collect::<Vec<_>>())),
        // Vigia das telas do ultrawide: só espera o app que o abriu.
        Some(a) if a == prism_stream::vdisplay::GUARD_ARG => {
            let pid = args.next().and_then(|p| p.to_str()?.parse().ok());
            if let (Some(pid), Some(mark)) = (pid, args.next()) {
                prism_stream::vdisplay::guard(pid, mark.as_ref());
            }
            return;
        }
        Some(a) if a == prism_stream::vdriver::INSTALL_ARG || a == prism_stream::vdriver::REMOVE_ARG => {
            std::process::exit(vdriver_job::elevated(a == prism_stream::vdriver::INSTALL_ARG, &args.collect::<Vec<_>>()));
        }
        Some(a) if a == overlay::tasks::KILL_ARG => std::process::exit(overlay::tasks::kill_elevated(&args.collect::<Vec<_>>())),
        Some(a) if a == prism_stream::vhid::INSTALL_ARG || a == prism_stream::vhid::REMOVE_ARG => {
            std::process::exit(mouse_driver::elevated(a == prism_stream::vhid::INSTALL_ARG, &args.collect::<Vec<_>>()));
        }
        Some(a) if a == overlay::perflog::ARG => std::process::exit(overlay::perflog::elevated(&args.collect::<Vec<_>>())),
        #[cfg(feature = "medir-memoria")]
        Some(a) if a == "--piso" => {
            let mut args = args.map(|a| a.to_string_lossy().into_owned());
            let mode = args.next().unwrap_or_default();
            let mut number = |or: u32| args.next().and_then(|a| a.parse().ok()).unwrap_or(or);
            let done = match mode.as_str() {
                "residente" => mem::resident::run(number(0), number(10).into(), number(1)),
                "faltas" => mem::faults::run(number(0), number(40)),
                _ => mem::floor::run(&mode),
            };
            if let Err(e) = done {
                eprintln!("{e}");
            }
            return;
        }
        _ => {}
    }
    prism_stream::vdisplay::recover(&prism_library::Library::default_dir().join("tela-virtual.txt"));
    let ran = window::run();
    overlay::fps::stop();
    saves::flush();
    if let Err(err) = ran {
        eprintln!("[prismhub] {err}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("[prismhub] por enquanto só há a janela Win32; o backend Linux vem depois.");
    std::process::exit(1);
}
