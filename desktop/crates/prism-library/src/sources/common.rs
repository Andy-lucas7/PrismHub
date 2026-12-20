//! Utilidades compartilhadas pelas fontes.

use crate::util::reg::{self, Uninstall};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Entradas de desinstalação, lidas uma vez por rodada de scan (várias lojas usam).
pub fn uninstall() -> Arc<Vec<Uninstall>> {
    static CACHE: Mutex<Option<(Instant, Arc<Vec<Uninstall>>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = c.as_ref() {
        if t.elapsed() < Duration::from_secs(5) {
            return v.clone();
        }
    }
    let v = Arc::new(reg::uninstall_entries());
    *c = Some((Instant::now(), v.clone()));
    v
}

/// Launchers, lojas e ferramentas que aparecem como "jogo" (pacote Xbox, Steam Tool, atalho) mas não são.
pub fn non_game_title(title: &str) -> bool {
    let t = crate::text::fold(title);
    let t = t.trim();
    const EXACT: &[&str] = &[
        "minecraft launcher", "minecraft bedrock launcher", "tmodloader", "xbox", "xbox app", "epic games launcher", "battle.net",
        "gog galaxy", "ea app", "ubisoft connect", "rockstar games launcher", "riot client", "playnite", "launchbox",
    ];
    EXACT.contains(&t) || t.ends_with(" launcher") && !t.contains("game") && t.split_whitespace().count() <= 3 && KNOWN_LAUNCHERS.iter().any(|k| t.starts_with(k))
}

const KNOWN_LAUNCHERS: &[&str] = &["minecraft", "epic", "riot", "ubisoft", "rockstar", "ea ", "battle", "gog", "origin", "hoyoplay", "amazon"];
