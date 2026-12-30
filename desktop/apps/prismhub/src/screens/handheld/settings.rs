//! Configurações, no visual do canvas (Configurações · Aparência): trilho de categorias em vidro
//! à esquerda e o conteúdo à direita. Poucas seções, cada uma com ajustes que funcionam de
//! verdade: Aparência, Biblioteca, Controles, Sistema e Sobre o dispositivo.

use crate::ui::fx;
use prism_library::Game;
use prism_ui::input::{CaptureKind, Captured, NavAction, PadButton};
use prism_ui::motion::Spring;
use prism_ui::Direction;

pub mod system_page;

use super::paint::{alpha, lerp, Font, GlassLook, Painter, Rect, BODY, DISPLAY};
use super::{Hit, LibraryStyle, Prefs};
use crate::screens::status::cat_mark;
use crate::system::controls;
use crate::system::device::{DeviceInfo, Disk};
use crate::system::radios::{self, RadioWhich, Radios};
use system_page::{SysCmd, SystemPage};
use crate::system::{DeviceStatus, PowerMode, StatusMonitor};
use crate::update;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const SUB: [f32; 4] = [0.706, 0.706, 0.737, 1.0];
/// Títulos de bloco ("Tamanho da interface"...): quase brancos, para ler bem sobre o vidro escuro.
const TITLE: [f32; 4] = [0.96, 0.96, 0.98, 1.0];

/// Posição de "Sistema" no trilho.
const SYSTEM: usize = 3;
const CATS: [&str; 5] = ["Aparência", "Biblioteca", "Controles", "Sistema", "Sobre o dispositivo"];

