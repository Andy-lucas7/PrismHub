//! O lado do PC sem o hub, para testar o app do celular: anuncia um jogo, lê o código do arquivo e transmite.
//! Uso: `stream-host <arquivo do código> [segundos] [capa.jpg] [janela em hexadecimal]`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use prism_stream::net::Offer;
use prism_stream::session::{Host, Status};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let file = a.first().expect("falta o arquivo do código");
    let secs = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let art = a.get(2).and_then(|f| std::fs::read(f).ok()).map(Arc::new);
    let window = a.get(3).and_then(|s| isize::from_str_radix(s, 16).ok()).unwrap_or(1);
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let host = Host::new("0000000000000000000000000000c0de".into(), "PC de teste".into(), Arc::new(|| {}), std::env::temp_dir().join("prism-stream-host.json"));
    host.announce(Some(Offer { title: "Jogo de teste".into(), art, playing: true, window: 0 }), true);
    let (start, mut last, mut used) = (Instant::now(), Status::Idle, String::new());
    let mut seen = 0;
    while start.elapsed() < Duration::from_secs(secs) {
        let s = host.status();
        if s != last {
            println!("{:.1} s: {s:?}", start.elapsed().as_secs_f32());
            last = s;
        }
        let n = host.phones().len();
        if n != seen {
            seen = n;
            println!("celulares na rede: {n}");
        }
        let code = std::fs::read_to_string(file).unwrap_or_default().trim().to_owned();
        if code.len() == 6 && code != used {
            used = code.clone();
            host.connect(&code, "Jogo de teste");
            host.set_window(window);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    host.stop();
    std::thread::sleep(Duration::from_millis(400));
}
