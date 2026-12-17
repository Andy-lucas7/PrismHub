//! Amazon Games: entradas de desinstalação pelo "Amazon Game Remover" (`-p <id>`).

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use std::path::PathBuf;

fn games() -> Vec<(String, crate::util::reg::Uninstall)> {
    super::common::uninstall()
        .iter()
        .filter_map(|e| {
            let u = e.uninstall.to_ascii_lowercase();
            if !u.contains("amazon game remover") {
                return None;
            }
            let i = e.uninstall.find("-p ")?;
            let id = e.uninstall[i + 3..].split_whitespace().next()?.trim_matches('"').to_string();
            Some((id, e.clone()))
        })
        .collect()
}

pub struct Amazon;

impl Source for Amazon {
    fn key(&self) -> String {
        "amazon".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Amazon
    }
    fn present(&self, _: &Config) -> bool {
        fsx::env_dir("LOCALAPPDATA").map_or(false, |d| d.join("Amazon Games").is_dir())
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        for k in crate::util::reg::uninstall_keys() {
            fp.str(&k);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        games()
            .into_iter()
            .filter_map(|(id, e)| {
                let dir = PathBuf::from(e.install_location.as_ref()?.trim_matches('"'));
                if !dir.is_dir() || cfg.is_excluded(&dir) {
                    return None;
                }
                let mut g = Game::new(format!("amazon:{id}"), e.name.clone(), SourceKind::Amazon, Platform::Pc, Launch::Uri(format!("amazon-games://play/{id}")));
                g.art.icon = super::loose::best_exe(&dir).map(|(p, _)| p);
                g.install_dir = Some(dir);
                Some(g)
            })
            .collect()
    }
}
