//! Escolhas do usuário que guiam o scan (pastas extras, pastas de ROM, emuladores, exclusões).

use crate::model::Platform;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RomDir {
    pub path: PathBuf,
    /// Plataforma forçada; sem ela, cada arquivo é identificado pela extensão/cabeçalho.
    pub platform: Option<Platform>,
    /// Emulador preferido para esta pasta (id do perfil).
    pub emulator: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    /// Pastas extras onde procurar jogos avulsos (cada subpasta = um jogo candidato).
    pub game_dirs: Vec<PathBuf>,
    /// Procurar também nas pastas comuns (X:\Games, X:\Jogos, Área de trabalho, Menu Iniciar...).
    pub default_game_dirs: bool,
    /// Pastas de ROM adicionadas pelo usuário (além das que cada emulador já conhece).
    pub rom_dirs: Vec<RomDir>,
    /// Executável escolhido à mão para um emulador (id do perfil, caminho).
    pub emulator_exes: Vec<(String, PathBuf)>,
    /// Caminhos ignorados em qualquer scan.
    pub excluded: Vec<PathBuf>,
    /// Nota mínima (0..=100) para um exe avulso entrar sozinho na biblioteca.
    /// Abaixo dela, mas acima de `suggest_min`, vira sugestão no menu de adicionar.
    pub auto_min: u8,
    pub suggest_min: u8,
    /// Chave da API do SteamGridDB (opcional): capas limpas, fundos e logos para jogos fora da Steam.
    pub steamgriddb_key: Option<String>,
    /// Buscar capa, fundo e logo na internet para jogos sem arte.
    pub online_art: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            game_dirs: Vec::new(),
            default_game_dirs: true,
            rom_dirs: Vec::new(),
            emulator_exes: Vec::new(),
            excluded: Vec::new(),
            auto_min: 60,
            suggest_min: 30,
            steamgriddb_key: None,
            online_art: true,
        }
    }
}

impl Config {
    pub fn is_excluded(&self, p: &std::path::Path) -> bool {
        self.excluded.iter().any(|e| crate::util::fsx::is_under(p, e))
    }
    pub fn emulator_exe(&self, id: &str) -> Option<&PathBuf> {
        self.emulator_exes.iter().find(|(a, _)| a == id).map(|(_, p)| p)
    }
}
