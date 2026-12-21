//! Arte online (mesmas fontes do `OnlineArtworkFetcher` do Android), nesta ordem:
//!
//! * Steam: app id pela busca da loja, caminhos oficiais pelo `IStoreBrowseService/GetItems`
//!   (assets novos ficam em pastas com hash), caminhos antigos do CDN só como reserva.
//! * SteamGridDB, quando há chave: capa limpa (sem logo), hero, logo e ícone.
//! * Wikipedia: logo do artigo, logo do Commons e a imagem principal do artigo (capa).
//!
//! Números de sequência são respeitados: "Dungeons II" nunca pega a arte de "Dungeons".

use super::http::{enc, get, get_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const STEAM_ASSET_BASE: &str = "https://shared.akamai.steamstatic.com/store_item_assets/";
const STEAM_LEGACY_BASE: &str = "https://cdn.cloudflare.steamstatic.com/steam/apps/";
const SGDB_API: &str = "https://www.steamgriddb.com/api/v2";

/// Um resultado da busca de capa ("qual jogo é este?").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtMatch {
    pub name: String,
    pub steam_appid: Option<u32>,
    pub sgdb_id: Option<u32>,
    /// Miniatura para a lista (URL).
    pub thumb_url: Option<String>,
    pub year: Option<i32>,
    /// Imagem do artigo da Wikipédia (jogos que não estão na Steam nem no SteamGridDB).
    pub wiki: Option<String>,
}

// ---------- títulos ----------

const ROMAN: [(&str, u32); 9] = [("II", 2), ("III", 3), ("IV", 4), ("V", 5), ("VI", 6), ("VII", 7), ("VIII", 8), ("IX", 9), ("X", 10)];

fn roman(w: &str) -> Option<u32> {
    let up = w.to_ascii_uppercase();
    ROMAN.iter().find(|(r, _)| *r == up).map(|(_, n)| *n)
}

