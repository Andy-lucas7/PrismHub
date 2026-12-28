//! Busca refinada em memória: sem acento e sem caixa, numerais romanos = arábicos, siglas
//! ("gtav", "rdr2"), erro de digitação de uma ou duas letras e filtros:
//!
//! - plataforma: `ps2`, `switch`, `plat:gba`, `p:snes`
//! - origem: `steam:`, `loja:epic`, `src:emu`, `emu`, `port`, `avulso`, `pirata`
//! - emulador: `emu:eden`
//! - engine: `engine:unity`
//!
//! Termos que não são filtro viram texto. Um termo que parece plataforma só vira filtro se
//! houver jogos dela; senão continua como texto ("Halo 2" não filtra nada estranho).

use crate::model::{Game, Platform, SourceKind};
use crate::text;

/// Índice pré-calculado de um jogo (montado uma vez quando a biblioteca muda).
#[derive(Debug, Clone)]
pub struct Entry {
    words: Vec<String>,
    compact: String,
    initials: Vec<String>,
    extras: Vec<String>,
}

pub fn index(g: &Game) -> Entry {
    let words = text::words(&g.title);
    let compact = words.concat();
    // siglas: com numerais convertidos e com as letras originais ("gta5" e "gtav")
    let raw: Vec<String> = text::fold(&g.title).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    let ini = |ws: &[String]| -> String {
        ws.iter().map(|w| if w.chars().all(|c| c.is_ascii_digit()) { w.clone() } else { w.chars().next().map(String::from).unwrap_or_default() }).collect()
    };
    // "V" sozinho no fim (GTA V) também vale 5 na sigla
    let single: Vec<String> = words
        .iter()
        .map(|w| match w.as_str() {
            "v" => "5".to_string(),
            "x" => "10".to_string(),
            o => o.to_string(),
        })
        .collect();
    let mut initials = vec![ini(&words), ini(&raw), ini(&single)];
    initials.dedup();
    let extras = g.extra.iter().filter(|(k, _)| matches!(k.as_str(), "serial" | "title_id" | "appid" | "port_of")).map(|(_, v)| text::fold(v)).collect();
    Entry { words, compact, initials, extras }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filters {
    pub platforms: Vec<Platform>,
    pub sources: Vec<SourceKind>,
    pub emulator: Option<String>,
    pub engine: Option<String>,
    pub cracked: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub text: Vec<String>,
    pub filters: Filters,
}

fn source_alias(s: &str) -> Option<Vec<SourceKind>> {
    use SourceKind::*;
    Some(match s {
        "steam" => vec![Steam, SteamShortcut],
        "epic" | "egs" => vec![Epic],
        "gog" => vec![Gog],
        "xbox" | "gamepass" | "msstore" | "store" => vec![Xbox],
        "ea" | "origin" => vec![Ea],
        "ubisoft" | "uplay" | "ubi" => vec![Ubisoft],
        "battlenet" | "bnet" | "blizzard" => vec![BattleNet],
        "itch" | "itchio" => vec![Itch],
        "amazon" | "prime" => vec![Amazon],
        "riot" => vec![Riot],
        "rockstar" => vec![Rockstar],
        "hoyoplay" | "hoyo" | "mihoyo" => vec![HoYoPlay],
        "emu" | "emulador" | "emuladores" | "rom" | "roms" => vec![Emulator],
        "port" | "ports" => vec![Port],
        "avulso" | "avulsos" | "exe" | "loose" => vec![Loose],
        "hub" | "importado" => vec![HubImport],
        "manual" => vec![Manual],
        _ => return None,
    })
}

/// Separa filtros e texto. `have` diz quais plataformas existem na biblioteca.
pub fn parse(q: &str, have: &[Platform]) -> Query {
    let mut out = Query::default();
    for tok in q.split_whitespace() {
        let t = text::fold(tok);
        if let Some((k, v)) = t.split_once(':') {
            match (k, v) {
                ("plat" | "p" | "plataforma", v) if !v.is_empty() => {
                    if let Some(p) = Platform::parse(v) {
                        out.filters.platforms.push(p);
                        continue;
                    }
                }
                ("loja" | "src" | "fonte" | "store", v) if !v.is_empty() => {
                    if let Some(s) = source_alias(v) {
                        out.filters.sources.extend(s);
                        continue;
                    }
                }
                ("emu", v) if !v.is_empty() => {
                    out.filters.emulator = Some(v.to_string());
                    continue;
                }
                ("engine", v) if !v.is_empty() => {
                    out.filters.engine = Some(v.to_string());
                    continue;
                }
                (k, "") => {
                    if let Some(s) = source_alias(k) {
                        out.filters.sources.extend(s);
                        continue;
                    }
                }
                _ => {}
            }
        }
        if matches!(t.as_str(), "pirata" | "crack" | "repack") {
            out.filters.cracked = true;
            continue;
        }
        if let Some(p) = Platform::parse(&t) {
            if have.contains(&p) && t != "pc" || (t == "pc" && have.len() > 1) {
                out.filters.platforms.push(p);
                continue;
            }
        }
        if let Some(s) = source_alias(&t).filter(|_| matches!(t.as_str(), "emu" | "emulador" | "port" | "ports" | "avulso" | "avulsos")) {
            out.filters.sources.extend(s);
            continue;
        }
        out.text.extend(text::words(tok));
    }
    out
}

fn passes(g: &Game, f: &Filters) -> bool {
    (f.platforms.is_empty() || f.platforms.contains(&g.platform))
        && (f.sources.is_empty() || f.sources.contains(&g.source))
        && f.emulator.as_ref().is_none_or(|e| g.extra("emulator").is_some_and(|x| x.contains(e.as_str())))
        && f.engine.as_ref().is_none_or(|e| g.engine.as_deref().is_some_and(|x| text::fold(x).contains(e.as_str())))
        && (!f.cracked
            || g.signals.iter().any(|s| {
                let s = s.to_ascii_lowercase();
                ["goldberg", "online-fix", "codex", "empress", "cpy", "emulador de steam", "creamapi", "smartsteamemu", "ali213", "3dm", "tenoke", "rune", "flt", "ofme", "unsteam", "release", "repack"]
                    .iter()
                    .any(|k| s.contains(k))
            }))
}

/// Distância de edição com transposição, com teto (para cedo quando passa).
fn damerau(a: &str, b: &str, max: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, v) in d[0].iter_mut().enumerate() {
        *v = j;
    }
    for i in 1..=n {
        let mut row_min = usize::MAX;
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return max + 1;
        }
    }
    d[n][m]
}

