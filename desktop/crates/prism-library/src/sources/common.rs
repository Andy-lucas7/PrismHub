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
