//! Snapshot binário da biblioteca: um arquivo postcard lido de uma vez na abertura
//! (sem banco, sem migração) e gravado de forma atômica (temporário + rename).

use crate::config::Config;
use crate::model::{Game, GameId};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const VERSION: u32 = 4;
const MAGIC: &[u8; 4] = b"PHLB";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SourceSnap {
    pub key: String,
    pub fingerprint: u64,
    pub games: Vec<Game>,
    /// Duração do último scan desta fonte, em microssegundos.
    pub scan_us: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub config: Config,
    pub sources: Vec<SourceSnap>,
    /// Adicionados à mão (exe, ROM, URI) e importados de hubs ou de pastas.
    pub manual: Vec<Game>,
    /// Escondidos pelo usuário (não voltam no próximo scan).
    pub hidden: Vec<GameId>,
    /// Sugestões aceitas (exe avulso com nota baixa que o usuário confirmou).
    pub accepted: Vec<GameId>,
    /// Onde os emuladores foram achados (evita refazer a busca a cada abertura).
    pub emu_discovery: Option<crate::emu::Discovery>,
    /// Arte extra por jogo (ícone do exe, capa online, escolha do usuário).
    pub art: Vec<crate::art::ArtEntry>,
    /// Nomes escolhidos pelo usuário, por id. Fica por último: a versão 3 é a 4 sem este campo.
    pub titles: Vec<(GameId, String)>,
}

pub fn load(path: &Path) -> Option<Snapshot> {
    let b = std::fs::read(path).ok()?;
    if b.len() < 8 || &b[0..4] != MAGIC {
        return None;
    }
    match u32::from_le_bytes(b[4..8].try_into().ok()?) {
        VERSION => postcard::from_bytes(&b[8..]).ok(),
        // Versão 3: igual, sem os nomes. Um zero no fim é a lista vazia do postcard.
        3 => {
            let mut body = b[8..].to_vec();
            body.push(0);
            postcard::from_bytes(&body).ok()
        }
        _ => None,
    }
}

pub fn save(path: &Path, s: &Snapshot) -> std::io::Result<()> {
    let body = postcard::to_allocvec(s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    let mut b = Vec::with_capacity(body.len() + 8);
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&VERSION.to_le_bytes());
    b.extend_from_slice(&body);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&b)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}