/// Nota de um termo contra as palavras do título (0 = não casa).
fn word_score(q: &str, words: &[String]) -> u32 {
    let mut best = 0;
    for w in words {
        let s = if w == q {
            100
        } else if w.starts_with(q) {
            80
        } else if q.len() >= 4 && w.contains(q) {
            50
        } else {
            let tol = if q.len() >= 8 { 2 } else if q.len() >= 4 { 1 } else { 0 };
            // compara com o prefixo do mesmo tamanho (digitando "zeld" ainda acha "zelda")
            let prefix: String = w.chars().take(q.chars().count()).collect();
            if tol > 0 && (damerau(q, w, tol) <= tol || damerau(q, &prefix, tol) <= tol) {
                35
            } else {
                0
            }
        };
        best = best.max(s);
    }
    best
}

fn is_subsequence(q: &str, s: &str) -> Option<usize> {
    let mut it = s.char_indices();
    let mut first = None;
    let mut last = 0;
    for c in q.chars() {
        let (i, _) = it.find(|(_, x)| *x == c)?;
        first.get_or_insert(i);
        last = i;
    }
    Some(last - first.unwrap_or(0))
}

/// Nota de 0 (não casa) a ~1000.
pub fn score(q: &[String], e: &Entry) -> u32 {
    if q.is_empty() {
        return 1;
    }
    let qc: String = q.concat();
    if qc == e.compact {
        return 1000;
    }
    if e.compact.starts_with(&qc) {
        return 850 - (e.compact.len().saturating_sub(qc.len())).min(50) as u32;
    }
    if e.initials.contains(&qc) && qc.len() >= 2 {
        return 800;
    }
    if e.extras.iter().any(|x| x.replace(['-', '_'], "") == qc.replace(['-', '_'], "")) {
        return 780;
    }
    // todos os termos precisam casar com alguma palavra
    let per: Vec<u32> = q.iter().map(|t| word_score(t, &e.words)).collect();
    if per.iter().all(|s| *s > 0) {
        let avg = per.iter().sum::<u32>() / per.len() as u32;
        // bônus se a ordem bate com o título
        let ordered = q.len() > 1 && e.compact.contains(&qc);
        return 400 + avg * 3 + if ordered { 50 } else { 0 } - (e.words.len() as u32).min(20);
    }
    if e.initials.iter().any(|i| i.starts_with(&qc)) && qc.len() >= 2 {
        return 380;
    }
    if qc.len() >= 3 && e.compact.contains(&qc) {
        return 350;
    }
    if qc.len() >= 3 {
        if let Some(spread) = is_subsequence(&qc, &e.compact) {
            // letras próximas = mais relevante
            let density = (qc.len() * 100 / (spread + 1).max(1)).min(100) as u32;
            if density >= 30 {
                return 100 + density;
            }
        }
    }
    0
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub index: usize,
    pub score: u32,
}

/// Busca em `games` usando o índice paralelo `idx` (mesma ordem).
pub fn run(query: &Query, games: &[Game], idx: &[Entry]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = games
        .iter()
        .zip(idx)
        .enumerate()
        .filter(|(_, (g, _))| passes(g, &query.filters))
        .filter_map(|(i, (_, e))| {
            let s = score(&query.text, e);
            (s > 0).then_some(Hit { index: i, score: s })
        })
        .collect();
    hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| games[a.index].title.len().cmp(&games[b.index].title.len())));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Launch;

    fn g(t: &str) -> Game {
        Game::new(t, t, SourceKind::Steam, Platform::Pc, Launch::Uri(String::new()))
    }

    fn top(q: &str, titles: &[&str]) -> String {
        let games: Vec<Game> = titles.iter().map(|t| g(t)).collect();
        let idx: Vec<Entry> = games.iter().map(index).collect();
        let hits = run(&parse(q, &[Platform::Pc]), &games, &idx);
        hits.first().map(|h| games[h.index].title.clone()).unwrap_or_default()
    }

    #[test]
    fn finds() {
        let t = ["Grand Theft Auto V", "Red Dead Redemption 2", "The Legend of Zelda", "Dungeons II", "Pokémon Legends"];
        assert_eq!(top("gtav", &t), "Grand Theft Auto V");
        assert_eq!(top("gta 5", &t), "Grand Theft Auto V");
        assert_eq!(top("rdr2", &t), "Red Dead Redemption 2");
        assert_eq!(top("zleda", &t), "The Legend of Zelda");
        assert_eq!(top("dungeons 2", &t), "Dungeons II");
        assert_eq!(top("pokemon", &t), "Pokémon Legends");
    }

    #[test]
    fn filters() {
        let q = parse("steam: plat:ps2 mario", &[]);
        assert_eq!(q.filters.platforms, vec![Platform::Ps2]);
        assert!(q.filters.sources.contains(&SourceKind::Steam));
        assert_eq!(q.text, vec!["mario"]);
    }
}
