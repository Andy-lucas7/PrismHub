//! HoYoPlay (Genshin, Star Rail, ZZZ, Honkai 3rd): `Cognosphere\HYP\1_0\<jogo>\GameInstallPath`.
//! Também lê o launcher antigo da miHoYo. Abre o exe do jogo direto.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::Fp;
use crate::util::reg::{self, Hive};
use std::path::PathBuf;

const ROOTS: &[&str] = &[r"Software\Cognosphere\HYP\1_0", r"Software\miHoYo\HYP\1_0"];

/// biz -> (título, exe)
fn known(biz: &str) -> Option<(&'static str, &'static [&'static str])> {
    let b = biz.split('_').next()?;
    Some(match b {
        "hk4e" => ("Genshin Impact", &["GenshinImpact.exe", "YuanShen.exe"]),
        "hkrpg" => ("Honkai: Star Rail", &["StarRail.exe"]),
        "nap" => ("Zenless Zone Zero", &["ZenlessZoneZero.exe"]),
        "bh3" => ("Honkai Impact 3rd", &["BH3.exe"]),
        _ => return None,
    })
}

fn installs() -> Vec<(String, PathBuf, Option<PathBuf>)> {
    let mut v = Vec::new();
    for r in ROOTS {
        let Some(k) = reg::open(Hive::Cu, r) else { continue };
        for biz in k.subkeys() {
            let Some(e) = k.sub(&biz) else { continue };
            let Some(p) = e.str("GameInstallPath").map(PathBuf::from).filter(|p| p.is_dir()) else { continue };
            v.push((biz, p, e.str("GameIconPath").map(PathBuf::from)));
        }
    }
    v
}

pub struct HoYoPlay;

impl Source for HoYoPlay {
    fn key(&self) -> String {
        "hoyoplay".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::HoYoPlay
    }
    fn present(&self, _: &Config) -> bool {
        ROOTS.iter().any(|r| reg::open(Hive::Cu, r).is_some())
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        for (b, p, _) in installs() {
            fp.str(&b);
            fp.stat(&p);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let mut out = Vec::new();
        for (biz, dir, icon) in installs() {
            if cfg.is_excluded(&dir) {
                continue;
            }
            let (title, exe) = match known(&biz) {
                Some((t, exes)) => match exes.iter().map(|e| dir.join(e)).find(|p| p.is_file()) {
                    Some(e) => (t.to_string(), e),
                    None => continue,
                },
                None => match super::loose::best_exe(&dir) {
                    Some((e, _)) => (crate::text::clean_title(&crate::util::fsx::dir_name(&dir)), e),
                    None => continue,
                },
            };
            let mut g = Game::new(format!("hoyoplay:{biz}"), title, SourceKind::HoYoPlay, Platform::Pc, Launch::Exe { path: exe.clone(), args: vec![], cwd: Some(dir.clone()) });
            g.art.icon = icon.filter(|i| i.is_file()).or(Some(exe));
            g.install_dir = Some(dir);
            out.push(g);
        }
        out
    }
}
