//! Configurações, no visual do canvas (Configurações · Aparência): trilho de categorias em vidro
//! à esquerda e a página à direita. O PC inteiro se ajusta aqui (rede, Bluetooth, som, tela,
//! energia, sistema), além do próprio PrismHub, sem abrir as Configurações do Windows.

use crate::ui::fx;
use prism_library::Game;
use prism_ui::input::{CaptureKind, Captured, NavAction, PadButton};
use prism_ui::motion::Spring;
use prism_ui::Direction;

pub mod net_page;
pub mod system_page;

use super::paint::{alpha, lerp, Font, GlassLook, Painter, Rect, BODY, DISPLAY};
use super::{Hit, Prefs};
use crate::screens::status::cat_mark;
use crate::system::controls;
use crate::system::device::{DeviceInfo, Disk};
use crate::system::radios::{self, RadioWhich, Radios};
use crate::ui::net::Net;
use crate::ui::paint::icon_font;
use net_page::NetPage;
use system_page::{Field, SysCmd, SystemPage};
use crate::system::{DeviceStatus, PowerMode, StatusMonitor};
use crate::update;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const SUB: [f32; 4] = [0.706, 0.706, 0.737, 1.0];
/// Títulos de bloco ("Tamanho da interface"...): quase brancos, para ler bem sobre o vidro escuro.
const TITLE: [f32; 4] = [0.96, 0.96, 0.98, 1.0];

/// Posições no trilho.
pub const NETWORK: usize = 0;
pub const BLUETOOTH: usize = 1;
const SOUND: usize = 2;
const SCREEN: usize = 3;
const ENERGY: usize = 4;
const LOOK: usize = 5;
const LIBRARY: usize = 6;
const CONTROLS: usize = 7;
const SYSTEM: usize = 8;

/// Nome, ícone e o que há na página.
const CATS: [(&str, char, &str); 9] = [
    ("Rede", '\u{E701}', ""),
    ("Bluetooth", '\u{E702}', ""),
    ("Som", '\u{E767}', "Saída, microfone e os sons do PrismHub"),
    ("Tela", '\u{E7F4}', "Imagem, resolução e segunda tela"),
    ("Energia", '\u{E945}', "Desempenho, tempos e desligar"),
    ("Aparência", '\u{E790}', "O PrismHub na sua tela"),
    ("Biblioteca", '\u{E8F1}', "Jogos, capas, celulares e backup"),
    ("Controles", '\u{E7FC}', "Botões, teclas e atalhos"),
    ("Sistema", '\u{E770}', "Atualização, início, data e hora, armazenamento e este PC"),
];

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
    /// Microfone ou luz noturna.
    System(SysCmd),
}

