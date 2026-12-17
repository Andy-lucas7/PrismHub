//! GOG (com ou sem Galaxy): Registro `GOG.com\Games` + `goggame-<id>.info` na pasta do jogo.
//! Abre o exe direto, sem precisar do Galaxy aberto.

use super::Source;
use crate::config::Config;
use crate::model::{Game, Launch, Platform, SourceKind};
use crate::util::fsx::{self, Fp};
use crate::util::reg::{self, Hive};
use std::path::PathBuf;

const KEY: &str = r"SOFTWARE\GOG.com\Games";

pub struct Gog;

impl Source for Gog {
    fn key(&self) -> String {
        "gog".into()
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Gog
    }
    fn present(&self, _: &Config) -> bool {
        reg::open(Hive::Lm, KEY).is_some() || reg::open(Hive::Lm, r"SOFTWARE\GOG.com\GalaxyClient").is_some()
    }
    fn fingerprint(&self, _: &Config) -> u64 {
        let mut fp = Fp::default();
        if let Some(k) = reg::open(Hive::Lm, KEY) {
            for id in k.subkeys() {
                fp.str(&id);
                if let Some(p) = k.sub(&id).and_then(|s| s.str("path")) {
                    fp.stat(&PathBuf::from(p));
                }
            }
        }
        fp.finish()
    }
    fn scan(&self, cfg: &Config) -> Vec<Game> {
        let Some(k) = reg::open(Hive::Lm, KEY) else { return Vec::new() };
        let mut out = Vec::new();
        for id in k.subkeys() {
            let Some(e) = k.sub(&id) else { continue };
            // DLC dependem de outro jogo
            if e.str("dependsOn").is_some() {
                continue;
            }
            let (Some(name), Some(path)) = (e.str("gameName"), e.str("path")) else { continue };
            let dir = PathBuf::from(&path);
            if !dir.is_dir() || cfg.is_excluded(&dir) {
                continue;
            }
            // tarefa principal do .info (mais confiável que "exe" do Registro em jogos com launcher)
            let mut exe = e.str("exe").map(PathBuf::from);
            let mut args: Vec<String> = e.str("launchParam").map(|s| super::steam::split_args(&s)).unwrap_or_default();
            let mut cwd = e.str("workingDir").map(PathBuf::from);
            if let Some(info) = fsx::read_json(&dir.join(format!("goggame-{id}.info"))) {
                if let Some(t) = info.get("playTasks").and_then(|t| t.as_array()).and_then(|a| {
                    a.iter().find(|t| t.get("isPrimary").and_then(|b| b.as_bool()).unwrap_or(false) && t.get("type").and_then(|x| x.as_str()) == Some("FileTask"))
                }) {
                    if let Some(p) = t.get("path").and_then(|p| p.as_str()) {
                        exe = Some(dir.join(p));
                        args = t.get("arguments").and_then(|a| a.as_str()).map(super::steam::split_args).unwrap_or_default();
                        cwd = t.get("workingDir").and_then(|w| w.as_str()).map(|w| dir.join(w)).or(Some(dir.clone()));
                    }
                }
            }
            let Some(exe) = exe.filter(|e| e.is_file()) else { continue };
            let mut g = Game::new(format!("gog:{id}"), name, SourceKind::Gog, Platform::Pc, Launch::Exe { path: exe.clone(), args, cwd });
            g.art.icon = fsx::first_existing([dir.join(format!("goggame-{id}.ico"))]).or(Some(exe));
            g.install_dir = Some(dir);
            g.extra.push(("gog_id".into(), id));
            out.push(g);
        }
        out
    }
}
