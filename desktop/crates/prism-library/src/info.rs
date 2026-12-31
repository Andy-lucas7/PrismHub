//! Ficha do jogo (desenvolvedora, publicadora, lançamento, gêneros e descrição) para a página de
//! detalhes. Steam (appdetails) e Wikidata, sem conta nem chave; guardada em `info.json`.
//! `get` nunca bloqueia: devolve o que há e busca o resto numa thread.

use crate::art::http::{enc, get_json};
use crate::art::online::{steam_appid, title_queries};
use crate::model::{Game, Launch, SourceKind};
use crate::Library;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub developer: String,
    pub publisher: String,
    pub released: String,
    pub genres: String,
    pub about: String,
}

impl Info {
    /// Completa os campos vazios com os de `o`.
    fn fill(&mut self, o: Info) {
        for (a, b) in [
            (&mut self.developer, o.developer),
            (&mut self.publisher, o.publisher),
            (&mut self.released, o.released),
            (&mut self.genres, o.genres),
            (&mut self.about, o.about),
        ] {
            if a.is_empty() {
                *a = b;
            }
        }
    }
}

#[derive(Default)]
struct Store {
    map: HashMap<String, Info>,
    asked: HashSet<String>,
}

fn store() -> &'static Mutex<Store> {
    static S: OnceLock<Mutex<Store>> = OnceLock::new();
    S.get_or_init(|| {
        let map = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Mutex::new(Store { map, asked: HashSet::new() })
    })
}

fn file() -> PathBuf {
    Library::default_dir().join("info.json")
}

/// Lê as fichas guardadas agora, para o primeiro `get` (no desenho) não esperar o arquivo.
pub fn warm() {
    store();
}

static FRESH: AtomicBool = AtomicBool::new(false);

/// `true` uma vez depois que uma ficha chega (a tela redesenha).
pub fn take_fresh() -> bool {
    FRESH.swap(false, Ordering::Relaxed)
}

/// Ficha guardada do jogo. Na primeira vez dispara a busca em segundo plano.
pub fn get(g: &Game, online: bool) -> Option<Info> {
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    // o título entra na chave: renomear o jogo refaz a busca
    let key = format!("{}|{}", g.id, g.title);
    if let Some(i) = s.map.get(&key) {
        return Some(i.clone());
    }
    if online && s.asked.insert(key.clone()) {
        let g = g.clone();
        let _ = std::thread::Builder::new().name("prismhub-info".into()).spawn(move || {
            let Some(info) = fetch(&g) else { return };
            // Uma gravação por vez, e fora da trava das fichas: o desenho a pega a cada quadro.
            static SAVING: Mutex<()> = Mutex::new(());
            let _saving = SAVING.lock().unwrap_or_else(|e| e.into_inner());
            let map = {
                let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
                s.map.insert(key, info);
                s.map.clone()
            };
            if let Ok(b) = serde_json::to_vec(&map) {
                let _ = std::fs::write(file(), b);
            }
            FRESH.store(true, Ordering::Relaxed);
        });
    }
    None
}

/// `None` = sem resposta da rede (tenta de novo na próxima abertura do app).
fn fetch(g: &Game) -> Option<Info> {
    let appid = (g.source == SourceKind::Steam).then(|| g.extra("appid").and_then(|a| a.parse::<u32>().ok())).flatten();
    let queries = title_queries(&g.title);
    let by_title = || queries.iter().take(2).find_map(|q| steam_appid(q)).and_then(steam);
    let wiki = || wikidata(&g.title);
    // Nos emulados a Wikidata vem primeiro: a página da Steam fala da versão de PC.
    let (a, b) = match appid {
        Some(id) => (steam(id), None),
        None if matches!(g.launch, Launch::Emulator { .. }) => (wiki(), by_title()),
        None => (by_title(), wiki()),
    };
    match (a, b) {
        (Some(mut a), b) => {
            a.fill(b.unwrap_or_default());
            Some(a)
        }
        (None, b) => b,
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").replace("&quot;", "\"").replace("&amp;", "&").replace("&#39;", "'").replace("&reg;", "®").replace("&trade;", "™").trim().to_string()
}