#[derive(Clone, Debug)]
enum Row {
    /// Bloco com legenda, controle segmentado e uma nota embaixo.
    Choice { id: &'static str, title: &'static str, options: Vec<String>, sel: usize, note: String },
    Toggle { id: &'static str, title: &'static str, desc: String, on: bool },
    Slider { id: &'static str, title: &'static str, value: f32 },
    Action { id: &'static str, title: &'static str, desc: String, button: &'static str },
    Info { title: String, value: String },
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
    /// Um valor de um ajuste, com o em uso marcado (saída de som, plano de energia...).
    Pick { field: Field, index: usize, title: String, current: bool },
    /// ‹ valor ›, aplicado quando a pessoa para de mexer.
    Step { field: Field, title: &'static str, desc: String, value: String, prev: bool, next: bool },
    /// Uma rede ou um aparelho: o que fazer com ele e, se já é conhecido, esquecer.
    /// `failed`: a segunda linha é o motivo de a última tentativa não ter dado certo.
    Item { index: usize, glyph: char, name: String, detail: String, failed: bool, action: String, forget: Option<&'static str>, on: bool },
    /// Detalhes da conexão, em duas colunas.
    Details(Vec<(String, String)>),
}

impl Row {
    fn focusable(&self) -> bool {
        !matches!(self, Row::Info { .. } | Row::Disks(_) | Row::Header(_) | Row::Details(_))
    }
    fn is_block(&self) -> bool {
        matches!(self, Row::Choice { .. } | Row::Power { .. } | Row::Header(_))
    }
    /// O que a linha é, para o foco seguir o mesmo item quando a lista muda sozinha.
    fn key(&self) -> String {
        match self {
            Row::Choice { id, .. } | Row::Toggle { id, .. } | Row::Slider { id, .. } | Row::Action { id, .. } => (*id).into(),
            Row::Info { title, .. } => format!("i:{title}"),
            Row::Device { id, .. } => format!("d:{id}"),
            Row::Power { .. } => "power".into(),
            Row::Bind { title, .. } => format!("b:{title}"),
            Row::Disks(_) => "disks".into(),
            Row::Header(t) => format!("h:{t}"),
            Row::Pick { field, index, .. } => format!("p:{field:?}:{index}"),
            Row::Step { field, .. } => format!("s:{field:?}"),
            Row::Item { name, .. } => format!("n:{name}"),
            Row::Details(_) => "details".into(),
        }
    }
}

fn action(id: &'static str, title: &'static str, desc: impl Into<String>, button: &'static str) -> Row {
    Row::Action { id, title, desc: desc.into(), button }
}

fn info(title: &str, value: impl Into<String>) -> Row {
    Row::Info { title: title.into(), value: value.into() }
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

fn usb_mouse_row() -> Row {
    use crate::mouse_driver::State;
    let (desc, button) = match crate::mouse_driver::state() {
        State::None => ("Modo mouse e teclado virtual em todas as janelas, até nas de permissão".into(), "Instalar"),
        State::Ours => ("Instalado: valem em todas as janelas do Windows".into(), "Remover"),
        State::Other => ("Instalado por outro programa: valem em todas as janelas do Windows".into(), "Pronto"),
        State::Downloading => ("Baixando…".into(), "Aguarde"),
        State::Asking => ("Responda ao Windows com um mouse ou teclado comum, só desta vez".into(), "Aguarde"),
        State::Failed(why) => (why, "Instalar"),
    };
    Row::Action { id: "usb_mouse", title: "Mouse e teclado USB", desc, button }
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
    /// Linha em foco pela identidade (`Row::key`).
    row_key: Option<String>,
    /// `None` até a leitura chegar.
    info: Option<DeviceInfo>,
    start_rx: Option<std::sync::mpsc::Receiver<Start>>,
    volume: Option<f32>,
    volume_rx: Option<std::sync::mpsc::Receiver<Option<f32>>>,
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
    /// Rolagem que mostra a linha em foco.
    focus_y: f32,
    press: Spring,
    radios: Radios,
    radios_rx: Option<std::sync::mpsc::Receiver<Radios>>,
    /// Posição (0..2) do destaque da pill de energia: desliza ao trocar de modo.
    power_x: Spring,
    power_init: bool,
    /// Coluna com foco: no remapeamento, 0 = controle e 1 = teclado; numa rede, 1 = esquecer.
    bind_col: usize,
    capture: Option<Capture>,
    /// Backup escolhido, esperando a confirmação (e quantos jogos tem).
    restore: Option<(std::path::PathBuf, usize)>,
    /// Som, tela, energia e sistema.
    pub system: SystemPage,
    /// Rede e Bluetooth.
    net: NetPage,
    /// Troca de página à direita (o `AnimatedContent` das seções do Android).
    swap: fx::Swap,
    /// A página desenhada no quadro anterior e a que está saindo.
    shown: Option<Page>,
    leaving: Option<Page>,
}

/// O lado direito como foi desenhado: quem sai continua na tela com o que mostrava.
struct Page {
    id: String,
    cat: usize,
    rows: Vec<Row>,
    boxes: Vec<(usize, Rect)>,
    sy: f32,
    heading: &'static str,
    sub: String,
}

/// Escala de quem entra ou sai numa troca (`PrismMotion.Scale.ENTER`).
const PAGE_SCALE: f32 = 0.96;

/// O que a aba Sistema mostra e não muda com ela aberta.
struct Start {
    info: DeviceInfo,
    autostart: bool,
    minimized: bool,
}

/// Remapeamento esperando a próxima tecla ou botão (volta sozinho depois de 5 s).
struct Capture {
    action: NavAction,
    kind: CaptureKind,
    left: f32,
}

/// Quanto uma seta rola quando não há mais linha para focar.
const PAGE_STEP: f32 = 160.0;
const CAPTURE_SECS: f32 = 5.0;
/// O maior desfoque que o motor aceita (px da fonte); a pirâmide satura um pouco antes.
const MAX_BLUR: f32 = 240.0;

impl Drop for Settings {
    fn drop(&mut self) {
        self.system.flush();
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
        // Registro, discos e som: um disco dormindo segura a resposta por segundos.
        let (start_tx, start_rx) = std::sync::mpsc::channel();
        let gpu = gpu.to_string();
        let _ = std::thread::Builder::new().name("prismhub-settings-info".into()).spawn(move || {
            let (autostart, minimized) = (controls::autostart_enabled(), controls::autostart_minimized());
            let _ = start_tx.send(Start { info: DeviceInfo::read(&gpu), autostart, minimized });
        });
        let (volume, volume_rx) = controls::volume_later();
        Self {
            phones: Vec::new(),
            forget: None,
            cat: 0,
            in_nav: true,
            close_f: false,
            row: 0,
            row_key: None,
            info: None,
            start_rx: Some(start_rx),
            volume,
            volume_rx: Some(volume_rx),
            brightness: None,
            brightness_rx: Some(rx),
            brightness_ctl: None,
            autostart: false,
            autostart_min: false,
            nav_y: super::PillFade::new(0),
            scroll: Spring::carousel(0.0).with_rest(0.5, 1.0),
            free_y: None,
            max_scroll: 0.0,
            focus_y: 0.0,
            press: Spring::tactile(1.0),
            radios: Radios::default(),
            radios_rx: Some(radios::read()),
            power_x: Spring::carousel(1.0).with_rest(0.002, 0.01),
            power_init: false,
            bind_col: 0,
            capture: None,
            restore: None,
            system: SystemPage::default(),
            net: NetPage::default(),
            swap: fx::Swap::default(),
            shown: None,
            leaving: None,
        }
    }

    fn rows(&self, prefs: &Prefs, dev: &DeviceStatus, games: &[Game]) -> Vec<Row> {
        if let Some(field) = self.system.list_open {
            return self.system.list_rows(field, CATS[self.cat].0);
        }
        match self.cat {
            NETWORK if !self.net.ready(RadioWhich::Wifi) => Vec::new(),
            BLUETOOTH if !self.net.ready(RadioWhich::Bluetooth) => Vec::new(),
            NETWORK => self.net.wifi_rows(&dev.network),
            BLUETOOTH => self.net.bt_rows(&self.system.shared.pads),
            SOUND => {
                let mut v = self.system.sound_rows(self.volume);
                v.push(Row::Choice {
                    id: "sound",
                    title: "Sons do PrismHub",
                    options: prism_cat::sound::Theme::ALL.iter().map(|t| t.label().to_string()).collect(),
                    sel: prism_cat::sound::Theme::ALL.iter().position(|t| *t == prefs.sound).unwrap_or(1),
                    note: prefs.sound.note().to_string(),
                });
                v.push(Row::Slider { id: "sfx_volume", title: "Volume dos sons do PrismHub", value: prefs.sound_volume });
                v
            }
            SCREEN => self.system.screen_rows(self.brightness),
            ENERGY => self.system.energy_rows(dev),
            LOOK => vec![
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
                    id: "saver",
                    title: "Protetor de tela",
                    options: crate::saver::DELAYS.iter().map(|d| d.0.to_string()).collect(),
                    sel: crate::saver::DELAYS.iter().position(|d| d.1 == prefs.saver).unwrap_or(0),
                    note: "Parado na tela inicial. Usa o visual de Privacidade ao transmitir (Luzes, se desligada)".into(),
                },
            ],
            LIBRARY => {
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
                    info("Jogos encontrados", format!("{}", games.len())),
                    info("Fontes de jogos", sources),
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
                v.push(info("Celulares emparelhados", n));
                v.extend(self.phones.iter().map(|(id, name, desc)| Row::Device { id: id.clone(), name: name.clone(), desc: desc.clone() }));
                v
            }
            CONTROLS => vec![
                usb_mouse_row(),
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
                info("Painel PrismHub / configurações", "Esc, Home ou H · Start ou C"),
                info("Editar o visual / buscar", "X no controle ou tecla Menu · Ctrl+F ou F3"),
                info("Adicionar jogos", "Ctrl+N ou Insert"),
                info("Ajuda", "F1"),
            ],
            _ => {
                let Some(i) = &self.info else { return Vec::new() };
                let mut v = vec![Row::Header("PrismHub"), update_row()];
                v.push(Row::Toggle { id: "autostart", title: "Abrir com o Windows", desc: "O PrismHub abre sozinho ao entrar".into(), on: self.autostart });
                if self.autostart {
                    v.push(Row::Toggle { id: "autostart_min", title: "Iniciar minimizado", desc: "Ao ligar o PC, fica só no ícone perto do relógio".into(), on: self.autostart_min });
                }
                v.extend(self.system.clock_rows());
                v.push(Row::Header("Armazenamento"));
                if i.disks.is_empty() {
                    v.push(info("Disco do sistema", i.disk_gb.map_or_else(|| "—".into(), |(free, total)| format!("{free:.0} GB livres de {total:.0} GB"))));
                } else {
                    v.push(Row::Disks(i.disks.clone()));
                }
                v.push(Row::Header("Este PC"));
                v.push(info("Processador", format!("{} · {} threads", i.cpu, i.threads)));
                v.push(info("Placa de vídeo", i.gpu.clone()));
                v.push(info("Memória", format!("{:.0} GB", i.ram_gb.round())));
                v.push(info("Windows", i.windows.clone()));
                v.push(info("PrismHub", format!("v{}", i.app_version)));
                v
            }
        }
    }

    /// Resumo à direita do nome, no trilho.
    fn cat_detail(&self, i: usize, prefs: &Prefs, dev: &DeviceStatus, games: &[Game]) -> String {
        match i {
            NETWORK => dev.network.describe(),
            BLUETOOTH => match self.radios.bluetooth {
                Some(true) => "Ligado".into(),
                Some(false) => "Desligado".into(),
                None => String::new(),
            },
            SOUND => self.volume.map_or_else(String::new, |v| format!("{}%", (v * 100.0).round())),
            SCREEN => self.system.mode_label(),
            ENERGY => dev.battery.map_or_else(String::new, |b| format!("{}%", b.percent)),
            LOOK => format!("{}%", (prefs.ui_scale * 100.0).round()),
            LIBRARY => format!("{} {}", games.len(), if games.len() == 1 { "jogo" } else { "jogos" }),
            CONTROLS => String::new(),
            _ => match update::state() {
                update::State::Available(r) => format!("Nova versão {}", r.version),
                _ => concat!("v", env!("CARGO_PKG_VERSION")).into(),
            },
        }
    }

    /// Linha embaixo do título da página.
    fn subtitle(&self) -> String {
        match self.cat {
            NETWORK | BLUETOOTH => self.net.status(),
            c => CATS[c].2.into(),
        }
    }

    /// Senha ou número de pareamento na tela.
    fn dialog(&self) -> bool {
        self.net.net.pass.is_some() || self.net.net.pin.is_some()
    }

    /// Campo de texto aberto nas configurações.
    pub fn text_field(&mut self) -> Option<&mut Net> {
        self.net.net.pass.is_some().then_some(&mut self.net.net)
    }

    pub fn wants_text(&self) -> bool {
        self.net.net.wants_text()
    }

    /// Foco numa linha escolhida agora.
    fn go(&mut self, row: usize, rows: &[Row]) {
        if row != self.row {
            self.system.flush();
            self.net.armed = None;
        }
        self.row = row;
        self.row_key = rows.get(row).map(Row::key);
        if !matches!(rows.get(row), Some(Row::Bind { .. })) {
            self.bind_col = 0;
        }
    }

    /// A lista mudou sozinha (chegou uma rede, um aparelho saiu): o foco fica no mesmo item ou, se
    /// ele sumiu, no mais perto.
    fn settle(&mut self, rows: &[Row]) {
        if self.in_nav || rows.get(self.row).map(Row::key) == self.row_key {
            return;
        }
        let same = self.row_key.as_ref().and_then(|k| rows.iter().position(|r| r.key() == *k));
        let at = self.row.min(rows.len().saturating_sub(1));
        let near = || (0..=at).rev().chain(at + 1..rows.len()).find(|&i| rows.get(i).is_some_and(Row::focusable));
        match same.or_else(near) {
            Some(r) => {
                self.row = r;
                self.row_key = rows.get(r).map(Row::key);
            }
            None => self.in_nav = true,
        }
        if !matches!(rows.get(self.row), Some(Row::Bind { .. } | Row::Item { forget: Some(_), .. })) {
            self.bind_col = 0;
        }
    }

    pub fn action(&mut self, a: NavAction, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus, games: &[Game]) -> Outcome {
        if self.capture.is_some() {
            return Outcome::Stay; // esperando a tecla ou o botão novo
        }
        let free = self.free_y.take();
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
        if self.net.net.nav_dialog(a) {
            return Outcome::Stay;
        }
        if self.system.list_open.is_some() && !self.in_nav && matches!(a, NavAction::Back | NavAction::Move(Direction::Left)) {
            self.leave_list(prefs, dev, games);
            return Outcome::Stay;
        }
        if a == NavAction::Favorite && matches!(self.cat, NETWORK | BLUETOOTH) {
            self.net.scan();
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
                        self.go(first, &rows);
                    } else if rows.is_empty() {
                        // Ainda lendo: entra mesmo assim, e o `settle` põe o foco quando ela chegar.
                        self.in_nav = false;
                    }
                }
                _ => {}
            }
            return Outcome::Stay;
        }
        let rows = self.rows(prefs, dev, games);
        self.settle(&rows);
        let Some(cur) = rows.get(self.row).cloned() else {
            // Página ainda lendo: só sair funciona.
            self.in_nav |= !rows.is_empty() || matches!(a, NavAction::Back | NavAction::Move(Direction::Left));
            return Outcome::Stay;
        };
        match a {
            // Primeiro volta às categorias; dali, fecha.
            NavAction::Back => {
                self.system.flush();
                self.in_nav = true;
            }
            NavAction::Start => return Outcome::Close,
            NavAction::Options => {
                if let Row::Item { index, .. } = cur {
                    self.net.forget(index);
                }
            }
            NavAction::PagePrev | NavAction::PageNext => {
                let next = a == NavAction::PageNext;
                let (mut at, mut left) = (self.row, 6);
                while left > 0 {
                    let to = if next { (at + 1..rows.len()).find(|&i| rows[i].focusable()) } else { (0..at).rev().find(|&i| rows[i].focusable()) };
                    let Some(to) = to else { break };
                    at = to;
                    left -= 1;
                }
                self.go(at, &rows);
            }
            NavAction::TabPrev | NavAction::TabNext => {
                let next = if a == NavAction::TabNext { (self.cat + 1).min(CATS.len() - 1) } else { self.cat.saturating_sub(1) };
                self.set_cat(next);
                self.in_nav = true;
            }
            // Abaixo da última linha com foco ainda há o que ler: as setas rolam até o fim e voltam.
            NavAction::Move(Direction::Up) if free.is_some_and(|y| y > self.focus_y + 1.0) && !rows[self.row + 1..].iter().any(Row::focusable) => {
                self.free_y = free.map(|y| (y - PAGE_STEP).max(self.focus_y));
            }
            NavAction::Move(Direction::Up) => match rows[..self.row].iter().rposition(Row::focusable) {
                Some(r) => self.go(r, &rows),
                None => self.in_nav = true,
            },
            NavAction::Move(Direction::Down) => {
                if let Some(r) = rows.iter().skip(self.row + 1).position(Row::focusable) {
                    self.go(self.row + r + 1, &rows);
                } else {
                    self.free_y = Some((free.unwrap_or(self.scroll.target) + PAGE_STEP).min(self.max_scroll));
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
                    Row::Step { field, .. } => {
                        crate::sfx::intent(prism_cat::sound::Sfx::Layout);
                        self.system.nudge(field, d);
                    }
                    Row::Item { forget: Some(_), .. } if (self.bind_col == 0) == (d > 0) => {
                        self.net.armed = None;
                        self.bind_col = usize::from(d > 0);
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
                    Row::Pick { field, index, .. } => {
                        // Escolheu na lista: volta para a linha que a abriu.
                        if self.system.pick(field, index) && self.system.list_open.is_some() {
                            self.leave_list(prefs, dev, games);
                        }
                    }
                    Row::Step { .. } => self.system.apply(),
                    Row::Item { index, .. } if self.bind_col == 1 => self.net.forget(index),
                    Row::Item { index, .. } => self.net.net.primary(index),
                    Row::Action { id, .. } => {
                        match id {
                            system_page::BACK => {
                                self.leave_list(prefs, dev, games);
                                return Outcome::Stay;
                            }
                            "net_scan" => {
                                self.net.scan();
                                return Outcome::Stay;
                            }
                            "net_location" => {
                                self.net.net.ask_location();
                                return Outcome::Stay;
                            }
                            _ => {}
                        }
                        if let Some(out) = self.system.action(id) {
                            if self.system.list_open.is_some() {
                                // O foco abre no que está em uso.
                                let rows = self.rows(prefs, dev, games);
                                self.go(rows.iter().position(|r| matches!(r, Row::Pick { current: true, .. })).unwrap_or(0), &rows);
                                self.scroll.snap(0.0);
                            }
                            return out;
                        }
                        match id {
                            "reset_binds" => {
                                prefs.binds = Default::default();
                                return Outcome::PrefsChanged;
                            }
                            "usb_mouse" => crate::mouse_driver::press(),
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
        if self.dialog() {
            if let Hit::SetDialog(what) = hit {
                self.net.net.click_dialog(what);
            }
            return Outcome::Stay;
        }
        let rows = self.rows(prefs, dev, games);
        match hit {
            Hit::SetClose => return Outcome::Close,
            Hit::SetCat(i) => {
                self.set_cat(i);
                self.in_nav = true;
                return Outcome::Stay;
            }
            Hit::SetRow(r) | Hit::SetOption(r, _) | Hit::SetBind(r, _) | Hit::SetSlider(r, ..) => {
                self.in_nav = false;
                // O segundo clique em "Confirmar" é na mesma linha: `go` não o desarma.
                self.go(r, &rows);
            }
            _ => return Outcome::Stay,
        }
        match (hit, &rows.get(self.row)) {
            (Hit::SetRow(_), Some(Row::Toggle { .. } | Row::Action { .. } | Row::Device { .. } | Row::Pick { .. })) => {
                self.action(NavAction::Confirm, prefs, status, dev, games)
            }
            (Hit::SetOption(_, i), Some(Row::Choice { id, .. })) => self.apply_choice(id, i, prefs, status, dev),
            (Hit::SetOption(_, i), Some(Row::Power { .. })) => self.apply_choice("power", i.min(2), prefs, status, dev),
            (Hit::SetOption(_, i), Some(Row::Step { field, .. })) => {
                self.system.nudge(*field, if i == 0 { -1 } else { 1 });
                Outcome::Stay
            }
            (Hit::SetBind(_, col), Some(Row::Item { index, .. })) => {
                self.bind_col = col.min(1);
                if col == 1 {
                    self.net.forget(*index);
                } else {
                    self.net.armed = None;
                    self.net.net.primary(*index);
                }
                Outcome::Stay
            }
            (Hit::SetBind(_, col), Some(Row::Bind { action, .. })) => {
                self.bind_col = col.min(1);
                self.begin_capture(*action);
                Outcome::Stay
            }
            (Hit::SetSlider(_, tx, tw), Some(Row::Slider { id, .. })) => self.apply_slider(id, (x - tx) / tw.max(1.0), prefs),
            _ => Outcome::Stay,
        }
    }

    /// O dedo (ou o mouse apertado) arrasta a página.
    pub fn drag(&mut self, dy: f32) {
        if self.capture.is_some() || self.system.pending.is_some() || self.dialog() {
            return;
        }
        let at = (self.scroll.value - dy).clamp(0.0, self.max_scroll.max(0.0));
        self.scroll.snap(at);
        self.free_y = Some(at);
    }

    /// Roda do mouse: rola as linhas (move o foco), ou as categorias se o foco está nelas.
    pub fn wheel(&mut self, down: bool, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus, games: &[Game]) -> Outcome {
        // A roda só rola o conteúdo (o foco não anda): a categoria inteira fica ao alcance.
        let _ = (status, games);
        if self.capture.is_some() || self.system.pending.is_some() || self.dialog() || self.close_f {
            return Outcome::Stay;
        }
        let step = if down { 130.0 } else { -130.0 };
        let cur = self.free_y.unwrap_or(self.scroll.target);
        self.free_y = Some((cur + step).clamp(0.0, self.max_scroll.max(0.0)));
        let _ = (prefs, dev);
        Outcome::Stay
    }

    /// Abre já numa categoria.
    pub fn with_cat(mut self, cat: usize) -> Self {
        self.set_cat(cat.min(CATS.len() - 1));
        self.nav_y.snap(self.cat);
        self
    }

    /// Foco atual (categoria, linha e se está no trilho): base do som de mover.
    pub fn focus_key(&self) -> (usize, usize, bool, bool, usize, usize) {
        let n = &self.net.net;
        let dialog = n.pass.as_ref().map_or(0, |p| p.focus + 1) + n.pin.as_ref().map_or(0, |p| p.focus + 10);
        (self.cat, self.row, self.in_nav, self.close_f, self.bind_col, dialog)
    }

    pub fn offer_restore(&mut self, path: std::path::PathBuf, games: usize) {
        self.restore = Some((path, games));
    }

    /// Sai da lista aberta com o foco na linha que a abriu.
    fn leave_list(&mut self, prefs: &Prefs, dev: &DeviceStatus, games: &[Game]) {
        let Some(field) = self.system.list_open.take() else { return };
        let rows = self.rows(prefs, dev, games);
        self.go(rows.iter().position(|r| matches!(r, Row::Action { id, .. } if *id == field.row_id())).unwrap_or(0), &rows);
    }

    /// Estado que o app mantém (microfone, luz noturna, controles) e a janela do hub.
    pub fn sync_system(&mut self, hwnd: isize, shared: system_page::Shared) {
        self.system.hwnd = hwnd;
        self.system.shared = shared;
    }

    fn set_cat(&mut self, cat: usize) {
        self.restore = None;
        self.system.list_open = None;
        self.system.armed = None;
        self.system.flush();
        let page = |c: usize| matches!(c, SOUND | SCREEN | ENERGY | SYSTEM);
        // Entre páginas do mesmo retrato não se relê nada.
        let fresh = page(cat) && !page(self.cat);
        self.cat = cat;
        if fresh && self.system.hwnd != 0 {
            self.system.refresh();
        }
        self.free_y = None;
        self.row = 0;
        self.row_key = None;
        self.scroll.set_target(0.0);
    }

    fn apply_choice(&mut self, id: &str, sel: usize, prefs: &mut Prefs, status: &StatusMonitor, dev: &mut DeviceStatus) -> Outcome {
        match id {
            "cover" => {
                prefs.cover = crate::cover::Style::ALL[sel.min(crate::cover::Style::ALL.len() - 1)];
                Outcome::PrefsChanged
            }
            "saver" => {
                prefs.saver = crate::saver::DELAYS[sel.min(crate::saver::DELAYS.len() - 1)].1;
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

    fn apply_toggle(&mut self, id: &str, on: bool, prefs: &mut Prefs) -> Outcome {
        match id {
            "reduced" => prefs.reduced_motion = on,
            "all_together" => prefs.all_together = on,
            "swap_ab" => prefs.swap_confirm = on,
            "fullscreen" => prefs.fullscreen = on,
            "share" => prefs.share_playing = on,
            "wifi" | "bluetooth" => {
                self.net.net.toggle_radio();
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
                controls::volume_to(v);
                self.volume = Some(v);
                self.volume_rx = None;
            }
            "mic_level" => self.system.set_mic_level(v),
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

    pub fn step(&mut self, dt: f32, reduced: bool, prefs: &mut Prefs, dev: &DeviceStatus) -> bool {
        let mut moving = false;
        if let Some(rx) = &self.radios_rx {
            fx::slow_frame();
            if let Ok(r) = rx.try_recv() {
                self.radios = r;
                self.radios_rx = None;
            }
        }
        let which = match self.cat {
            NETWORK => Some(RadioWhich::Wifi),
            BLUETOOTH => Some(RadioWhich::Bluetooth),
            _ => None,
        };
        moving |= self.net.step(which, &dev.network);
        if self.cat == BLUETOOTH && self.net.net.on.is_some() {
            self.radios.bluetooth = self.net.net.on;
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
        if self.cat == CONTROLS && crate::mouse_driver::busy() {
            fx::slow_frame();
        }
        if let Some(rx) = &self.start_rx {
            fx::slow_frame();
            if let Ok(s) = rx.try_recv() {
                (self.info, self.autostart, self.autostart_min) = (Some(s.info), s.autostart, s.minimized);
                self.start_rx = None;
                moving = true;
            }
        }
        if let Some(rx) = &self.volume_rx {
            fx::slow_frame();
            if let Ok(v) = rx.try_recv() {
                self.volume = v;
                self.volume_rx = None;
                moving = true;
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
        // Lê o sistema só com uma página dele aberta.
        if matches!(self.cat, SOUND | SCREEN | ENERGY | SYSTEM) && self.system.hwnd != 0 {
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
        for (i, (name, glyph, _)) in CATS.iter().enumerate() {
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
            icon(p, zc + 4, &format!("set.cati.{i}"), *glyph, s(22.0), [r.x + s(34.0), r.center()[1]], fg);
            p.text(zc + 4, &format!("set.cat.{i}"), name, nf, [r.x + s(62.0), r.center()[1] - l.height * 0.5], fg);
            let d = self.cat_detail(i, prefs, dev, games);
            let df = Font::new(BODY, s(15.0), 500);
            let dl = p.measure(&format!("set.catd.{i}"), &d, df, 0.0);
            let room = r.w - l.width - s(62.0 + 22.0 + 18.0);
            if dl.width > 0.0 && room > s(40.0) {
                let wd = dl.width.min(room);
                p.text_ellipsis(zc + 4, &format!("set.catd.{i}"), &d, df, room, [r.right() - s(22.0) - wd, r.center()[1] - dl.height * 0.5], alpha(fg, 0.7));
            }
        }

        // Conteúdo.
        let main_x = ox + s(520.0);
        // Folga para o botão de fechar não encostar nos blocos ao rolar.
        let main_w = w - main_x - s(124.0);
        let top = s(72.0);
        let bottom = h - s(72.0);
        let rows = self.rows(prefs, dev, games);
        self.settle(&rows);
        // Layout vertical primeiro (para rolar até o item em foco).
        let mut y = top + s(48.0 + 40.0 + if rows.first().is_some_and(Row::is_block) { 58.0 } else { 34.0 });
        let mut boxes: Vec<(usize, Rect)> = Vec::with_capacity(rows.len());
        let mut i = 0;
        while i < rows.len() {
            let row = &rows[i];
            let hgt = match row {
                Row::Choice { .. } => s(13.0 + 16.0 + 68.0 + 16.0 + 26.0),
                Row::Power { .. } => s(13.0 + 16.0 + 68.0 + 12.0 + 24.0),
                Row::Disks(d) => s(20.0 + 74.0 * d.len() as f32),
                Row::Details(d) => s(28.0 + 62.0 * d.len().div_ceil(2) as f32),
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
        if let Some((_, fr)) = boxes.get(self.row).filter(|_| !self.in_nav) {
            self.focus_y = (fr.bottom() + s(24.0) - bottom).max(0.0).max(self.scroll.target.min(fr.y - top - s(122.0)).max(0.0));
        } else {
            self.focus_y = 0.0;
        }
        self.scroll.set_target(self.free_y.map_or(self.focus_y, |y| y.min(self.max_scroll)));
        let heading = self.system.list_open.map_or(CATS[self.cat].0, Field::title);
        let id = format!("{}:{heading}", self.cat);
        if self.shown.as_ref().is_some_and(|old| old.id != id) {
            // A nova nasce no lugar dela: a rolagem da anterior fica com quem sai.
            self.scroll.snap(self.scroll.target);
            self.leaving = self.shown.take();
        }
        let page = Page { sub: self.subtitle(), id, cat: self.cat, rows, boxes, sy: self.scroll.value, heading };
        let mut swap = std::mem::take(&mut self.swap);
        let parts: Vec<fx::Part> = swap.show(&page.id).collect();
        self.swap = swap;
        let leaving = self.leaving.take();
        // Faixas de Z separadas: a escala de uma página não pega os desenhos da outra.
        for part in &parts {
            let k = lerp(PAGE_SCALE, 1.0, part.a);
            if part.id == page.id {
                // A página que esperou uma leitura entra de uma vez, em fade.
                let a = t * part.a * fx::on(("set.body", page.cat), !page.rows.is_empty());
                self.draw_page(p, &page, true, (zc, zc + 9), (main_x, main_w), part.side, k, a, u);
            } else if let Some(old) = leaving.as_ref().filter(|o| o.id == part.id) {
                let hits = p.hits.len();
                self.draw_page(p, old, false, (zc, zc + 3), (main_x, main_w), part.side, k, t * part.a, u);
                p.hits.truncate(hits);
            }
        }
        if parts.len() > 1 {
            self.leaving = leaving;
        }
        self.shown = Some(page);
        if let Some(c) = &self.capture {
            self.draw_capture(p, zc + 30, c.action, c.kind, c.left, prefs, u, t);
        }
        if let Some(pending) = &self.system.pending {
            draw_trial(p, zc + 30, pending, u, t);
        }
        if self.dialog() {
            draw_dialog(p, zc + 30, &self.net.net, u, t);
        }
    }

    /// Título e linhas da página à direita, em `x` com largura `w`, na escala `k` em torno do meio
    /// dela. O vidro dos grupos fica em `zg`, abaixo das duas páginas de uma troca, e o resto em
    /// `z0 + 1..=z0 + 5`. `live` = é a página atual (tem foco); `side` separa os textos das duas.
    fn draw_page(&mut self, p: &mut Painter<'_>, page: &Page, live: bool, (zg, z0): (u32, u32), (main_x, main_w): (f32, f32), side: usize, k: f32, a: f32, u: f32) {
        let s = |v: f32| v * u;
        let (_, h) = p.size();
        let top = s(72.0);
        let Page { rows, boxes, sy, .. } = page;
        let sy = *sy;
        // O vidro é desenhado à parte dos quads, então encolhe aqui; o resto, no fim.
        let pivot = [main_x + main_w * 0.5, h * 0.5];
        let plate = |r: Rect| Rect::new(pivot[0] + (r.x - pivot[0]) * k, pivot[1] + (r.y - pivot[1]) * k, r.w * k, r.h * k);
        p.text(z0 + 1, &format!("set.h1.{side}"), page.heading, Font::new(DISPLAY, s(48.0), 700), [main_x, top - sy], alpha(WHITE, a));
        p.text_ellipsis(z0 + 1, &format!("set.h2.{side}"), &page.sub, Font::new(BODY, s(18.0), 500), main_w, [main_x, top + s(66.0) - sy], [0.9, 0.9, 0.93, a]);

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
                page_glass(p, zg, z0 + 1, group, plate(group), s(28.0), panel_look(u).with_opacity(a));
            }
        }

        for (i, (ri, r)) in boxes.iter().enumerate() {
            let idx = side * 1000 + i;
            let r = Rect::new(r.x, r.y - sy, r.w, r.h);
            if r.bottom() < top || r.y > h {
                continue;
            }
            let focused = live && !self.in_nav && self.row == *ri;
            let zr = z0 + 1;
            // As animações seguem a linha, e não o lugar dela: uma lista que cresce não pisca.
            let key = fx::key((page.cat, rows[*ri].key()));
            // Anel de foco: apaga na linha atual e acende na próxima.
            let fk = fx::on(("set.focus", key), focused);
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
                    page_glass(p, zr, zr + 1, seg, plate(seg), seg.h * 0.5, panel_look(u).with_opacity(a));
                    let mut x = seg.x + s(6.0);
                    for (oi, o) in options.iter().enumerate() {
                        let b = Rect::new(x, seg.y + s(6.0), widths[oi], s(56.0));
                        let on = oi == *sel;
                        p.hit(zr + 3, b, Hit::SetOption(*ri, oi));
                        let k = fx::on(("set.opt", key, oi), on);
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
                Row::Power { sel, note } => self.draw_power(p, zr, idx, r, plate, *sel, note, focused, u, a, *ri),
                Row::Toggle { title, desc, on, .. } => {
                    row_text(p, zr, idx, r, title, desc, 0.82, u, a);
                    let track = Rect::new(r.right() - s(28.0 + 72.0), r.center()[1] - s(20.0), s(72.0), s(40.0));
                    let track = if focused { track.scaled(self.press.value) } else { track };
                    let k = fx::on(("set.sw", key), *on);
                    p.rect(zr, track, s(20.0), fx::mix([1.0, 1.0, 1.0, 0.18 * a], alpha(WHITE, a), k));
                    let knob = Rect::new(track.x + lerp(s(4.0), s(36.0), k), track.y + s(4.0), s(32.0), s(32.0));
                    p.rect(zr + 1, knob, s(16.0), fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], k));
                    if fk > 0.0 {
                        p.stroke(zr + 2, track.outset(s(5.0)), s(25.0), s(3.0), alpha(WHITE, a * fk));
                    }
                }
                Row::Slider { title, value, .. } => {
                    let pct = format!("{}%", (value * 100.0).round() as i32);
                    row_text(p, zr, idx, r, title, &pct, 0.55, u, a);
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
                    row_text(p, zr, idx, r, title, desc, 0.74, u, a);
                    row_button(p, zr, idx, r, button, if focused { self.press.value } else { 1.0 }, fk, u, a);
                }
                Row::Device { name, desc, .. } => {
                    row_text(p, zr, idx, r, name, desc, 0.55, u, a);
                    row_button(p, zr, idx, r, "Esquecer", if focused { self.press.value } else { 1.0 }, fk, u, a);
                }
                Row::Bind { title, pad, key, .. } => {
                    row_text(p, zr, idx, r, title, "", 0.55, u, a);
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
                        let k = fx::on(("set.bind", key, col), on);
                        p.panel(zr, b, s(24.0), [1.0, 1.0, 1.0, lerp(0.1, 0.95, k) * a], s(1.0), [1.0, 1.0, 1.0, 0.24 * a]);
                        p.text_centered(zr + 1, &slot, label, bf, b.center(), fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], k));
                        let kf = Font::new(BODY, s(12.0), 600).caps(0.1);
                        let kl = p.measure(&format!("{slot}.k"), kind, kf, 0.0);
                        p.text(zr + 1, &format!("{slot}.k"), kind, kf, [b.center()[0] - kl.width * 0.5, b.y - s(15.0)], alpha(SUB, a));
                    }
                }
                Row::Disks(list) => {
                    for (di, d) in list.iter().enumerate() {
                        let y = r.y + s(12.0) + di as f32 * s(74.0);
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
                Row::Pick { title, current, .. } => {
                    row_text(p, zr, idx, r, title, "", 0.55, u, a);
                    // Marca de escolha: anel vazio, ou cheio com o visto no que está em uso.
                    let b = Rect::new(r.right() - s(28.0 + 40.0), r.center()[1] - s(20.0), s(40.0), s(40.0));
                    let b = if focused { b.scaled(self.press.value) } else { b };
                    let k = fx::on(("set.pick", key), *current);
                    p.stroke(zr, b, b.h * 0.5, s(2.0), [1.0, 1.0, 1.0, 0.4 * a]);
                    if k > 0.0 {
                        p.rect(zr + 1, b, b.h * 0.5, alpha(WHITE, a * k));
                        icon(p, zr + 2, &format!("set.r{idx}.c"), '\u{E73E}', s(20.0), b.center(), [0.0, 0.0, 0.0, a * k]);
                    }
                    focus_row(p, zr, r, fk, u, a);
                }
                Row::Step { title, desc, value, prev, next, .. } => {
                    row_text(p, zr, idx, r, title, desc, 0.55, u, a);
                    let right = r.right() - s(28.0);
                    let pill = Rect::new(right - s(300.0), r.center()[1] - s(26.0), s(300.0), s(52.0));
                    p.panel(zr, pill, s(26.0), [1.0, 1.0, 1.0, lerp(0.08, 0.2, fk) * a], s(1.0), [1.0, 1.0, 1.0, 0.22 * a]);
                    for (side, (glyph, open)) in [('\u{E76B}', *prev), ('\u{E76C}', *next)].into_iter().enumerate() {
                        let b = Rect::new(if side == 0 { pill.x } else { pill.right() - s(56.0) }, pill.y, s(56.0), pill.h);
                        icon(p, zr + 1, &format!("set.r{idx}.s{side}"), glyph, s(18.0), b.center(), [1.0, 1.0, 1.0, a * if open { 1.0 } else { 0.25 }]);
                        if open {
                            p.hit(zr + 3, b, Hit::SetOption(*ri, side));
                        }
                    }
                    p.text_centered(zr + 1, &format!("set.r{idx}.v"), value, Font::new(DISPLAY, s(20.0), 600), pill.center(), alpha(WHITE, a));
                    if fk > 0.0 {
                        p.stroke(zr + 2, pill.outset(s(5.0)), s(31.0), s(3.0), alpha(WHITE, a * fk));
                    }
                }
                Row::Item { glyph, name, detail, failed, action, forget, on, .. } => {
                    let c = [r.x + s(28.0 + 26.0), r.center()[1]];
                    let disc = Rect::new(c[0] - s(26.0), c[1] - s(26.0), s(52.0), s(52.0));
                    let k = fx::on(("set.item", key), *on);
                    p.rect(zr, disc, s(26.0), [1.0, 1.0, 1.0, lerp(0.1, 1.0, k) * a]);
                    icon(p, zr + 1, &format!("set.r{idx}.g"), *glyph, s(24.0), c, fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], k));
                    let bf = Font::new(DISPLAY, s(18.0), 600);
                    let mut x = r.right() - s(28.0);
                    // Da direita para a esquerda: esquecer, depois a ação principal.
                    let buttons = [(1usize, *forget), (0, Some(action.as_str()))];
                    for (col, label) in buttons.into_iter().filter_map(|(c, l)| l.map(|l| (c, l))) {
                        let slot = format!("set.r{idx}.b{col}");
                        let wd = p.measure(&slot, label, bf, 0.0).width + s(48.0);
                        let b = Rect::new(x - wd, r.center()[1] - s(24.0), wd, s(48.0));
                        x = b.x - s(12.0);
                        let lit = focused && self.bind_col == col;
                        let k = fx::on(("set.itemb", key, col), lit);
                        let b = if lit { b.scaled(self.press.value) } else { b };
                        p.panel(zr, b, s(24.0), [1.0, 1.0, 1.0, lerp(0.08, 0.95, k) * a], s(1.0), [1.0, 1.0, 1.0, 0.22 * a]);
                        p.text_centered(zr + 1, &slot, label, bf, b.center(), fx::mix(alpha(WHITE, a), [0.0, 0.0, 0.0, a], k));
                        p.hit(zr + 3, b, Hit::SetBind(*ri, col));
                    }
                    let tx = disc.right() + s(20.0);
                    let room = (x - tx - s(12.0)).max(s(40.0));
                    let (tf, df) = (Font::new(DISPLAY, s(22.0), 600), Font::new(BODY, s(16.0), 400));
                    let tl = p.measure(&format!("set.r{idx}.t"), name, tf, 0.0);
                    let dl = p.measure(&format!("set.r{idx}.d"), detail, df, 0.0);
                    let y = r.center()[1] - (tl.height + s(4.0) + dl.height) * 0.5;
                    p.text_ellipsis(zr, &format!("set.r{idx}.t"), name, tf, room, [tx, y], alpha(WHITE, a));
                    // Conectando, conectado, o motivo da falha: a linha troca animada.
                    for part in fx::text(("set.item.d", key), detail) {
                        let slot = format!("set.r{idx}.d{}", part.side);
                        let color = if *failed { crate::ui::paint::WARN } else { SUB };
                        p.text_ellipsis(zr, &slot, &part.id, df, room, [tx, y + tl.height + s(4.0)], alpha(color, a * part.a));
                    }
                }
                Row::Details(list) => {
                    let cw = (r.w - s(56.0 + 24.0)) * 0.5;
                    let (lf, vf) = (Font::new(BODY, s(14.0), 500), Font::new(DISPLAY, s(18.0), 600));
                    for (di, (label, value)) in list.iter().enumerate() {
                        let x = r.x + s(28.0) + (di % 2) as f32 * (cw + s(24.0));
                        let y = r.y + s(16.0) + (di / 2) as f32 * s(62.0);
                        p.text(zr, &format!("set.r{idx}.dk{di}"), label, lf, [x, y], alpha(SUB, a));
                        p.text_ellipsis(zr, &format!("set.r{idx}.dv{di}"), value, vf, cw, [x, y + s(21.0)], alpha(WHITE, a));
                    }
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
                p.rect(zr, Rect::new(r.x + s(28.0), r.bottom() - s(1.0), r.w - s(56.0), s(1.0)), 0.0, [1.0, 1.0, 1.0, 0.1 * a]);
            }
        }
        // Como o `graphicsLayer` do Compose: texto e formas encolhem juntos, sem refazer layout.
        if k < 1.0 {
            let px = p.k;
            let area = [(main_x - s(20.0)) * px, -h * px, (main_w + s(40.0)) * px, 3.0 * h * px];
            p.canvas_at(z0).press(area, (z0 + 1, z0 + 6), h * px, k, 0.0);
        }
    }

    fn draw_power(&mut self, p: &mut Painter<'_>, zr: u32, idx: usize, r: Rect, plate: impl Fn(Rect) -> Rect, sel: usize, note: &str, focused: bool, u: f32, a: f32, ri: usize) {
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
        page_glass(p, zr, zr + 1, seg, plate(seg), seg.h * 0.5, panel_look(u).with_opacity(a));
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
        let fk = fx::on(("set.focus", self.cat, "power"), focused);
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

/// Vidro de uma página em troca: a placa vai já encolhida (`plate`), e a borda fica em `r`, para
/// encolher junto com os outros quads.
fn page_glass(p: &mut Painter<'_>, z: u32, edge_z: u32, r: Rect, plate: Rect, radius: f32, look: GlassLook) {
    p.glass(z, plate, radius, GlassLook { edge: 0.0, ..look });
    p.stroke(edge_z, r, radius, 1.0, [1.0, 1.0, 1.0, look.edge * look.opacity]);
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

/// Ícone da fonte do Windows, centrado em `c`.
fn icon(p: &mut Painter<'_>, z: u32, slot: &str, glyph: char, size: f32, c: [f32; 2], color: [f32; 4]) {
    let mut buf = [0u8; 4];
    p.text_centered(z, slot, glyph.encode_utf8(&mut buf), Font::new(icon_font(), size, 400), c, color);
}

/// Anel de foco da linha inteira (escolhas sem botão próprio).
fn focus_row(p: &mut Painter<'_>, z: u32, r: Rect, fk: f32, u: f32, a: f32) {
    if fk > 0.0 {
        let b = Rect::new(r.x + 10.0 * u, r.y + 8.0 * u, r.w - 20.0 * u, r.h - 16.0 * u);
        p.rect(z, b, 20.0 * u, [1.0, 1.0, 1.0, 0.1 * a * fk]);
        p.stroke(z + 2, b, 20.0 * u, 3.0 * u, [1.0, 1.0, 1.0, a * fk]);
    }
}

fn row_text(p: &mut Painter<'_>, z: u32, idx: usize, r: Rect, title: &str, desc: &str, room: f32, u: f32, a: f32) {
    let s = |v: f32| v * u;
    let tf = Font::new(DISPLAY, s(22.0), 600);
    let df = Font::new(BODY, s(16.0), 400);
    let tl = p.measure(&format!("set.r{idx}.t"), title, tf, 0.0);
    let dl = p.measure(&format!("set.r{idx}.d"), desc, df, 0.0);
    // Sem descrição o título fica no meio, alinhado com o botão.
    let total = if desc.is_empty() { tl.height } else { tl.height + s(4.0) + dl.height };
    let y = r.center()[1] - total * 0.5;
    p.text(z, &format!("set.r{idx}.t"), title, tf, [r.x + s(28.0), y], alpha(WHITE, a));
    p.text_ellipsis(z, &format!("set.r{idx}.d"), desc, df, r.w * room, [r.x + s(28.0), y + tl.height + s(4.0)], alpha(SUB, a));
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

/// Botões lado a lado de um aviso; `focus` diz qual está aceso.
fn dialog_buttons(p: &mut Painter<'_>, z: u32, area: Rect, labels: [(&str, u8); 2], focus: Option<usize>, u: f32, t: f32) {
    let s = |v: f32| v * u;
    let bw = (area.w - s(16.0)) * 0.5;
    for (i, (label, what)) in labels.into_iter().enumerate() {
        let b = Rect::new(area.x + i as f32 * (bw + s(16.0)), area.y, bw, area.h);
        let k = fx::on(("set.dlg", i), focus == Some(i));
        p.panel(z, b, b.h * 0.5, [1.0, 1.0, 1.0, lerp(0.08, 0.95, k) * t], s(1.0), [1.0, 1.0, 1.0, 0.22 * t]);
        p.text_centered(z + 1, &format!("set.dlg.{i}"), label, Font::new(DISPLAY, s(20.0), 700), b.center(), fx::mix(alpha(WHITE, t), [0.0, 0.0, 0.0, t], k));
        p.hit(z + 2, b, Hit::SetDialog(what));
    }
}

/// Senha da rede ou número do pareamento. Fica no alto: o teclado virtual abre embaixo.
fn draw_dialog(p: &mut Painter<'_>, z: u32, net: &Net, u: f32, t: f32) {
    use crate::ui::net::dialog;
    let s = |v: f32| v * u;
    let (w, h) = p.size();
    p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.5 * t]);
    p.hit(z + 1, Rect::new(0.0, 0.0, w, h), Hit::Block);
    let box_ = Rect::new(w * 0.5 - s(340.0), h * 0.12, s(680.0), s(330.0));
    p.glass(z + 2, box_, s(32.0), panel_look(u).with_opacity(t));
    let inner = Rect::new(box_.x + s(40.0), box_.y + s(40.0), box_.w - s(80.0), box_.h - s(80.0));
    let buttons = Rect::new(inner.x, inner.bottom() - s(64.0), inner.w, s(64.0));
    let title = Font::new(DISPLAY, s(28.0), 700);
    if let Some(pin) = &net.pin {
        p.text_centered(z + 3, "set.dlg.t", "O aparelho mostra este número?", title, [box_.center()[0], inner.y + s(16.0)], alpha(WHITE, t));
        p.text_centered(z + 3, "set.dlg.n", &pin.number, Font::new(DISPLAY, s(60.0), 700), [box_.center()[0], inner.y + s(100.0)], alpha(WHITE, t));
        dialog_buttons(p, z + 3, buttons, [("É o mesmo", dialog::ACCEPT), ("Cancelar", dialog::CANCEL)], Some(pin.focus), u, t);
    } else if let Some(pw) = &net.pass {
        p.text_ellipsis(z + 3, "set.dlg.t", &format!("Senha de {}", pw.net.ssid), title, inner.w, [inner.x, inner.y], alpha(WHITE, t));
        let field = Rect::new(inner.x, inner.y + s(56.0), inner.w, s(68.0));
        let on = fx::on("set.dlg.field", pw.focus == 0);
        p.panel(z + 3, field, s(20.0), [1.0, 1.0, 1.0, 0.08 * t], s(2.0), [1.0, 1.0, 1.0, lerp(0.18, 0.9, on) * t]);
        p.hit(z + 4, field, Hit::SetDialog(dialog::FIELD));
        let shown = if pw.show { pw.text.clone() } else { "•".repeat(pw.text.chars().count()) };
        let (shown, color) = if shown.is_empty() { ("Digite a senha".to_string(), alpha(SUB, t)) } else { (format!("{shown}|"), alpha(WHITE, t)) };
        let vf = Font::new(BODY, s(22.0), 500);
        let l = p.measure("set.dlg.v", &shown, vf, 0.0);
        p.text_ellipsis(z + 4, "set.dlg.v", &shown, vf, field.w - s(100.0), [field.x + s(24.0), field.center()[1] - l.height * 0.5], color);
        let eye = Rect::new(field.right() - s(60.0), field.center()[1] - s(24.0), s(48.0), s(48.0));
        icon(p, z + 4, "set.dlg.eye", if pw.show { '\u{ED1A}' } else { '\u{E7B3}' }, s(22.0), eye.center(), alpha(WHITE, t));
        p.hit(z + 6, eye, Hit::SetDialog(dialog::EYE));
        // No teclado essa tecla é letra da senha: ali quem mostra é o olho.
        let note = match net.message.as_str() {
            "" if prism_ui::input::pad_in_use() => format!("{} mostra a senha", prism_ui::input::hint(NavAction::Favorite)),
            m => m.to_string(),
        };
        p.text_ellipsis(z + 3, "set.dlg.m", &note, Font::new(BODY, s(16.0), 500), inner.w, [inner.x, field.bottom() + s(14.0)], alpha(SUB, t));
        dialog_buttons(p, z + 3, buttons, [("Conectar", dialog::ACCEPT), ("Cancelar", dialog::CANCEL)], pw.focus.checked_sub(1), u, t);
    }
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

    /// Entrar em cada página, descer até o fim e subir nunca troca de categoria, antes e depois de
    /// as leituras chegarem, e B volta às categorias.
    #[test]
    fn walking_every_page_stays_in_it() {
        std::env::set_var("PRISM_TESTE", "1");
        let status = StatusMonitor::start(std::time::Duration::from_secs(60), std::sync::Arc::new(|| {}));
        let (mut prefs, mut dev) = (Prefs::default(), DeviceStatus::default());
        let mut s = Settings::new("teste");
        s.sync_system(1, system_page::Shared { mic_muted: Some(false), pads: vec!["Controle".into()], ..Default::default() });
        let press = |s: &mut Settings, a, prefs: &mut Prefs, dev: &mut DeviceStatus| {
            s.action(a, prefs, &status, dev, &[]);
            s.step(1.0 / 60.0, true, prefs, dev);
        };
        for cat in 0..CATS.len() {
            assert_eq!((s.cat, s.in_nav), (cat, true));
            for wait in [0, 1500] {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                s.step(1.0 / 60.0, true, &mut prefs, &dev);
                press(&mut s, NavAction::Move(Direction::Right), &mut prefs, &mut dev);
                assert!(!s.rows(&prefs, &dev, &[]).iter().any(Row::focusable) || !s.in_nav, "{} não entrou", CATS[cat].0);
                for _ in 0..40 {
                    press(&mut s, NavAction::Move(Direction::Down), &mut prefs, &mut dev);
                    assert_eq!(s.cat, cat, "desceu para fora na linha {}", s.row);
                    if s.in_nav {
                        break;
                    }
                }
                if !s.in_nav {
                    press(&mut s, NavAction::Back, &mut prefs, &mut dev);
                }
                assert_eq!((s.cat, s.in_nav), (cat, true));
            }
            press(&mut s, NavAction::Move(Direction::Down), &mut prefs, &mut dev);
        }
    }

    /// A lista muda sozinha: o foco continua na mesma rede, não na mesma posição.
    #[test]
    fn focus_follows_the_same_item() {
        let item = |name: &str| Row::Item { index: 0, glyph: ' ', name: name.into(), detail: String::new(), failed: false, action: "Conectar".into(), forget: None, on: false };
        let mut s = Settings::new("teste");
        s.in_nav = false;
        let rows = [Row::Header("Redes"), item("Casa"), item("Loja")];
        s.go(2, &rows);
        s.settle(&[Row::Header("Redes"), item("Loja"), item("Nova"), item("Casa")]);
        assert_eq!(s.row, 1);
        // Sumiu: fica no mais perto que aceita foco.
        s.settle(&[Row::Header("Redes"), item("Casa")]);
        assert_eq!((s.row, s.in_nav), (1, false));
        s.settle(&[Row::Header("Redes")]);
        assert!(s.in_nav);
    }
}
