//! Modelo de dados da biblioteca, compartilhado com a UI.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Id estável de um jogo: `<fonte>:<id na fonte>`, ex. `steam:228980`, `epic:Sugar`,
/// `emu:eden:0100DC701A388000`, `exe:e:/games/tekken 8/tekken 8.exe`.
pub type GameId = String;

/// Onde o jogo foi encontrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceKind {
    Steam,
    SteamShortcut,
    Epic,
    Gog,
    Xbox,
    Ea,
    Ubisoft,
    BattleNet,
    Itch,
    Amazon,
    Riot,
    Rockstar,
    HoYoPlay,
    /// ROM listada por um emulador.
    Emulator,
    /// Port de PC (recompilação, engine aberta) reconhecido pelo exe.
    Port,
    /// Exe de fora de loja (GitHub, repack, portátil) reconhecido por heurística.
    Loose,
    /// Importado de outro hub (LaunchBox, Heroic, Playnite) a pedido do usuário.
    HubImport,
    /// Adicionado à mão.
    Manual,
}

impl SourceKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::SteamShortcut => "steam-shortcut",
            Self::Epic => "epic",
            Self::Gog => "gog",
            Self::Xbox => "xbox",
            Self::Ea => "ea",
            Self::Ubisoft => "ubisoft",
            Self::BattleNet => "battlenet",
            Self::Itch => "itch",
            Self::Amazon => "amazon",
            Self::Riot => "riot",
            Self::Rockstar => "rockstar",
            Self::HoYoPlay => "hoyoplay",
            Self::Emulator => "emu",
            Self::Port => "port",
            Self::Loose => "exe",
            Self::HubImport => "hub",
            Self::Manual => "manual",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::SteamShortcut => "Atalhos da Steam",
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::Xbox => "Xbox",
            Self::Ea => "EA app",
            Self::Ubisoft => "Ubisoft Connect",
            Self::BattleNet => "Battle.net",
            Self::Itch => "itch.io",
            Self::Amazon => "Amazon Games",
            Self::Riot => "Riot",
            Self::Rockstar => "Rockstar",
            Self::HoYoPlay => "HoYoPlay",
            Self::Emulator => "Emulador",
            Self::Port => "Port",
            Self::Loose => "Jogo avulso",
            Self::HubImport => "Importado",
            Self::Manual => "Manual",
        }
    }

    /// Lojas e serviços (aparecem na seção "Lojas" do menu de adicionar).
    pub fn is_store(self) -> bool {
        !matches!(self, Self::Emulator | Self::Port | Self::Loose | Self::HubImport | Self::Manual)
    }
}

/// Plataforma do jogo (vira a aba da barra de plataformas).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Platform {
    Pc,
    Switch,
    Ps1,
    Ps2,
    Ps3,
    Ps4,
    Psp,
    Vita,
    GameCube,
    Wii,
    WiiU,
    N3ds,
    Nds,
    Gba,
    Gbc,
    Gb,
    N64,
    Snes,
    Nes,
    Genesis,
    MasterSystem,
    Saturn,
    Dreamcast,
    Xbox,
    Xbox360,
    Arcade,
    Other(String),
    /// No fim: a biblioteca gravada guarda a posição da variante.
    Switch2,
}

impl Platform {
    pub fn key(&self) -> &str {
        match self {
            Self::Pc => "pc",
            Self::Switch => "switch",
            Self::Switch2 => "switch2",
            Self::Ps1 => "ps1",
            Self::Ps2 => "ps2",
            Self::Ps3 => "ps3",
            Self::Ps4 => "ps4",
            Self::Psp => "psp",
            Self::Vita => "vita",
            Self::GameCube => "gc",
            Self::Wii => "wii",
            Self::WiiU => "wiiu",
            Self::N3ds => "3ds",
            Self::Nds => "nds",
            Self::Gba => "gba",
            Self::Gbc => "gbc",
            Self::Gb => "gb",
            Self::N64 => "n64",
            Self::Snes => "snes",
            Self::Nes => "nes",
            Self::Genesis => "genesis",
            Self::MasterSystem => "sms",
            Self::Saturn => "saturn",
            Self::Dreamcast => "dreamcast",
            Self::Xbox => "xbox",
            Self::Xbox360 => "x360",
            Self::Arcade => "arcade",
            Self::Other(s) => s,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Pc => "PC",
            Self::Switch => "Nintendo Switch",
            Self::Switch2 => "Nintendo Switch 2",
            Self::Ps1 => "PlayStation",
            Self::Ps2 => "PlayStation 2",
            Self::Ps3 => "PlayStation 3",
            Self::Ps4 => "PlayStation 4",
            Self::Psp => "PSP",
            Self::Vita => "PS Vita",
            Self::GameCube => "GameCube",
            Self::Wii => "Wii",
            Self::WiiU => "Wii U",
            Self::N3ds => "Nintendo 3DS",
            Self::Nds => "Nintendo DS",
            Self::Gba => "Game Boy Advance",
            Self::Gbc => "Game Boy Color",
            Self::Gb => "Game Boy",
            Self::N64 => "Nintendo 64",
            Self::Snes => "Super Nintendo",
            Self::Nes => "NES",
            Self::Genesis => "Mega Drive",
            Self::MasterSystem => "Master System",
            Self::Saturn => "Saturn",
            Self::Dreamcast => "Dreamcast",
            Self::Xbox => "Xbox",
            Self::Xbox360 => "Xbox 360",
            Self::Arcade => "Arcade",
            Self::Other(s) => s,
        }
    }

