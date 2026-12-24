//! Os celulares que já conectaram uma vez: com a chave guardada, a próxima conexão dispensa o código.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::crypto;

/// Mais que isto, o mais antigo sai: todos vão no anúncio, que precisa caber num pacote.
const MAX: usize = 16;

#[derive(Clone, PartialEq)]
pub struct Link {
    pub id: String,
    pub name: String,
    pub key: [u8; 32],
    /// Última conexão, em segundos desde 1970.
    pub last: u64,
    /// Onde ele estava da última vez: o anúncio vai também direto para lá.
    pub ip: Option<std::net::Ipv4Addr>,
}

pub struct Links {
    path: PathBuf,
    all: Vec<Link>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Links {
    pub fn load(path: PathBuf) -> Self {
        let all = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                Some(Link {
                    id: v["id"].as_str()?.to_owned(),
                    name: v["name"].as_str()?.to_owned(),
                    key: crypto::unhex(v["key"].as_str()?)?.try_into().ok()?,
                    last: v["last"].as_u64().unwrap_or(0),
                    ip: v["ip"].as_str().and_then(|s| s.parse().ok()),
                })
            })
            .collect();
        Self { path, all }
    }

    /// Mais recente primeiro.
    pub fn all(&self) -> &[Link] {
        &self.all
    }

    pub fn get(&self, id: &str) -> Option<Link> {
        self.all.iter().find(|l| l.id == id).cloned()
    }

    pub fn keep(&mut self, link: Link) {
        self.all.retain(|l| l.id != link.id);
        self.all.insert(0, link);
        self.all.truncate(MAX);
        self.save();
    }

    pub fn forget(&mut self, id: &str) {
        self.all.retain(|l| l.id != id);
        self.save();
    }

    /// Por arquivo temporário: uma queda no meio não apaga a lista.
    fn save(&self) {
        let v: Vec<Value> = self.all.iter().map(|l| json!({"id": l.id, "name": l.name, "key": crypto::hex(&l.key), "last": l.last, "ip": l.ip.map(|i| i.to_string())})).collect();
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, Value::from(v).to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_e_esquece() {
        let path = std::env::temp_dir().join(format!("prism-links-{}.json", std::process::id()));
        let mut l = Links::load(path.clone());
        l.keep(Link { id: "a".into(), name: "A".into(), key: [3; 32], last: 1, ip: None });
        l.keep(Link { id: "b".into(), name: "B".into(), key: [4; 32], last: 2, ip: None });
        let mut again = Links::load(path.clone());
        assert_eq!(again.all().len(), 2);
        assert_eq!(again.all()[0].id, "b");
        assert!(again.get("a").unwrap().key == [3; 32]);
        again.forget("a");
        assert!(Links::load(path.clone()).get("a").is_none());
        let _ = std::fs::remove_file(path);
    }
}
