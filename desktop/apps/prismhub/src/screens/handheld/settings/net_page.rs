//! As páginas Rede e Bluetooth das configurações: o mesmo modelo do menu rápido (`ui::net`), com
//! os detalhes da conexão. Só lê com a página aberta, e nada roda no quadro.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use super::Row;
use crate::system::network::{self, Adapter, Connection, NetworkStatus};
use crate::system::radios::RadioWhich;
use crate::system::wlan::{self, Link};
use crate::ui::net::{Item, Net};

/// Quem só passa pela aba não dispara leitura nenhuma.
const LINGER: Duration = Duration::from_millis(350);

struct Info {
    /// `None` = só as placas foram relidas; a conexão Wi-Fi continua a que estava.
    link: Option<Option<Link>>,
    adapters: Vec<Adapter>,
}

pub struct NetPage {
    /// O rádio da página aberta.
    pub net: Net,
    /// O da outra página, com o que ela mostrava.
    other: Net,
    /// Páginas (Wi-Fi, Bluetooth) que já leram tudo uma vez e aparecem prontas.
    ready: [bool; 2],
    /// Os detalhes da conexão já chegaram.
    detailed: bool,
    link: Option<Link>,
    adapters: Vec<Adapter>,
    rx: Option<Receiver<Info>>,
    /// Quando a aba atual ficou em foco.
    since: Option<(RadioWhich, Instant)>,
    seen: u32,
    status: NetworkStatus,
    /// Rede ou aparelho esperando o segundo aperto em "Esquecer".
    pub armed: Option<String>,
}

fn row(items: &mut Vec<(String, String)>, label: &str, value: impl Into<String>) {
    let value = value.into();
    if !value.is_empty() {
        items.push((label.into(), value));
    }
}

fn speed(mbps: u64) -> String {
    match mbps {
        0 => String::new(),
        m if m >= 1000 && m % 1000 == 0 => format!("{} Gbps", m / 1000),
        m if m >= 1000 => format!("{:.1} Gbps", m as f32 / 1000.0).replace('.', ","),
        m => format!("{m} Mbps"),
    }
}

/// `signal`: o mesmo número do cartão da rede conectada (a lista e os detalhes são lidos à parte).
fn details(a: &Adapter, link: Option<&Link>, signal: Option<u8>, internet: bool) -> Row {
    let mut v = Vec::new();
    row(&mut v, "Internet", if internet { "Com acesso" } else { "Sem acesso" });
    if let Some(l) = link.filter(|_| a.wifi) {
        row(&mut v, "Sinal", format!("{}%", signal.unwrap_or(l.signal)));
        row(&mut v, "Rádio", l.radio.clone());
        row(&mut v, "Velocidade", format!("{} ↓  {} ↑ Mbps", l.rates.0, l.rates.1));
        row(&mut v, "Segurança", l.security.clone());
    } else {
        row(&mut v, "Velocidade", speed(a.speed));
    }
    row(&mut v, "Endereço IP", a.ipv4.clone());
    row(&mut v, "Origem do IP", if a.automatic { "Automático (DHCP)" } else { "Fixo" });
    row(&mut v, "Roteador", a.gateway.clone());
    row(&mut v, "DNS", a.dns.clone());
    row(&mut v, "IPv6", a.ipv6.clone());
    row(&mut v, "Endereço físico", a.mac.clone());
    if let Some(l) = link.filter(|_| a.wifi) {
        row(&mut v, "Ponto de acesso", l.bssid.clone());
    }
    row(&mut v, "Placa", a.name.clone());
    Row::Details(v)
}

impl Default for NetPage {
    fn default() -> Self {
        Self {
            net: Net::new(RadioWhich::Wifi),
            other: Net::new(RadioWhich::Bluetooth),
            ready: [false; 2],
            detailed: false,
            link: None,
            adapters: Vec::new(),
            rx: None,
            since: None,
            seen: 0,
            status: NetworkStatus::default(),
            armed: None,
        }
    }
}

impl NetPage {
    /// A página tem o que mostrar: ela entra inteira, em vez de se montar aos pedaços.
    pub fn ready(&self, which: RadioWhich) -> bool {
        self.net.which == which && self.ready[usize::from(which == RadioWhich::Bluetooth)]
    }

