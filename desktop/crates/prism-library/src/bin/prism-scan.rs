//! Ferramenta de teste: varre este PC e mostra o que achou, com tempos.
//!
//! prism-scan            atualização incremental (usa e grava o snapshot)
//! prism-scan --all      relê tudo
//! prism-scan --sug      mostra também as sugestões e os descartados com nota
//! prism-scan --menu     mostra o menu de adicionar
//! prism-scan --find X   busca
//! prism-scan --art      extrai ícones dos exe e busca arte online para os jogos sem arte
//! prism-scan --artsearch X   busca manual de arte (Steam / SteamGridDB)
//! prism-scan --data D   pasta do snapshot (padrão: %LOCALAPPDATA%\PrismHub)

use prism_library::{Launch, Library};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let dir = val("--data").map(Into::into).unwrap_or_else(Library::default_dir);

    let t = Instant::now();
    let mut lib = Library::open(&dir);
    println!("abrir do snapshot: {:.2} ms, {} jogos", t.elapsed().as_secs_f64() * 1000.0, lib.games().len());

    let rep = if has("--all") { lib.rescan_all() } else { lib.refresh() };
    println!(
        "refresh: {:.1} ms (impressões {:.1} ms, scan {:.1} ms) | relidas {:?} | iguais {} | falhas {:?}",
        rep.total_ms, rep.fingerprint_ms, rep.scan_ms, rep.rescanned, rep.unchanged.len(), rep.failed
    );
    for (k, n, ms) in lib.source_stats() {
        println!("  {k:<22} {n:>4} jogos  {ms:>8.1} ms");
    }
    if has("--art") {
        let t = Instant::now();
        let n = lib.fetch_icons();
        println!("ícones: {n} novos em {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let missing = lib.art_missing().len();
        let n = lib.fetch_online_art(64);
        println!("arte online: {n} de {missing} jogos sem arte, {:.1} s", t.elapsed().as_secs_f64());
    }
    if let Some(q) = val("--artsearch") {
        let t = Instant::now();
        for m in lib.art_search(&q) {
            println!("  {} steam={:?} sgdb={:?} thumb={:?}", m.name, m.steam_appid, m.sgdb_id, lib.art_thumb(&m).map(|p| p.display().to_string()));
        }
        println!("busca de arte: {:.1} s", t.elapsed().as_secs_f64());
    }
    println!();
    for g in lib.games() {
        let how = match &g.launch {
            Launch::Uri(u) => u.clone(),
            Launch::Exe { path, .. } => path.display().to_string(),
            Launch::Appx { aumid } => format!("shell:AppsFolder\\{aumid}"),
            Launch::Emulator { emulator, rom, .. } => format!("{emulator}: {}", rom.display()),
        };
        let also = if g.also_in.is_empty() { String::new() } else { format!(" (+{})", g.also_in.join(", ")) };
        let art = if g.art.cover.is_some() { "capa" } else if g.art.wide.is_some() || g.art.hero.is_some() { "arte" } else if g.art.icon.is_some() { "ícone" } else { "-" };
        println!(
            "{:<45} {:<10} {:<8} {:>3} {:<5} {}{}",
            truncate(&g.title, 45),
            g.source.key(),
            g.platform.key(),
            g.confidence,
            art,
            truncate(&how, 70),
            also
        );
        if has("--why") && !g.signals.is_empty() {
            println!("    sinais: {}", g.signals.join(", "));
        }
    }
    println!("\nplataformas: {:?}", lib.platforms().iter().map(|(p, n)| format!("{} {}", p.label(), n)).collect::<Vec<_>>());

    if has("--sug") {
        println!("\n== sugestões (nota entre o mínimo de sugestão e o de entrada automática) ==");
        for c in lib.browse(&prism_library::BrowseTarget::Suggestions) {
            println!("{:<45} {:>3}  {}  [{}]", truncate(&c.game.title, 45), c.game.confidence, c.game.install_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default(), c.note);
        }
    }
    if let Some(k) = val("--src") {
        println!("\n== fonte {k} (bruto) ==");
        for c in lib.browse(&prism_library::BrowseTarget::Source(k)) {
            println!("{:<40} {:>3} in_lib={} dir={:?} [{}]", truncate(&c.game.title, 40), c.game.confidence, c.in_library, c.game.install_dir, c.note);
        }
    }
    if let Some(h) = val("--hub") {
        let hub = prism_library::Hub::all().into_iter().find(|x| x.key() == h);
        if let Some(hub) = hub {
            println!("\n== importar do {} ==", hub.label());
            for c in lib.hub_games(hub) {
                println!("{:<40} já na biblioteca={} {:?}", truncate(&c.game.title, 40), c.in_library, c.game.install_dir);
            }
        }
    }
    if has("--menu") {
        println!("\n== menu de adicionar ==");
        for s in lib.add_menu().sections {
            println!("[{}]", s.title);
            for i in s.items {
                println!("  {:<28} {}{}", i.label, i.detail, if i.available { "" } else { " (indisponível)" });
            }
        }
    }
    if let Some(q) = val("--find") {
        let t = Instant::now();
        let hits = lib.search(&q);
        println!("\nbusca {q:?}: {} resultados em {:.3} ms", hits.len(), t.elapsed().as_secs_f64() * 1000.0);
        for (g, s) in hits.iter().take(15) {
            println!("  {s:>4}  {}  ({}, {})", g.title, g.source.key(), g.platform.key());
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).collect::<String>() + "…"
    }
}