fn split_words(t: &str) -> Vec<String> {
    t.chars()
        .map(|c| if matches!(c, ':' | '-' | '–' | '—' | '(' | ')' | '[' | ']') { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Número da sequência (II..X ou 2..20 entre as três últimas palavras); `None` = primeiro jogo.
pub fn sequel_number(title: &str) -> Option<u32> {
    for w in split_words(title).iter().rev().take(3) {
        if let Some(n) = roman(w) {
            return Some(n);
        }
        if let Ok(n) = w.parse::<u32>() {
            if (2..=20).contains(&n) {
                return Some(n);
            }
        }
    }
    None
}

fn alnum(t: &str) -> String {
    crate::text::fold(t).chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn norm_title(t: &str) -> String {
    let words: Vec<String> = t
        .split_whitespace()
        .map(|w| roman(w.trim_matches([':', ',', '.'])).map_or_else(|| w.to_string(), |n| n.to_string()))
        .collect();
    alnum(&words.join(" "))
}

fn same_game(wanted: &str, cand: &str) -> bool {
    sequel_number(wanted) == sequel_number(cand) && norm_title(wanted) == norm_title(cand)
}

fn non_game_listing(name: &str) -> bool {
    let low = format!(" {} ", crate::text::fold(name));
    [" soundtrack ", " ost ", " demo ", " dlc ", " artbook ", " season pass "].iter().any(|w| low.contains(w))
}

/// Variações do título para buscar: como está, sem palavra de edição, com o número trocado (II ↔ 2).
pub fn title_queries(raw: &str) -> Vec<String> {
    let clean = split_words(raw).join(" ");
    if clean.is_empty() {
        return Vec::new();
    }
    let mut stripped = clean.clone();
    for suf in [" HD", " Remastered", " Optimized", " Recompiled", " Java Edition", " Bedrock Edition", " Launcher", " for Windows"] {
        if stripped.to_lowercase().ends_with(&suf.to_lowercase()) {
            stripped.truncate(stripped.len() - suf.len());
        }
    }
    let mut out = vec![clean.clone(), stripped.clone()];
    if let Some(n) = sequel_number(&clean) {
        let mut w: Vec<&str> = stripped.split_whitespace().collect();
        if w.last().is_some_and(|l| roman(l).is_some() || l.parse::<u32>().is_ok()) {
            w.pop();
            out.push(format!("{} {n}", w.join(" ")));
        }
    }
    let expanded = expand_abbreviations(&stripped);
    if expanded != stripped {
        out.push(expanded);
    }
    out.retain(|q| q.len() >= 2);
    out.dedup();
    out
}

// ---------- Steam ----------

/// App id da Steam pelo nome (mesmo número de sequência; nome igual ou só um sufixo de edição).
pub fn steam_appid(query: &str) -> Option<u32> {
    let v = get_json(&format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", enc(query)), None)?;
    let target = alnum(query);
    if target.len() < 3 {
        return None;
    }
    let qt = norm_title(query);
    let mut fallback = None;
    for o in v.get("items")?.as_array()? {
        let name = o.get("name").and_then(Value::as_str).unwrap_or("");
        let id = o.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
        if id == 0 || non_game_listing(name) || sequel_number(name) != sequel_number(query) {
            continue;
        }
        let nt = norm_title(name);
        if alnum(name) == target || nt == qt {
            return Some(id);
        }
        if fallback.is_none() && (nt.starts_with(&qt) || qt.starts_with(&nt)) && nt.len().min(qt.len()) * 10 >= nt.len().max(qt.len()) * 7 {
            fallback = Some(id);
        }
    }
    fallback
}

#[derive(Debug, Default)]
pub struct SteamAssets {
    /// Arte sem logo (library_hero).
    pub hero: Vec<String>,
    /// Arte larga com o logo impresso (header, cápsulas).
    pub hero_with_logo: Vec<String>,
    /// Capa vertical 2:3.
    pub portrait: Vec<String>,
    pub logo: Vec<String>,
}

pub fn steam_assets(appid: u32) -> SteamAssets {
    let mut a = SteamAssets::default();
    let input = format!(r#"{{"ids":[{{"appid":{appid}}}],"context":{{"language":"english","country_code":"US"}},"data_request":{{"include_assets":true}}}}"#);
    let url = format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", enc(&input));
    if let Some(assets) = get_json(&url, None).as_ref().and_then(|v| v.pointer("/response/store_items/0/assets")) {
        if let Some(fmt) = assets.get("asset_url_format").and_then(Value::as_str).filter(|f| f.contains("${FILENAME}")) {
            let u = |k: &str| assets.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(|f| format!("{STEAM_ASSET_BASE}{}", fmt.replace("${FILENAME}", f)));
            a.hero.extend(u("library_hero"));
            a.hero_with_logo.extend(["library_capsule_2x", "header", "main_capsule"].iter().filter_map(|k| u(k)));
            a.portrait.extend(["library_capsule_2x", "library_capsule"].iter().filter_map(|k| u(k)));
            a.logo.push(format!("{STEAM_ASSET_BASE}{}", fmt.replace("${FILENAME}", "logo.png")));
        }
    }
    a.hero.push(format!("{STEAM_LEGACY_BASE}{appid}/library_hero.jpg"));
    a.hero_with_logo.push(format!("{STEAM_LEGACY_BASE}{appid}/header.jpg"));
    a.portrait.push(format!("{STEAM_LEGACY_BASE}{appid}/library_600x900_2x.jpg"));
    a.portrait.push(format!("{STEAM_LEGACY_BASE}{appid}/library_600x900.jpg"));
    a.logo.push(format!("{STEAM_LEGACY_BASE}{appid}/logo.png"));
    for v in [&mut a.hero, &mut a.hero_with_logo, &mut a.portrait, &mut a.logo] {
        let mut seen = std::collections::HashSet::new();
        v.retain(|x| seen.insert(x.clone()));
    }
    a
}

// ---------- SteamGridDB ----------

pub fn sgdb_game_id(query: &str, key: &str) -> Option<u32> {
    let v = get_json(&format!("{SGDB_API}/search/autocomplete/{}", enc(query)), Some(key))?;
    let wanted = alnum(query);
    let hits: Vec<&Value> = v.get("data")?.as_array()?.iter().filter(|o| sequel_number(o["name"].as_str().unwrap_or("")) == sequel_number(query)).collect();
    // Sem nome igual, só vale um resultado que contenha todas as palavras da consulta: o primeiro
    // da lista pode ser outro jogo com nome parecido (Demon Slayer pixel art x Hinokami Chronicles).
    hits.iter()
        .find(|o| {
            let n = o["name"].as_str().unwrap_or("");
            alnum(n) == wanted || same_game(query, n)
        })
        .or_else(|| hits.iter().find(|o| relevant(query, o["name"].as_str().unwrap_or(""))))
        .and_then(|o| o["id"].as_u64())
        .map(|i| i as u32)
}

/// URLs dos melhores assets de um tipo: "heroes", "logos", "grids", "grids_clean", "icons".
pub fn sgdb_assets(kind: &str, id: u32, key: &str) -> Vec<String> {
    let filters = match kind {
        "heroes" => "?types=static&nsfw=false&humor=false&epilepsy=false&dimensions=1920x620,3840x1240,1600x650",
        "grids" => "?types=static&nsfw=false&humor=false&epilepsy=false&dimensions=600x900,342x482,660x930",
        "grids_clean" => "?types=static&nsfw=false&humor=false&epilepsy=false&styles=no_logo&dimensions=600x900,342x482,660x930",
        _ => "?types=static&nsfw=false&humor=false&epilepsy=false&mimes=image/png",
    };
    let path = if kind == "grids_clean" { "grids" } else { kind };
    let Some(v) = get_json(&format!("{SGDB_API}/{path}/game/{id}{filters}"), Some(key)) else { return Vec::new() };
    let mut data: Vec<&Value> = v.get("data").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    data.sort_by_key(|o| std::cmp::Reverse(o["score"].as_i64().unwrap_or(0)));
    data.iter().filter_map(|o| o["url"].as_str()).filter(|u| u.starts_with("https://")).take(3).map(str::to_string).collect()
}

fn sgdb_thumb(id: u32, key: &str) -> Option<String> {
    // Capa; sem capa, arte larga, logo ou ícone (jogos novos como ModFoundry só têm um deles).
    for kind in ["grids", "heroes", "logos", "icons"] {
        let Some(v) = get_json(&format!("{SGDB_API}/{kind}/game/{id}?types=static&nsfw=false&humor=false&epilepsy=false"), Some(key)) else { continue };
        let Some(arr) = v.get("data").and_then(Value::as_array) else { continue };
        let mut data: Vec<&Value> = arr.iter().collect();
        data.sort_by_key(|o| std::cmp::Reverse(o["score"].as_i64().unwrap_or(0)));
        if let Some(u) = data.iter().filter_map(|o| o["thumb"].as_str().or_else(|| o["url"].as_str())).find(|u| u.starts_with("https://")) {
            return Some(u.to_string());
        }
    }
    None
}

/// A chave do SteamGridDB é aceita?
pub fn sgdb_key_ok(key: &str) -> bool {
    get(&format!("{SGDB_API}/search/autocomplete/zelda"), Some(key)).is_some()
}

// ---------- Wikipedia ----------

const WIKI_UI: [&str; 24] = [
    "wikiversity",
    "commons-logo", "wikidata", "wikibooks", "wikiquote", "wikisource", "wiktionary", "ambox", "question_book", "oojs", "symbol_", "lock-",
    "padlock", "disambig", "folder", "steady", "increase", "decrease", "speakerlink", "crystal_clear", "nuvola", "edit-clear", "wikimedia", "portal",
];

fn wiki_search(q: &str, limit: u32) -> Vec<String> {
    let url = format!("https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit={limit}&format=json", enc(&format!("{q} video game")));
    get_json(&url, None)
        .and_then(|v| v.pointer("/query/search").and_then(Value::as_array).map(|a| a.iter().filter_map(|o| o["title"].as_str().map(str::to_string)).collect()))
        .unwrap_or_default()
}

/// Imagem principal do artigo do jogo (capa ou arte), só se o título do artigo é o jogo.
pub fn wikipedia_cover(title: &str) -> Option<String> {
    let norm = alnum(title);
    if norm.len() < 3 {
        return None;
    }
    let article = wiki_search(title, 3).into_iter().find(|t| {
        let base = t.split(" (").next().unwrap_or(t);
        sequel_number(base) == sequel_number(title) && {
            let b = alnum(base);
            b == norm || b.starts_with(&norm)
        }
    })?;
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&titles={}&redirects=1&prop=pageimages&piprop=thumbnail&pithumbsize=1280&pilicense=any&format=json",
        enc(&article)
    );
    let v = get_json(&url, None)?;
    v.pointer("/query/pages")?
        .as_object()?
        .values()
        .filter_map(|p| p.pointer("/thumbnail/source").and_then(Value::as_str))
        .find(|s| !s.ends_with(".svg.png"))
        .map(str::to_string)
}

fn best_logo(body: &Value, game: &str, require_word: bool) -> Option<String> {
    let norm = alnum(game);
    let first = game.split_whitespace().next().unwrap_or("").to_lowercase();
    let mut best: Option<(i32, String)> = None;
    for page in body.pointer("/query/pages")?.as_object()?.values() {
        let ft = page["title"].as_str().unwrap_or("");
        let low = ft.to_lowercase();
        if WIKI_UI.iter().any(|x| low.contains(x)) || !(low.contains("logo") || low.contains("wordmark")) {
            continue;
        }
        if require_word && first.len() >= 3 && !low.contains(&first) {
            continue;
        }
        let Some(ii) = page.pointer("/imageinfo/0") else { continue };
        let mime = ii["mime"].as_str().unwrap_or("");
        if mime != "image/svg+xml" && mime != "image/png" {
            continue;
        }
        let url = ii["thumburl"].as_str().filter(|s| !s.is_empty()).or(ii["url"].as_str()).unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let file = ft.trim_start_matches("File:");
        let stem = file.rsplit_once('.').map_or(file, |(a, _)| a);
        let words: String = stem.split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(w.to_lowercase().as_str(), "logo" | "wordmark" | "svg" | "png")).collect::<Vec<_>>().join(" ");
        if sequel_number(&words) != sequel_number(game) {
            continue;
        }
        let nf = alnum(file);
        let mut score = 0;
        if !norm.is_empty() && (nf.starts_with(&format!("{norm}logo")) || nf.starts_with(&format!("{norm}wordmark"))) {
            score += 50;
        } else if !norm.is_empty() && nf.contains(&norm) {
            score += 25;
        }
        if mime == "image/svg+xml" {
            score += 10;
        }
        if low.contains("higher_quality") {
            score += 12;
        }
        if ["lego", "festival", "marketplace", "tcg", "studio", "developer", "engine"].iter().any(|w| low.contains(w)) {
            score -= 30;
        }
        if low.contains("booth") || low.contains("icon") {
            score -= 20;
        }
        if best.as_ref().map_or(true, |(b, _)| score > *b) {
            best = Some((score, url.to_string()));
        }
    }
    best.filter(|(s, _)| *s >= 0).map(|(_, u)| u)
}

fn wiki_images(article: &str, game: &str) -> Option<String> {
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&titles={}&redirects=1&generator=images&gimlimit=35&prop=imageinfo&iiprop=url|mime&iiurlwidth=960&format=json",
        enc(article)
    );
    best_logo(&get_json(&url, None)?, game, false)
}

/// Logo do artigo da Wikipedia (direto pelo título, senão pela busca "<título> video game").
pub fn wikipedia_logo(title: &str) -> Option<String> {
    if title.trim().len() < 2 {
        return None;
    }
    if let Some(u) = wiki_images(title, title) {
        return Some(u);
    }
    let article = wiki_search(title, 1).into_iter().next().filter(|a| {
        !a.eq_ignore_ascii_case(title) && sequel_number(a.split(" (").next().unwrap_or(a)) == sequel_number(title)
    })?;
    wiki_images(&article, title)
}

/// Logo transparente pela busca do Wikimedia Commons.
pub fn commons_logo(title: &str) -> Option<String> {
    let url = format!(
        "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrnamespace=6&gsrlimit=10&prop=imageinfo&iiprop=url|mime&iiurlwidth=960&format=json",
        enc(&format!("{title} logo"))
    );
    best_logo(&get_json(&url, None)?, title, true)
}

// ---------- busca manual ----------

/// Artigo da Wikipédia do jogo (lançamentos só de console, anunciados, sem Steam): nome e imagem.
fn wikipedia_match(q: &str) -> Option<ArtMatch> {
    let query = expand_abbreviations(q);
    for t in wiki_search(query.trim(), 3) {
        if t.starts_with("List of") || t.contains("series") {
            continue;
        }
        let url = format!(
            "https://en.wikipedia.org/w/api.php?action=query&titles={}&redirects=1&prop=pageimages&piprop=thumbnail&pithumbsize=1280&pilicense=any&format=json",
            enc(&t)
        );
        let img = get_json(&url, None).and_then(|v| {
            v.pointer("/query/pages")?.as_object()?.values().filter_map(|p| p.pointer("/thumbnail/source").and_then(Value::as_str)).find(|s| !s.ends_with(".svg.png")).map(str::to_string)
        });
        if let Some(img) = img {
            let name = t.split(" (").next().unwrap_or(&t).to_string();
            return Some(ArtMatch { name, steam_appid: None, sgdb_id: None, thumb_url: Some(img.clone()), year: None, wiki: Some(img) });
        }
    }
    None
}

const ABBREVIATIONS: &[(&str, &str)] = &[
    ("gta", "Grand Theft Auto"), ("cod", "Call of Duty"), ("ff", "Final Fantasy"), ("re", "Resident Evil"), ("ac", "Assassin's Creed"),
    ("nfs", "Need for Speed"), ("tes", "The Elder Scrolls"), ("mk", "Mortal Kombat"), ("dmc", "Devil May Cry"), ("lol", "League of Legends"),
    ("cs", "Counter-Strike"), ("csgo", "Counter-Strike Global Offensive"), ("pubg", "PlayerUnknown's Battlegrounds"), ("rdr", "Red Dead Redemption"),
    ("mgs", "Metal Gear Solid"), ("kh", "Kingdom Hearts"), ("fc", "Far Cry"), ("sa", "San Andreas"), ("vc", "Vice City"),
    ("bf", "Battlefield"), ("sw", "Star Wars"), ("lotr", "The Lord of the Rings"), ("tlou", "The Last of Us"), ("botw", "Breath of the Wild"),
];

/// "GTA SA" → "Grand Theft Auto San Andreas": cada palavra que é sigla vira o nome inteiro.
/// Só a primeira palavra pode ser sigla de série; "sa"/"vc" valem depois de "gta".
pub fn expand_abbreviations(q: &str) -> String {
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    let mut series = false;
    for (i, w) in words.iter().enumerate() {
        let low = w.to_lowercase();
        let hit = ABBREVIATIONS.iter().find(|(a, _)| *a == low);
        match hit {
            Some((a, full)) if i == 0 || (series && matches!(*a, "sa" | "vc")) => {
                series = i == 0 && *a == "gta";
                out.push((*full).to_string());
            }
            _ => out.push((*w).to_string()),
        }
    }
    out.join(" ")
}

/// Palavras que não contam na comparação de nomes.
const STOP: &[&str] = &["the", "a", "an", "of", "for", "and", "edition", "game", "windows", "pc", "version"];

fn tokens(t: &str) -> Vec<String> {
    crate::text::fold(t)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| roman(w).map_or_else(|| w.to_string(), |n| n.to_string()))
        .collect()
}

/// Todas as palavras que importam da consulta aparecem no nome do resultado (e o número de sequência bate).
fn relevant(variant: &str, name: &str) -> bool {
    let nt = tokens(name);
    let need: Vec<String> = tokens(variant).into_iter().filter(|w| !STOP.contains(&w.as_str())).collect();
    if need.is_empty() {
        return false;
    }
    need.iter().all(|w| nt.contains(w)) && sequel_number(variant) == sequel_number(name)
}

/// Consultas a tentar, da mais específica à mais curta: o nome pedido, com siglas expandidas,
/// com o número trocado (5 ↔ V) e depois cortando a última palavra, uma por vez.
pub fn search_variants(q: &str) -> Vec<String> {
    let mut bases = vec![q.trim().to_string()];
    let exp = expand_abbreviations(q.trim());
    if exp != bases[0] {
        bases.insert(0, exp); // a sigla sozinha ("GTA") acha lixo; o nome inteiro primeiro
    }
    let mut out: Vec<String> = Vec::new();
    for b in &bases {
        let mut w: Vec<String> = split_words(b);
        if w.is_empty() {
            continue;
        }
        let swapped = |w: &[String]| -> Option<Vec<String>> {
            let last = w.last()?;
            let new = if let Some(n) = roman(last) {
                n.to_string()
            } else {
                let n: u32 = last.parse().ok()?;
                ROMAN.iter().find(|(_, v)| *v == n)?.0.to_string()
            };
            let mut v = w.to_vec();
            *v.last_mut()? = new;
            Some(v)
        };
        let mut push = |v: &[String]| {
            let s = v.join(" ");
            if s.len() >= 2 && !out.iter().any(|o| o.eq_ignore_ascii_case(&s)) {
                out.push(s);
            }
        };
        push(&w);
        if let Some(sw) = swapped(&w) {
            push(&sw);
        }
        while w.len() > 1 {
            w.pop();
            push(&w);
        }
    }
    out
}

/// Busca na loja da Steam e (com chave) no SteamGridDB, para a tela "qual jogo é este?".
/// Se o nome inteiro não acha nada, tenta variações (siglas, números, nome cortado palavra a palavra).
pub fn search(query: &str, sgdb_key: Option<&str>) -> Vec<ArtMatch> {
    let q = query.trim();
    if q.len() < 2 {
        return Vec::new();
    }
    let key = sgdb_key.filter(|k| !k.trim().is_empty());
    let mut out = Vec::new();
    for v in search_variants(q) {
        out = search_catalogs(&v, key);
        if !out.is_empty() {
            break;
        }
    }
    if let Some(m) = wikipedia_match(q) {
        if !out.iter().any(|o| alnum(&o.name) == alnum(&m.name)) {
            out.push(m);
        }
    }
    // o que tem exatamente o nome de alguma variação sobe; depois, o mais curto
    let exact: Vec<String> = search_variants(q).iter().map(|v| alnum(v)).collect();
    out.sort_by_key(|m| (!exact.contains(&alnum(&m.name)), rank(m, q).1, tokens(&m.name).len()));
    if let Some(key) = key {
        let missing: Vec<(usize, u32)> = out.iter().enumerate().filter(|(_, m)| m.thumb_url.is_none()).filter_map(|(i, m)| m.sgdb_id.map(|id| (i, id))).collect();
        let thumbs = crate::par::map(missing, |(i, id)| (i, sgdb_thumb(id, key)));
        for (i, t) in thumbs.into_iter().flatten() {
            out[i].thumb_url = t;
        }
    }
    out
}

/// Steam + SteamGridDB para uma consulta; só resultados que contêm todas as palavras dela.
fn search_catalogs(q: &str, sgdb_key: Option<&str>) -> Vec<ArtMatch> {
    let mut out: Vec<ArtMatch> = Vec::new();
    if let Some(v) = get_json(&format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", enc(q)), None) {
        for o in v.get("items").and_then(Value::as_array).into_iter().flatten() {
            let name = o["name"].as_str().unwrap_or("");
            let id = o["id"].as_u64().unwrap_or(0) as u32;
            if id == 0 || name.is_empty() || non_game_listing(name) || !relevant(q, name) {
                continue;
            }
            let thumb = o["tiny_image"].as_str().filter(|u| u.starts_with("https://")).map(str::to_string)
                .unwrap_or_else(|| format!("{STEAM_LEGACY_BASE}{id}/capsule_231x87.jpg"));
            out.push(ArtMatch { name: name.to_string(), steam_appid: Some(id), sgdb_id: None, thumb_url: Some(thumb), year: None, wiki: None });
        }
    }
    if let Some(key) = sgdb_key.filter(|k| !k.trim().is_empty()) {
        if let Some(v) = get_json(&format!("{SGDB_API}/search/autocomplete/{}", enc(q)), Some(key)) {
            for o in v.get("data").and_then(Value::as_array).into_iter().flatten() {
                let name = o["name"].as_str().unwrap_or("");
                let id = o["id"].as_u64().unwrap_or(0) as u32;
                if id == 0 || name.is_empty() || !relevant(q, name) {
                    continue;
                }
                if let Some(m) = out.iter_mut().find(|m| alnum(&m.name) == alnum(name)) {
                    m.sgdb_id = Some(id);
                } else {
                    let year = o["release_date"].as_i64().filter(|t| *t > 0).map(|t| 1970 + (t / 31_556_952) as i32);
                    out.push(ArtMatch { name: name.to_string(), steam_appid: None, sgdb_id: Some(id), thumb_url: None, year, wiki: None });
                }
            }
        }
    }
    // mais próximos do pedido primeiro (menos palavras sobrando); a lista rola, então sem corte curto
    out.sort_by_key(|m| rank(m, q));
    out.truncate(30);
    out
}

/// Ordem de relevância: nome igual ao pedido, depois o que só traz o ano a mais ("Minecraft (2011)"),
/// depois o que tem menos palavras sobrando.
fn rank(m: &ArtMatch, q: &str) -> (bool, bool, usize) {
    let extra: Vec<String> = tokens(&m.name).into_iter().filter(|w| !tokens(q).contains(w)).collect();
    let year_only = extra.iter().all(|w| w.len() == 4 && w.chars().all(|c| c.is_ascii_digit()));
    (alnum(&m.name) != alnum(q), !year_only, tokens(&m.name).len())
}

/// Melhor jogo para a busca automática: o mesmo corte progressivo do nome que a busca manual.
pub fn best_match(title: &str, sgdb_key: Option<&str>) -> Option<ArtMatch> {
    let key = sgdb_key.filter(|k| !k.trim().is_empty());
    let sig = |t: &str| tokens(t).into_iter().filter(|w| !STOP.contains(&w.as_str())).count();
    let total = sig(title);
    for v in search_variants(title) {
        // Cortar palavras só vale enquanto sobra metade do nome: "Demon Slayer Kimetsu no Yaiba
        // Hinokami Chronicles 2" nunca vira "Demon Slayer" (outro jogo).
        if sig(&v) * 2 < total {
            continue;
        }
        let mut r = search_catalogs(&v, key);
        r.sort_by_key(|m| rank(m, &v));
        // automático só aceita o jogo certo: nome igual, ou só com o ano a mais ("Minecraft (2011)")
        if let Some(m) = r.into_iter().find(|m| {
            let k = rank(m, &v);
            !k.0 || !k.1
        }) {
            return Some(m);
        }
    }
    None
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn variants_cut_words() {
        let v = search_variants("minecraft for windows");
        assert_eq!(v, ["minecraft for windows", "minecraft for", "minecraft"]);
    }
    #[test]
    fn gta_expands_and_swaps_number() {
        let v = search_variants("GTA 5");
        assert!(v.contains(&"Grand Theft Auto 5".to_string()) && v.contains(&"Grand Theft Auto V".to_string()), "{v:?}");
        assert_eq!(expand_abbreviations("gta sa"), "Grand Theft Auto San Andreas");
    }
    #[test]
    fn relevance() {
        assert!(relevant("minecraft for windows", "Minecraft"));
        assert!(relevant("minecraft for", "Minecraft"));
        assert!(!relevant("Dungeons", "Dungeons II"));
        assert!(relevant("Grand Theft Auto 5", "Grand Theft Auto V"));
    }
}

#[cfg(test)]
mod net_probe {
    #[test]
    #[ignore]
    fn wm() {
        for q in ["Minecraft for Windows", "Minecraft"] {
            eprintln!("{q}: {:?} {:?}", super::wiki_search(q, 3), super::wikipedia_match(q));
        }
    }
    #[test]
    #[ignore]
    fn gta6() {
        eprintln!("{:?}", super::wikipedia_match("GTA 6"));
    }
    #[test]
    #[ignore]
    fn search_cases() {
        for q in ["Minecraft for Windows", "GTA", "GTA 5", "gta san andreas", "GTA IV"] {
            let r = super::search(q, None);
            eprintln!("{q} -> {:?}", r.iter().map(|m| m.name.as_str()).collect::<Vec<_>>());
        }
    }
    #[test]
    #[ignore]
    fn best() {
        eprintln!("{:?}", super::best_match("Minecraft for Windows", None));
    }
    #[test]
    fn year_rank() {
        let m = |n: &str| super::ArtMatch { name: n.into(), steam_appid: None, sgdb_id: None, thumb_url: None, year: None, wiki: None };
        assert!(super::rank(&m("Minecraft (2011)"), "Minecraft") < super::rank(&m("Minecraft Dungeons"), "Minecraft"));
    }
    #[test]
    #[ignore]
    fn minecraft() {
        for q in super::title_queries("Minecraft Launcher") {
            eprintln!("q={q} logo={:?} cover={:?}", super::wikipedia_logo(&q), super::wikipedia_cover(&q));
        }
    }
}
