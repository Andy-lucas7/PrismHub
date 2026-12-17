//! Battle.net: entradas de desinstalação da Blizzard que passam pelo Battle.net.
//! Abre por `battlenet://<código>` quando o código do produto é conhecido; senão, pelo exe.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::Fp;
use crate::util::reg::{self, Hive};
use std::path::PathBuf;

/// Nome (prefixo, minúsculas) -> código do produto no Battle.net.
const CODES: &[(&str, &str)] = &[
    ("overwatch", "Pro"),
    ("diablo iv", "Fen"),
    ("diablo iii", "D3"),
    ("diablo ii", "OSI"),
    ("diablo immortal", "ANBS"),
    ("world of warcraft classic", "WoWC"),
    ("world of warcraft", "WoW"),
    ("hearthstone", "WTCG"),
    ("heroes of the storm", "Hero"),
    ("starcraft ii", "S2"),
    ("starcraft", "S1"),
    ("warcraft iii", "W3"),
    ("warcraft rumble", "GRY"),
];

fn games() -> Vec<crate::util::reg::Uninstall> {
    super::common::uninstall()
        .iter()
        .filter(|e| e.publisher == "Blizzard Entertainment" && e.uninstall.to_ascii_lowercase().contains("battle.net") && !e.name.eq_ignore_ascii_case("Battle.net"))
        .cloned()
        .collect()
}

pub struct BattleNet;

impl Source for BattleNet {
    fn key(&self) -> String {
        "battlenet".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::BattleNet
    }
    fn present(&self, _: &Config) -> bool {
        reg::open(Hive::Cu, r"SOFTWARE\Blizzard Entertainment\Battle.net").is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        for k in crate::util::reg::uninstall_keys() {
            fp.str(&k);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let mut out = Vec::new();
        for e in games() {
            let dir = e.install_location.as_ref().map(|l| PathBuf::from(l.trim_matches('"')));
            if dir.as_ref().map_or(true, |d| !d.is_dir() || cfg.is_excluded(d)) {
                continue;
            }
            let dir = dir.unwrap();
            let lower = e.name.to_ascii_lowercase();
            let exe = super::loose::best_exe(&dir).map(|(p, _)| p);
            let launch = match CODES.iter().find(|(n, _)| lower.starts_with(n)) {
                Some((_, code)) => Launch::Uri(format!("battlenet://{code}")),
                None => match &exe {
                    Some(p) => Launch::Exe { path: p.clone(), args: vec![], cwd: Some(dir.clone()) },
                    None => continue,
                },
            };
            let mut g = Game::new(format!("battlenet:{}", e.key), e.name.clone(), SourceKind::BattleNet, Platform::Pc, launch);
            g.art.icon = e.icon.as_ref().map(|i| PathBuf::from(i.split(',').next().unwrap_or(i).trim_matches('"'))).or(exe);
            g.size = e.size_kb.map(|k| k as u64 * 1024);
            g.install_dir = Some(dir);
            out.push(g);
        }
        out
    }
}
