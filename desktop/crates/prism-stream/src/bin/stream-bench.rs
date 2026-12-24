//! Mede captura, conversão e codificação do monitor principal. Uso: `stream-bench [altura] [fps] [kbps] [hevc|h264] [segundos] [arquivo]`.

use std::time::{Duration, Instant};

use prism_stream::{capture, nvenc, Codec};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: u32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (h, fps, kbps, secs) = (num(0, 1080), num(1, 60), num(2, 65_000), num(4, 5));
    let codec = a.get(3).and_then(|s| Codec::parse(s)).unwrap_or(Codec::Hevc);
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mon = capture::monitor_of(Default::default());
    let mut cap = capture::Capture::new(mon, h).expect("captura");
    println!("monitor {:?} {} Hz, saída {:?}", cap.monitor.rect, cap.monitor.hz, cap.out);
    let s = nvenc::Settings { codec, w: cap.out[0], h: cap.out[1], fps, kbps };
    let mut enc = nvenc::Nvenc::new(&cap.dev, &cap.nv12, s).expect("nvenc");
    let (mut conv, mut code, mut sizes, mut out) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut file = Vec::new();
    let gap = Duration::from_secs_f64(1.0 / fps as f64);
    let start = Instant::now();
    let mut due = start;
    while start.elapsed() < Duration::from_secs(secs as u64) {
        cap.wait(due, gap).expect("espera");
        due = Instant::now() + gap.mul_f32(0.7);
        let t = Instant::now();
        if cap.convert().is_err() {
            continue;
        }
        let t2 = Instant::now();
        out.clear();
        enc.encode(sizes.is_empty(), &mut out).expect("codificação");
        conv.push((t2 - t).as_secs_f64() * 1e3);
        code.push(t2.elapsed().as_secs_f64() * 1e3);
        sizes.push(out.len());
        file.extend_from_slice(&out);
    }
    let el = start.elapsed().as_secs_f64();
    let p = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() * 99 / 100])
    };
    let n = sizes.len();
    println!("{n} quadros, {:.1} fps, {:.1} Mbps, maior {} KB", n as f64 / el, file.len() as f64 * 8e-6 / el, sizes.iter().max().unwrap() / 1024);
    println!("conversão ms (meio, p99) {:?}  codificação {:?}", p(&mut conv), p(&mut code));
    if let Some(f) = a.get(5) {
        std::fs::write(f, file).unwrap();
    }
}
