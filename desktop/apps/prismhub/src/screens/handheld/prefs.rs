//! Preferências do app (aparência, biblioteca, favoritos), salvas em
//! `%LOCALAPPDATA%\PrismHub\prefs.txt` como `chave=valor` (legível e sem dependência nova).

use std::collections::BTreeSet;
use std::path::PathBuf;

/// Família da interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// TV e monitor, de longe, só com controle.
    Console,
    /// Telas de 7 a 8 polegadas, com toque e controle.
    Handheld,
    /// Portátil na tela integrada, console quando ligado na TV.
    Auto,
}

impl Family {
    pub const ALL: [Family; 3] = [Family::Console, Family::Handheld, Family::Auto];
    fn key(self) -> &'static str {
        match self {
            Family::Console => "console",
            Family::Handheld => "portatil",
            Family::Auto => "auto",
        }
    }
}

/// Estilo da biblioteca. Destaque e Grade são do modo tela; os outros cinco, do portátil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryStyle {
    Spotlight,
    Grid,
    Carousel,
    Shelf,
    Orbit,
    /// Fileira de capas planas (estilo novo do portátil).
    Row,
    /// Galeria de capas em linhas (estilo novo do portátil).
    Gallery,
}

impl LibraryStyle {
    pub const ALL: [LibraryStyle; 7] = [
        LibraryStyle::Spotlight,
        LibraryStyle::Grid,
        LibraryStyle::Carousel,
        LibraryStyle::Shelf,
        LibraryStyle::Orbit,
        LibraryStyle::Row,
        LibraryStyle::Gallery,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LibraryStyle::Spotlight => "Destaque",
            LibraryStyle::Grid => "Grade",
            LibraryStyle::Carousel => "Carrossel",
            LibraryStyle::Shelf => "Estante",
            LibraryStyle::Orbit => "Órbita",
            LibraryStyle::Row => "Fileira",
            LibraryStyle::Gallery => "Galeria",
        }
    }
    pub fn is_handheld(self) -> bool {
        !matches!(self, LibraryStyle::Spotlight | LibraryStyle::Grid)
    }
    fn key(self) -> &'static str {
        match self {
            LibraryStyle::Spotlight => "destaque",
            LibraryStyle::Grid => "grade",
            LibraryStyle::Carousel => "carrossel",
            LibraryStyle::Shelf => "estante",
            LibraryStyle::Orbit => "orbita",
            LibraryStyle::Row => "fileira",
            LibraryStyle::Gallery => "galeria",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub family: Family,
    /// Estilo usado no modo tela (Destaque ou Grade).
    pub console_style: LibraryStyle,
    /// Estilo usado no modo portátil (Carrossel, Estante ou Órbita).
    pub handheld_style: LibraryStyle,
    /// Estilo escolhido (um só, para todas as telas). `None`: o aparelho decide.
    pub style: Option<LibraryStyle>,
    /// Tema dos sons da interface.
    pub sound: prism_cat::sound::Theme,
    /// Volume dos sons da interface, de 0 a 1.
    pub sound_volume: f32,
    /// Escala do tamanho dos itens, fontes e menus (1,0 = normal).
    pub ui_scale: f32,
    /// Uma biblioteca só, sem abas de plataforma.
    pub all_together: bool,
    /// Troca molas e 3D por cortes curtos.
    pub reduced_motion: bool,
    /// Controle: o botão da direita confirma e o de baixo volta (layout Nintendo).
    pub swap_confirm: bool,
    /// Janela em tela cheia sem borda. Não é salva: o app sempre abre assim (F11 vale até fechar).
    pub fullscreen: bool,
    /// Celulares na rede veem o jogo aberto (nome e capa).
    pub share_playing: bool,
    /// O que cobre a tela do PC enquanto transmite.
    pub cover: crate::cover::Style,
    /// Segundos parado na tela inicial até o protetor de tela (0 = nunca).
    pub saver: u32,
    /// Atalho do controle que abre o teclado virtual (índice em `ui::keys::COMBOS`).
    pub kbd_combo: usize,
    pub favorites: BTreeSet<String>,
    /// Teclas e botões de controle remapeados (uma tecla e um botão por ação).
    pub binds: prism_ui::input::Bindings,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            family: Family::Auto,
            console_style: LibraryStyle::Spotlight,
            handheld_style: LibraryStyle::Carousel,
            style: None,
            sound: prism_cat::sound::Theme::Modern,
            sound_volume: 0.66,
            ui_scale: 1.0,
            all_together: false,
            reduced_motion: false,
            swap_confirm: false,
            fullscreen: true,
            share_playing: true,
            cover: crate::cover::Style::Off,
            saver: 300,
            kbd_combo: 0,
            favorites: BTreeSet::new(),
            binds: prism_ui::input::Bindings::default(),
        }
    }
}

impl Prefs {
    fn path() -> PathBuf {
        prism_library::Library::default_dir().join("prefs.txt")
    }