fn list(v: Option<&Value>, key: Option<&str>) -> String {
    let all: Vec<String> = v.and_then(Value::as_array).into_iter().flatten().take(3).map(|x| text(key.map_or(x, |k| &x[k]))).filter(|s| !s.is_empty()).collect();
    all.join(", ")
}

fn steam(appid: u32) -> Option<Info> {
    let v = get_json(&format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=brazilian&cc=br"), None)?;
    let d = &v[appid.to_string()]["data"];
    if !d.is_object() {
        return Some(Info::default());
    }
    Some(Info {
        developer: list(d.get("developers"), None),
        publisher: list(d.get("publishers"), None),
        released: text(&d["release_date"]["date"]),
        genres: list(d.get("genres"), Some("description")),
        about: text(&d["short_description"]),
    })
}

fn wikidata(title: &str) -> Option<Info> {
    let name = title.replace(" - ", ": ").replace(['"', '\\'], " ");
    let q = format!(
        r#"SELECT ?item ?devLabel ?pubLabel ?genreLabel ?date WHERE {{
SERVICE wikibase:mwapi {{ bd:serviceParam wikibase:endpoint "www.wikidata.org"; wikibase:api "EntitySearch"; mwapi:search "{name}"; mwapi:language "en". ?item wikibase:apiOutputItem mwapi:item. ?n wikibase:apiOrdinal true. }}
?item wdt:P31 wd:Q7889.
OPTIONAL {{ ?item wdt:P178 ?dev. }} OPTIONAL {{ ?item wdt:P123 ?pub. }} OPTIONAL {{ ?item wdt:P136 ?genre. }} OPTIONAL {{ ?item wdt:P577 ?date. }}
SERVICE wikibase:label {{ bd:serviceParam wikibase:language "pt-br,pt,en". }}
}} ORDER BY ?n LIMIT 80"#
    );
    let v = get_json(&format!("https://query.wikidata.org/sparql?format=json&query={}", enc(&q)), None)?;
    Some(parse_wikidata(&v))
}

/// Só o primeiro jogo achado; cada campo junta até três valores, e vale a data mais antiga.
fn parse_wikidata(v: &Value) -> Info {
    let rows: Vec<&Value> = v["results"]["bindings"].as_array().into_iter().flatten().collect();
    let Some(first) = rows.first().map(|r| r["item"]["value"].clone()) else { return Info::default() };
    let col = |k: &str| {
        let mut out: Vec<String> = Vec::new();
        for r in rows.iter().filter(|r| r["item"]["value"] == first) {
            let s = text(&r[k]["value"]);
            if !s.is_empty() && !out.contains(&s) {
                out.push(s);
            }
        }
        out
    };
    let join = |k: &str| col(k).into_iter().take(3).collect::<Vec<_>>().join(", ");
    let date = col("date").into_iter().min().unwrap_or_default();
    let released = match (date.get(8..10), date.get(5..7), date.get(0..4)) {
        (Some(d), Some(m), Some(y)) => format!("{d}/{m}/{y}"),
        _ => String::new(),
    };
    Info { developer: join("devLabel"), publisher: join("pubLabel"), released, genres: join("genreLabel"), about: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wikidata_rows_merge_first_game_only() {
        let row = |i: &str, d: &str, date: &str| serde_json::json!({"item":{"value":i},"devLabel":{"value":d},"date":{"value":date}});
        let v = serde_json::json!({"results":{"bindings":[row("Q1","Nintendo","1998-11-23T00:00:00Z"), row("Q1","Grezzo","2011-06-16T00:00:00Z"), row("Q2","Outra","1990-01-01T00:00:00Z")]}});
        let i = parse_wikidata(&v);
        assert_eq!(i.developer, "Nintendo, Grezzo");
        assert_eq!(i.released, "23/11/1998");
    }

    #[test]
    #[ignore = "rede"]
    fn live() {
        for t in ["Legend of Zelda - Ocarina of Time", "Sonic Mania"] {
            println!("{t}: {:?}", wikidata(t));
        }
        println!("steam: {:?}", steam(1778820));
    }
}
