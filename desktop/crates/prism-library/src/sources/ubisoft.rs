//! Ubisoft Connect: `Ubisoft\Launcher\Installs\<id>\InstallDir`, nome da entrada "Uplay Install <id>".

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use crate::util::reg::{self, Hive};
use std::path::PathBuf;

const KEY: &str = r"SOFTWARE\Ubisoft\Launcher\Installs";

fn installs() -> Vec<(String, PathBuf)> {
    let Some(k) = reg::open(Hive::Lm, KEY) else { return Vec::new() };
    k.subkeys()
        .into_iter()
        .filter_map(|id| Some((id.clone(), PathBuf::from(k.sub(&id)?.str("InstallDir")?))))
        .filter(|(_, d)| d.is_dir())
        .collect()
}

pub struct Ubisoft;

impl Source for Ubisoft {
    fn key(&self) -> String {
        "ubisoft".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Ubisoft
    }
    fn present(&self, _: &Config) -> bool {
        reg::open(Hive::Lm, r"SOFTWARE\Ubisoft\Launcher").is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        for (id, d) in installs() {
            fp.str(&id);
            fp.stat(&d);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let un = super::common::uninstall();
        installs()
            .into_iter()
            .filter(|(_, d)| !cfg.is_excluded(d))
            .map(|(id, dir)| {
                let title = un
                    .iter()
                    .find(|e| e.key == format!("Uplay Install {id}"))
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| fsx::dir_name(&dir));
                let mut g = Game::new(format!("ubisoft:{id}"), title, SourceKind::Ubisoft, Platform::Pc, Launch::Uri(format!("uplay://launch/{id}/0")));
                g.art.icon = super::loose::best_exe(&dir).map(|(e, _)| e);
                g.install_dir = Some(dir);
                g
            })
            .collect()
    }
}
