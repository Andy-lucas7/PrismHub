//! Leitura do Registro do Windows (só leitura). Fora do Windows tudo devolve vazio.

#[derive(Clone, Copy, Debug)]
pub enum Hive {
    Lm,
    Cu,
}

#[cfg(windows)]
mod imp {
    use super::Hive;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
    use winreg::RegKey;

    pub struct Key(pub(super) RegKey);

    fn root(h: Hive) -> RegKey {
        RegKey::predef(match h {
            Hive::Lm => HKEY_LOCAL_MACHINE,
            Hive::Cu => HKEY_CURRENT_USER,
        })
    }

    /// Abre a chave na visão de 64 bits; se não houver, tenta a de 32 (WOW6432Node).
    pub fn open(h: Hive, path: &str) -> Option<Key> {
        let r = root(h);
        r.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY)
            .or_else(|_| r.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_32KEY))
            .ok()
            .map(Key)
    }

    /// Abre só na visão indicada (para listar Uninstall de 32 e 64 bits sem repetir).
    pub fn open_view(h: Hive, path: &str, wow32: bool) -> Option<Key> {
        let f = if wow32 { KEY_WOW64_32KEY } else { KEY_WOW64_64KEY };
        root(h).open_subkey_with_flags(path, KEY_READ | f).ok().map(Key)
    }

    impl Key {
        pub fn str(&self, name: &str) -> Option<String> {
            self.0.get_value::<String, _>(name).ok().filter(|s| !s.is_empty())
        }
        pub fn dword(&self, name: &str) -> Option<u32> {
            self.0.get_value::<u32, _>(name).ok()
        }
        pub fn subkeys(&self) -> Vec<String> {
            self.0.enum_keys().filter_map(|k| k.ok()).collect()
        }
        pub fn sub(&self, name: &str) -> Option<Key> {
            self.0.open_subkey_with_flags(name, KEY_READ).ok().map(Key)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Hive;
    pub struct Key;
    pub fn open(_: Hive, _: &str) -> Option<Key> {
        None
    }
    pub fn open_view(_: Hive, _: &str, _: bool) -> Option<Key> {
        None
    }
    impl Key {
        pub fn str(&self, _: &str) -> Option<String> {
            None
        }
        pub fn dword(&self, _: &str) -> Option<u32> {
            None
        }
        pub fn subkeys(&self) -> Vec<String> {
            Vec::new()
        }
        pub fn sub(&self, _: &str) -> Option<Key> {
            None
        }
    }
}

pub use imp::{open, open_view, Key};

/// Uma entrada de "Programas e Recursos".
#[derive(Debug, Clone)]
pub struct Uninstall {
    pub key: String,
    pub name: String,
    pub publisher: String,
    pub install_location: Option<String>,
    pub uninstall: String,
    pub icon: Option<String>,
    pub size_kb: Option<u32>,
}

/// Só os nomes das chaves de desinstalação (barato: para impressão digital).
pub fn uninstall_keys() -> Vec<String> {
    const P: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    for (h, wow) in [(Hive::Lm, false), (Hive::Lm, true), (Hive::Cu, false)] {
        if let Some(root) = open_view(h, P, wow) {
            out.extend(root.subkeys());
        }
    }
    out
}

/// Lista as entradas de desinstalação das três visões (HKLM 64, HKLM 32, HKCU).
pub fn uninstall_entries() -> Vec<Uninstall> {
    const P: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    for (h, wow) in [(Hive::Lm, false), (Hive::Lm, true), (Hive::Cu, false)] {
        let Some(root) = open_view(h, P, wow) else { continue };
        for k in root.subkeys() {
            let Some(e) = root.sub(&k) else { continue };
            let Some(name) = e.str("DisplayName") else { continue };
            out.push(Uninstall {
                key: k,
                name,
                publisher: e.str("Publisher").unwrap_or_default(),
                install_location: e.str("InstallLocation"),
                uninstall: e.str("UninstallString").unwrap_or_default(),
                icon: e.str("DisplayIcon"),
                size_kb: e.dword("EstimatedSize"),
            });
        }
    }
    out
}
