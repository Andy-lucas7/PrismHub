//! Texto: normalização de títulos (dedup e busca), limpeza de nomes de arquivo e numerais.

/// Troca letras acentuadas pela base ASCII e deixa minúsculo. Rápido: só aloca uma vez.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let m = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            'ý' | 'ÿ' | 'Ý' => 'y',
            'ß' => 's',
            _ => {
                for l in c.to_lowercase() {
                    out.push(l);
                }
                continue;
            }
        };
        out.push(m);
    }
    out
}

/// Palavras normalizadas: sem acento, minúsculas, pontuação vira separador,
/// marcas (™®©) somem e numerais romanos viram arábicos ("II" == "2").
pub fn words(s: &str) -> Vec<String> {
    let f = fold(s);
    let mut v = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, v: &mut Vec<String>| {
        if !cur.is_empty() {
            let w = std::mem::take(cur);
            v.push(roman_to_digits(&w).unwrap_or(w));
        }
    };
    for c in f.chars() {
        if c.is_alphanumeric() {
            cur.push(c);
        } else if c == '\'' || c == '’' || c == '™' || c == '®' || c == '©' {
            // "Assassin's" -> "assassins"; marcas somem sem separar
        } else if c == '&' {
            flush(&mut cur, &mut v);
            v.push("and".into());
        } else {
            flush(&mut cur, &mut v);
        }
    }
    flush(&mut cur, &mut v);
    v
}

/// Chave de agrupamento para juntar o mesmo jogo vindo de lojas diferentes.
/// Tira artigos iniciais e sufixos de edição que não mudam o jogo.
pub fn group_key(title: &str) -> String {
    let mut w = words(title);
    const EDITION_TAIL: &[&str] = &[
        "edition", "deluxe", "goty", "definitive", "complete", "ultimate", "remastered_", "digital",
        "standard", "enhanced", "directors", "cut", "game", "of", "the", "year", "gold", "premium",
    ];
    // só corta a cauda se houver "edition" ou "goty" no fim, para não comer "Ultimate Chicken Horse"
    if w.len() > 2 && matches!(w.last().map(|s| s.as_str()), Some("edition") | Some("goty") | Some("cut")) {
        while w.len() > 1 && EDITION_TAIL.contains(&w.last().unwrap().as_str()) {
            w.pop();
        }
    }
    if w.first().map(|s| s == "the").unwrap_or(false) && w.len() > 1 {
        w.remove(0);
    }
    // sem espaços: "Cyberpunk2077" e "Cyberpunk 2077" são o mesmo jogo
    w.concat()
}

/// Numeral romano (I..XXXIX) em palavra isolada vira dígitos. "i" sozinho não, é ambíguo.
pub fn roman_to_digits(w: &str) -> Option<String> {
    if w.len() < 2 || w.len() > 6 || !w.chars().all(|c| matches!(c, 'i' | 'v' | 'x')) {
        return None;
    }
    let val = |c| match c {
        'i' => 1,
        'v' => 5,
        _ => 10,
    };
    let cs: Vec<char> = w.chars().collect();
    let mut n = 0i32;
    for i in 0..cs.len() {
        let a = val(cs[i]);
        if i + 1 < cs.len() && a < val(cs[i + 1]) {
            n -= a;
        } else {
            n += a;
        }
    }
    // rejeita formas inválidas reconvertendo
    if n <= 0 || n > 39 || to_roman(n as u32) != w {
        return None;
    }
    Some(n.to_string())
}