pub enum Outcome {
    Stay,
    Close,
    Rescan,
    Setup,
    Add,
    PrefsChanged,
    ExportBackup,
    /// Abrir o seletor do arquivo a restaurar.
    PickBackup,
    /// Restaurar o arquivo já escolhido e confirmado.
    RestoreBackup(std::path::PathBuf),
    /// Abrir a lista de redes ou de aparelhos.
    Net(RadioWhich),
    /// Microfone ou luz noturna.
    System(SysCmd),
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
    /// Um celular emparelhado, com o botão de esquecer.
    Device { id: String, name: String, desc: String },
    /// Os três perfis de energia do Windows numa pill, com o nome do modo embaixo.
    Power { sel: usize, note: String },
    /// Uma ação de navegação remapeável: um botão de controle e uma tecla.
    Bind { action: NavAction, title: &'static str, pad: String, key: String },
    /// Todos os discos, cada um com a sua barra de uso.
    Disks(Vec<Disk>),
    /// Título de um grupo de linhas.
    Header(&'static str),
    /// Uma opção de subpágina (resolução, saída de som...).
    Pick { index: usize, title: String, desc: String, current: bool },
}

impl Row {
    fn focusable(&self) -> bool {
        !matches!(self, Row::Info { .. } | Row::Disks(_) | Row::Header(_))
    }
    fn is_block(&self) -> bool {
        matches!(self, Row::Choice { .. } | Row::Styles { .. } | Row::Power { .. } | Row::Header(_))
    }
}

fn update_row() -> Row {
    let (desc, button) = match update::state() {
        update::State::Idle | update::State::Checking => ("Procurando uma versão nova…".into(), "Procurar"),
        update::State::Latest => ("Esta é a versão mais recente".into(), "Procurar"),
        update::State::Available(r) => (format!("A versão {} está disponível. O PrismHub fecha e abre de novo", r.version), "Atualizar"),
        update::State::Installing(r) => (format!("Baixando e instalando a versão {}…", r.version), "Aguarde"),
        update::State::Failed(why, again) => (why.to_string(), if again.is_some() { "Atualizar" } else { "Procurar" }),
    };
    Row::Action { id: "update", title: "Atualização", desc, button }
}

const SCALES: [(&str, f32); 5] = [("80%", 0.8), ("90%", 0.9), ("100%", 1.0), ("110%", 1.1), ("120%", 1.2)];

pub struct Settings {
    /// Celulares emparelhados (id, nome, quando conectou), mantidos pelo app.
    pub phones: Vec<(String, String, String)>,
    /// Pedido de esquecer um deles, para o app atender.
    pub forget: Option<String>,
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
    autostart_min: bool,
    nav_y: super::PillFade,
    scroll: Spring,
    /// Rolagem livre pela roda do mouse (solta quando o teclado ou o controle mexem).
    free_y: Option<f32>,
    max_scroll: f32,
    press: Spring,
    radios: Radios,
    radios_rx: Option<std::sync::mpsc::Receiver<Radios>>,
    radio_set_rx: Option<std::sync::mpsc::Receiver<(Radios, bool)>>,
    /// Posição (0..2) do destaque da pill de energia: desliza ao trocar de modo.
    power_x: Spring,
    power_init: bool,
    /// Coluna do remapeamento com foco: 0 = controle, 1 = teclado.
    bind_col: usize,
    capture: Option<Capture>,
    /// Backup escolhido, esperando a confirmação (e quantos jogos tem).
    restore: Option<(std::path::PathBuf, usize)>,
    /// A aba Sistema (tela, som, energia).
    pub system: SystemPage,
}

/// Remapeamento esperando a próxima tecla ou botão (volta sozinho depois de 5 s).
struct Capture {
    action: NavAction,
    kind: CaptureKind,
    left: f32,
}

const CAPTURE_SECS: f32 = 5.0;
/// O maior desfoque que o motor aceita (px da fonte); a pirâmide satura um pouco antes.
const MAX_BLUR: f32 = 240.0;

impl Drop for Settings {
    fn drop(&mut self) {
        if self.capture.is_some() {
            prism_ui::input::cancel_capture();
        }
    }
}

impl Settings {
    pub fn new(gpu: &str) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-settings-brightness".into()).spawn(move || {
            let _ = tx.send(controls::read_brightness());
        });
        Self {
            phones: Vec::new(),
            forget: None,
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
            autostart_min: controls::autostart_minimized(),
            nav_y: super::PillFade::new(0),
            scroll: Spring::carousel(0.0).with_rest(0.5, 1.0),
            free_y: None,
            max_scroll: 0.0,
            press: Spring::tactile(1.0),
            radios: Radios::default(),
            radios_rx: Some(radios::read()),
            radio_set_rx: None,
            power_x: Spring::carousel(1.0).with_rest(0.002, 0.01),
            power_init: false,
            bind_col: 0,
            capture: None,
            restore: None,
            system: SystemPage::default(),
        }
    }

    fn rows(&self, prefs: &Prefs, dev: &DeviceStatus, games: &[Game]) -> Vec<Row> {
        match self.cat {
            // Primeiro o que se vê (estilo, tamanho), depois o que se ouve.
            0 => vec![
                {
                    let list = style_list(prefs, dev);
                    let cur = prefs.wanted(auto_handheld(dev));
                    Row::Styles { sel: list.iter().position(|s| *s == cur).unwrap_or(0), list }
                },
                Row::Choice {
                    id: "scale",
                    title: "Tamanho da interface",
                    options: SCALES.iter().map(|(l, _)| l.to_string()).collect(),
                    sel: SCALES.iter().position(|(_, v)| (*v - prefs.ui_scale).abs() < 0.01).unwrap_or(2),
                    note: "Muda menus, fontes e itens de todos os estilos".to_string(),
                },
                Row::Toggle { id: "fullscreen", title: "Tela cheia", desc: "F11 alterna com a janela redimensionável · ao abrir, volta à tela cheia".into(), on: prefs.fullscreen },
                Row::Toggle { id: "reduced", title: "Movimento reduzido", desc: "Troca molas e 3D por cortes curtos".into(), on: prefs.reduced_motion },
                Row::Choice {
                    id: "sound",
                    title: "Tema dos sons",
                    options: prism_cat::sound::Theme::ALL.iter().map(|t| t.label().to_string()).collect(),
                    sel: prism_cat::sound::Theme::ALL.iter().position(|t| *t == prefs.sound).unwrap_or(1),
                    note: prefs.sound.note().to_string(),
                },
                Row::Slider { id: "sfx_volume", title: "Volume dos sons", value: prefs.sound_volume },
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
                counts.sort_by_key(|c| std::cmp::Reverse(c.1));
                let sources = if counts.is_empty() {
                    "Nenhuma ainda".to_string()
                } else {
                    counts.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(" · ")
                };
                let mut v = vec![
                    Row::Toggle { id: "all_together", title: "Tudo junto", desc: "Uma biblioteca só, sem abas de plataforma".into(), on: prefs.all_together },
                    Row::Toggle { id: "share", title: "Mostrar na rede o que estou jogando", desc: "O PrismHub do celular, no mesmo Wi-Fi, vê o nome e a capa e pode receber a imagem".into(), on: prefs.share_playing },
                    Row::Choice {
                        id: "cover",
                        title: "Privacidade ao transmitir",
                        options: crate::cover::Style::ALL.iter().map(|c| c.label().to_string()).collect(),
                        sel: crate::cover::Style::ALL.iter().position(|c| *c == prefs.cover).unwrap_or(0),
                        note: "Cobre a tela deste PC; o celular continua vendo o jogo. Ctrl+Shift+P descobre".into(),
                    },
                    Row::Info { title: "Jogos encontrados", value: format!("{}", games.len()) },
                    Row::Info { title: "Fontes de jogos", value: sources },
                    Row::Action { id: "add", title: "Adicionar jogos", desc: "Executável, ROM, pasta, loja, emulador ou endereço".into(), button: "Adicionar" },
                    Row::Action { id: "setup", title: "Capas online e pastas", desc: "Busca automática de capas, chave do SteamGridDB e pastas de jogos".into(), button: "Abrir" },
                    Row::Action { id: "rescan", title: "Procurar jogos de novo", desc: "Lê lojas, emuladores e pastas agora".into(), button: "Procurar" },
                    Row::Action { id: "backup_export", title: "Salvar backup", desc: "Jogos, capas, favoritos e ajustes em um arquivo".into(), button: "Salvar" },
                    match &self.restore {
                        Some((_, n)) => Row::Action {
                            id: "backup_import",
                            title: "Restaurar backup",
                            desc: format!("Trocar a biblioteca atual pela do arquivo ({n} jogos)? O PrismHub reinicia"),
                            button: "Confirmar",
                        },
                        None => Row::Action { id: "backup_import", title: "Restaurar backup", desc: "Traz de volta um arquivo salvo, neste ou em outro PC".into(), button: "Escolher" },
                    },
                ];
                let n = match self.phones.len() {
                    0 => "Nenhum ainda: o primeiro código digitado emparelha".into(),
                    n => format!("{n}"),
                };
                v.push(Row::Info { title: "Celulares emparelhados", value: n });
                v.extend(self.phones.iter().map(|(id, name, desc)| Row::Device { id: id.clone(), name: name.clone(), desc: desc.clone() }));
                v
            }
            2 => vec![
                Row::Toggle { id: "swap_ab", title: "Confirmar com o botão da direita", desc: "Troca A e B (B no Xbox, ○ no PlayStation, A no Switch confirma)".into(), on: prefs.swap_confirm },
                Row::Choice {
                    id: "kbd_combo",
                    title: "Atalho do teclado virtual",
                    options: crate::ui::keys::COMBOS.iter().map(|c| c.0.to_string()).collect(),
                    sel: prefs.kbd_combo,
                    note: "Abre e fecha o teclado sobre qualquer programa ou jogo (nomes de Xbox: LB é L1, X é □)".into(),
                },
                Row::Bind { action: bind_of(0), title: "Mover para cima", pad: pad_name(prefs, bind_of(0)), key: key_name(prefs, bind_of(0)) },
                Row::Bind { action: bind_of(1), title: "Mover para baixo", pad: pad_name(prefs, bind_of(1)), key: key_name(prefs, bind_of(1)) },
                Row::Bind { action: bind_of(2), title: "Mover para a esquerda", pad: pad_name(prefs, bind_of(2)), key: key_name(prefs, bind_of(2)) },
                Row::Bind { action: bind_of(3), title: "Mover para a direita", pad: pad_name(prefs, bind_of(3)), key: key_name(prefs, bind_of(3)) },
                Row::Bind { action: bind_of(4), title: "Abrir / jogar", pad: pad_name(prefs, bind_of(4)), key: key_name(prefs, bind_of(4)) },
                Row::Bind { action: bind_of(5), title: "Voltar", pad: pad_name(prefs, bind_of(5)), key: key_name(prefs, bind_of(5)) },
                Row::Bind { action: bind_of(6), title: "Aba anterior", pad: pad_name(prefs, bind_of(6)), key: key_name(prefs, bind_of(6)) },
                Row::Bind { action: bind_of(7), title: "Próxima aba", pad: pad_name(prefs, bind_of(7)), key: key_name(prefs, bind_of(7)) },
                Row::Bind { action: bind_of(8), title: "Favoritar", pad: pad_name(prefs, bind_of(8)), key: key_name(prefs, bind_of(8)) },
                Row::Action { id: "reset_binds", title: "Restaurar teclas e botões", desc: "Volta os atalhos de navegação ao padrão".into(), button: "Restaurar" },
                Row::Info { title: "Painel PrismHub / configurações", value: "Esc, Home ou H · Start ou C".into() },
                Row::Info { title: "Editar o visual / buscar", value: "X no controle ou tecla Menu · Ctrl+F ou F3".into() },
                Row::Info { title: "Adicionar jogos", value: "Ctrl+N ou Insert".into() },
                Row::Info { title: "Ajuda", value: "F1".into() },
            ],
            3 => self.system.rows(dev, self.radios, self.volume, self.brightness, (self.autostart, self.autostart_min)),
            _ => {
                let i = &self.info;
                let mut v = vec![
                    Row::Info { title: "Processador", value: format!("{} · {} threads", i.cpu, i.threads) },
                    Row::Info { title: "Placa de vídeo", value: i.gpu.clone() },
                    Row::Info { title: "Memória", value: format!("{:.0} GB", i.ram_gb.round()) },
                    if i.disks.is_empty() {
                        Row::Info {
                            title: "Armazenamento",
                            value: i.disk_gb.map(|(free, total)| format!("{free:.0} GB livres de {total:.0} GB")).unwrap_or_else(|| "—".into()),
                        }
                    } else {
                        Row::Disks(i.disks.clone())
                    },
                    Row::Info { title: "Tela", value: i.display.clone() },
                    Row::Info { title: "Windows", value: i.windows.clone() },
                    Row::Info { title: "PrismHub", value: format!("v{}", i.app_version) },
                ];
                // Num PC de mesa não há bateria para mostrar.
                if let Some(b) = dev.battery {
                    let value = if b.charging { format!("{}% · carregando", b.percent) } else { format!("{}%", b.percent) };
                    let at = v.len() - 2;
                    v.insert(at, Row::Info { title: "Bateria", value });
                }
                v.push(update_row());
                v
            }
        }
    }

    fn cat_detail(&self, i: usize, prefs: &Prefs, games: &[Game]) -> String {
        match i {
            0 => prefs.style.map_or("Automático", |s| s.label()).into(),
            1 => format!("{} {}", games.len(), if games.len() == 1 { "jogo" } else { "jogos" }),
            2 => "Teclado e controle".into(),
            3 => "Rede, som, tela, energia".into(),
            _ => match update::state() {
                update::State::Available(r) => format!("Nova versão {}", r.version),
                _ => format!("v{}", self.info.app_version),
            },
        }
    }

    pub fn action(&mut self, a: NavAction, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus, games: &[Game]) -> Outcome {
        if self.capture.is_some() {
            return Outcome::Stay; // esperando a tecla ou o botão novo
        }
        self.free_y = None;
        if let Some(p) = &mut self.system.pending {
            match a {
                NavAction::Move(Direction::Left) => p.focus = 0,
                NavAction::Move(Direction::Right) => p.focus = 1,
                NavAction::Confirm => {
                    let keep = p.focus == 1;
                    self.system.answer(keep);
                }
                NavAction::Back => self.system.answer(false),
                _ => {}
            }
            return Outcome::Stay;
        }
        if a != NavAction::Confirm {
            self.system.armed = None;
        }
        if self.system.page.is_some() && !self.in_nav && matches!(a, NavAction::Back | NavAction::Move(Direction::Left)) {
            self.leave_page(prefs, dev, games);
            return Outcome::Stay;
        }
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
                    Row::Power { sel, .. } => {
                        let next = (sel as i32 + d).clamp(0, 2) as usize;
                        if next != sel {
                            crate::sfx::intent(prism_cat::sound::Sfx::Layout);
                            return self.apply_choice("power", next, prefs, status, dev);
                        }
                    }
                    Row::Bind { .. } => {
                        if dir == Direction::Left && self.bind_col == 0 {
                            self.in_nav = true;
                        } else {
                            self.bind_col = usize::from(dir == Direction::Right);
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
                    Row::Bind { action, .. } => self.begin_capture(action),
                    Row::Power { sel, .. } => return self.apply_choice("power", (sel + 1) % 3, prefs, status, dev),
                    Row::Device { id, .. } => self.forget = Some(id),
                    Row::Pick { index, .. } => self.system.pick(index),
                    Row::Action { id, .. } => {
                        if id == system_page::BACK {
                            self.leave_page(prefs, dev, games);
                            return Outcome::Stay;
                        }
                        let was = self.system.page;
                        if let Some(out) = self.system.action(id) {
                            if self.system.page != was {
                                // O foco abre no que está em uso.
                                let rows = self.rows(prefs, dev, games);
                                self.row = rows.iter().position(|r| matches!(r, Row::Pick { current: true, .. })).unwrap_or(0);
                                self.scroll.snap(0.0);
                            }
                            return out;
                        }
                        match id {
                            "reset_binds" => {
                                prefs.binds = Default::default();
                                return Outcome::PrefsChanged;
                            }
                            "rescan" => return Outcome::Rescan,
                            "setup" => return Outcome::Setup,
                            "add" => return Outcome::Add,
                            "backup_export" => return Outcome::ExportBackup,
                            "backup_import" => return self.restore.take().map_or(Outcome::PickBackup, |(p, _)| Outcome::RestoreBackup(p)),
                            "update" => match update::state() {
                                update::State::Available(_) | update::State::Failed(_, Some(_)) => update::install(),
                                _ => update::check_now(),
                            },
                            _ => {}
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
        if self.capture.is_some() {
            // Clicar no aviso cancela o remapeamento sem mudar nada.
            self.capture = None;
            prism_ui::input::cancel_capture();
            return Outcome::Stay;
        }
        if self.system.pending.is_some() {
            if let Hit::SetTrial(keep) = hit {
                self.system.answer(keep);
            }
            return Outcome::Stay;
        }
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
                    Some(Row::Toggle { .. } | Row::Action { .. } | Row::Device { .. } | Row::Pick { .. }) => self.action(NavAction::Confirm, prefs, status, dev, games),
                    _ => Outcome::Stay,
                }
            }
            Hit::SetOption(r, i) => {
                self.in_nav = false;
                self.row = r;
                match self.rows(prefs, dev, games).get(r) {
                    Some(Row::Choice { id, .. }) => self.apply_choice(id, i, prefs, status, dev),
                    Some(Row::Power { .. }) => self.apply_choice("power", i.min(2), prefs, status, dev),
                    _ => Outcome::Stay,
                }
            }
            Hit::SetBind(r, col) => {
                self.in_nav = false;
                self.row = r;
                self.bind_col = col.min(1);
                if let Some(Row::Bind { action, .. }) = self.rows(prefs, dev, games).get(r) {
                    self.begin_capture(*action);
                }
                Outcome::Stay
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
        // A roda só rola o conteúdo (o foco não anda): a categoria inteira fica ao alcance.
        let _ = (status, games);
        if self.capture.is_some() || self.system.pending.is_some() || self.close_f {
            return Outcome::Stay;
        }
        let step = if down { 130.0 } else { -130.0 };
        let cur = self.free_y.unwrap_or(self.scroll.target);
        self.free_y = Some((cur + step).clamp(0.0, self.max_scroll.max(0.0)));
        let _ = (prefs, dev);
        Outcome::Stay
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

    pub fn offer_restore(&mut self, path: std::path::PathBuf, games: usize) {
        self.restore = Some((path, games));
    }

    /// Sai da subpágina com o foco na linha que a abriu.
    fn leave_page(&mut self, prefs: &Prefs, dev: &DeviceStatus, games: &[Game]) {
        let Some(page) = self.system.page.take() else { return };
        let rows = self.rows(prefs, dev, games);
        self.row = rows.iter().position(|r| matches!(r, Row::Action { title, .. } if *title == page.title())).unwrap_or(0);
    }

    /// Estado que o app mantém (microfone, luz noturna, controles) e a janela do hub.
    pub fn sync_system(&mut self, hwnd: isize, shared: system_page::Shared) {
        self.system.hwnd = hwnd;
        self.system.shared = shared;
    }

    pub fn refresh_radios(&mut self) {
        self.radios_rx = Some(radios::read());
        self.system.refresh();
    }

    fn set_cat(&mut self, cat: usize) {
        self.restore = None;
        self.system.page = None;
        self.system.armed = None;
        self.cat = cat;
        if cat == SYSTEM && self.system.hwnd != 0 {
            self.system.refresh();
        }
        self.free_y = None;
        self.row = 0;
        self.scroll.set_target(0.0);
    }

    fn apply_choice(&mut self, id: &str, sel: usize, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus) -> Outcome {
        match id {
            "cover" => {
                prefs.cover = crate::cover::Style::ALL[sel.min(crate::cover::Style::ALL.len() - 1)];
                Outcome::PrefsChanged
            }
            "scale" => {
                prefs.ui_scale = SCALES[sel.min(SCALES.len() - 1)].1;
                Outcome::PrefsChanged
            }
            "sound" => {
                prefs.sound = prism_cat::sound::Theme::ALL[sel.min(4)];
                crate::sfx::configure(prefs.sound, prefs.sound_volume);
                crate::sfx::preview(prefs.sound);
                Outcome::PrefsChanged
            }
            "projection" => {
                self.system.project(sel);
                Outcome::Stay
            }
            "kbd_combo" => {
                prefs.kbd_combo = sel.min(crate::ui::keys::COMBOS.len() - 1);
                Outcome::PrefsChanged
            }
            "power" => {
                self.power_x.set_target(sel.min(2) as f32);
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
            "reduced" => prefs.reduced_motion = on,
            "all_together" => prefs.all_together = on,
            "swap_ab" => prefs.swap_confirm = on,
            "fullscreen" => prefs.fullscreen = on,
            "share" => prefs.share_playing = on,
            "wifi" | "bluetooth" => {
                if self.radio_set_rx.is_none() {
                    let which = if id == "wifi" { RadioWhich::Wifi } else { RadioWhich::Bluetooth };
                    match which {
                        RadioWhich::Wifi => self.radios.wifi = Some(on),
                        RadioWhich::Bluetooth => self.radios.bluetooth = Some(on),
                    }
                    self.radios_rx = None;
                    self.radio_set_rx = Some(radios::set(which, on));
                }
                return Outcome::Stay;
            }
            "autostart" => {
                if controls::set_autostart(on, false) {
                    self.autostart = on;
                    self.autostart_min = false;
                }
                return Outcome::Stay;
            }
            "mic" | "night" | "hdr" => return self.system.toggle(id, on).unwrap_or(Outcome::Stay),
            "autostart_min" => {
                if controls::set_autostart(true, on) {
                    self.autostart_min = on;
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
                    crate::sfx::configure(prefs.sound, v);
                    crate::sfx::preview(prefs.sound);
                    return Outcome::PrefsChanged;
                }
            }
            "volume" => {
                if controls::set_volume(v) {
                    self.volume = Some(v);
                }
            }
            "warmth" => {
                let v = v.max(0.1);
                self.system.shared.warmth = v;
                return Outcome::System(SysCmd::Warmth((v * 100.0).round() as u8));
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

    fn begin_capture(&mut self, action: NavAction) {
        let kind = if self.bind_col == 0 { CaptureKind::Pad } else { CaptureKind::Key };
        prism_ui::input::begin_capture(kind);
        self.capture = Some(Capture { action, kind, left: CAPTURE_SECS });
    }

    pub fn step(&mut self, dt: f32, reduced: bool, prefs: &mut Prefs) -> bool {
        let mut moving = false;
        if let Some(rx) = &self.radios_rx {
            fx::slow_frame();
            if let Ok(r) = rx.try_recv() {
                self.radios = r;
                self.radios_rx = None;
            }
        }
        if let Some(rx) = &self.radio_set_rx {
            fx::slow_frame();
            if let Ok((r, _ok)) = rx.try_recv() {
                self.radios = r;
                self.radio_set_rx = None;
            }
        }
        if let Some(c) = &mut self.capture {
            moving = true;
            c.left -= dt;
            let (action, kind) = (c.action, c.kind);
            if let Some(got) = prism_ui::input::take_captured() {
                self.capture = None;
                apply_bind(prefs, action, got);
                prefs.save();
                crate::sfx::intent(prism_cat::sound::Sfx::Layout);
            } else if self.capture.as_ref().is_some_and(|c| c.left <= 0.0) {
                // Ninguém apertou nada em 5 s: volta sem mudar.
                self.capture = None;
                prism_ui::input::cancel_capture();
                let _ = kind;
            }
        }
        if let Some(rx) = &self.brightness_rx {
            fx::slow_frame();
            if let Ok(b) = rx.try_recv() {
                self.brightness = b;
                self.brightness_rx = None;
                moving = true;
            }
        }
        // Lê o sistema só com a aba aberta.
        if self.cat == SYSTEM && self.system.hwnd != 0 {
            self.system.load();
        }
        moving |= self.system.step();
        self.nav_y.go(self.cat);
        for s in [&mut self.nav_y.t, &mut self.scroll, &mut self.press, &mut self.power_x] {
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
        p.glass(z + 1, Rect::new(-s(80.0), -s(80.0), w + s(160.0), h + s(160.0)), 0.0, GlassLook { blur: MAX_BLUR, brightness: 1.5, saturation: 1.15, ..GlassLook::backdrop(u) }.with_opacity(t));
        p.rect(z + 2, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.3 * t]);
        // Fechar (mouse e toque).
        let cb = Rect::new(w - s(48.0 + 52.0), s(48.0), s(52.0), s(52.0));
        p.glass(z + 12, cb, s(26.0), panel_look(u).with_opacity(t));
        let cf = fx::on("set.close", self.close_f);
        if cf > 0.0 {
            p.rect(z + 12, cb, s(26.0), [1.0, 1.0, 1.0, t * cf]);
        }
        for sign in [1.0_f32, -1.0] {
            let c = cb.center();
            let bar = Rect::new(c[0] - s(10.0), c[1] - s(1.5), s(20.0), s(3.0));
            p.rect_rot(z + 13, bar, s(1.5), fx::mix(alpha(WHITE, t), [0.0, 0.0, 0.0, t], cf), sign * std::f32::consts::FRAC_PI_4);
        }
        if self.close_f {
            fx::mark_focus(cb);
        }
        p.hit(z + 14, cb, Hit::SetClose);
        let zc = z + 10;
        let k = lerp(0.96, 1.0, t);
        let ox = (w - w * k) * 0.5;

        // Trilho de categorias.
        let nav = Rect::new(ox + s(48.0), s(48.0), s(420.0), h - s(96.0));
        p.glass(zc, nav, s(34.0), panel_look(u).with_opacity(t));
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
            if on && self.in_nav {
                fx::mark_focus(r);
            }
            let lit = fx::on(("set.nav", i), on && self.in_nav);
            let sel = fx::on(("set.navsel", i), on);
            let fg = fx::mix(fx::mix([0.894, 0.894, 0.918, t], [1.0, 1.0, 1.0, t], sel), [0.0, 0.0, 0.0, t], lit);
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
        // Folga para o botão de fechar não encostar nos blocos ao rolar.
        let main_w = w - main_x - s(124.0);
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
                Row::Power { .. } => s(13.0 + 16.0 + 68.0 + 12.0 + 24.0),
                Row::Disks(d) => s(26.0 + 20.0 + 74.0 * d.len() as f32),
                Row::Header(_) => s(24.0),
                _ => s(88.0),
            };
            boxes.push((i, Rect::new(main_x, y, main_w, hgt)));
            y += hgt;
            let next_block = rows.get(i + 1).is_none_or(|n| n.is_block() != row.is_block() || row.is_block());
            if matches!(row, Row::Header(_)) {
                y += s(16.0);
            } else if next_block {
                y += s(if row.is_block() { 40.0 } else { 40.0 + 16.0 });
            }
            i += 1;
        }
        self.max_scroll = (y - s(40.0) - bottom + s(24.0)).max(0.0);
        if let Some(fy) = self.free_y {
            self.scroll.set_target(fy.min(self.max_scroll));
        } else if let Some((_, fr)) = boxes.get(self.row).filter(|_| !self.in_nav) {
            let target = (fr.bottom() + s(24.0) - bottom).max(0.0).max(self.scroll.target.min(fr.y - top - s(88.0)).max(0.0));
            self.scroll.set_target(target);
        } else {
            self.scroll.set_target(0.0);
        }
        let sy = self.scroll.value;
        let a = t;
        let heading = self.system.page.map_or(CATS[self.cat], |p| p.title());
        p.text(zc, "set.h1", heading, Font::new(DISPLAY, s(48.0), 700), [main_x, top - sy], alpha(WHITE, a));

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
            // Um grupo maior que a tela é cortado logo fora dela (as pontas não aparecem): passando do
            // vidro de fundo, ele deixava de contar como painel de dentro e perdia o escurecido.
            let (g0, g1) = (first.y - sy - s(8.0), last.bottom() - sy + s(8.0));
            let g0 = g0.max(-s(60.0));
            let group = Rect::new(first.x, g0, first.w, (g1.min(h + s(60.0)) - g0).max(0.0));
            if group.bottom() > 0.0 && group.y < h {
                p.glass(zc, group, s(28.0), panel_look(u).with_opacity(a));
            }
        }

        for (idx, (ri, r)) in boxes.iter().enumerate() {
            let r = Rect::new(r.x, r.y - sy, r.w, r.h);
            if r.bottom() < top || r.y > h {
                continue;
            }
            let focused = !self.in_nav && self.row == *ri;
            let zr = zc + 4;
            // Anel de foco: apaga na linha atual e acende na próxima.
            let fk = fx::on(("set.focus", self.cat, idx), focused);
            if rows[*ri].focusable() {
                p.hit(zr, r, Hit::SetRow(*ri));
            }
            match &rows[*ri] {
                Row::Choice { title, options, sel, note, .. } => {
                    p.text(zr, &format!("set.r{idx}.t"), &title.to_uppercase(), Font::new(DISPLAY, s(16.0), 700).caps(0.12), [r.x, r.y - s(1.0)], alpha(TITLE, a));
                    let of = Font::new(DISPLAY, s(20.0), 600);
                    let mut widths = Vec::new();
                    for (oi, o) in options.iter().enumerate() {
                        widths.push(p.measure(&format!("set.r{idx}.o{oi}"), o, of, 0.0).width + s(60.0));
                    }
                    let seg = Rect::new(r.x, r.y + s(29.0), widths.iter().sum::<f32>() + s(12.0) + s(4.0) * (options.len() as f32 - 1.0), s(68.0));
                    p.glass(zr, seg, seg.h * 0.5, panel_look(u).with_opacity(a));
                    let mut x = seg.x + s(6.0);
                    for (oi, o) in options.iter().enumerate() {
                        let b = Rect::new(x, seg.y + s(6.0), widths[oi], s(56.0));
                        let on = oi == *sel;
                        p.hit(zr + 3, b, Hit::SetOption(*ri, oi));
                        let k = fx::on(("set.opt", self.cat, idx, oi), on);
                        if k > 0.0 {
                            p.rect(zr + 2, b, s(26.0), alpha(WHITE, a * k));
                        }
                        p.text_centered(zr + 3, &format!("set.r{idx}.o{oi}"), o, of, b.center(), fx::mix([0.894, 0.894, 0.918, a], [0.0, 0.0, 0.0, a], k));
                        x += widths[oi] + s(4.0);
                    }
                    if fk > 0.0 {
                        p.stroke(zr + 4, seg.outset(s(5.0)), seg.h * 0.5 + s(5.0), s(3.0), alpha(WHITE, a * fk));
                    }
                    p.text(zr, &format!("set.r{idx}.n"), note, Font::new(BODY, s(18.0), 600), [r.x, seg.bottom() + s(16.0)], [0.95, 0.95, 0.97, a]);
                }
                Row::Power { sel, note } => self.draw_power(p, zr, idx, r, *sel, note, focused, u, a, *ri),
                Row::Styles { sel, list } => {
                    p.text(zr, &format!("set.r{idx}.t"), "ESTILO DA BIBLIOTECA", Font::new(DISPLAY, s(16.0), 700).caps(0.12), [r.x, r.y - s(1.0)], alpha(TITLE, a));
                    let gap = s(18.0);
                    let n = list.len().max(1) as f32;
                    let cw = ((r.w - gap * (n - 1.0)) / n).min(s(300.0));
                    for (si, st) in list.iter().enumerate() {
                        let card = Rect::new(r.x + si as f32 * (cw + gap), r.y + s(29.0), cw, s(220.0));
                        let on = si == *sel;
                        p.hit(zr + 3, card, Hit::SetStyle(*ri, si));
                        let card = if on && focused { card.scaled(self.press.value) } else { card };
                        let dim = a;
                        p.glass(zr, card, s(24.0), panel_look(u).with_opacity(dim));
                        let img = Rect::new(card.x + s(18.0), card.y + s(18.0), card.w - s(36.0), s(118.0));
                        p.gradient(zr + 2, img, s(14.0), [0.2, 0.2, 0.26, dim], [0.08, 0.08, 0.1, dim], [0.0, 1.0]);
                        let side = s(64.0).round();
                        let c = img.center();
                        let ib = Rect::new((c[0] - side * 0.5).round(), (c[1] - side * 0.5).round(), side, side);
                        crate::screens::style_icon::draw(p, zr + 3, ib, *st, alpha(WHITE, dim));
                        let tf = Font::new(DISPLAY, s(21.0), 700);
                        p.text(zr + 3, &format!("set.st{si}"), st.label(), tf, [card.x + s(18.0), card.bottom() - s(18.0 + 26.0)], alpha(WHITE, dim));
                        let k = fx::on(("set.style", self.cat, si), on);
                        if k > 0.0 {
                            p.stroke(zr + 4, card.outset(s(4.0 + 1.5)), s(29.5), s(3.0), alpha(WHITE, a * k));
                        }
                    }
                    if fk > 0.0 {
                        let all = Rect::new(r.x, r.y + s(29.0), (cw + gap) * n - gap, s(220.0)).outset(s(14.0));
                        p.stroke(zr + 4, all, s(34.0), s(1.5), [1.0, 1.0, 1.0, 0.35 * a * fk]);
                    }
                }
                Row::Toggle { title, desc, on, .. } => {
                    row_text(p, zr, idx, r, title, desc, u, a);
                    let track = Rect::new(r.right() - s(28.0 + 72.0), r.center()[1] - s(20.0), s(72.0), s(40.0));
                    let track = if focused { track.scaled(self.press.value) } else { track };
                    let k = fx::on(("set.sw", self.cat, idx), *on);
                    p.rect(zr, track, s(20.0), fx::mix([1.0, 1.0, 1.0, 0.18 * a], alpha(WHITE, a), k));
                    let knob = Rect::new(track.x + lerp(s(4.0), s(36.0), k), track.y + s(4.0), s(32.0), s(32.0));
                    p.rect(zr + 1, knob, s(16.0), fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], k));
                    if fk > 0.0 {
                        p.stroke(zr + 2, track.outset(s(5.0)), s(25.0), s(3.0), alpha(WHITE, a * fk));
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
                    if fk > 0.0 {
                        p.stroke(zr + 2, Rect::new(track.x - s(16.0), r.y + s(14.0), track.w + s(32.0), r.h - s(28.0)), s(20.0), s(3.0), alpha(WHITE, a * fk));
                    }
                }
                Row::Action { title, desc, button, .. } => {
                    row_text(p, zr, idx, r, title, desc, u, a);
                    row_button(p, zr, idx, r, button, if focused { self.press.value } else { 1.0 }, fk, u, a);
                }
                Row::Device { name, desc, .. } => {
                    row_text(p, zr, idx, r, name, desc, u, a);
                    row_button(p, zr, idx, r, "Esquecer", if focused { self.press.value } else { 1.0 }, fk, u, a);
                }
                Row::Bind { title, pad, key, .. } => {
                    row_text(p, zr, idx, r, title, "", u, a);
                    let bf = Font::new(DISPLAY, s(19.0), 700);
                    let (mut x, bw) = (r.right() - s(28.0), s(0.0));
                    let _ = bw;
                    for col in [1usize, 0] {
                        let label = if col == 0 { pad } else { key };
                        let kind = if col == 0 { "Controle" } else { "Teclado" };
                        let slot = format!("set.r{idx}.bind{col}");
                        let bl = p.measure(&slot, label, bf, 0.0);
                        let wd = (bl.width + s(40.0)).max(s(96.0));
                        let b = Rect::new(x - wd, r.center()[1] - s(24.0), wd, s(48.0));
                        x = b.x - s(14.0);
                        let on = focused && self.bind_col == col;
                        let b = if on { b.scaled(self.press.value) } else { b };
                        p.hit(zr + 3, b, Hit::SetBind(*ri, col));
                        let k = fx::on(("set.bind", self.cat, idx, col), on);
                        p.panel(zr, b, s(24.0), [1.0, 1.0, 1.0, lerp(0.1, 0.95, k) * a], s(1.0), [1.0, 1.0, 1.0, 0.24 * a]);
                        p.text_centered(zr + 1, &slot, label, bf, b.center(), fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], k));
                        let kf = Font::new(BODY, s(12.0), 600).caps(0.1);
                        let kl = p.measure(&format!("{slot}.k"), kind, kf, 0.0);
                        p.text(zr + 1, &format!("{slot}.k"), kind, kf, [b.center()[0] - kl.width * 0.5, b.y - s(15.0)], alpha(SUB, a));
                    }
                }
                Row::Disks(list) => {
                    let tf = Font::new(DISPLAY, s(22.0), 600);
                    p.text(zr, &format!("set.r{idx}.t"), "Armazenamento", tf, [r.x + s(28.0), r.y + s(10.0)], alpha(WHITE, a));
                    for (di, d) in list.iter().enumerate() {
                        let y = r.y + s(26.0 + 20.0) + di as f32 * s(74.0);
                        let nf = Font::new(DISPLAY, s(19.0), 600);
                        let ll = p.measure(&format!("set.r{idx}.d{di}"), &d.letter, nf, 0.0);
                        p.text(zr, &format!("set.r{idx}.d{di}"), &d.letter, nf, [r.x + s(28.0), y + s(6.0)], alpha(WHITE, a));
                        if !d.label.is_empty() {
                            let lf = Font::new(BODY, s(17.0), 500);
                            p.text(zr, &format!("set.r{idx}.dl{di}"), &d.label, lf, [r.x + s(28.0) + ll.width + s(14.0), y + s(8.0)], alpha(SUB, a));
                        }
                        let used = (d.total_gb - d.free_gb).max(0.0);
                        let info = format!("{:.0} GB livres de {:.0} GB", d.free_gb, d.total_gb);
                        let vf = Font::new(BODY, s(17.0), 500);
                        let vl = p.measure(&format!("set.r{idx}.dv{di}"), &info, vf, 0.0);
                        p.text(zr, &format!("set.r{idx}.dv{di}"), &info, vf, [r.right() - s(28.0) - vl.width, y + s(8.0)], alpha(SUB, a));
                        let track = Rect::new(r.x + s(28.0), y + s(40.0), r.w - s(56.0), s(12.0));
                        p.rect(zr, track, s(6.0), [1.0, 1.0, 1.0, 0.14 * a]);
                        let frac = if d.total_gb > 0.0 { (used / d.total_gb).clamp(0.0, 1.0) } else { 0.0 };
                        let col = if frac > 0.9 { [1.0, 0.42, 0.38, a] } else if frac > 0.75 { [1.0, 0.72, 0.25, a] } else { [0.45, 0.9, 0.85, a] };
                        p.rect(zr + 1, Rect::new(track.x, track.y, (track.w * frac).max(s(12.0)), track.h), s(6.0), col);
                    }
                }
                Row::Header(title) => {
                    p.text(zr, &format!("set.r{idx}.t"), &title.to_uppercase(), Font::new(DISPLAY, s(16.0), 700).caps(0.12), [r.x, r.y], alpha(TITLE, a));
                }
                Row::Pick { title, desc, current, .. } => {
                    let button = if *current { "Em uso" } else { "Usar" };
                    row_text(p, zr, idx, r, title, desc, u, a);
                    row_button(p, zr, idx, r, button, if focused { self.press.value } else { 1.0 }, fk.max(if *current { 0.2 } else { 0.0 }), u, a);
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
        if let Some(c) = &self.capture {
            self.draw_capture(p, zc + 30, c.action, c.kind, c.left, prefs, u, t);
        }
        if let Some(pending) = &self.system.pending {
            draw_trial(p, zc + 30, pending, u, t);
        }
    }

    fn draw_power(&mut self, p: &mut Painter<'_>, zr: u32, idx: usize, r: Rect, sel: usize, note: &str, focused: bool, u: f32, a: f32, ri: usize) {
        let s = |v: f32| v * u;
        if !self.power_init {
            self.power_init = true;
            self.power_x.snap(sel as f32);
        }
        self.power_x.set_target(sel as f32);
        p.text(zr, &format!("set.r{idx}.t"), "MODO DE ENERGIA", Font::new(DISPLAY, s(16.0), 700).caps(0.12), [r.x, r.y - s(1.0)], alpha(TITLE, a));
        let of = Font::new(DISPLAY, s(20.0), 600);
        let names = ["Eco", "Equilibrado", "Desempenho"];
        let icon_w = s(30.0);
        let widths: Vec<f32> = names.iter().enumerate().map(|(i, n)| p.measure(&format!("set.r{idx}.o{i}"), n, of, 0.0).width + icon_w + s(10.0) + s(52.0)).collect();
        let seg = Rect::new(r.x, r.y + s(29.0), widths.iter().sum::<f32>() + s(12.0) + s(4.0) * 2.0, s(68.0));
        p.glass(zr, seg, seg.h * 0.5, panel_look(u).with_opacity(a));
        let mut cells = Vec::new();
        let mut x = seg.x + s(6.0);
        for w in &widths {
            cells.push(Rect::new(x, seg.y + s(6.0), *w, s(56.0)));
            x += w + s(4.0);
        }
        // O destaque desliza só dentro da pill.
        let v = self.power_x.value.clamp(0.0, 2.0);
        let i0 = v.floor() as usize;
        let i1 = (i0 + 1).min(2);
        let hl = Rect::lerp(cells[i0], cells[i1], v - i0 as f32);
        p.rect(zr + 2, hl, s(26.0), alpha(WHITE, a));
        let accents = [[0.16, 0.68, 0.32, 1.0], [0.92, 0.66, 0.04, 1.0], [0.98, 0.42, 0.08, 1.0]];
        for (i, n) in names.iter().enumerate() {
            let c = cells[i];
            p.hit(zr + 3, c, Hit::SetOption(ri, i));
            let k = (1.0 - (v - i as f32).abs()).clamp(0.0, 1.0);
            let text_c = [lerp(0.894, 0.0, k), lerp(0.894, 0.0, k), lerp(0.918, 0.0, k), a];
            let dim = [0.78, 0.78, 0.82, a];
            let icon_c = [lerp(dim[0], accents[i][0], k), lerp(dim[1], accents[i][1], k), lerp(dim[2], accents[i][2], k), a];
            let tl = p.measure(&format!("set.r{idx}.o{i}"), n, of, 0.0);
            let content = icon_w + s(10.0) + tl.width;
            let x0 = c.center()[0] - content * 0.5;
            let ic = [x0 + icon_w * 0.5, c.center()[1]];
            match i {
                0 => leaf_icon(p, zr + 3, ic, s(26.0), icon_c),
                1 => balance_icon(p, zr + 3, ic, s(26.0), icon_c),
                _ => speedo_icon(p, zr + 3, ic, s(28.0), icon_c),
            }
            p.text(zr + 3, &format!("set.r{idx}.o{i}"), n, of, [x0 + icon_w + s(10.0), c.center()[1] - tl.height * 0.5], text_c);
        }
        let fk = fx::on(("set.focus", self.cat, idx), focused);
        if fk > 0.0 {
            p.stroke(zr + 4, seg.outset(s(5.0)), seg.h * 0.5 + s(5.0), s(3.0), alpha(WHITE, a * fk));
        }
        p.text(zr, &format!("set.r{idx}.n"), note, Font::new(BODY, s(15.0), 500), [r.x + s(6.0), seg.bottom() + s(12.0)], alpha(SUB, a));
    }

    /// Aviso do remapeamento: espera 5 s pela próxima tecla ou botão e volta sozinho.
    fn draw_capture(&mut self, p: &mut Painter<'_>, z: u32, action: NavAction, kind: CaptureKind, left: f32, prefs: &Prefs, u: f32, t: f32) {
        let s = |v: f32| v * u;
        let (w, h) = p.size();
        p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.5 * t]);
        p.hit(z + 1, Rect::new(0.0, 0.0, w, h), Hit::Block);
        let box_ = Rect::new(w * 0.5 - s(280.0), h * 0.5 - s(130.0), s(560.0), s(260.0));
        p.glass(z + 2, box_, s(32.0), panel_look(u).with_opacity(t));
        let what = match kind {
            CaptureKind::Key => "Aperte a nova tecla",
            CaptureKind::Pad => "Aperte o novo botão do controle",
        };
        let name = BINDABLE_TITLES.iter().find(|(a, _)| *a == action).map_or("", |(_, n)| *n);
        let cur = match kind {
            CaptureKind::Key => key_name(prefs, action),
            CaptureKind::Pad => pad_name(prefs, action),
        };
        p.text_centered(z + 3, "set.cap.t", what, Font::new(DISPLAY, s(28.0), 700), [box_.center()[0], box_.y + s(62.0)], alpha(WHITE, t));
        p.text_centered(z + 3, "set.cap.s", &format!("{name} · agora: {cur}"), Font::new(BODY, s(18.0), 500), [box_.center()[0], box_.y + s(112.0)], alpha(SUB, t));
        let track = Rect::new(box_.x + s(48.0), box_.y + s(158.0), box_.w - s(96.0), s(8.0));
        p.rect(z + 3, track, s(4.0), [1.0, 1.0, 1.0, 0.16 * t]);
        p.rect(z + 4, Rect::new(track.x, track.y, track.w * (left / CAPTURE_SECS).clamp(0.0, 1.0), track.h), s(4.0), alpha(WHITE, t));
        p.text_centered(z + 3, "set.cap.h", "Sem apertar nada, volta sozinho sem mudar", Font::new(BODY, s(15.0), 500), [box_.center()[0], box_.y + s(204.0)], alpha(SUB, t));
    }
}

const BINDABLE_TITLES: [(NavAction, &str); 9] = {
    use prism_ui::Direction::*;
    [
        (NavAction::Move(Up), "Mover para cima"),
        (NavAction::Move(Down), "Mover para baixo"),
        (NavAction::Move(Left), "Mover para a esquerda"),
        (NavAction::Move(Right), "Mover para a direita"),
        (NavAction::Confirm, "Abrir / jogar"),
        (NavAction::Back, "Voltar"),
        (NavAction::TabPrev, "Aba anterior"),
        (NavAction::TabNext, "Próxima aba"),
        (NavAction::Favorite, "Favoritar"),
    ]
};

fn panel_look(u: f32) -> GlassLook {
    // Painéis um pouco mais escuros que o vidro padrão: o fundo aparece borrado por trás e o texto
    // branco continua legível sobre capas claras.
    GlassLook { blur: MAX_BLUR, veil: 0.6, tint: [0.03, 0.03, 0.04, 1.0], ..GlassLook::chrome(u) }
}

// ───────────────────────── Ícones (desenhados com retângulos e anéis) ─────────────────────────

fn leaf_icon(p: &mut Painter<'_>, z: u32, c: [f32; 2], size: f32, color: [f32; 4]) {
    // Folha: elipse inclinada, nervura escura e o cabinho.
    let ang = std::f32::consts::FRAC_PI_4;
    let body = Rect::new(c[0] - size * 0.30, c[1] - size * 0.50, size * 0.60, size * 1.0);
    p.rect_rot(z, body, size * 0.30, color, ang);
    let vein = Rect::new(c[0] - size * 0.03, c[1] - size * 0.40, size * 0.06, size * 0.80);
    p.rect_rot(z + 1, vein, size * 0.03, [0.04, 0.05, 0.06, 0.55 * color[3]], ang);
    let stem = Rect::new(c[0] - size * 0.045 - size * 0.30, c[1] + size * 0.30, size * 0.09, size * 0.26);
    p.rect_rot(z, stem, size * 0.045, color, ang);
}

fn balance_icon(p: &mut Painter<'_>, z: u32, c: [f32; 2], size: f32, color: [f32; 4]) {
    // Equilíbrio: anel com dois traços iguais.
    p.stroke(z, Rect::new(c[0] - size * 0.5, c[1] - size * 0.5, size, size), size * 0.5, size * 0.11, color);
    for dy in [-0.12f32, 0.12] {
        p.rect(z, Rect::new(c[0] - size * 0.22, c[1] + size * dy - size * 0.045, size * 0.44, size * 0.09), size * 0.045, color);
    }
}

fn speedo_icon(p: &mut Painter<'_>, z: u32, c: [f32; 2], size: f32, color: [f32; 4]) {
    // Velocímetro: anel, marcas e o ponteiro.
    p.stroke(z, Rect::new(c[0] - size * 0.5, c[1] - size * 0.5, size, size), size * 0.5, size * 0.11, color);
    let theta = 0.75_f32;
    let len = size * 0.34;
    let mid = [c[0] + theta.sin() * len * 0.5, c[1] - theta.cos() * len * 0.5];
    p.rect_rot(z + 1, Rect::new(mid[0] - size * 0.045, mid[1] - len * 0.5, size * 0.09, len), size * 0.045, color, theta);
    p.rect(z + 1, Rect::new(c[0] - size * 0.09, c[1] - size * 0.09, size * 0.18, size * 0.18), size * 0.09, color);
}

/// Ícone descritivo de cada estilo da biblioteca, desenhado dentro de `img`.
fn row_text(p: &mut Painter<'_>, z: u32, idx: usize, r: Rect, title: &str, desc: &str, u: f32, a: f32) {
    let s = |v: f32| v * u;
    let tf = Font::new(DISPLAY, s(22.0), 600);
    let df = Font::new(BODY, s(16.0), 400);
    let tl = p.measure(&format!("set.r{idx}.t"), title, tf, 0.0);
    let dl = p.measure(&format!("set.r{idx}.d"), desc, df, 0.0);
    // Sem descrição o título fica no meio, alinhado com o botão.
    let total = if desc.is_empty() { tl.height } else { tl.height + s(4.0) + dl.height };
    let y = r.center()[1] - total * 0.5;
    p.text(z, &format!("set.r{idx}.t"), title, tf, [r.x + s(28.0), y], alpha(WHITE, a));
    p.text_ellipsis(z, &format!("set.r{idx}.d"), desc, df, r.w * 0.55, [r.x + s(28.0), y + tl.height + s(4.0)], alpha(SUB, a));
}

/// Botão à direita de uma linha.
fn row_button(p: &mut Painter<'_>, z: u32, idx: usize, r: Rect, label: &str, press: f32, fk: f32, u: f32, a: f32) {
    let s = |v: f32| v * u;
    let bf = Font::new(DISPLAY, s(18.0), 600);
    let bl = p.measure(&format!("set.r{idx}.b"), label, bf, 0.0);
    let b = Rect::new(r.right() - s(28.0) - bl.width - s(48.0), r.center()[1] - s(24.0), bl.width + s(48.0), s(48.0)).scaled(press);
    p.panel(z, b, s(24.0), [1.0, 1.0, 1.0, lerp(0.08, 0.95, fk) * a], s(1.0), [1.0, 1.0, 1.0, 0.22 * a]);
    p.text_centered(z + 1, &format!("set.r{idx}.b"), label, bf, b.center(), fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], fk));
}

