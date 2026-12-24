//! Backup da biblioteca: um zip com a biblioteca, as preferências e as capas. A restauração é pedida
//! numa execução e aplicada na abertura seguinte, antes de qualquer coisa abrir os arquivos.
//! Os celulares emparelhados ficam de fora: o arquivo daria acesso ao PC a quem o copiasse.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::store::{self, Snapshot};

const FILES: [&str; 5] = ["library.bin", "prefs.txt", "setup.json", "overlay.json", "tutorial.done"];
const MANIFEST: &str = "prismhub-backup.json";
const PENDING: &str = "restaurar.zip";
const STAGING: &str = "restaurar.tmp";
/// O que havia antes da última restauração.
pub const SAFETY: &str = "antes-de-restaurar.zip";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    /// Pasta de dados de quem exportou: os caminhos das capas são trocados pela pasta daqui.
    pub data_dir: String,
    pub games: usize,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Grava o backup de `data` em `out`.
pub fn export(data: &Path, out: &Path) -> Result<Manifest, String> {
    let snap = store::load(&data.join("library.bin")).ok_or("Ainda não há uma biblioteca para salvar")?;
    let games = crate::Library::open(data).games().len();
    drop(snap);
    let manifest = Manifest { version: 1, data_dir: data.to_string_lossy().into_owned(), games };
    let tmp = out.with_extension("parcial");
    let write = || -> Result<(), String> {
        let mut zip = ZipWriter::new(File::create(&tmp).map_err(text)?);
        // As capas já são JPEG e PNG: comprimir de novo só gastaria tempo.
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(MANIFEST, opts).map_err(text)?;
        serde_json::to_writer(&mut zip, &manifest).map_err(text)?;
        for name in FILES {
            add(&mut zip, &data.join(name), name, opts)?;
        }
        for file in walk(&data.join("art")) {
            let Ok(rel) = file.strip_prefix(data) else { continue };
            let name = rel.to_string_lossy().replace('\\', "/");
            add(&mut zip, &file, &name, opts)?;
        }
        zip.finish().map_err(text)?;
        Ok(())
    };
    let done = write().and_then(|()| fs::rename(&tmp, out).map_err(text));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done.map(|()| manifest)
}

fn add(zip: &mut ZipWriter<File>, path: &Path, name: &str, opts: SimpleFileOptions) -> Result<(), String> {
    let Ok(mut f) = File::open(path) else { return Ok(()) };
    zip.start_file(name, opts).map_err(text)?;
    io::copy(&mut f, zip).map_err(text)?;
    Ok(())
}

/// Arquivos de capa, sem as miniaturas (são refeitas sozinhas).
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_dir() {
            out.push(p);
        } else if e.file_name() != "thumbs" {
            out.extend(walk(&p));
        }
    }
    out
}

fn open(zip: &Path) -> Result<(ZipArchive<File>, Manifest), String> {
    const NOT_OURS: &str = "Este arquivo não é um backup do PrismHub";
    let mut a = ZipArchive::new(File::open(zip).map_err(text)?).map_err(|_| NOT_OURS)?;
    let m: Manifest = serde_json::from_reader(a.by_name(MANIFEST).map_err(|_| NOT_OURS)?).map_err(|_| NOT_OURS)?;
    if m.version != 1 {
        return Err("Este backup é de um PrismHub mais novo. Atualize antes de restaurar".into());
    }
    Ok((a, m))
}

pub fn inspect(zip: &Path) -> Result<Manifest, String> {
    open(zip).map(|(_, m)| m)
}

/// Guarda o backup escolhido para a próxima abertura aplicar.
pub fn request(data: &Path, zip: &Path) -> Result<(), String> {
    inspect(zip)?;
    fs::create_dir_all(data).map_err(text)?;
    fs::copy(zip, data.join(PENDING)).map_err(text)?;
    Ok(())
}

/// Aplica a restauração pedida, se houver. Chamar antes de abrir a biblioteca e as preferências.
pub fn apply_pending(data: &Path) -> Option<Result<Manifest, String>> {
    let pending = data.join(PENDING);
    if !pending.is_file() {
        return None;
    }
    let done = apply(data, &pending);
    let _ = fs::remove_file(&pending);
    let _ = fs::remove_dir_all(data.join(STAGING));
    Some(done)
}

