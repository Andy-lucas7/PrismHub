//! Epic Games: manifestos `.item` em `ProgramData\Epic\EpicGamesLauncher\Data\Manifests`.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use std::path::PathBuf;

fn manifests() -> Option<PathBuf> {
    let p = fsx::env_dir("ProgramData")?.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    p.is_dir().then_some(p)
}

pub struct Epic;

impl Source for Epic {
    fn key(&self) -> String {
        "epic".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Epic
    }
    fn present(&self, _: &Config) -> bool {
        manifests().is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        if let Some(m) = manifests() {
            fp.dir_shallow(&m);
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let Some(m) = manifests() else { return Vec::new() };
        let mut out = Vec::new();
        for f in fsx::list(&m) {
            if fsx::ext_lower(&f) != "item" {
                continue;
            }
            let Some(j) = fsx::read_json(&f) else { continue };
            let s = |k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or("");
            let b = |k: &str| j.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
            let app = s("AppName");
            if app.is_empty() || b("bIsIncompleteInstall") {
                continue;
            }
            // DLC: aponta para outro jogo principal
            let main = s("MainGameAppName");
            if !main.is_empty() && main != app {
                continue;
            }
            let cats: Vec<&str> = j.get("AppCategories").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
            if !cats.is_empty() && (!cats.contains(&"games") || cats.contains(&"addons") || cats.contains(&"plugins") || cats.contains(&"engines")) {
                continue;
            }
            let dir = PathBuf::from(s("InstallLocation"));
            if !dir.is_dir() || cfg.is_excluded(&dir) {
                continue;
            }
            let uri = format!(
                "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
                s("CatalogNamespace"),
                s("CatalogItemId"),
                app
            );
            let mut g = Game::new(format!("epic:{app}"), s("DisplayName"), SourceKind::Epic, Platform::Pc, Launch::Uri(uri));
            let exe = s("LaunchExecutable");
            if !exe.is_empty() {
                g.art.icon = Some(dir.join(exe));
            }
            g.size = j.get("InstallSize").and_then(|v| v.as_u64());
            g.install_dir = Some(dir);
            g.extra.push(("app_name".into(), app.into()));
            out.push(g);
        }
        out
    }
}