    /// Chamado a cada quadro com a aba em foco (`None` = outra aba). `true` = redesenhar.
    pub fn step(&mut self, want: Option<RadioWhich>, status: &NetworkStatus) -> bool {
        let Some(which) = want else {
            if self.net.is_open() {
                self.net.close();
            }
            self.since = None;
            self.armed = None;
            return false;
        };
        if self.since.is_none_or(|(w, _)| w != which) {
            self.net.close();
            if self.net.which != which {
                std::mem::swap(&mut self.net, &mut self.other);
            }
            self.since = Some((which, Instant::now()));
        }
        let mut moving = false;
        if !self.net.is_open() {
            if self.since.is_some_and(|(_, t)| t.elapsed() < LINGER) {
                crate::ui::fx::slow_frame();
                return false;
            }
            self.net.resume();
            self.seen = self.net.changes;
            if which == RadioWhich::Wifi {
                self.read(true);
            }
            moving = true;
        }
        moving |= self.net.tick();
        if which == RadioWhich::Wifi {
            if self.net.changes != self.seen {
                self.seen = self.net.changes;
                self.read(true);
            } else if self.status != *status && self.rx.is_none() {
                // Caiu, voltou ou trocou de placa: os endereços mudam junto.
                let moved = std::mem::discriminant(&self.status.connection) != std::mem::discriminant(&status.connection)
                    || self.status.ssid != status.ssid;
                self.status = status.clone();
                if moved {
                    self.read(false);
                }
            }
        }
        if let Some(rx) = &self.rx {
            crate::ui::fx::slow_frame();
            match rx.try_recv() {
                Ok(i) => {
                    moving = true;
                    self.rx = None;
                    self.detailed = true;
                    self.adapters = i.adapters;
                    if let Some(l) = i.link {
                        self.link = l;
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    moving = true;
                    self.rx = None;
                    self.detailed = true;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        self.ready[usize::from(which == RadioWhich::Bluetooth)] |= self.net.loaded && self.net.asked_radio && (self.detailed || which == RadioWhich::Bluetooth);
        moving
    }

    fn read(&mut self, wifi: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-net-info".into()).spawn(move || {
            let _ = tx.send(Info { link: wifi.then(wlan::link), adapters: network::adapters() });
        });
        self.rx = Some(rx);
    }

    /// Procura redes ou aparelhos e relê os detalhes.
    pub fn scan(&mut self) {
        if self.net.is_open() {
            self.net.reload(true);
            if self.net.which == RadioWhich::Wifi {
                self.read(true);
            }
        }
    }

    /// O que a página diz embaixo do título.
    pub fn status(&self) -> String {
        let wifi = self.net.which == RadioWhich::Wifi;
        if !self.ready(self.net.which) {
            if wifi { "Lendo a rede…".into() } else { "Lendo o Bluetooth…".into() }
        } else if self.net.on.is_none() && self.net.busy.is_none() && self.net.message.is_empty() {
            if wifi { "Este PC não tem Wi-Fi, ou ele está desativado".into() } else { "Este PC não tem Bluetooth, ou ele está desativado".into() }
        } else {
            self.net.status()
        }
    }

    fn item(&self, i: usize) -> Row {
        let it = &self.net.items[i];
        let name = it.name().to_string();
        let busy = self.net.busy.as_ref().filter(|(n, _)| *n == name).map(|(_, verb)| format!("{verb}…"));
        let forget = it.known().then(|| match (self.armed.as_ref() == Some(&name), it) {
            (true, _) => "Confirmar",
            (false, Item::Net(_)) => "Esquecer",
            (false, Item::Dev(_)) => "Remover",
        });
        let why = self.net.failure(&name);
        let failed = why.is_some();
        let detail = why.map_or_else(|| it.detail(), str::to_string);
        Row::Item { index: i, glyph: it.glyph(), detail, failed, action: busy.unwrap_or_else(|| it.action().into()), forget, on: it.connected(), name }
    }

    fn items(&self, keep: impl Fn(&Item) -> bool) -> Vec<Row> {
        (0..self.net.items.len()).filter(|&i| keep(&self.net.items[i])).map(|i| self.item(i)).collect()
    }

    pub(super) fn wifi_rows(&self, status: &NetworkStatus) -> Vec<Row> {
        let mut v = Vec::new();
        if let Some(on) = self.net.on {
            v.push(Row::Toggle { id: "wifi", title: "Wi-Fi", desc: "Liga e desliga o rádio".into(), on });
        }
        let wifi = self.adapters.iter().find(|a| a.wifi);
        let mut current = self.items(Item::connected);
        // Com a lista fechada pela localização, a conexão ainda aparece pelo que o sistema diz.
        if current.is_empty() {
            if let (Some(ssid), Connection::Wifi { signal }) = (&status.ssid, status.connection) {
                if self.net.on == Some(true) && self.net.busy.is_none() {
                    current.push(Row::Info { title: ssid.clone(), value: format!("Conectado · {signal}%") });
                }
            }
        }
        if !current.is_empty() {
            v.push(Row::Header("Conexão Wi-Fi"));
            v.append(&mut current);
        }
        if self.net.on == Some(true) {
            let near = self.items(|i| !i.connected());
            v.push(Row::Header(if self.net.needs_location { "Redes salvas" } else { "Redes por perto" }));
            if self.net.needs_location {
                v.push(super::action(
                    "net_location",
                    "Ver as redes por perto",
                    "O Windows pede a sua permissão de localização para listar as redes",
                    "Permitir",
                ));
            }
            let looking = self.net.searching();
            v.push(super::action("net_scan", "Procurar redes", "Atualiza a lista e o sinal", if looking { "Procurando…" } else { "Procurar" }));
            v.extend(near);
        }
        let signal = self.net.items.iter().find_map(|i| match i {
            Item::Net(n) if n.connected => n.signal,
            _ => None,
        });
        // Os endereços ficam depois das redes: a lista é o que se procura primeiro.
        for a in wifi.into_iter().chain(self.adapters.iter().filter(|a| !a.wifi)) {
            v.push(Row::Header(if a.wifi { "Detalhes do Wi-Fi" } else { "Detalhes do cabo" }));
            v.push(details(a, self.link.as_ref(), signal, status.internet));
        }
        if self.net.on.is_none() {
            if v.is_empty() {
                v.push(Row::Info { title: "Conexão".into(), value: status.describe() });
            }
            v.push(Row::Header("Verificar"));
            v.push(super::action("net_scan", "Ler a rede de novo", "Confere a placa, o cabo e os endereços", "Atualizar"));
        }
        v
    }

    pub(super) fn bt_rows(&self, pads: &[String]) -> Vec<Row> {
        let mut v = Vec::new();
        if let Some(on) = self.net.on {
            v.push(Row::Toggle { id: "bluetooth", title: "Bluetooth", desc: "Controles, fones, teclados e celulares".into(), on });
        }
        if self.net.on == Some(true) {
            let mine = self.items(Item::known);
            if !mine.is_empty() {
                v.push(Row::Header("Seus aparelhos"));
                v.extend(mine);
            }
            v.push(Row::Header("Adicionar aparelho"));
            let looking = self.net.discovering();
            v.push(super::action(
                "net_scan",
                "Procurar aparelhos",
                "Deixe o aparelho em modo de pareamento e por perto",
                if looking { "Procurando…" } else { "Procurar" },
            ));
            v.extend(self.items(|i| !i.known()));
        }
        if self.net.on.is_none() {
            v.push(super::action("net_scan", "Procurar de novo", "Confere se há um adaptador Bluetooth", "Atualizar"));
        }
        v.push(Row::Header("Controles ligados agora"));
        if pads.is_empty() {
            v.push(Row::Info { title: "Nenhum controle".into(), value: "Por cabo, Bluetooth ou receptor".into() });
        }
        v.extend(pads.iter().map(|n| Row::Info { title: n.clone(), value: "Conectado".into() }));
        v
    }

    /// Esquecer pede dois apertos.
    pub fn forget(&mut self, i: usize) {
        let Some(it) = self.net.items.get(i).filter(|i| i.known()) else { return };
        let name = it.name().to_string();
        if self.armed.as_ref() == Some(&name) {
            self.armed = None;
            self.net.forget(i);
        } else {
            self.armed = Some(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::wlan::{Network, Security};

    fn net(ssid: &str, connected: bool, saved: bool) -> Item {
        Item::Net(Network { ssid: ssid.into(), signal: Some(70), security: Security::Wpa2, connected, profile: saved.then(|| ssid.into()) })
    }

    #[test]
    fn wifi_page_splits_current_and_near() {
        let mut p = NetPage::default();
        p.net.on = Some(true);
        p.net.items = vec![net("Casa", true, true), net("Vizinho", false, false)];
        p.adapters = vec![Adapter { wifi: true, ipv4: "192.168.0.10".into(), ..Default::default() }];
        let rows = p.wifi_rows(&NetworkStatus::default());
        let at = |n: &str| rows.iter().position(|r| matches!(r, Row::Item { name, .. } if name == n)).unwrap();
        let near = rows.iter().position(|r| matches!(r, Row::Header("Redes por perto"))).unwrap();
        assert!(at("Casa") < near && near < at("Vizinho"));
        assert!(matches!(&rows[at("Casa")], Row::Item { action, forget: Some("Esquecer"), .. } if action == "Desconectar"));
        assert!(matches!(&rows[at("Vizinho")], Row::Item { action, forget: None, .. } if action == "Conectar"));
        assert!(rows.iter().any(|r| matches!(r, Row::Details(d) if d.iter().any(|(_, v)| v == "192.168.0.10"))));
    }

    #[test]
    fn forgetting_asks_twice() {
        let mut p = NetPage::default();
        p.net.items = vec![net("Casa", false, true)];
        p.forget(0);
        assert!(p.armed.is_some() && p.net.busy.is_none());
        assert!(matches!(p.item(0), Row::Item { forget: Some("Confirmar"), .. }));
    }

    #[test]
    fn speeds_read_well() {
        assert_eq!((speed(100), speed(1000), speed(2500), speed(0)), ("100 Mbps".into(), "1 Gbps".into(), "2,5 Gbps".into(), String::new()));
    }
}