fn apply(data: &Path, zip: &Path) -> Result<Manifest, String> {
    let (mut a, m) = open(zip)?;
    let staging = data.join(STAGING);
    let _ = fs::remove_dir_all(&staging);
    for i in 0..a.len() {
        let mut e = a.by_index(i).map_err(text)?;
        let Some(rel) = e.enclosed_name() else { continue };
        let ours = FILES.iter().any(|f| rel == Path::new(f)) || rel.starts_with("art");
        if !ours || e.is_dir() {
            continue;
        }
        let out = staging.join(rel);
        fs::create_dir_all(out.parent().unwrap_or(&staging)).map_err(text)?;
        io::copy(&mut e, &mut File::create(out).map_err(text)?).map_err(text)?;
    }
    // Tudo é conferido antes de tocar no que existe.
    let lib = staging.join("library.bin");
    let snap = store::load(&lib).ok_or("Este backup é de um PrismHub mais novo. Atualize antes de restaurar")?;
    store::save(&lib, &moved(&snap, &m.data_dir, data)?).map_err(text)?;
    if data.join("library.bin").is_file() {
        export(data, &data.join(SAFETY)).map_err(|e| format!("Não deu para guardar o que havia antes: {e}"))?;
    }
    // Capas a mais ficam; as do backup passam por cima.
    let mut files = walk(&staging);
    // A biblioteca por último: se algo falhar antes, ela continua a de antes.
    files.sort_by_key(|f| f.ends_with("library.bin"));
    for f in files {
        let Ok(rel) = f.strip_prefix(&staging) else { continue };
        let out = data.join(rel);
        fs::create_dir_all(out.parent().unwrap_or(data)).map_err(text)?;
        fs::rename(&f, &out).map_err(text)?;
    }
    Ok(m)
}

/// A biblioteca com os caminhos da pasta de dados antiga apontando para a daqui.
fn moved(snap: &Snapshot, from: &str, to: &Path) -> Result<Snapshot, String> {
    fn walk(v: &mut Value, from: &str, to: &str) {
        match v {
            Value::String(s) => {
                let inside = s.get(..from.len()).is_some_and(|p| p.eq_ignore_ascii_case(from))
                    && s[from.len()..].starts_with(['\\', '/']);
                if inside {
                    *s = format!("{to}{}", &s[from.len()..]);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|v| walk(v, from, to)),
            Value::Object(o) => o.values_mut().for_each(|v| walk(v, from, to)),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(snap).map_err(text)?;
    walk(&mut v, from, &to.to_string_lossy());
    serde_json::from_value(v).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::ArtEntry;

    fn library(dir: &Path, cover: &str, title: &str) {
        let art = dir.join("art");
        fs::create_dir_all(art.join("thumbs")).unwrap();
        fs::write(art.join(cover), b"capa").unwrap();
        fs::write(art.join("thumbs").join("x.jpg"), b"miniatura").unwrap();
        let mut entry = ArtEntry { id: "a".into(), ..Default::default() };
        entry.user.cover = Some(art.join(cover));
        let snap = Snapshot { art: vec![entry], titles: vec![("a".into(), title.into())], ..Default::default() };
        store::save(&dir.join("library.bin"), &snap).unwrap();
        fs::write(dir.join("prefs.txt"), format!("favorite={title}\n")).unwrap();
        fs::write(dir.join("paired-phones.json"), "segredo").unwrap();
    }

    #[test]
    fn leva_para_outra_pasta_e_guarda_o_que_havia() {
        let root = std::env::temp_dir().join(format!("prism-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (old, new, zip) = (root.join("velho"), root.join("novo"), root.join("b.zip"));
        library(&old, "user_cover.png", "Antigo");
        library(&new, "outra.png", "Atual");

        export(&old, &zip).unwrap();
        let mut a = ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        let names: Vec<String> = (0..a.len()).map(|i| a.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"art/user_cover.png".to_string()));
        assert!(!names.iter().any(|n| n.contains("thumbs") || n.contains("paired")));

        assert!(apply_pending(&new).is_none());
        request(&new, &zip).unwrap();
        apply_pending(&new).unwrap().unwrap();
        let snap = store::load(&new.join("library.bin")).unwrap();
        assert_eq!(snap.titles[0].1, "Antigo");
        assert_eq!(snap.art[0].user.cover, Some(new.join("art").join("user_cover.png")));
        assert_eq!(fs::read(new.join("art").join("user_cover.png")).unwrap(), b"capa");
        assert_eq!(fs::read_to_string(new.join("prefs.txt")).unwrap(), "favorite=Antigo\n");
        assert!(new.join(SAFETY).is_file() && !new.join(PENDING).exists() && !new.join(STAGING).exists());

        fs::write(root.join("x.zip"), b"nada").unwrap();
        assert!(inspect(&root.join("x.zip")).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
