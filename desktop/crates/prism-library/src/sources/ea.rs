//! EA app (e Origin antigo): entradas de desinstalação cuja pasta tem `__Installer\installerdata.xml`.
//! Abre pelo protocolo `origin2://` com os ids de oferta do jogo.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::Fp;
use crate::util::reg::{self, Hive};
use crate::util::xml;
use std::path::PathBuf;

fn entries() -> Vec<(String, PathBuf, Option<u32>)> {
    let mut v = Vec::new();
    for e in super::common::uninstall().iter() {
        let Some(loc) = e.install_location.as_ref() else { continue };
        let dir = PathBuf::from(loc.trim_matches('"'));
        if dir.join("__Installer/installerdata.xml").is_file() {
            v.push((e.name.clone(), dir, e.size_kb));
        }
    }
    v
}

pub struct Ea;

impl Source for Ea {
    fn key(&self) -> String {
        "ea".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Ea
    }
    fn present(&self, _: &Config) -> bool {
        reg::open(Hive::Lm, r"SOFTWARE\Electronic Arts\EA Desktop").is_some() || reg::open(Hive::Lm, r"SOFTWARE\Origin").is_some()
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
        for (name, dir, size_kb) in entries() {
            if cfg.is_excluded(&dir) {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(dir.join("__Installer/installerdata.xml")) else { continue };
            let els = xml::parse(&src);
            let ids: Vec<&str> = els.iter().filter(|e| e.name == "contentID").map(|e| e.text.as_str()).filter(|t| !t.is_empty()).collect();
            if ids.is_empty() {
                continue;
            }
            let title = els
                .iter()
                .find(|e| e.name == "gameTitle" && e.attr("locale").map_or(false, |l| l.eq_ignore_ascii_case("en_US")))
                .map(|e| e.text.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or(name);
            let uri = format!("origin2://game/launch?offerIds={}&autoDownload=1", ids.join(","));
            let mut g = Game::new(format!("ea:{}", ids[0]), title, SourceKind::Ea, Platform::Pc, Launch::Uri(uri));
            g.size = size_kb.map(|k| k as u64 * 1024);
            g.install_dir = Some(dir);
            out.push(g);
        }
        out
    }
}
