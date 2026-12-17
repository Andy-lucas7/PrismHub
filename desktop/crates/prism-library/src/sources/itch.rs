//! itch.io app: cada pasta em `%APPDATA%\itch\apps` é um jogo; o exe sai da heurística de jogos.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use std::path::PathBuf;

fn apps() -> Option<PathBuf> {
    let p = fsx::env_dir("APPDATA")?.join("itch/apps");
    p.is_dir().then_some(p)
}

pub struct Itch;

impl Source for Itch {
    fn key(&self) -> String {
        "itch".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Itch
    }
    fn present(&self, _: &Config) -> bool {
        fsx::env_dir("APPDATA").map_or(false, |d| d.join("itch").is_dir())
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        if let Some(a) = apps() {
            fp.dir_shallow(&a);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let Some(a) = apps() else { return Vec::new() };
        fsx::list(&a)
            .into_iter()
            .filter(|d| d.is_dir() && !cfg.is_excluded(d))
            .filter_map(|dir| {
                let (exe, _) = super::loose::best_exe(&dir)?;
                let title = crate::text::clean_title(&fsx::dir_name(&dir));
                let mut g = Game::new(
                    format!("itch:{}", fsx::name_lower(&dir)),
                    title,
                    SourceKind::Itch,
                    Platform::Pc,
                    Launch::Exe { path: exe.clone(), args: vec![], cwd: exe.parent().map(|p| p.to_path_buf()) },
                );
                g.art.icon = Some(exe);
                g.install_dir = Some(dir);
                Some(g)
            })
            .collect()
    }
}
