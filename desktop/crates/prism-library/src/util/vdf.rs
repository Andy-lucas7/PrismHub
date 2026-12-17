//! KeyValues da Valve: texto (`.vdf`/`.acf`) e binário (`shortcuts.vdf`).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Int(u32),
    Map(BTreeMap<String, Vdf>),
}

impl Vdf {
    /// Busca por chave sem diferenciar caixa (a Steam mistura "LaunchOptions" e "launchoptions").
    pub fn get(&self, k: &str) -> Option<&Vdf> {
        match self {
            Vdf::Map(m) => m.get(k).or_else(|| m.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v)),
            _ => None,
        }
    }
    pub fn str(&self, k: &str) -> Option<&str> {
        match self.get(k)? {
            Vdf::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn int(&self, k: &str) -> Option<u32> {
        match self.get(k)? {
            Vdf::Int(i) => Some(*i),
            Vdf::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
    pub fn entries(&self) -> impl Iterator<Item = (&String, &Vdf)> {
        let m = match self {
            Vdf::Map(m) => Some(m),
            _ => None,
        };
        m.into_iter().flat_map(|m| m.iter())
    }
}

/// Texto. Tolerante: lixo no fim ou chaves faltando não derrubam o parse.
pub fn parse_text(src: &str) -> Vdf {
    let mut it = src.chars().peekable();
    parse_map(&mut it)
}

fn parse_map(it: &mut std::iter::Peekable<std::str::Chars>) -> Vdf {
    let mut m = BTreeMap::new();
    loop {
        let Some(k) = token(it) else { break };
        if k == Tok::Close {
            break;
        }
        let Tok::S(key) = k else { continue };
        match token(it) {
            Some(Tok::S(v)) => {
                m.insert(key, Vdf::Str(v));
            }
            Some(Tok::Open) => {
                m.insert(key, parse_map(it));
            }
            _ => break,
        }
    }
    Vdf::Map(m)
}

#[derive(PartialEq)]
enum Tok {
    S(String),
    Open,
    Close,
}

fn token(it: &mut std::iter::Peekable<std::str::Chars>) -> Option<Tok> {
    loop {
        let c = *it.peek()?;
        if c.is_whitespace() {
            it.next();
        } else if c == '/' {
            // comentário //
            while let Some(c) = it.next() {
                if c == '\n' {
                    break;
                }
            }
        } else {
            break;
        }
    }
    match it.next()? {
        '{' => Some(Tok::Open),
        '}' => Some(Tok::Close),
        '"' => {
            let mut s = String::new();
            while let Some(c) = it.next() {
                match c {
                    '"' => break,
                    '\\' => match it.next() {
                        Some('n') => s.push('\n'),
                        Some('t') => s.push('\t'),
                        Some(o) => s.push(o),
                        None => break,
                    },
                    o => s.push(o),
                }
            }
            Some(Tok::S(s))
        }
        c => {
            let mut s = String::from(c);
            while let Some(&c) = it.peek() {
                if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                    break;
                }
                s.push(c);
                it.next();
            }
            Some(Tok::S(s))
        }
    }
}

/// Binário (tipo 0 = mapa, 1 = string, 2 = int32, 8 = fim).
pub fn parse_binary(b: &[u8]) -> Vdf {
    let mut p = 0usize;
    bin_map(b, &mut p, None)
}

/// Binário com chaves como índice numa tabela de strings (appinfo.vdf v29).
pub fn parse_binary_table(b: &[u8], table: &[String]) -> Vdf {
    let mut p = 0usize;
    bin_map(b, &mut p, Some(table))
}

fn bin_map(b: &[u8], p: &mut usize, table: Option<&[String]>) -> Vdf {
    let mut m = BTreeMap::new();
    while *p < b.len() {
        let t = b[*p];
        *p += 1;
        if t == 8 {
            break;
        }
        let key = match table {
            Some(tb) => {
                if *p + 4 > b.len() {
                    break;
                }
                let i = u32::from_le_bytes([b[*p], b[*p + 1], b[*p + 2], b[*p + 3]]) as usize;
                *p += 4;
                tb.get(i).cloned().unwrap_or_default()
            }
            None => cstr(b, p),
        };
        match t {
            0 => {
                m.insert(key, bin_map(b, p, table));
            }
            1 => {
                m.insert(key, Vdf::Str(cstr(b, p)));
            }
            2 | 4 | 6 => {
                if *p + 4 > b.len() {
                    break;
                }
                let v = u32::from_le_bytes([b[*p], b[*p + 1], b[*p + 2], b[*p + 3]]);
                *p += 4;
                m.insert(key, Vdf::Int(v));
            }
            7 => {
                *p += 8; // uint64, não usado
            }
            _ => break,
        }
    }
    Vdf::Map(m)
}

pub fn cstr(b: &[u8], p: &mut usize) -> String {
    let start = *p;
    while *p < b.len() && b[*p] != 0 {
        *p += 1;
    }
    let s = String::from_utf8_lossy(&b[start..*p]).into_owned();
    *p += 1;
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text() {
        let v = parse_text("\"AppState\"\n{\n\t\"appid\"\t\t\"220\"\n\t\"name\"\t\"Half-Life 2\"\n\t\"x\" { \"y\" \"z\" }\n}");
        let a = v.get("appstate").unwrap();
        assert_eq!(a.str("name"), Some("Half-Life 2"));
        assert_eq!(a.int("appid"), Some(220));
        assert_eq!(a.get("x").unwrap().str("y"), Some("z"));
    }
}
