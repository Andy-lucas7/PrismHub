//! Riot: `ProgramData\Riot Games\Metadata\<produto>.<canal>\*.product_settings.yaml`.
//! Abre pelo Riot Client com `--launch-product`.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use std::path::PathBuf;

fn base() -> Option<PathBuf> {
    let p = fsx::env_dir("ProgramData")?.join("Riot Games");
    p.is_dir().then_some(p)
}

fn client(base: &std::path::Path) -> Option<PathBuf> {
    let j = fsx::read_json(&base.join("RiotClientInstalls.json"))?;
    ["rc_default", "rc_live"].iter().find_map(|k| j.get(*k)?.as_str().map(PathBuf::from)).filter(|p| p.is_file())
}

fn title(product: &str) -> String {
    match product {
        "league_of_legends" => "League of Legends".into(),
        "valorant" => "VALORANT".into(),
        "bacon" => "Legends of Runeterra".into(),
        "lion" => "2XKO".into(),
        other => other.replace('_', " "),
    }
}

pub struct Riot;

impl Source for Riot {
    fn key(&self) -> String {
        "riot".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Riot
    }
    fn present(&self, _: &Config) -> bool {
        base().and_then(|b| client(&b)).is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        if let Some(b) = base() {
            fp.dir_shallow(&b.join("Metadata"));
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let Some(b) = base() else { return Vec::new() };
        let Some(rc) = client(&b) else { return Vec::new() };
        let mut out = Vec::new();
        for d in fsx::list(&b.join("Metadata")) {
            let n = fsx::name_lower(&d);
            let Some((product, patchline)) = n.split_once('.') else { continue };
            if product == "riot_client" {
                continue;
            }
            let yaml = d.join(format!("{n}.product_settings.yaml"));
            let Ok(s) = std::fs::read_to_string(&yaml) else { continue };
            let dir = s.lines().find_map(|l| l.trim().strip_prefix("product_install_full_path:")).map(|v| PathBuf::from(v.trim().trim_matches('"')));
            let Some(dir) = dir.filter(|d| d.is_dir() && !cfg.is_excluded(d)) else { continue };
            let args = vec![format!("--launch-product={product}"), format!("--launch-patchline={patchline}")];
            let mut g = Game::new(format!("riot:{product}"), title(product), SourceKind::Riot, Platform::Pc, Launch::Exe { path: rc.clone(), args, cwd: None });
            g.art.icon = fsx::first_existing([d.join(format!("{n}.ico"))]).or_else(|| super::loose::best_exe(&dir).map(|(p, _)| p));
            g.install_dir = Some(dir);
            out.push(g);
        }
        out
    }
}