fn to_roman(mut n: u32) -> String {
    let mut s = String::new();
    for (v, r) in [(10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

/// Nome de arquivo de ROM ou pasta de release vira título legível:
/// "Sonic Mania [01009AA000FAA000][USA][v0].nsp" -> "Sonic Mania"
/// "RV.There.Yet.v1.2.17120-OFME" -> "RV There Yet"
pub fn clean_title(raw: &str) -> String {
    let mut s = raw.to_string();
    // tira extensão conhecida
    if let Some(dot) = s.rfind('.') {
        let ext = &s[dot + 1..];
        if ext.len() <= 4 && ext.chars().all(|c| c.is_ascii_alphanumeric()) && !ext.chars().all(|c| c.is_ascii_digit()) {
            s.truncate(dot);
        }
    }
    // tira blocos [..] (..) {..}, menos quando é tudo o que sobra
    let mut out = String::with_capacity(s.len());
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    if out.trim().is_empty() {
        out = s.clone();
    }
    // pontos e underlines de release viram espaço (sem quebrar "v1.2")
    let dotted = out.matches('.').count() >= 2 && !out.contains(' ');
    let mut t: String = out
        .chars()
        .map(|c| if c == '_' || (dotted && c == '.') { ' ' } else { c })
        .collect();
    // corta marcadores de scene/repack e versão no fim
    let lower = t.to_ascii_lowercase();
    const TAGS: &[&str] = &[
        "-ofme", "-codex", "-plaza", "-empress", "-skidrow", "-reloaded", "-cpy", "-hoodlum", "-flt",
        "-tenoke", "-rune", "-dodi", "-fitgirl", "-elamigos", "-gog", "-razor1911", "-tinyiso", "-darksiders",
        "-rela", "-goldberg", "-p2p", "-repack", "-online-fix", "-doge", "-chronos", "-i_know",
    ];
    for tag in TAGS {
        if let Some(i) = lower.rfind(tag) {
            t.truncate(i);
            break;
        }
    }
    let mut ws: Vec<&str> = t.split_whitespace().collect();
    // "v1 2 17120": a partir da primeira palavra de versão, o resto é número de build
    if let Some(i) = ws.iter().position(|w| {
        let l = w.to_ascii_lowercase();
        l.len() > 1 && l.starts_with('v') && l[1..].chars().all(|c| c.is_ascii_digit() || c == '.')
    }) {
        if i > 0 {
            ws.truncate(i);
        }
    }
    while let Some(last) = ws.last() {
        let l = last.to_ascii_lowercase();
        let is_ver = (l.starts_with('v') && l.len() > 1 && l[1..].chars().next().map_or(false, |c| c.is_ascii_digit()))
            || (l.starts_with("build") && l.len() > 5)
            || matches!(l.as_str(), "repack" | "multi" | "x64" | "win64" | "win" | "pc" | "portable" | "-" | "nsp" | "xci" | "nup");
        if is_ver && ws.len() > 1 {
            ws.pop();
        } else {
            break;
        }
    }
    let t = ws.join(" ");
    let t = t.trim_matches(|c: char| c == '-' || c == ' ' || c == '.');
    // "super-smash-bros-ultimate" -> "super smash bros ultimate" (slug de site)
    let t = if t.matches('-').count() >= 3 && t.matches(' ').count() <= 1 || !t.contains(' ') && t.matches('-').count() >= 2 {
        t.replace('-', " ")
    } else {
        t.to_string()
    };
    title_case_if_lower(&t)
}

fn title_case_if_lower(s: &str) -> String {
    if s.chars().any(|c| c.is_uppercase()) {
        return s.to_string();
    }
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roman() {
        assert_eq!(group_key("Dungeons II"), group_key("Dungeons 2"));
        assert_ne!(group_key("Dungeons II"), group_key("Dungeons"));
        assert_eq!(roman_to_digits("iv").as_deref(), Some("4"));
        assert_eq!(roman_to_digits("vix"), None);
        assert_eq!(roman_to_digits("i"), None);
    }

    #[test]
    fn cleans() {
        assert_eq!(clean_title("Sonic Mania [01009AA000FAA000][USA][v0].nsp"), "Sonic Mania");
        assert_eq!(clean_title("RV.There.Yet.v1.2.17120-OFME"), "RV There Yet");
        assert_eq!(clean_title("super-smash-bros-ultimate-(nsp)(99-dlcs)(14-july-25)"), "Super Smash Bros Ultimate");
        assert_eq!(clean_title("Crash Bandicoot (USA) (Rev 1).chd"), "Crash Bandicoot");
    }

    #[test]
    fn groups() {
        assert_eq!(group_key("Rocket League®"), group_key("Rocket League"));
        assert_eq!(group_key("The Witcher 3: Wild Hunt - Game of the Year Edition"), group_key("Witcher 3 Wild Hunt"));
        assert_eq!(group_key("Pokémon"), "pokemon");
        assert_eq!(group_key("Cyberpunk2077"), group_key("Cyberpunk 2077"));
    }
}
