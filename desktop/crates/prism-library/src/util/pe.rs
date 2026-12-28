//! Leitura mínima de executáveis PE: subsistema, DLLs importadas e strings de versão.
//! Lê só os pedaços necessários com seek, sem carregar o exe inteiro (jogos têm centenas de MB).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Default, Clone)]
pub struct PeInfo {
    pub gui: bool,
    pub is_64: bool,
    pub is_dll: bool,
    /// DLLs importadas, em minúsculas.
    pub imports: Vec<String>,
    pub product_name: Option<String>,
    pub file_description: Option<String>,
    pub company: Option<String>,
    pub original_filename: Option<String>,
    /// Exe .NET (tem diretório CLR).
    pub dotnet: bool,
}

struct R {
    f: File,
    len: u64,
}

impl R {
    fn at(&mut self, off: u64, n: usize) -> Option<Vec<u8>> {
        if off >= self.len {
            return None;
        }
        let n = n.min((self.len - off) as usize);
        self.f.seek(SeekFrom::Start(off)).ok()?;
        let mut v = vec![0; n];
        self.f.read_exact(&mut v).ok()?;
        Some(v)
    }
}

fn u16a(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32a(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

struct Section {
    va: u32,
    vsize: u32,
    raw: u32,
    rsize: u32,
}

fn rva_to_off(secs: &[Section], rva: u32) -> Option<u64> {
    secs.iter()
        .find(|s| rva >= s.va && rva < s.va + s.vsize.max(s.rsize))
        .map(|s| (rva - s.va + s.raw) as u64)
}

pub fn read(path: &Path) -> Option<PeInfo> {
    let f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut r = R { f, len };
    let h = r.at(0, 4096)?;
    if h.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32a(&h, 0x3C)? as usize;
    if h.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let nsec = u16a(&h, coff + 2)? as usize;
    let opt_size = u16a(&h, coff + 16)? as usize;
    let chars = u16a(&h, coff + 18)?;
    let opt = coff + 20;
    let magic = u16a(&h, opt)?;
    let is_64 = magic == 0x20B;
    let subsystem = u16a(&h, opt + 68)?;
    let dd = opt + if is_64 { 112 } else { 96 };
    let dir = |i: usize| -> Option<(u32, u32)> { Some((u32a(&h, dd + i * 8)?, u32a(&h, dd + i * 8 + 4)?)) };
    let st = opt + opt_size;
    let mut secs = Vec::with_capacity(nsec);
    for i in 0..nsec {
        let s = st + i * 40;
        secs.push(Section { vsize: u32a(&h, s + 8)?, va: u32a(&h, s + 12)?, rsize: u32a(&h, s + 16)?, raw: u32a(&h, s + 20)? });
    }
    let mut info = PeInfo { gui: subsystem == 2, is_64, is_dll: chars & 0x2000 != 0, ..Default::default() };
    info.dotnet = dir(14).map(|(rva, _)| rva != 0).unwrap_or(false);

    // Importações
    if let Some((rva, _)) = dir(1).filter(|(rva, _)| *rva != 0) {
        if let Some(off) = rva_to_off(&secs, rva) {
            if let Some(desc) = r.at(off, 20 * 256) {
                for i in 0..256 {
                    let name_rva = u32a(&desc, i * 20 + 12).unwrap_or(0);
                    if name_rva == 0 {
                        break;
                    }
                    if let Some(no) = rva_to_off(&secs, name_rva) {
                        if let Some(nb) = r.at(no, 64) {
                            let end = nb.iter().position(|&c| c == 0).unwrap_or(nb.len());
                            info.imports.push(String::from_utf8_lossy(&nb[..end]).to_ascii_lowercase());
                        }
                    }
                }
            }
        }
    }

    // Recursos: RT_VERSION (16) -> primeiro id -> primeira língua -> dados
    if let Some((rva, _)) = dir(2).filter(|(rva, _)| *rva != 0) {
        if let Some(base) = rva_to_off(&secs, rva) {
            if let Some((data_rva, size)) = find_version(&mut r, base) {
                if let Some(off) = rva_to_off(&secs, data_rva) {
                    if let Some(v) = r.at(off, (size as usize).min(64 * 1024)) {
                        parse_version(&v, &mut info);
                    }
                }
            }
        }
    }
    Some(info)
}

fn find_version(r: &mut R, base: u64) -> Option<(u32, u32)> {
    // nível 1: tipos
    let entry = |r: &mut R, dir_off: u64, want: Option<u32>| -> Option<u32> {
        let h = r.at(dir_off, 16)?;
        let n = u16a(&h, 12)? as usize + u16a(&h, 14)? as usize;
        let e = r.at(dir_off + 16, n.min(512) * 8)?;
        for i in 0..n.min(512) {
            let id = u32a(&e, i * 8)?;
            let off = u32a(&e, i * 8 + 4)?;
            if want.is_none_or(|w| id == w) {
                return Some(off);
            }
        }
        None
    };
    let t = entry(r, base, Some(16))?;
    if t & 0x8000_0000 == 0 {
        return None;
    }
    let n = entry(r, base + (t & 0x7FFF_FFFF) as u64, None)?;
    if n & 0x8000_0000 == 0 {
        return None;
    }
    let l = entry(r, base + (n & 0x7FFF_FFFF) as u64, None)?;
    if l & 0x8000_0000 != 0 {
        return None;
    }
    let d = r.at(base + l as u64, 8)?;
    Some((u32a(&d, 0)?, u32a(&d, 4)?))
}

/// Procura as chaves de StringFileInfo direto nos bytes UTF-16 (mais robusto que andar a árvore,
/// que muitos exes trazem com tamanhos errados).
fn parse_version(v: &[u8], info: &mut PeInfo) {
    let utf16: Vec<u16> = v.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let find = |key: &str| -> Option<String> {
        let k: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
        let pos = utf16.windows(k.len()).position(|w| w == k.as_slice())?;
        let mut i = pos + k.len();
        // alinhamento de 32 bits a partir do início do bloco: pula zeros de padding
        while i < utf16.len() && utf16[i] == 0 {
            i += 1;
        }
        let end = utf16[i..].iter().position(|&c| c == 0).map(|e| i + e)?;
        let s = String::from_utf16_lossy(&utf16[i..end]).trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    info.product_name = find("ProductName");
    info.file_description = find("FileDescription");
    info.company = find("CompanyName");
    info.original_filename = find("OriginalFilename");
}
