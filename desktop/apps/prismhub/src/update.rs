//! Versão nova do PrismHub: consulta a release mais recente no GitHub, baixa o instalador, confere o
//! SHA-256 publicado e roda em silêncio. O instalador fecha esta cópia, instala e abre a nova.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use prism_library::art::http;
use serde_json::Value;
use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/Andy-lucas7/PrismHub/releases/latest";
const DOWNLOADS: &str = "https://github.com/Andy-lucas7/PrismHub/releases/download/";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Latest,
    Available(Release),
    Installing(Release),
    /// O que deu errado e, se já se sabia qual era, a versão para tentar de novo.
    Failed(&'static str, Option<Release>),
}

type Waker = Arc<dyn Fn() + Send + Sync>;

static STATE: Mutex<State> = Mutex::new(State::Idle);
static WAKE: OnceLock<Waker> = OnceLock::new();
/// Aviso curto para o hub mostrar no próximo quadro.
static NEWS: Mutex<Option<String>> = Mutex::new(None);

pub fn state() -> State {
    STATE.lock().unwrap().clone()
}

pub fn notify(text: impl Into<String>) {
    *NEWS.lock().unwrap() = Some(text.into());
    wake();
}

pub fn take_news() -> Option<String> {
    NEWS.lock().unwrap().take()
}

fn wake() {
    if let Some(w) = WAKE.get() {
        w();
    }
}

fn set(s: State) {
    *STATE.lock().unwrap() = s;
    wake();
}

/// Confere ao abrir e, como o hub fica na bandeja por dias, de tempos em tempos.
pub fn watch(waker: Waker) {
    let _ = WAKE.set(waker);
    let _ = std::thread::Builder::new().name("prismhub-update".into()).spawn(|| loop {
        check();
        std::thread::sleep(EVERY);
    });
}

pub fn check_now() {
    std::thread::spawn(check);
}

fn check() {
    let before = {
        let mut s = STATE.lock().unwrap();
        if matches!(*s, State::Checking | State::Installing(_)) {
            return;
        }
        std::mem::replace(&mut *s, State::Checking)
    };
    wake();
    let Some(json) = http::get_json(LATEST, None) else {
        return set(State::Failed("Sem resposta do GitHub", None));
    };
    let Some(r) = newer(&json, CURRENT) else { return set(State::Latest) };
    // Uma vez por versão, para a conferência seguinte não repetir o aviso.
    if !matches!(&before, State::Available(old) if *old == r) {
        notify(format!("PrismHub {} disponível em Configurações › Sobre o dispositivo", r.version));
    }
    set(State::Available(r));
}

/// Baixa e instala a versão encontrada.
pub fn install() {
    let release = {
        let mut s = STATE.lock().unwrap();
        let (State::Available(r) | State::Failed(_, Some(r))) = s.clone() else { return };
        *s = State::Installing(r.clone());
        r
    };
    wake();
    std::thread::spawn(move || {
        let dir = prism_library::Library::default_dir().join("update");
        let done = download(&release, &dir).and_then(|exe| {
            std::process::Command::new(exe)
                .args(["/S", "/RELAUNCH"])
                .spawn()
                .map_err(|_| "Não deu para abrir o instalador")
        });
        match done {
            Ok(_) => crate::window::exit_hub(),
            Err(why) => {
                set(State::Failed(why, Some(release)));
                notify(why);
            }
        }
    });
}

fn download(r: &Release, dir: &Path) -> Result<PathBuf, &'static str> {
    let bytes = http::get(&r.url, None).ok_or("O download falhou")?;
    let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if bytes.len() as u64 != r.size || sha != r.sha256 {
        return Err("O arquivo baixado não confere com o publicado");
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|_| "Não deu para gravar o instalador")?;
    let out = dir.join(format!("PrismHub-Setup-{}.exe", r.version));
    std::fs::write(&out, bytes).map_err(|_| "Não deu para gravar o instalador")?;
    Ok(out)
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut it = s.trim_start_matches('v').split('.').map(|n| n.parse().ok());
    let v = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(v)
}

/// A release, se for mais nova que `current` e tiver um instalador com o SHA-256 publicado.
fn newer(json: &Value, current: &str) -> Option<Release> {
    let tag = json["tag_name"].as_str()?;
    let found = version(tag)?;
    if found <= version(current)? {
        return None;
    }
    json["assets"].as_array()?.iter().find_map(|a| {
        let name = a["name"].as_str()?;
        let url = a["browser_download_url"].as_str()?;
        if !name.starts_with("PrismHub-Setup") || !name.ends_with(".exe") || !url.starts_with(DOWNLOADS) {
            return None;
        }
        Some(Release {
            version: format!("{}.{}.{}", found[0], found[1], found[2]),
            url: url.into(),
            sha256: a["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase(),
            size: a["size"].as_u64()?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn so_oferece_versao_maior_com_instalador() {
        let url = format!("{DOWNLOADS}v0.10.0/PrismHub-Setup-0.10.0.exe");
        let j = json!({"tag_name": "v0.10.0", "assets": [
            {"name": "PrismHub.exe", "browser_download_url": url, "digest": "sha256:aa", "size": 1},
            {"name": "PrismHub-Setup-0.10.0.exe", "browser_download_url": url, "digest": "sha256:AB", "size": 2}]});
        let r = newer(&j, "0.9.9").unwrap();
        assert_eq!((r.version.as_str(), r.sha256.as_str(), r.size), ("0.10.0", "ab", 2));
        assert_eq!(newer(&j, "0.10.0"), None);
        assert_eq!(newer(&j, "1.0.0"), None);
        assert_eq!(version("0.1"), None);
    }

    /// Vai à internet: `cargo test -p prismhub -- --ignored`. Baixa o instalador publicado e confere.
    #[test]
    #[ignore]
    fn baixa_e_confere_a_release_publicada() {
        let j = http::get_json(LATEST, None).expect("GitHub respondeu");
        let r = newer(&j, "0.0.1").expect("há instalador com SHA-256");
        let dir = std::env::temp_dir().join(format!("prism-update-{}", std::process::id()));
        let exe = download(&r, &dir).expect("baixado e conferido");
        assert!(exe.is_file());
        let _ = std::fs::remove_dir_all(dir);
    }
}
