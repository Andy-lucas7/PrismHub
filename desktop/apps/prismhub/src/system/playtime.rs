//! Quanto cada jogo foi jogado: a cada dez segundos, o tempo em que a janela dele esteve na frente
//! vai para o dia de hoje. Fora disso é uma thread parada; o programa da frente só é examinado
//! quando muda.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use prism_library::running::Matcher;
use prism_library::Game;
use serde::{Deserialize, Serialize};

const EVERY: Duration = Duration::from_secs(10);
/// O máximo que uma volta conta: o PC suspenso no meio não vira tempo de jogo.
const CAP: Duration = Duration::from_secs(20);
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// Dias guardados.
const KEEP: i64 = 35;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Segundos jogados hoje e nos últimos sete dias.
    pub today: u32,
    pub week: u32,
    /// O mais jogado nos sete dias, e por quanto tempo.
    pub top: Option<(String, u32)>,
    /// O processo do jogo aberto (na frente, ou o último que esteve e continua vivo).
    pub playing: Option<u32>,
}

static SUMMARY: Mutex<Summary> = Mutex::new(Summary { today: 0, week: 0, top: None, playing: None });

pub fn summary() -> Summary {
    SUMMARY.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Há um jogo da biblioteca aberto.
pub fn playing() -> bool {
    SUMMARY.lock().unwrap_or_else(|e| e.into_inner()).playing.is_some()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Log {
    /// Dia (contado desde 1970, no fuso do PC) → jogo → segundos.
    days: BTreeMap<i64, BTreeMap<String, u32>>,
}

impl Log {
    fn add(&mut self, day: i64, game: &str, secs: u32) {
        *self.days.entry(day).or_default().entry(game.to_string()).or_default() += secs;
        self.days.retain(|d, _| *d > day - KEEP);
    }

    /// Hoje, os sete dias até hoje e o jogo mais jogado neles.
    fn totals(&self, day: i64) -> (u32, u32, Option<(&str, u32)>) {
        let today = self.days.get(&day).map_or(0, |g| g.values().sum());
        let mut by_game: BTreeMap<&str, u32> = BTreeMap::new();
        for (game, secs) in self.days.range(day - 6..=day).flat_map(|d| d.1) {
            *by_game.entry(game).or_default() += secs;
        }
        let week = by_game.values().sum();
        (today, week, by_game.into_iter().max_by_key(|g| g.1))
    }
}

/// A biblioteca mudou: os jogos que a thread reconhece.
pub fn set_games(games: &[Game]) {
    static TO: std::sync::OnceLock<mpsc::Sender<Vec<Game>>> = std::sync::OnceLock::new();
    // A cópia de teste não mexe no registro de quem usa o PC.
    if super::test_copy() {
        return;
    }
    let tx = TO.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-tempo".into()).spawn(move || run(&rx));
        tx
    });
    let _ = tx.send(games.to_vec());
}

fn path() -> PathBuf {
    prism_library::Library::default_dir().join("tempo-de-jogo.json")
}

fn run(inbox: &mpsc::Receiver<Vec<Game>>) {
    let mut log: Log = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut games: Vec<Game> = Vec::new();
    let mut matcher = Matcher::default();
    // Quem está na frente e que jogo é (`None` = não é jogo).
    let mut front: Option<(u32, Option<String>)> = None;
    let mut playing: Option<u32> = None;
    let (mut last, mut saved, mut dirty) = (Instant::now(), Instant::now(), false);
    loop {
        match inbox.recv_timeout(EVERY) {
            Ok(new) => {
                matcher = Matcher::new(&new);
                games = new;
                front = None;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let passed = last.elapsed();
        last = Instant::now();
        let day = today();
        // O tempo que passou é de quem estava na frente no começo da volta.
        if let Some((_, Some(game))) = &front {
            log.add(day, game, passed.min(CAP).as_secs_f32().round() as u32);
            dirty = true;
        }
        let pid = crate::overlay::sys::front_pid();
        if front.as_ref().map(|f| f.0) != Some(pid) {
            let game = crate::overlay::sys::exe_of(pid)
                .and_then(|exe| matcher.find(&games, &[], &exe, crate::overlay::sys::package_family(pid).as_deref()).map(|f| f.game.id.clone()));
            if game.is_some() {
                playing = Some(pid);
            }
            front = Some((pid, game));
        }
        playing = playing.filter(|p| crate::overlay::sys::exe_of(*p).is_some());
        {
            let (today, week, top) = log.totals(day);
            let top = top.and_then(|(id, secs)| games.iter().find(|g| g.id == id).map(|g| (g.title.clone(), secs)));
            *SUMMARY.lock().unwrap_or_else(|e| e.into_inner()) = Summary { today, week, top, playing };
        }
        // Ao sair do jogo grava já; durante ele, de minuto em minuto.
        let left = !matches!(front, Some((_, Some(_))));
        if dirty && (left || saved.elapsed() >= SAVE_EVERY) {
            if let Ok(b) = serde_json::to_vec(&log) {
                crate::saves::later(path(), b, "tempo de jogo");
            }
            (saved, dirty) = (Instant::now(), false);
        }
    }
}

fn today() -> i64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    day_number(i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay))
}

/// Dias desde 1º de janeiro de 1970 (algoritmo de Howard Hinnant).
fn day_number(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_dias_seguem_na_virada_do_ano() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2027, 1, 1) - day_number(2026, 12, 31), 1);
        assert_eq!(day_number(2028, 3, 1) - day_number(2028, 2, 28), 2);
    }

    #[test]
    fn soma_hoje_a_semana_e_o_mais_jogado() {
        let mut log = Log::default();
        log.add(100, "a", 50);
        log.add(106, "b", 30);
        log.add(107, "a", 10);
        // O dia 100 já saiu dos sete dias.
        assert_eq!(log.totals(107), (10, 40, Some(("b", 30))));
        log.add(140, "c", 5);
        assert_eq!(log.days.len(), 3);
    }
}