    pub fn load() -> Self {
        let mut p = Prefs::default();
        let mut muted = false;
        let Ok(text) = std::fs::read_to_string(Self::path()) else { return p };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let on = v == "1";
            match k {
                "familia" => {
                    if let Some(f) = Family::ALL.into_iter().find(|f| f.key() == v) {
                        p.family = f;
                    }
                }
                "estilo" => {
                    if let Some(s) = LibraryStyle::ALL.into_iter().find(|s| s.key() == v) {
                        p.style = Some(s);
                    }
                }
                "estilo_tela" | "estilo_portatil" => {
                    if let Some(s) = LibraryStyle::ALL.into_iter().find(|s| s.key() == v) {
                        if s.is_handheld() {
                            p.handheld_style = s;
                        } else {
                            p.console_style = s;
                        }
                    }
                }
                "som" => {
                    if let Some(t) = prism_cat::sound::Theme::ALL.into_iter().find(|t| t.key() == v) {
                        p.sound = t;
                    }
                }
                "sons_ligados" => muted = !on,
                "volume_sons" => {
                    if let Ok(x) = v.parse::<f32>() {
                        p.sound_volume = x.clamp(0.0, 1.0);
                    }
                }
                "escala" => {
                    if let Ok(x) = v.parse::<f32>() {
                        p.ui_scale = x.clamp(0.7, 1.5);
                    }
                }
                "tudo_junto" => p.all_together = on,
                "movimento_reduzido" => p.reduced_motion = on,
                "trocar_a_b" => p.swap_confirm = on,
                "mostrar_na_rede" => p.share_playing = on,
                "cobrir_tela" => {
                    if let Some(c) = crate::cover::Style::ALL.into_iter().find(|c| c.key() == v) {
                        p.cover = c;
                    }
                }
                "protetor_tela" => p.saver = v.parse().unwrap_or(p.saver),
                "atalho_teclado" => p.kbd_combo = v.parse::<usize>().unwrap_or(0).min(crate::ui::keys::COMBOS.len() - 1),
                "tecla" => {
                    if let Some((a, vk)) = v.split_once(':') {
                        if let (Some(a), Ok(vk)) = (bind_action(a), vk.parse::<u32>()) {
                            p.binds.keys.push((a, vk));
                        }
                    }
                }
                "botao" => {
                    if let Some((a, b)) = v.split_once(':') {
                        if let (Some(a), Some(b)) = (bind_action(a), prism_ui::input::PadButton::from_key(b)) {
                            p.binds.pads.push((a, b));
                        }
                    }
                }
                "favorito" => {
                    p.favorites.insert(v.to_string());
                }
                _ => {}
            }
        }
        // A chave antiga "Sons ligados" virou a opção Desligado do tema (como no Android).
        if muted {
            p.sound = prism_cat::sound::Theme::Off;
        }
        // Preferências antigas (família + um estilo por família) viram um estilo só.
        if p.style.is_none() {
            match p.family {
                Family::Console => p.style = Some(p.console_style),
                Family::Handheld => p.style = Some(p.handheld_style),
                Family::Auto => {}
            }
        }
        p
    }

    /// O estilo que vale agora: o escolhido, ou o do aparelho (portátil na tela integrada).
    pub fn wanted(&self, auto_handheld: bool) -> LibraryStyle {
        self.style.unwrap_or(if auto_handheld { self.handheld_style } else { self.console_style })
    }

    pub fn save(&self) {
        let b = |v: bool| if v { "1" } else { "0" };
        let mut out = format!(
            "familia={}\nescala={}\nsom={}\nvolume_sons={}\nestilo={}\nestilo_tela={}\nestilo_portatil={}\ntudo_junto={}\nmovimento_reduzido={}\ntrocar_a_b={}\nmostrar_na_rede={}\n",
            self.family.key(),
            self.ui_scale,
            self.sound.key(),
            self.sound_volume,
            self.style.map_or("auto", |s| s.key()),
            self.console_style.key(),
            self.handheld_style.key(),
            b(self.all_together),
            b(self.reduced_motion),
            b(self.swap_confirm),
            b(self.share_playing),
        );
        out.push_str(&format!("atalho_teclado={}\n", self.kbd_combo));
        out.push_str(&format!("cobrir_tela={}\n", self.cover.key()));
        out.push_str(&format!("protetor_tela={}\n", self.saver));
        for (a, vk) in &self.binds.keys {
            out.push_str(&format!("tecla={}:{vk}\n", bind_key(*a)));
        }
        for (a, b) in &self.binds.pads {
            out.push_str(&format!("botao={}:{}\n", bind_key(*a), b.key()));
        }
        for f in &self.favorites {
            out.push_str("favorito=");
            out.push_str(f);
            out.push('\n');
        }
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = crate::write_whole(&path, out.as_bytes()) {
            eprintln!("[prismhub] preferências não salvas: {e}");
        }
    }
}

/// Ações que o usuário pode remapear, na ordem em que aparecem em Controles.
pub const BINDABLE: [prism_ui::input::NavAction; 9] = {
    use prism_ui::input::NavAction::*;
    use prism_ui::Direction::*;
    [Move(Up), Move(Down), Move(Left), Move(Right), Confirm, Back, TabPrev, TabNext, Favorite]
};

pub fn bind_key(a: prism_ui::input::NavAction) -> &'static str {
    use prism_ui::input::NavAction::*;
    use prism_ui::Direction::*;
    match a {
        Move(Up) => "cima",
        Move(Down) => "baixo",
        Move(Left) => "esquerda",
        Move(Right) => "direita",
        Confirm => "confirmar",
        Back => "voltar",
        TabPrev => "aba_anterior",
        TabNext => "aba_proxima",
        Favorite => "favoritar",
        _ => "outra",
    }
}

fn bind_action(k: &str) -> Option<prism_ui::input::NavAction> {
    BINDABLE.into_iter().find(|a| bind_key(*a) == k)
}
