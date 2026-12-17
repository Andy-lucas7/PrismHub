//! Rockstar Games Launcher: `Rockstar Games\<jogo>\InstallFolder`. Cópias da Steam/Epic
//! (InstallFolderSteam/Epic) ficam com a loja de origem.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::Fp;
use crate::util::reg::{self, Hive};
use std::path::PathBuf;

const KEY: &str = r"SOFTWARE\Rockstar Games";

fn installs() -> Vec<(String, PathBuf)> {
    let Some(k) = reg::open(Hive::Lm, KEY) else { return Vec::new() };
    k.subkeys()
        .into_iter()
        .filter(|n| !matches!(n.as_str(), "Launcher" | "Rockstar Games Social Club" | "Social Club"))
        .filter_map(|n| Some((n.clone(), PathBuf::from(k.sub(&n)?.str("InstallFolder")?))))
        .filter(|(_, d)| d.is_dir())
        .collect()
}

pub struct Rockstar;

impl Source for Rockstar {
    fn key(&self) -> String {
        "rockstar".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Rockstar
    }
    fn present(&self, _: &Config) -> bool {
        reg::open(Hive::Lm, r"SOFTWARE\Rockstar Games\Launcher").is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        for (n, d) in installs() {
            fp.str(&n);
            fp.stat(&d);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        installs()
            .into_iter()
            .filter(|(_, d)| !cfg.is_excluded(d))
            .filter_map(|(name, dir)| {
                let (exe, _) = super::loose::best_exe(&dir)?;
                let mut g = Game::new(
                    format!("rockstar:{name}"),
                    name,
                    SourceKind::Rockstar,
                    Platform::Pc,
                    Launch::Exe { path: exe.clone(), args: vec![], cwd: Some(dir.clone()) },
                );
                g.art.icon = Some(exe);
                g.install_dir = Some(dir);
                Some(g)
            })
            .collect()
    }
}
