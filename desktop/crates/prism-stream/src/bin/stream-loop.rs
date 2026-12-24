//! Transmissão completa dentro desta máquina: o PC de verdade e um celular simulado, com perda opcional.
//! Uso: `stream-loop [altura] [fps] [kbps] [perda%] [segundos] [arquivo]`. Os tempos saem do mesmo relógio.
//! Com `PRISM_LOOP_AUTO=1` o bitrate é automático e a perda para na metade: dá para ver cair e voltar.

use std::collections::BTreeMap;
use std::net::{TcpListener, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use prism_stream::crypto;
use prism_stream::net::{self, phone, Offer};
use prism_stream::session::{Host, Status};
use prism_stream::wire::{self, Event, Feedback, Pad};
use serde_json::json;

struct Part {
    head: wire::VideoHead,
    shards: Vec<Option<Vec<u8>>>,
    got: usize,
    asked: Option<Instant>,
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: u32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (height, fps, kbps, loss, secs) = (num(0, 1080), num(1, 60), num(2, 65_000), num(3, 0), num(4, 5));
    let auto = std::env::var_os("PRISM_LOOP_AUTO").is_some();
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    // Porta própria: não conversa com um PrismHub aberto na rede.
    let air = UdpSocket::bind("127.0.0.1:0").unwrap();
    std::env::set_var("PRISM_STREAM_PEER", air.local_addr().unwrap().to_string());
    let (id, code, salt) = ("teste", "K7M2QX", crypto::random::<16>());
    let host = Host::new("pc-teste".into(), "PC".into(), Arc::new(|| {}), std::env::temp_dir().join("prism-stream-loop.json"));
    let art = Arc::new(vec![7u8; 20_000]);
    host.announce(Some(Offer { title: "Teste".into(), art: Some(art.clone()), playing: true, window: 0 }), true);

    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut buf = vec![0u8; 65536];
    let (n, from) = air.recv_from(&mut buf).unwrap();
    let b = phone::beacon(&buf[..n]).unwrap();
    println!("anúncio: {b}");
    air.send_to(&phone::hello(id, port, true, &salt, b["art"].as_str().unwrap()), from).unwrap();
    let (kind, body) = net::read_frame(&mut tcp.accept().unwrap().0).unwrap();
    assert!(kind == 2 && body[8..] == art[..]);
    println!("capa recebida: {} bytes", body.len() - 8);

    host.connect(code, "Teste");
    // Janela da área de trabalho: monitor principal.
    host.set_window(1);
    let (mut s, _) = tcp.accept().unwrap();
    let keys = phone::accept(&mut s, id, code, &salt).unwrap().expect("código certo");
    let udp = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None).unwrap();
    udp.set_recv_buffer_size(8 << 20).unwrap();
    udp.bind(&"127.0.0.1:0".parse::<std::net::SocketAddr>().unwrap().into()).unwrap();
    let udp: UdpSocket = udp.into();
    udp.set_read_timeout(Some(Duration::from_millis(2))).unwrap();
    let hello = json!({"t": "client", "udp": udp.local_addr().unwrap().port(), "codecs": ["hevc", "h264"],
        "height": height, "fps": fps, "kbps": kbps, "auto": auto, "fec": 10, "audio": true, "mute": false});
    net::write_frame(&mut s, 3, &net::seal_control(&keys.control_up, 1, hello.to_string().as_bytes())).unwrap();
    let k = keys.clone();
    std::thread::spawn(move || {
        let mut last = 0;
        while let Ok(v) = net::read_control(&mut s, &k.control_down, &mut last) {
            println!("controle: {v}");
        }
    });

    let ses = keys.session;
    let mut frames: BTreeMap<u32, Part> = BTreeMap::new();
    let (mut done, mut lost, mut packets, mut dropped, mut sound, mut acks) = (0u32, 0u32, 0u64, 0u64, 0u32, 0u32);
    let (mut late, mut host_ms, mut sizes, mut rtt) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut last_done, mut file, mut out) = (0u32, Vec::new(), Vec::new());
    let (mut peer, mut ctr, mut offset) = (None, 1u32, None::<i64>);
    let mut rnd = 12345u32;
    let start = Instant::now();
    let us = || start.elapsed().as_micros() as u32;
    let mut beat = Instant::now();
    let mut ask_key = true;
    let mut first_at = None;
    let (mut tick, mut bytes, mut got, mut gone, mut report) = (Instant::now(), 0usize, 0u32, 0u32, 0u16);
    while start.elapsed() < Duration::from_secs(secs as u64) {
        let mut missing = Vec::new();
        if let Ok((n, from)) = udp.recv_from(&mut buf) {
            peer = Some(from);
            let p = &mut buf[..n];
            match p[0] {
                wire::T_VIDEO => {
                    packets += 1;
                    rnd = rnd.wrapping_mul(1103515245).wrapping_add(12345);
                    let calm = auto && start.elapsed() > Duration::from_secs(secs as u64 / 2);
                    bytes += n;
                    got += 1;
                    if !calm && (rnd >> 16) % 100 < loss {
                        gone += 1;
                        dropped += 1;
                        continue;
                    }
                    let Some(h) = wire::read_video(p, ses) else { panic!("cabeçalho") };
                    if h.frame <= last_done {
                        continue;
                    }
                    let l = wire::Layout { data: h.size.div_ceil(wire::SHARD), blocks: h.blocks, parity: h.parity };
                    let f = frames.entry(h.frame).or_insert_with(|| Part { head: h, shards: vec![None; l.total()], got: 0, asked: None });
                    if f.shards[h.shard].is_none() {
                        f.shards[h.shard] = Some(p[wire::HEAD..].to_vec());
                        f.got += 1;
                    }
                    if f.got >= l.data {
                        if let Some(d) = wire::assemble(&f.shards, &f.head, ses, &keys.media) {
                            if let Some(o) = offset {
                                late.push((us() as i64 + o - h.stamp_us as i64) as f64 / 1000.0);
                            }
                            first_at.get_or_insert(start.elapsed());
                            host_ms.push(h.host_tenths as f64 / 10.0);
                            sizes.push(d.len() as f64 / 1024.0);
                            if h.frame != last_done + 1 && last_done != 0 {
                                lost += h.frame - last_done - 1;
                                ask_key = true;
                            }
                            last_done = h.frame;
                            done += 1;
                            file.extend(d);
                            frames = frames.split_off(&(h.frame + 1));
                        }
                    }
                }
                wire::T_AUDIO => {
                    let (_, b) = wire::open(p, ses, 0, &keys.media).expect("som");
                    assert_eq!(b.len(), 4 + 960);
                    sound += 1;
                }
                wire::T_CLOCK => {
                    let (_, b) = wire::open(p, ses, wire::NONCE_CLOCK, &keys.media).expect("relógio");
                    let w = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
                    acks = w(0);
                    let d = us().wrapping_sub(w(4));
                    if w(4) != 0 && d < 100_000 {
                        rtt.push(d as f64 / 1000.0);
                        offset = Some(w(8) as i64 - us() as i64 + d as i64 / 2);
                    }
                }
                _ => {}
            }
        }
        if tick.elapsed() >= Duration::from_secs(1) {
            report = (gone * 1000 / got.max(1)) as u16;
            if auto {
                println!("{:>2} s: {:.1} Mbps, perda {:.1}%", start.elapsed().as_secs(), bytes as f64 * 8e-6 / tick.elapsed().as_secs_f64(), report as f64 / 10.0);
            }
            (tick, bytes, got, gone) = (Instant::now(), 0, 0, 0);
        }
        let newest = frames.keys().next_back().copied().unwrap_or(0);
        for (id, f) in &mut frames {
            if *id < newest && f.asked.map_or(true, |t| t.elapsed() > Duration::from_millis(5)) {
                f.asked = Some(Instant::now());
                missing.extend(f.shards.iter().enumerate().filter(|s| s.1.is_none()).map(|s| (*id, s.0 as u16)).take(100));
            }
        }
        if let Some(to) = peer {
            if !missing.is_empty() || ask_key || beat.elapsed() > Duration::from_millis(50) {
                beat = Instant::now();
                let f = Feedback { clock_us: us(), key: std::mem::take(&mut ask_key), loss: report, missing };
                wire::seal(4, ses, ctr, 4 << 40, &keys.input, &wire::write_feedback(&f), &mut out);
                udp.send_to(&out, to).unwrap();
                // Controle em repouso: prova o caminho dos comandos sem mexer no PC.
                let ev = wire::write_events(1, &[Event::Pad(0, Pad::default())]);
                wire::seal(3, ses, ctr, 3 << 40, &keys.input, &ev, &mut out);
                udp.send_to(&out, to).unwrap();
                ctr += 1;
            }
        }
    }
    let show = |n: &str, v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        if !v.is_empty() {
            println!("{n}: meio {:.2}  p99 {:.2}  máx {:.2}", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]);
        }
    };
    println!("primeira imagem em {first_at:?}; {done} quadros em {secs} s, {lost} perdidos, {packets} pacotes, {dropped} descartados de propósito, som {sound}, comando confirmado {acks}");
    println!("{:.1} Mbps", file.len() as f64 * 8e-6 / secs as f64);
    show("captura até remontado (ms)", &mut late);
    show("no PC (ms)", &mut host_ms);
    show("ida e volta (ms)", &mut rtt);
    show("quadro (KB)", &mut sizes);
    println!("{:?}", host.status());
    assert!(matches!(host.status(), Status::On { live: true, .. }));
    host.stop();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(host.status(), Status::Idle);
    // Recém-emparelhado, sem reiniciar o PC: sem jogo, ele já se anuncia a este celular.
    host.announce(None, false);
    air.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    loop {
        let (n, _) = air.recv_from(&mut buf).expect("anúncio do celular emparelhado");
        let Some(b) = phone::beacon(&buf[..n]) else { continue };
        if b["state"] == "idle" {
            assert!(b["knows"].as_array().is_some_and(|k| k.iter().any(|i| i == id)), "{b}");
            println!("presença: {b}");
            break;
        }
    }
    if let Some(f) = a.get(5) {
        std::fs::write(f, file).unwrap();
    }
}