/// "Manter esta configuração?": volta sozinho se ninguém responder.
fn draw_trial(p: &mut Painter<'_>, z: u32, pending: &system_page::Pending, u: f32, t: f32) {
    let s = |v: f32| v * u;
    let (w, h) = p.size();
    p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.5 * t]);
    p.hit(z + 1, Rect::new(0.0, 0.0, w, h), Hit::Block);
    let box_ = Rect::new(w * 0.5 - s(280.0), h * 0.5 - s(150.0), s(560.0), s(300.0));
    p.glass(z + 2, box_, s(32.0), panel_look(u).with_opacity(t));
    let left = pending.left();
    p.text_centered(z + 3, "set.try.t", "Manter esta configuração?", Font::new(DISPLAY, s(28.0), 700), [box_.center()[0], box_.y + s(56.0)], alpha(WHITE, t));
    let sub = format!("{} · volta em {} s", pending.what, left.ceil() as u32);
    p.text_centered(z + 3, "set.try.s", &sub, Font::new(BODY, s(18.0), 500), [box_.center()[0], box_.y + s(104.0)], alpha(SUB, t));
    let track = Rect::new(box_.x + s(48.0), box_.y + s(142.0), box_.w - s(96.0), s(8.0));
    p.rect(z + 3, track, s(4.0), [1.0, 1.0, 1.0, 0.16 * t]);
    p.rect(z + 4, Rect::new(track.x, track.y, track.w * (left / SystemPage::SECONDS).clamp(0.0, 1.0), track.h), s(4.0), alpha(WHITE, t));
    let bw = (track.w - s(16.0)) * 0.5;
    for (i, (label, keep)) in [("Voltar", false), ("Manter", true)].into_iter().enumerate() {
        let b = Rect::new(track.x + i as f32 * (bw + s(16.0)), box_.y + s(190.0), bw, s(64.0));
        let k = fx::on(("set.try", i), pending.focus == i);
        p.panel(z + 3, b, s(32.0), [1.0, 1.0, 1.0, lerp(0.08, 0.95, k) * t], s(1.0), [1.0, 1.0, 1.0, 0.22 * t]);
        p.text_centered(z + 4, &format!("set.try.{i}"), label, Font::new(DISPLAY, s(20.0), 700), b.center(), fx::mix(alpha(WHITE, t), [0.0, 0.0, 0.0, t], k));
        p.hit(z + 5, b, Hit::SetTrial(keep));
    }
}

