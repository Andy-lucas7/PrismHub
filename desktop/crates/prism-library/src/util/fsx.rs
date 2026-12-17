//! Arquivos: impressão digital barata para scan incremental e utilidades de pasta.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// FNV-1a 64: sem dependência, rápido para poucos KB.
#[derive(Clone, Copy)]
pub struct Fp(u64);

impl Default for Fp {
    fn default() -> Self {
        Fp(0xcbf2_9ce4_8422_2325)
    }
}

impl Fp {
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= x as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
        self.bytes(&[0]);
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    /// Caminho + mtime + tamanho. Arquivo ausente também entra (sumir é mudança).
    pub fn stat(&mut self, p: &Path) {
        self.str(&p.to_string_lossy());
        match std::fs::metadata(p) {
            Ok(m) => {
                self.u64(m.len());
                self.u64(m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64));
            }
            Err(_) => self.u64(u64::MAX),
        }
    }
    /// A pasta e cada arquivo/subpasta imediata (nome + mtime). Pega instalar, remover e atualizar.
    pub fn dir_shallow(&mut self, p: &Path) {
        self.stat(p);
        for e in list(p) {
            self.stat(&e);
        }
    }
    pub fn finish(self) -> u64 {
        self.0
    }
}

/// Entradas de uma pasta, ordenadas (ordem estável = digital estável). Vazio se não existir.
pub fn list(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
    v.sort();
    v
}

pub fn ext_lower(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default()
}

pub fn name_lower(p: &Path) -> String {
    p.file_name().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default()
}

pub fn stem(p: &Path) -> String {
    p.file_stem().and_then(|e| e.to_str()).unwrap_or_default().to_string()
}

/// Nome de uma pasta inteiro ("Beam.NG drive" não vira "Beam").
pub fn dir_name(p: &Path) -> String {
    p.file_name().and_then(|e| e.to_str()).unwrap_or_default().to_string()
}

pub fn read_json(p: &Path) -> Option<serde_json::Value> {
    let b = std::fs::read(p).ok()?;
    // alguns launchers gravam com BOM
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
    serde_json::from_slice(b).ok()
}

/// Primeiro arquivo existente da lista.
pub fn first_existing(c: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    c.into_iter().find(|p| p.is_file())
}

/// Variável de ambiente como caminho.
pub fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Raízes de unidade fixas presentes (C:\, D:\, ...).
pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        (b'C'..=b'Z').map(|c| PathBuf::from(format!("{}:\\", c as char))).filter(|p| p.is_dir()).collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

/// Caminho com barras e caixa normalizadas, para comparar e para virar id.
pub fn norm_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// `a` está dentro de `b`?
pub fn is_under(a: &Path, b: &Path) -> bool {
    let (a, b) = (norm_path(a), norm_path(b));
    a == b || a.starts_with(&(b + "/"))
}
