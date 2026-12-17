//! Atalhos do Windows sem COM: `.lnk` (MS-SHLLINK) e `.url` (INI).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shortcut {
    pub target: Option<PathBuf>,
    pub args: String,
    pub cwd: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    /// Para `.url`: o endereço (`steam://rungameid/..`, `com.epicgames.launcher://..`).
    pub url: Option<String>,
}

pub fn read(path: &Path) -> Option<Shortcut> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let bytes = std::fs::read(path).ok()?;
    match ext.as_str() {
        "lnk" => parse_lnk(&bytes),
        "url" => parse_url(&String::from_utf8_lossy(&bytes)),
        _ => None,
    }
}

fn parse_url(s: &str) -> Option<Shortcut> {
    let mut sc = Shortcut::default();
    for line in s.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("URL=") {
            sc.url = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("IconFile=") {
            sc.icon = Some(PathBuf::from(v));
        }
    }
    sc.url.as_ref()?;
    Some(sc)
}

fn u16le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn ansi_z(b: &[u8], o: usize) -> Option<String> {
    let s = b.get(o..)?;
    let end = s.iter().position(|&c| c == 0)?;
    Some(String::from_utf8_lossy(&s[..end]).into_owned())
}
fn utf16_z(b: &[u8], o: usize) -> Option<String> {
    let mut v = Vec::new();
    let mut i = o;
    loop {
        let c = u16le(b, i)?;
        if c == 0 {
            break;
        }
        v.push(c);
        i += 2;
    }
    Some(String::from_utf16_lossy(&v))
}

pub fn parse_lnk(b: &[u8]) -> Option<Shortcut> {
    if u32le(b, 0)? != 0x4C {
        return None;
    }
    let flags = u32le(b, 0x14)?;
    let unicode = flags & 0x80 != 0;
    let mut p = 0x4Cusize;
    if flags & 0x1 != 0 {
        p += 2 + u16le(b, p)? as usize;
    }
    let mut target = None;
    if flags & 0x2 != 0 {
        let li = p;
        let size = u32le(b, li)? as usize;
        let hdr = u32le(b, li + 4)? as usize;
        let lflags = u32le(b, li + 8)?;
        if lflags & 1 != 0 {
            let base = if hdr >= 0x24 {
                utf16_z(b, li + u32le(b, li + 0x1C)? as usize)
            } else {
                ansi_z(b, li + u32le(b, li + 0x10)? as usize)
            };
            let suffix = if hdr >= 0x24 {
                utf16_z(b, li + u32le(b, li + 0x20)? as usize)
            } else {
                ansi_z(b, li + u32le(b, li + 0x18)? as usize)
            };
            if let Some(mut base) = base {
                if let Some(s) = suffix.filter(|s| !s.is_empty()) {
                    if !base.ends_with('\\') {
                        base.push('\\');
                    }
                    base.push_str(&s);
                }
                target = Some(PathBuf::from(base));
            }
        }
        p += size;
    }
    let read_str = |p: &mut usize| -> Option<String> {
        let n = u16le(b, *p)? as usize;
        *p += 2;
        let s = if unicode {
            let v: Vec<u16> = (0..n).filter_map(|i| u16le(b, *p + i * 2)).collect();
            *p += n * 2;
            String::from_utf16_lossy(&v)
        } else {
            let s = String::from_utf8_lossy(b.get(*p..*p + n)?).into_owned();
            *p += n;
            s
        };
        Some(s)
    };
    let mut sc = Shortcut::default();
    let mut rel = None;
    if flags & 0x4 != 0 {
        read_str(&mut p)?;
    }
    if flags & 0x8 != 0 {
        rel = read_str(&mut p);
    }
    if flags & 0x10 != 0 {
        sc.cwd = read_str(&mut p).filter(|s| !s.is_empty()).map(|s| PathBuf::from(expand_env(&s)));
    }
    if flags & 0x20 != 0 {
        sc.args = read_str(&mut p).unwrap_or_default();
    }
    if flags & 0x40 != 0 {
        sc.icon = read_str(&mut p).filter(|s| !s.is_empty()).map(|s| PathBuf::from(expand_env(&s)));
    }
    // ExtraData: EnvironmentVariableDataBlock guarda o alvo com %variáveis%
    if target.is_none() {
        let mut q = p;
        while let (Some(sz), Some(sig)) = (u32le(b, q), u32le(b, q + 4)) {
            if sz < 8 {
                break;
            }
            if sig == 0xA000_0001 {
                let t = utf16_z(b, q + 8 + 260).filter(|s| !s.is_empty()).or_else(|| ansi_z(b, q + 8));
                target = t.map(|s| PathBuf::from(expand_env(&s)));
                break;
            }
            q += sz as usize;
        }
    }
    if target.is_none() {
        if let (Some(r), Some(cwd)) = (rel, sc.cwd.as_ref()) {
            target = Some(cwd.join(r.trim_start_matches(".\\")));
        }
    }
    sc.target = target;
    Some(sc)
}

/// Expande `%VAR%` com as variáveis do processo.
pub fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) => {
                let name = &after[..j];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}