/// Todos os estilos: não há mais separação entre modos.
pub(super) fn style_list(_prefs: &Prefs, _dev: &DeviceStatus) -> Vec<LibraryStyle> {
    LibraryStyle::ALL.to_vec()
}

pub(super) fn auto_handheld(dev: &DeviceStatus) -> bool {
    dev.battery.is_some() && crate::system::device::primary_diagonal_inches().is_some_and(|d| d < 17.5)
}

// ───────────────────────── Remapeamento ─────────────────────────

fn bind_of(i: usize) -> NavAction {
    super::prefs::BINDABLE[i]
}

fn default_vk(a: NavAction) -> u32 {
    match a {
        NavAction::Move(Direction::Up) => 0x26,
        NavAction::Move(Direction::Down) => 0x28,
        NavAction::Move(Direction::Left) => 0x25,
        NavAction::Move(Direction::Right) => 0x27,
        NavAction::Confirm => 0x0D,
        NavAction::Back => 0x1B,
        NavAction::TabPrev => 0x51,
        NavAction::TabNext => 0x45,
        _ => 0x46,
    }
}

fn key_name(prefs: &Prefs, a: NavAction) -> String {
    let vk = prefs.binds.keys.iter().find(|(x, _)| *x == a).map_or_else(|| default_vk(a), |(_, k)| *k);
    vk_name(vk)
}

