//! Configurações, no visual do canvas (Configurações · Aparência): trilho de categorias em vidro
//! à esquerda e o conteúdo à direita. Poucas seções, cada uma com ajustes que funcionam de
//! verdade: Aparência, Biblioteca, Controles, Sistema e Sobre o dispositivo.

use prism_engine::compositor::GradientKind;
use prism_library::Game;
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::paint::{alpha, lerp, Font, GlassLook, Painter, Rect, BODY, DISPLAY};
use super::{cover_art, wide_art, Hit, LibraryStyle, Prefs};
use crate::screens::status::cat_mark;
use crate::system::controls;
use crate::system::device::DeviceInfo;
use crate::system::{DeviceStatus, PowerMode, StatusMonitor};

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const SUB: [f32; 4] = [0.706, 0.706, 0.737, 1.0];

const CATS: [&str; 5] = ["Aparência", "Biblioteca", "Controles", "Sistema", "Sobre o dispositivo"];

pub enum Outcome {
    Stay,
    Close,
    Rescan,
    Setup,
    Add,
    PrefsChanged,
}

#[derive(Clone, Debug)]
enum Row {
    /// Bloco com legenda, controle segmentado e uma nota embaixo.
    Choice { id: &'static str, title: &'static str, options: Vec<String>, sel: usize, note: String },
    /// Cartões dos cinco estilos da biblioteca.
    Styles { sel: usize, list: Vec<LibraryStyle> },
    Toggle { id: &'static str, title: &'static str, desc: String, on: bool },
    Slider { id: &'static str, title: &'static str, value: f32 },
    Action { id: &'static str, title: &'static str, desc: String, button: &'static str },
    Info { title: &'static str, value: String },
}

impl Row {
    fn focusable(&self) -> bool {
        !matches!(self, Row::Info { .. })
    }
    fn is_block(&self) -> bool {
        matches!(self, Row::Choice { .. } | Row::Styles { .. })
    }
}

const SCALES: [(&str, f32); 5] = [("80%", 0.8), ("90%", 0.9), ("100%", 1.0), ("110%", 1.1), ("120%", 1.2)];

pub struct Settings {
    cat: usize,
    in_nav: bool,
    /// Foco no botão de fechar (seta para cima na primeira categoria).
    close_f: bool,
    row: usize,
    info: DeviceInfo,
    volume: Option<f32>,
    brightness: Option<u8>,
    brightness_rx: Option<std::sync::mpsc::Receiver<Option<u8>>>,
    brightness_ctl: Option<controls::Brightness>,
    autostart: bool,
    nav_y: super::PillFade,
    scroll: Spring,
    press: Spring,
}

impl Settings {
    pub fn new(gpu: &str) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-settings-brightness".into()).spawn(move || {
            let _ = tx.send(controls::read_brightness());
        });
        Self {
            cat: 0,
            in_nav: true,
            close_f: false,
            row: 0,
            info: DeviceInfo::read(gpu),
            volume: controls::volume(),
            brightness: None,
            brightness_rx: Some(rx),
            brightness_ctl: None,
            autostart: controls::autostart_enabled(),
            nav_y: super::PillFade::new(0),
            scroll: Spring::carousel(0.0).with_rest(0.5, 1.0),
            press: Spring::tactile(1.0),
        }
    }

    fn rows(&self, prefs: &Prefs, dev: &DeviceStatus, games: &[Game]) -> Vec<Row> {
        match self.cat {
            0 => vec![
                Row::Choice {
                    id: "scale",
                    title: "Tamanho da interface",
                    options: SCALES.iter().map(|(l, _)| l.to_string()).collect(),
                    sel: SCALES.iter().position(|(_, v)| (*v - prefs.ui_scale).abs() < 0.01).unwrap_or(2),
                    note: "Muda menus, fontes e itens de todos os estilos".to_string(),
                },
                Row::Choice {
                    id: "sound",
                    title: "Tema dos sons",
                    options: prism_cat::sound::Theme::ALL.iter().map(|t| t.label().to_string()).collect(),
                    sel: prism_cat::sound::Theme::ALL.iter().position(|t| *t == prefs.sound).unwrap_or(1),
                    note: prefs.sound.note().to_string(),
                },
                Row::Toggle { id: "ui_sounds", title: "Sons ligados", desc: "Desligue para deixar a interface sem nenhum som".into(), on: prefs.sounds_on },
                Row::Slider { id: "sfx_volume", title: "Volume dos sons", value: prefs.sound_volume },
                {
                    let list = style_list(prefs, dev);
                    let cur = prefs.wanted(auto_handheld(dev));
                    Row::Styles { sel: list.iter().position(|s| *s == cur).unwrap_or(0), list }
                },
                Row::Toggle { id: "media", title: "Música e trailer de fundo", desc: "Toca no jogo em foco depois de 2 s".into(), on: prefs.background_media },
                Row::Toggle { id: "reduced", title: "Movimento reduzido", desc: "Troca molas e 3D por cortes curtos".into(), on: prefs.reduced_motion },
            ],
            1 => {
                let mut counts: Vec<(String, usize)> = Vec::new();
                for g in games {
                    let k = g.source.label().to_string();
                    match counts.iter_mut().find(|(s, _)| *s == k) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((k, 1)),
                    }
                }
                counts.sort_by(|a, b| b.1.cmp(&a.1));
                let sources = if counts.is_empty() {
                    "Nenhuma ainda".to_string()
                } else {
                    counts.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(" · ")
                };
                vec![
                    Row::Toggle { id: "all_together", title: "Tudo junto", desc: "Uma biblioteca só, sem abas de plataforma".into(), on: prefs.all_together },
                    Row::Toggle { id: "auto_art", title: "Arte automática", desc: "SteamGridDB e Steam, com cache local".into(), on: prefs.auto_art },
                    Row::Info { title: "Jogos encontrados", value: format!("{}", games.len()) },
                    Row::Info { title: "Fontes de jogos", value: sources },
                    Row::Action { id: "add", title: "Adicionar jogos", desc: "Executável, ROM, pasta, loja, emulador ou endereço".into(), button: "Adicionar" },
                    Row::Action { id: "setup", title: "Chave do SteamGridDB e pastas", desc: "Capas e logos online, teste da chave e pastas de jogos".into(), button: "Abrir" },
                    Row::Action { id: "rescan", title: "Procurar jogos de novo", desc: "Lê lojas, emuladores e pastas agora".into(), button: "Procurar" },
                ]
            }
            2 => vec![
                Row::Toggle { id: "home_quick", title: "Botão Home abre o PrismHub", desc: "Guide no Xbox, PS no DualSense, Home no Switch".into(), on: prefs.home_opens_quick },
                Row::Toggle { id: "swap_ab", title: "Confirmar com o botão da direita", desc: "Troca A e B (B no Xbox, ○ no PlayStation, A no Switch confirma)".into(), on: prefs.swap_confirm },
                Row::Toggle { id: "fullscreen", title: "Tela cheia ao abrir", desc: "Sem borda e por cima da barra de tarefas · F11 alterna".into(), on: prefs.fullscreen },
                Row::Info { title: "Navegar", value: "Direcional ou setas".into() },
                Row::Info { title: "Abrir / jogar", value: if prefs.swap_confirm { "B ou Enter" } else { "A ou Enter" }.into() },
                Row::Info { title: "Voltar", value: if prefs.swap_confirm { "A ou Esc" } else { "B ou Esc" }.into() },
                Row::Info { title: "Trocar aba", value: "LB/RB ou Q/E".into() },
                Row::Info { title: "Favoritar", value: "Y ou F".into() },
                Row::Info { title: "Painel PrismHub / configurações", value: "Esc, Home ou H · Start ou C".into() },
                Row::Info { title: "Editar o visual / buscar", value: "E ou X · Ctrl+F ou F3".into() },
                Row::Info { title: "Adicionar jogos", value: "Ctrl+N ou Insert".into() },
                Row::Info { title: "Ajuda", value: "F1".into() },
            ],
            3 => {
                let mut v = Vec::new();
                if let Some(vol) = self.volume {
                    v.push(Row::Slider { id: "volume", title: "Volume", value: vol });
                }
                if let Some(b) = self.brightness {
                    v.push(Row::Slider { id: "brightness", title: "Brilho da tela", value: b as f32 / 100.0 });
                }
                if let Some(mode) = dev.power_mode {
                    v.push(Row::Choice {
                        id: "power",
                        title: "Modo de energia",
                        options: PowerMode::ALL.iter().map(|m| m.label().to_string()).collect(),
                        sel: PowerMode::ALL.iter().position(|m| *m == mode).unwrap_or(1),
                        note: format!("O mesmo do Windows: {}.", mode.windows_label()),
                    });
                }
                v.push(Row::Toggle { id: "autostart", title: "Abrir com o Windows", desc: "O PrismHub abre sozinho ao entrar".into(), on: self.autostart });
                v.push(Row::Action { id: "open:network", title: "Rede", desc: dev.network.describe(), button: "Ajustes" });
                v.push(Row::Action { id: "open:bluetooth", title: "Bluetooth", desc: "Controles, fones e outros aparelhos".into(), button: "Ajustes" });
                v.push(Row::Action { id: "open:display", title: "Tela", desc: "Resolução, escala e HDR".into(), button: "Ajustes" });
                v.push(Row::Action { id: "open:sound", title: "Som", desc: "Saída e entrada de áudio".into(), button: "Ajustes" });
                v.push(Row::Info { title: "Idioma", value: "Português (Brasil)".into() });
                v
            }
            _ => {
                let i = &self.info;
                let battery = match dev.battery {
                    Some(b) if b.charging => format!("{}% · carregando", b.percent),
                    Some(b) => format!("{}%", b.percent),
                    None => "Sem bateria".into(),
                };
                vec![
                    Row::Info { title: "Processador", value: format!("{} · {} threads", i.cpu, i.threads) },
                    Row::Info { title: "Placa de vídeo", value: i.gpu.clone() },
                    Row::Info { title: "Memória", value: format!("{:.0} GB", i.ram_gb.round()) },
                    Row::Info {
                        title: "Armazenamento",
                        value: i.disk_gb.map(|(free, total)| format!("{free:.0} GB livres de {total:.0} GB")).unwrap_or_else(|| "—".into()),
                    },
                    Row::Info { title: "Tela", value: i.display.clone() },
                    Row::Info { title: "Bateria", value: battery },
                    Row::Info { title: "Conexão", value: dev.network.describe() },
                    Row::Info { title: "Windows", value: i.windows.clone() },
                    Row::Info { title: "PrismHub", value: format!("v{}", i.app_version) },
                ]
            }
        }
    }

    fn cat_detail(&self, i: usize, prefs: &Prefs, games: &[Game]) -> String {
        match i {
            0 => prefs.style.map_or("Automático", |s| s.label()).into(),
            1 => format!("{} jogos", games.len()),
            2 => "Teclado e controle".into(),
            3 => "Rede, som, energia".into(),
            _ => format!("v{}", self.info.app_version),
        }
    }

    pub fn action(&mut self, a: NavAction, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus, games: &[Game]) -> Outcome {
        if self.close_f {
            match a {
                NavAction::Confirm | NavAction::Back | NavAction::Start => return Outcome::Close,
                NavAction::Move(Direction::Down) => self.close_f = false,
                _ => {}
            }
            return Outcome::Stay;
        }
        if self.in_nav {
            match a {
                NavAction::Back | NavAction::Start => return Outcome::Close,
                NavAction::Move(Direction::Up) if self.cat == 0 => self.close_f = true,
                NavAction::Move(Direction::Up) => self.set_cat(self.cat.saturating_sub(1)),
                NavAction::Move(Direction::Down) => self.set_cat((self.cat + 1).min(CATS.len() - 1)),
                NavAction::TabPrev => self.set_cat(self.cat.saturating_sub(1)),
                NavAction::TabNext => self.set_cat((self.cat + 1).min(CATS.len() - 1)),
                NavAction::Move(Direction::Right) | NavAction::Confirm => {
                    let rows = self.rows(prefs, dev, games);
                    if let Some(first) = rows.iter().position(Row::focusable) {
                        self.in_nav = false;
                        self.row = first;
                    }
                }
                _ => {}
            }
            return Outcome::Stay;
        }
        let rows = self.rows(prefs, dev, games);
        let Some(cur) = rows.get(self.row).cloned() else {
            self.in_nav = true;
            return Outcome::Stay;
        };
        match a {
            NavAction::Back => return Outcome::Close,
            NavAction::Start => return Outcome::Close,
            NavAction::TabPrev | NavAction::TabNext => {
                let next = if a == NavAction::TabNext { (self.cat + 1).min(CATS.len() - 1) } else { self.cat.saturating_sub(1) };
                self.set_cat(next);
                self.in_nav = true;
            }
            NavAction::Move(Direction::Up) => match rows[..self.row].iter().rposition(Row::focusable) {
                Some(r) => self.row = r,
                None => self.in_nav = true,
            },
            NavAction::Move(Direction::Down) => {
                if let Some(r) = rows.iter().skip(self.row + 1).position(Row::focusable) {
                    self.row += r + 1;
                }
            }
            NavAction::Move(dir @ (Direction::Left | Direction::Right)) => {
                let d: i32 = if dir == Direction::Right { 1 } else { -1 };
                match cur {
                    Row::Choice { id, options, sel, .. } => {
                        let next = (sel as i32 + d).clamp(0, options.len() as i32 - 1) as usize;
                        if next != sel {
                            crate::sfx::intent(prism_cat::sound::Sfx::Layout);
                            return self.apply_choice(id, next, prefs, status, dev);
                        }
                    }
                    Row::Styles { sel, list } => {
                        let next = (sel as i32 + d).clamp(0, list.len() as i32 - 1) as usize;
                        if next != sel {
                            crate::sfx::intent(prism_cat::sound::Sfx::Layout);
                            return self.apply_style(next, prefs, dev);
                        }
                    }
                    Row::Slider { id, value, .. } => return self.apply_slider(id, value + d as f32 * 0.05, prefs),
                    _ if dir == Direction::Left => self.in_nav = true,
                    _ => {}
                }
            }
            NavAction::Confirm => {
                self.press.snap(0.95);
                self.press.set_target(1.0);
                match cur {
                    Row::Toggle { id, on, .. } => return self.apply_toggle(id, !on, prefs),
                    Row::Action { id, .. } => {
                        match id {
                            "rescan" => return Outcome::Rescan,
                            "setup" => return Outcome::Setup,
                            "add" => return Outcome::Add,
                            _ => {}
                        }
                        if let Some(page) = id.strip_prefix("open:") {
                            controls::open_windows_settings(page);
                        }
                    }
                    Row::Choice { id, options, sel, .. } => return self.apply_choice(id, (sel + 1) % options.len(), prefs, status, dev),
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Clique/toque numa área das configurações. `x` = posição horizontal (sliders).
    pub fn click(&mut self, hit: Hit, x: f32, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus, games: &[Game]) -> Outcome {
        match hit {
            Hit::SetClose => Outcome::Close,
            Hit::SetCat(i) => {
                self.set_cat(i);
                self.in_nav = true;
                Outcome::Stay
            }
            Hit::SetRow(r) => {
                self.in_nav = false;
                self.row = r;
                match self.rows(prefs, dev, games).get(r) {
                    Some(Row::Toggle { .. } | Row::Action { .. }) => self.action(NavAction::Confirm, prefs, status, dev, games),
                    _ => Outcome::Stay,
                }
            }
            Hit::SetOption(r, i) => {
                self.in_nav = false;
                self.row = r;
                match self.rows(prefs, dev, games).get(r) {
                    Some(Row::Choice { id, .. }) => self.apply_choice(id, i, prefs, status, dev),
                    _ => Outcome::Stay,
                }
            }
            Hit::SetStyle(r, i) => {
                self.in_nav = false;
                self.row = r;
                self.apply_style(i, prefs, dev)
            }
            Hit::SetSlider(r, tx, tw) => {
                self.in_nav = false;
                self.row = r;
                if let Some(Row::Slider { id, .. }) = self.rows(prefs, dev, games).get(r) {
                    return self.apply_slider(id, (x - tx) / tw.max(1.0), prefs);
                }
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// Roda do mouse: rola as linhas (move o foco), ou as categorias se o foco está nelas.
    pub fn wheel(&mut self, down: bool, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus, games: &[Game]) -> Outcome {
        if self.in_nav {
            self.in_nav = false;
            self.row = self.rows(prefs, dev, games).iter().position(Row::focusable).unwrap_or(0);
            return Outcome::Stay;
        }
        let dir = if down { Direction::Down } else { Direction::Up };
        let out = self.action(NavAction::Move(dir), prefs, status, dev, games);
        self.in_nav = false;
        out
    }

    /// Abre já numa categoria (Home › Biblioteca abre aqui, em "Biblioteca").
    pub fn with_cat(mut self, cat: usize) -> Self {
        self.set_cat(cat.min(CATS.len() - 1));
        self.nav_y.snap(self.cat);
        self
    }

    /// Foco atual (categoria, linha e se está no trilho): base do som de mover.
    pub fn focus_key(&self) -> (usize, usize, bool, bool) {
        (self.cat, self.row, self.in_nav, self.close_f)
    }

    fn set_cat(&mut self, cat: usize) {
        self.cat = cat;
        self.row = 0;
        self.scroll.set_target(0.0);
    }

    fn apply_choice(&mut self, id: &str, sel: usize, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus) -> Outcome {
        match id {
            "scale" => {
                prefs.ui_scale = SCALES[sel.min(SCALES.len() - 1)].1;
                Outcome::PrefsChanged
            }
            "sound" => {
                prefs.sound = prism_cat::sound::Theme::ALL[sel.min(4)];
                crate::sfx::configure(prefs.sound, prefs.sound_volume, prefs.sounds_on);
                crate::sfx::preview(prefs.sound);
                Outcome::PrefsChanged
            }
            "power" => {
                if status.set_power_mode(PowerMode::ALL[sel.min(2)]) {
                    *dev = status.get();
                }
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    fn apply_style(&mut self, sel: usize, prefs: &mut Prefs, _dev: &DeviceStatus) -> Outcome {
        let Some(&s) = LibraryStyle::ALL.get(sel) else { return Outcome::Stay };
        prefs.style = Some(s);
        Outcome::PrefsChanged
    }

    fn apply_toggle(&mut self, id: &str, on: bool, prefs: &mut Prefs) -> Outcome {
        match id {
            "media" => prefs.background_media = on,
            "reduced" => prefs.reduced_motion = on,
            "all_together" => prefs.all_together = on,
            "auto_art" => prefs.auto_art = on,
            "home_quick" => prefs.home_opens_quick = on,
            "swap_ab" => prefs.swap_confirm = on,
            "fullscreen" => prefs.fullscreen = on,
            "ui_sounds" => {
                prefs.sounds_on = on;
                crate::sfx::configure(prefs.sound, prefs.sound_volume, on);
                if on {
                    crate::sfx::preview(prefs.sound);
                }
            }
            "autostart" => {
                if controls::set_autostart(on) {
                    self.autostart = on;
                }
                return Outcome::Stay;
            }
            _ => return Outcome::Stay,
        }
        Outcome::PrefsChanged
    }

    fn apply_slider(&mut self, id: &str, v: f32, prefs: &mut Prefs) -> Outcome {
        let v = v.clamp(0.0, 1.0);
        match id {
            "sfx_volume" => {
                let v = (v * 20.0).round() / 20.0;
                if (v - prefs.sound_volume).abs() > 0.001 {
                    prefs.sound_volume = v;
                    crate::sfx::configure(prefs.sound, v, prefs.sounds_on);
                    crate::sfx::preview(prefs.sound);
                    return Outcome::PrefsChanged;
                }
            }
            "volume" => {
                if controls::set_volume(v) {
                    self.volume = Some(v);
                }
            }
            "brightness" => {
                let b = (v * 100.0).round() as u8;
                self.brightness = Some(b);
                self.brightness_ctl.get_or_insert_with(controls::Brightness::start).set(b);
            }
            _ => {}
        }
        Outcome::Stay
    }

    pub fn step(&mut self, dt: f32, reduced: bool) -> bool {
        let mut moving = false;
        if let Some(rx) = &self.brightness_rx {
            if let Ok(b) = rx.try_recv() {
                self.brightness = b;
                self.brightness_rx = None;
                moving = true;
            }
        }
        self.nav_y.go(self.cat);
        for s in [&mut self.nav_y.t, &mut self.scroll, &mut self.press] {
            if reduced {
                s.snap(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        moving
    }

    pub fn draw(&mut self, p: &mut Painter<'_>, prefs: &Prefs, dev: &DeviceStatus, games: &[Game], t: f32, _scale: f32) {
        if t <= 0.005 {
            return;
        }
        let (w, h) = p.size();
        let u = (w / 1920.0).min(h / 1080.0).max(0.1) * prefs.ui_scale.clamp(0.5, 2.0);
        let s = |v: f32| v * u;
        let z = 1000;
        // Fundo: escurece o que estiver atrás e, se houver arte, o vidro a borra.
        p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.1 * t]);
        p.hit(z, Rect::new(0.0, 0.0, w, h), Hit::Block);
        p.glass(z + 1, Rect::new(-s(80.0), -s(80.0), w + s(160.0), h + s(160.0)), 0.0, GlassLook { brightness: 1.8, saturation: 1.2, ..GlassLook::backdrop(u * 1.25) }.with_opacity(0.95 * t));
        p.rect(z + 2, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.12 * t]);
        // Fechar (mouse e toque).
        let cb = Rect::new(w - s(48.0 + 52.0), s(48.0), s(52.0), s(52.0));
        p.glass(z + 12, cb, s(26.0), GlassLook { veil: 0.68, tint: [0.055, 0.055, 0.07, 1.0], ..GlassLook::chrome(u) }.with_opacity(t));
        for sign in [1.0_f32, -1.0] {
            let c = cb.center();
            let bar = Rect::new(c[0] - s(10.0), c[1] - s(1.5), s(20.0), s(3.0));
            p.rect_rot(z + 13, bar, s(1.5), alpha(WHITE, t), sign * std::f32::consts::FRAC_PI_4);
        }
        if self.close_f {
            p.stroke(z + 15, cb.outset(s(3.0)), s(29.0), s(2.5), [1.0, 1.0, 1.0, t]);
        }
        p.hit(z + 14, cb, Hit::SetClose);
        let zc = z + 10;
        let k = lerp(0.96, 1.0, t);
        let ox = (w - w * k) * 0.5;

        // Trilho de categorias.
        let nav = Rect::new(ox + s(48.0), s(48.0), s(420.0), h - s(96.0));
        p.glass(zc, nav, s(34.0), GlassLook { veil: 0.68, tint: [0.055, 0.055, 0.07, 1.0], ..GlassLook::chrome(u) }.with_opacity(t));
        cat_mark(p, zc + 3, [nav.x + s(24.0 + 14.0 + 20.0), nav.y + s(36.0 + 20.0)], s(40.0), alpha(WHITE, t));
        p.text(zc + 3, "set.title", "Configurações", Font::new(DISPLAY, s(30.0), 700), [nav.x + s(24.0 + 14.0 + 66.0), nav.y + s(36.0 + 2.0)], alpha(WHITE, t));
        let list_y = nav.y + s(36.0 + 40.0 + 28.0);
        let (sel_x, sel_w) = (nav.x + s(24.0), nav.w - s(48.0));
        // Um foco só: com o foco nas linhas, a categoria escolhida fica só marcada (vidro claro),
        // e o branco cheio vai para onde o foco está. Troca com fade, sem deslizar.
        for (i, a) in self.nav_y.parts() {
            if a > 0.01 {
                let sel = Rect::new(sel_x, list_y + i as f32 * s(70.0), sel_w, s(64.0));
                p.rect(zc + 3, sel, s(20.0), alpha(WHITE, a * if self.in_nav { t } else { 0.14 * t }));
            }
        }
        for (i, name) in CATS.iter().enumerate() {
            let r = Rect::new(sel_x, list_y + i as f32 * s(70.0), sel_w, s(64.0));
            p.hit(zc + 4, r, Hit::SetCat(i));
            let on = self.nav_y.cur == i;
            let fg = if on && self.in_nav { [0.0, 0.0, 0.0, t] } else if on { [1.0, 1.0, 1.0, t] } else { [0.894, 0.894, 0.918, t] };
            let nf = Font::new(DISPLAY, s(22.0), 600);
            let l = p.measure(&format!("set.cat.{i}"), name, nf, 0.0);
            p.text(zc + 4, &format!("set.cat.{i}"), name, nf, [r.x + s(22.0), r.center()[1] - l.height * 0.5], fg);
            let d = self.cat_detail(i, prefs, games);
            let df = Font::new(BODY, s(15.0), 500);
            let dl = p.measure(&format!("set.catd.{i}"), &d, df, 0.0);
            if l.width + dl.width + s(60.0) < r.w {
                p.text(zc + 4, &format!("set.catd.{i}"), &d, df, [r.right() - s(22.0) - dl.width, r.center()[1] - dl.height * 0.5], alpha(fg, 0.7));
            }
        }

        // Conteúdo.
        let main_x = ox + s(520.0);
        let main_w = w - main_x - s(96.0);
        let top = s(72.0);
        let bottom = h - s(72.0);
        let rows = self.rows(prefs, dev, games);
        // Layout vertical primeiro (para rolar até o item em foco).
        let mut y = top + s(48.0 + 40.0);
        let mut boxes: Vec<(usize, Rect)> = Vec::with_capacity(rows.len());
        let mut i = 0;
        while i < rows.len() {
            let row = &rows[i];
            let hgt = match row {
                Row::Choice { .. } => s(13.0 + 16.0 + 68.0 + 16.0 + 26.0),
                Row::Styles { .. } => s(13.0 + 16.0 + 220.0),
                _ => s(88.0),
            };
            boxes.push((i, Rect::new(main_x, y, main_w, hgt)));
            y += hgt;
            let next_block = rows.get(i + 1).is_none_or(|n| n.is_block() != row.is_block() || row.is_block());
            if next_block {
                y += s(if row.is_block() { 40.0 } else { 40.0 + 16.0 });
            }
            i += 1;
        }
        if let Some((_, fr)) = boxes.get(self.row).filter(|_| !self.in_nav) {
            let target = (fr.bottom() + s(24.0) - bottom).max(0.0).max(self.scroll.target.min(fr.y - top - s(88.0)).max(0.0));
            self.scroll.set_target(target);
        } else {
            self.scroll.set_target(0.0);
        }
        let sy = self.scroll.value;
        let a = t;
        p.text(zc, "set.h1", CATS[self.cat], Font::new(DISPLAY, s(48.0), 700), [main_x, top - sy], alpha(WHITE, a));

        // Grupos de linhas comuns dentro de um vidro só.
        let mut gi = 0;
        while gi < boxes.len() {
            let (ri, _) = boxes[gi];
            if rows[ri].is_block() {
                gi += 1;
                continue;
            }
            let start = gi;
            while gi < boxes.len() && !rows[boxes[gi].0].is_block() {
                gi += 1;
            }
            let first = boxes[start].1;
            let last = boxes[gi - 1].1;
            let group = Rect::new(first.x, first.y - sy - s(8.0), first.w, last.bottom() - first.y + s(16.0));
            if group.bottom() > 0.0 && group.y < h {
                p.glass(zc, group, s(28.0), GlassLook { veil: 0.68, tint: [0.055, 0.055, 0.07, 1.0], ..GlassLook::chrome(u) }.with_opacity(a));
            }
        }

        for (idx, (ri, r)) in boxes.iter().enumerate() {
            let r = Rect::new(r.x, r.y - sy, r.w, r.h);
            if r.bottom() < top || r.y > h {
                continue;
            }
            let focused = !self.in_nav && self.row == *ri;
            let zr = zc + 4;
            if rows[*ri].focusable() {
                p.hit(zr, r, Hit::SetRow(*ri));
            }
            match &rows[*ri] {
                Row::Choice { title, options, sel, note, .. } => {
                    p.text(zr, &format!("set.r{idx}.t"), &title.to_uppercase(), Font::new(BODY, s(13.0), 600).caps(0.14), [r.x, r.y], alpha(SUB, a));
                    let of = Font::new(DISPLAY, s(20.0), 600);
                    let mut widths = Vec::new();
                    for (oi, o) in options.iter().enumerate() {
                        widths.push(p.measure(&format!("set.r{idx}.o{oi}"), o, of, 0.0).width + s(60.0));
                    }
                    let seg = Rect::new(r.x, r.y + s(29.0), widths.iter().sum::<f32>() + s(12.0) + s(4.0) * (options.len() as f32 - 1.0), s(68.0));
                    p.glass(zr, seg, seg.h * 0.5, GlassLook { veil: 0.68, tint: [0.055, 0.055, 0.07, 1.0], ..GlassLook::chrome(u) }.with_opacity(a));
                    let mut x = seg.x + s(6.0);
                    for (oi, o) in options.iter().enumerate() {
                        let b = Rect::new(x, seg.y + s(6.0), widths[oi], s(56.0));
                        let on = oi == *sel;
                        p.hit(zr + 3, b, Hit::SetOption(*ri, oi));
                        if on {
                            p.rect(zr + 2, b, s(26.0), alpha(WHITE, a));
                        }
                        p.text_centered(zr + 3, &format!("set.r{idx}.o{oi}"), o, of, b.center(), if on { [0.0, 0.0, 0.0, a] } else { [0.894, 0.894, 0.918, a] });
                        x += widths[oi] + s(4.0);
                    }
                    if focused {
                        p.stroke(zr + 4, seg.outset(s(5.0)), seg.h * 0.5 + s(5.0), s(3.0), alpha(WHITE, a));
                    }
                    p.text(zr, &format!("set.r{idx}.n"), note, Font::new(BODY, s(18.0), 600), [r.x, seg.bottom() + s(16.0)], [0.95, 0.95, 0.97, a]);
                }
                Row::Styles { sel, list } => {
                    p.text(zr, &format!("set.r{idx}.t"), "ESTILO DA BIBLIOTECA", Font::new(BODY, s(13.0), 600).caps(0.14), [r.x, r.y], alpha(SUB, a));
                    let gap = s(18.0);
                    let n = list.len().max(1) as f32;
                    let cw = ((r.w - gap * (n - 1.0)) / n).min(s(300.0));
                    let sample: Vec<&Game> = games.iter().filter(|g| cover_art(g).is_some()).take(5).collect();
                    for (si, st) in list.iter().enumerate() {
                        let card = Rect::new(r.x + si as f32 * (cw + gap), r.y + s(29.0), cw, s(220.0));
                        let on = si == *sel;
                        p.hit(zr + 3, card, Hit::SetStyle(*ri, si));
                        let card = if on && focused { card.scaled(self.press.value) } else { card };
                        let dim = a;
                        p.glass(zr, card, s(24.0), GlassLook { veil: 0.68, tint: [0.055, 0.055, 0.07, 1.0], ..GlassLook::chrome(u) }.with_opacity(dim));
                        let img = Rect::new(card.x + s(18.0), card.y + s(18.0), card.w - s(36.0), s(118.0));
                        let art = sample.get(si % sample.len().max(1)).and_then(|g| if si % 2 == 0 { wide_art(g) } else { cover_art(g) });
                        let drew = art.is_some_and(|path| p.image_cover(zr + 2, &path, img, s(14.0), dim));
                        if !drew {
                            p.gradient(zr + 2, img, s(14.0), GradientKind::Linear, [0.2, 0.2, 0.26, dim], [0.08, 0.08, 0.1, dim], [0.0, 1.0]);
                        }
                        let tf = Font::new(DISPLAY, s(21.0), 700);
                        p.text(zr + 3, &format!("set.st{si}"), st.label(), tf, [card.x + s(18.0), card.bottom() - s(18.0 + 26.0)], alpha(WHITE, dim));
                        if on {
                            p.stroke(zr + 4, card.outset(s(4.0 + 1.5)), s(29.5), s(3.0), alpha(WHITE, a));
                        }
                    }
                    if focused {
                        let all = Rect::new(r.x, r.y + s(29.0), (cw + gap) * n - gap, s(220.0)).outset(s(14.0));
                        p.stroke(zr + 4, all, s(34.0), s(1.5), [1.0, 1.0, 1.0, 0.35 * a]);
                    }
                }
                Row::Toggle { title, desc, on, .. } => {
                    row_text(p, zr, idx, r, title, desc, u, a);
                    let track = Rect::new(r.right() - s(28.0 + 72.0), r.center()[1] - s(20.0), s(72.0), s(40.0));
                    let track = if focused { track.scaled(self.press.value) } else { track };
                    p.rect(zr, track, s(20.0), if *on { alpha(WHITE, a) } else { [1.0, 1.0, 1.0, 0.18 * a] });
                    let knob = Rect::new(track.x + if *on { s(36.0) } else { s(4.0) }, track.y + s(4.0), s(32.0), s(32.0));
                    p.rect(zr + 1, knob, s(16.0), if *on { [0.0, 0.0, 0.0, a] } else { alpha(WHITE, a) });
                    if focused {
                        p.stroke(zr + 2, track.outset(s(5.0)), s(25.0), s(3.0), alpha(WHITE, a));
                    }
                }
                Row::Slider { title, value, .. } => {
                    let pct = format!("{}%", (value * 100.0).round() as i32);
                    row_text(p, zr, idx, r, title, &pct, u, a);
                    let track = Rect::new(r.right() - s(28.0 + 360.0), r.center()[1] - s(3.0), s(360.0), s(6.0));
                    p.hit(zr + 3, Rect::new(track.x - s(14.0), r.y, track.w + s(28.0), r.h), Hit::SetSlider(*ri, track.x, track.w));
                    p.rect(zr, track, s(3.0), [1.0, 1.0, 1.0, 0.18 * a]);
                    p.rect(zr, Rect::new(track.x, track.y, track.w * value, track.h), s(3.0), alpha(WHITE, a));
                    let knob = Rect::new(track.x + track.w * value - s(12.0), track.center()[1] - s(12.0), s(24.0), s(24.0));
                    p.rect(zr + 1, knob, s(12.0), alpha(WHITE, a));
                    if focused {
                        p.stroke(zr + 2, Rect::new(track.x - s(16.0), r.y + s(14.0), track.w + s(32.0), r.h - s(28.0)), s(20.0), s(3.0), alpha(WHITE, a));
                    }
                }
                Row::Action { title, desc, button, .. } => {
                    row_text(p, zr, idx, r, title, desc, u, a);
                    let bf = Font::new(DISPLAY, s(18.0), 600);
                    let bl = p.measure(&format!("set.r{idx}.b"), button, bf, 0.0);
                    let b = Rect::new(r.right() - s(28.0) - bl.width - s(48.0), r.center()[1] - s(24.0), bl.width + s(48.0), s(48.0));
                    let b = if focused { b.scaled(self.press.value) } else { b };
                    p.panel(zr, b, s(24.0), [1.0, 1.0, 1.0, if focused { 0.95 * a } else { 0.08 * a }], s(1.0), [1.0, 1.0, 1.0, 0.22 * a]);
                    p.text_centered(zr + 1, &format!("set.r{idx}.b"), button, bf, b.center(), if focused { [0.0, 0.0, 0.0, a] } else { alpha(WHITE, a) });
                }
                Row::Info { title, value } => {
                    let tf = Font::new(DISPLAY, s(22.0), 600);
                    let l = p.measure(&format!("set.r{idx}.t"), title, tf, 0.0);
                    p.text(zr, &format!("set.r{idx}.t"), title, tf, [r.x + s(28.0), r.center()[1] - l.height * 0.5], alpha(WHITE, a));
                    let vf = Font::new(BODY, s(18.0), 400);
                    let max = r.w - l.width - s(96.0);
                    let vl = p.measure(&format!("set.r{idx}.v"), value, vf, 0.0);
                    let vw = vl.width.min(max);
                    p.text_ellipsis(zr, &format!("set.r{idx}.v"), value, vf, max, [r.right() - s(28.0) - vw, r.center()[1] - vl.height * 0.5], alpha(SUB, a));
                }
            }
            // Divisória entre linhas do mesmo grupo.
            let next_same = rows.get(ri + 1).is_some_and(|n| !n.is_block()) && !rows[*ri].is_block();
            if next_same {
                p.rect(zc + 3, Rect::new(r.x + s(28.0), r.bottom() - s(1.0), r.w - s(56.0), s(1.0)), 0.0, [1.0, 1.0, 1.0, 0.1 * a]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn row_text(p: &mut Painter<'_>, z: u32, idx: usize, r: Rect, title: &str, desc: &str, u: f32, a: f32) {
    let s = |v: f32| v * u;
    let tf = Font::new(DISPLAY, s(22.0), 600);
    let df = Font::new(BODY, s(16.0), 400);
    let tl = p.measure(&format!("set.r{idx}.t"), title, tf, 0.0);
    let dl = p.measure(&format!("set.r{idx}.d"), desc, df, 0.0);
    let total = tl.height + s(4.0) + dl.height;
    let y = r.center()[1] - total * 0.5;
    p.text(z, &format!("set.r{idx}.t"), title, tf, [r.x + s(28.0), y], alpha(WHITE, a));
    p.text_ellipsis(z, &format!("set.r{idx}.d"), desc, df, r.w * 0.55, [r.x + s(28.0), y + tl.height + s(4.0)], alpha(SUB, a));
}

/// Todos os estilos: não há mais separação entre modos.
pub(super) fn style_list(_prefs: &Prefs, _dev: &DeviceStatus) -> Vec<LibraryStyle> {
    LibraryStyle::ALL.to_vec()
}

pub(super) fn auto_handheld(dev: &DeviceStatus) -> bool {
    dev.battery.is_some() && crate::system::device::primary_diagonal_inches().is_some_and(|d| d < 17.5)
}