    /// Aceita a chave, o nome e apelidos comuns ("ps2", "playstation 2", "megadrive", "nsw").
    pub fn parse(s: &str) -> Option<Platform> {
        let k: String = crate::text::fold(s).chars().filter(|c| c.is_alphanumeric()).collect();
        Some(match k.as_str() {
            "pc" | "windows" | "win" => Self::Pc,
            "switch" | "nsw" | "ns" | "nintendoswitch" => Self::Switch,
            "switch2" | "nsw2" | "ns2" | "nintendoswitch2" => Self::Switch2,
            "ps1" | "psx" | "ps" | "playstation" | "playstation1" => Self::Ps1,
            "ps2" | "playstation2" => Self::Ps2,
            "ps3" | "playstation3" => Self::Ps3,
            "ps4" | "playstation4" => Self::Ps4,
            "psp" => Self::Psp,
            "vita" | "psvita" => Self::Vita,
            "gc" | "gcn" | "gamecube" | "ngc" => Self::GameCube,
            "wii" => Self::Wii,
            "wiiu" => Self::WiiU,
            "3ds" | "n3ds" | "nintendo3ds" => Self::N3ds,
            "nds" | "ds" | "nintendods" => Self::Nds,
            "gba" | "gameboyadvance" => Self::Gba,
            "gbc" | "gameboycolor" => Self::Gbc,
            "gb" | "gameboy" => Self::Gb,
            "n64" | "nintendo64" => Self::N64,
            "snes" | "supernintendo" | "sfc" | "superfamicom" => Self::Snes,
            "nes" | "famicom" | "fc" => Self::Nes,
            "genesis" | "megadrive" | "md" | "segagenesis" => Self::Genesis,
            "sms" | "mastersystem" => Self::MasterSystem,
            "saturn" | "segasaturn" => Self::Saturn,
            "dreamcast" | "dc" => Self::Dreamcast,
            "xbox" | "xboxog" => Self::Xbox,
            "x360" | "xbox360" => Self::Xbox360,
            "arcade" | "mame" | "fbneo" => Self::Arcade,
            _ => return None,
        })
    }
}

/// Como abrir o jogo. A UI não precisa saber o que tem dentro: entrega ao lançador.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Launch {
    /// Protocolo da loja: `steam://rungameid/..`, `com.epicgames.launcher://..`, `uplay://..`.
    Uri(String),
    /// Executável direto.
    Exe { path: PathBuf, args: Vec<String>, cwd: Option<PathBuf> },
    /// Pacote da Microsoft Store/Xbox: `shell:AppsFolder\<aumid>`.
    Appx { aumid: String },
    /// ROM aberta por um emulador (perfil `emulator`); `args` já vem com `{rom}` resolvido.
    Emulator { emulator: String, exe: PathBuf, args: Vec<String>, rom: PathBuf },
}

/// Arte encontrada no disco, sem rede. Tudo opcional; a UI escolhe o melhor que houver.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Art {
    /// Capa vertical (600x900).
    pub cover: Option<PathBuf>,
    /// Arte larga de cabeçalho (460x215 ou 920x430).
    pub wide: Option<PathBuf>,
    /// Fundo grande (hero).
    pub hero: Option<PathBuf>,
    /// Logo com transparência.
    pub logo: Option<PathBuf>,
    /// Ícone pronto (png/ico) ou exe de onde extrair o ícone.
    pub icon: Option<PathBuf>,
}


/// A melhor imagem para o card de um jogo, nesta ordem: capa 2:3, arte larga (fundo, hero) e,
/// por último, o ícone (o exe sempre tem um), que a UI compõe centrado num fundo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture<'a> {
    Cover(&'a std::path::Path),
    Wide(&'a std::path::Path),
    Icon(&'a std::path::Path),
}

impl Art {
    pub fn picture(&self) -> Option<Picture<'_>> {
        fn ok(p: &Option<PathBuf>) -> Option<&std::path::Path> {
            p.as_deref().filter(|p| crate::art::is_image(p))
        }
        ok(&self.cover)
            .map(Picture::Cover)
            .or_else(|| ok(&self.hero).or_else(|| ok(&self.wide)).map(Picture::Wide))
            .or_else(|| ok(&self.icon).map(Picture::Icon))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub id: GameId,
    pub title: String,
    pub source: SourceKind,
    pub platform: Platform,
    pub launch: Launch,
    pub install_dir: Option<PathBuf>,
    pub art: Art,
    /// 0..=100. Lojas e emuladores = 100; exe avulso varia com os sinais encontrados.
    pub confidence: u8,
    /// Motivos legíveis da detecção ("Unity", "crack Goldberg", "listado no Eden").
    pub signals: Vec<String>,
    /// Engine, quando reconhecida.
    pub engine: Option<String>,
    /// Tamanho instalado em bytes, quando a fonte informa.
    pub size: Option<u64>,
    /// Chave de agrupamento (ver `text::group_key`).
    pub group: String,
    /// Ids do mesmo jogo em outras fontes (preenchido na união de duplicatas).
    pub also_in: Vec<GameId>,
    /// Extras da fonte (id do título do Switch, serial do PS2, appid, ...).
    pub extra: Vec<(String, String)>,
}

impl Game {
    pub fn new(id: impl Into<String>, title: impl Into<String>, source: SourceKind, platform: Platform, launch: Launch) -> Self {
        let title = title.into();
        Game {
            id: id.into(),
            group: crate::text::group_key(&title),
            title,
            source,
            platform,
            launch,
            install_dir: None,
            art: Art::default(),
            confidence: 100,
            signals: Vec::new(),
            engine: None,
            size: None,
            also_in: Vec::new(),
            extra: Vec::new(),
        }
    }

    pub fn extra(&self, k: &str) -> Option<&str> {
        self.extra.iter().find(|(a, _)| a == k).map(|(_, b)| b.as_str())
    }
}