fn pad_name(prefs: &Prefs, a: NavAction) -> String {
    if let Some((_, b)) = prefs.binds.pads.iter().find(|(x, _)| *x == a) {
        return b.label().to_string();
    }
    let def = PadButton::ALL.into_iter().find(|b| b.action() == a);
    match def {
        // O botão de baixo e o da direita trocam de lugar com "Confirmar com o botão da direita".
        Some(PadButton::South) if prefs.swap_confirm => "B".into(),
        Some(PadButton::East) if prefs.swap_confirm => "A".into(),
        Some(b) => b.label().to_string(),
        None => "—".into(),
    }
}

fn apply_bind(prefs: &mut Prefs, a: NavAction, got: Captured) {
    match got {
        Captured::Key(vk) => {
            prefs.binds.keys.retain(|(x, k)| *x != a && *k != vk);
            prefs.binds.keys.push((a, vk));
        }
        Captured::Pad(b) => {
            prefs.binds.pads.retain(|(x, k)| *x != a && *k != b);
            prefs.binds.pads.push((a, b));
        }
    }
}

/// Nome da tecla pelo código virtual do Windows.
fn vk_name(vk: u32) -> String {
    let named = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x10 => "Shift",
        0x11 => "Ctrl",
        0x12 => "Alt",
        0x14 => "Caps Lock",
        0x1B => "Esc",
        0x20 => "Espaço",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5D => "Menu",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "'",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "~",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("Tecla {vk}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entrar em "Sistema" e descer até o fim nunca troca de categoria, antes e depois de a
    /// leitura do sistema chegar.
    #[test]
    fn walking_the_system_tab_stays_in_it() {
        std::env::set_var("PRISM_TESTE", "1");
        let status = StatusMonitor::start(std::time::Duration::from_secs(60), std::sync::Arc::new(|| {}));
        let (mut prefs, mut dev) = (Prefs::default(), DeviceStatus::default());
        let mut s = Settings::new("teste");
        s.sync_system(1, system_page::Shared { mic_muted: Some(false), ..Default::default() });
        let press = |s: &mut Settings, a, prefs: &mut Prefs, dev: &mut DeviceStatus| {
            s.action(a, prefs, &status, dev, &[]);
            s.step(1.0 / 60.0, true, prefs);
        };
        for _ in 0..SYSTEM {
            press(&mut s, NavAction::Move(Direction::Down), &mut prefs, &mut dev);
        }
        assert_eq!((s.cat, s.in_nav), (SYSTEM, true));
        for enter in [NavAction::Confirm, NavAction::Move(Direction::Right)] {
            for wait in [0, 3000] {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                s.step(1.0 / 60.0, true, &mut prefs);
                press(&mut s, enter, &mut prefs, &mut dev);
                assert_eq!((s.cat, s.in_nav), (SYSTEM, false), "{enter:?} não entrou");
                for _ in 0..40 {
                    press(&mut s, NavAction::Move(Direction::Down), &mut prefs, &mut dev);
                    assert_eq!((s.cat, s.in_nav), (SYSTEM, false), "desceu para fora na linha {}", s.row);
                }
                while !s.in_nav {
                    press(&mut s, NavAction::Move(Direction::Up), &mut prefs, &mut dev);
                }
                assert_eq!((s.cat, s.in_nav), (SYSTEM, true));
            }
        }
    }
}
