//! PrismHub desktop entry point. The UI engine (wgpu, ported from PrismView) lands here next;
//! for now the binary loads the shared library so packaging and the data contract are exercised end to end.

mod platform;

use prismhub_core::Library;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("prismhub {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let Some(path) = platform::library_path() else {
        eprintln!("prismhub: could not resolve a data directory");
        return ExitCode::FAILURE;
    };
    match Library::load(&path) {
        Ok(lib) => {
            println!(
                "PrismHub {} · {} entries · {}",
                env!("CARGO_PKG_VERSION"),
                lib.entries.len(),
                path.display()
            );
            for entry in lib.sorted().into_iter().filter(|e| !e.is_hidden) {
                println!(
                    "  {}{}",
                    if entry.is_favorite { "★ " } else { "  " },
                    entry.title
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("prismhub: {e} ({})", path.display());
            ExitCode::FAILURE
        }
    }
}
