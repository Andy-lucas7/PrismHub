//! Fontes de jogos. Cada fonte é isolada: detecta se existe, tira uma impressão digital barata
//! (para o scan incremental) e lista os jogos. Uma fonte que falha ou entra em pânico não
//! derruba as outras.

use crate::config::Config;
use crate::model::{Game, SourceKind};

pub mod amazon;
pub mod battlenet;
pub mod common;
pub mod ea;
pub mod epic;
pub mod gog;
pub mod hoyoplay;
pub mod itch;
pub mod loose;
pub mod riot;
pub mod rockstar;
pub mod steam;
pub mod ubisoft;
pub mod xbox;

pub trait Source: Send + Sync {
    /// Chave única e estável (vira chave do snapshot): "steam", "emu:retroarch", "exe".
    fn key(&self) -> String;
    fn kind(&self) -> SourceKind;
    /// Nome para mostrar no menu.
    fn label(&self) -> String {
        self.kind().label().to_string()
    }
    /// O cliente/emulador está instalado? (Para o menu mostrar a seção mesmo sem jogos.)
    fn present(&self, cfg: &Config) -> bool;
    /// Impressão digital dos arquivos que mudam quando jogos entram ou saem. Só `stat`, sem ler.
    fn fingerprint(&self, cfg: &Config) -> u64;
    /// Lista os jogos. Chamado só quando a impressão digital mudou.
    fn scan(&self, cfg: &Config) -> Vec<Game>;
}

/// Todas as fontes automáticas: lojas, emuladores e exe avulsos. Hubs ficam de fora de propósito:
/// o PrismHub é o hub, então importar de outro hub é escolha do usuário no menu de adicionar.
pub fn all(cfg: &Config) -> Vec<Box<dyn Source>> {
    let mut v: Vec<Box<dyn Source>> = vec![
        Box::new(steam::Steam),
        Box::new(steam::SteamShortcuts),
        Box::new(epic::Epic),
        Box::new(gog::Gog),
        Box::new(xbox::Xbox),
        Box::new(ea::Ea),
        Box::new(ubisoft::Ubisoft),
        Box::new(battlenet::BattleNet),
        Box::new(itch::Itch),
        Box::new(amazon::Amazon),
        Box::new(riot::Riot),
        Box::new(rockstar::Rockstar),
        Box::new(hoyoplay::HoYoPlay),
    ];
    v.extend(crate::emu::sources(cfg));
    v.push(Box::new(loose::Loose));
    v
}
