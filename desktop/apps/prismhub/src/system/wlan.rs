//! Redes Wi-Fi à vista: listar, conectar (com senha nova ou perfil salvo), desconectar e
//! esquecer, pela API de Wlan do Windows. As chamadas bloqueiam; rodam numa thread e o resultado
//! volta por canal.

use std::ffi::c_void;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};
use windows::Devices::WiFi::{WiFiAccessStatus, WiFiAdapter};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_infrastructure, wlan_connection_mode_profile, wlan_interface_state_connected,
    wlan_intf_opcode_channel_number, wlan_intf_opcode_current_connection, WlanCloseHandle, WlanConnect,
    WlanDeleteProfile, WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanGetNetworkBssList, WlanGetProfile, WlanGetProfileList, WlanOpenHandle, WlanQueryInterface, WlanScan,
    WlanSetProfile, DOT11_AUTH_ALGORITHM, WLAN_AVAILABLE_NETWORK_LIST, WLAN_BSS_LIST, WLAN_CONNECTION_ATTRIBUTES,
    WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST, WLAN_PROFILE_INFO_LIST,
};

const CONNECTED: u32 = 1;
const HAS_PROFILE: u32 = 2;
const ACCESS_DENIED: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Open,
    Wpa2,
    Wpa3,
    /// Empresarial, WEP e outros.
    Other,
}

impl Security {
    pub fn label(self) -> &'static str {
        match self {
            Security::Open => "Aberta",
            Security::Wpa2 => "WPA2",
            Security::Wpa3 => "WPA3",
            Security::Other => "Protegida",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// 0..=100. `None` = salva, mas o Windows não diz se está por perto.
    pub signal: Option<u8>,
    pub security: Security,
    pub connected: bool,
    /// Já há um perfil salvo no Windows (conecta sem pedir senha).
    pub profile: Option<String>,
}

#[derive(Debug)]
pub enum ScanError {
    /// O Windows 11 só lista as redes por perto com a localização permitida; vêm as salvas.
    NeedsLocation(Vec<Network>),
    NoAdapter,
}

struct Client {
    handle: HANDLE,
    adapters: Vec<GUID>,
}

impl Client {
    fn open() -> Option<Self> {
        unsafe {
            let mut version = 0u32;
            let mut handle = HANDLE::default();
            if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
                return None;
            }
            let mut client = Client { handle, adapters: Vec::new() };
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(handle, None, &mut list) == 0 && !list.is_null() {
                let n = (*list).dwNumberOfItems as usize;
                client.adapters = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), n).iter().map(|i| i.InterfaceGuid).collect();
                WlanFreeMemory(list as *const c_void);
            }
            Some(client)
        }
    }

    /// Nome da rede em que o adaptador está conectado.
    fn current(&self, adapter: &GUID) -> Option<String> {
        unsafe {
            let mut size = 0u32;
            let mut data: *mut c_void = std::ptr::null_mut();
            if WlanQueryInterface(self.handle, adapter, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None) != 0 || data.is_null() {
                return None;
            }
            let a = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
            let s = &a.wlanAssociationAttributes.dot11Ssid;
            let name = (a.isState == wlan_interface_state_connected)
                .then(|| String::from_utf8_lossy(&s.ucSSID[..(s.uSSIDLength as usize).min(s.ucSSID.len())]).to_string());
            WlanFreeMemory(data);
            name
        }
    }

    /// Já está nesta rede? Sem a localização, pergunta ao gerenciador de redes.
    fn is_on(&self, adapter: &GUID, ssid: &str) -> bool {
        self.current(adapter).or_else(super::network::wifi_name).as_deref() == Some(ssid)
    }

    fn list(&self) -> Result<Vec<Network>, ScanError> {
        if self.adapters.is_empty() {
            return Err(ScanError::NoAdapter);
        }
        let mut out: Vec<Network> = Vec::new();
        for adapter in &self.adapters {
            unsafe {
                let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
                let rc = WlanGetAvailableNetworkList(self.handle, adapter, 0, None, &mut list);
                if rc == ACCESS_DENIED {
                    return Err(ScanError::NeedsLocation(self.saved()));
                }
                if rc != 0 || list.is_null() {
                    continue;
                }
                let n = (*list).dwNumberOfItems as usize;
                for e in std::slice::from_raw_parts((*list).Network.as_ptr(), n) {
                    let len = (e.dot11Ssid.uSSIDLength as usize).min(e.dot11Ssid.ucSSID.len());
                    let ssid = String::from_utf8_lossy(&e.dot11Ssid.ucSSID[..len]).to_string();
                    if ssid.trim().is_empty() {
                        continue;
                    }
                    let end = e.strProfileName.iter().position(|c| *c == 0).unwrap_or(e.strProfileName.len());
                    let profile = (e.dwFlags & HAS_PROFILE != 0).then(|| String::from_utf16_lossy(&e.strProfileName[..end]));
                    let new = Network {
                        ssid,
                        signal: Some(e.wlanSignalQuality.min(100) as u8),
                        security: security(e.bSecurityEnabled.as_bool(), e.dot11DefaultAuthAlgorithm),
                        connected: e.dwFlags & CONNECTED != 0,
                        profile,
                    };
                    // A mesma rede aparece uma vez por perfil e por faixa: junta.
                    match out.iter_mut().find(|o| o.ssid == new.ssid) {
                        Some(o) => {
                            o.signal = o.signal.max(new.signal);
                            o.connected |= new.connected;
                            if o.profile.is_none() {
                                o.profile = new.profile;
                            }
                        }
                        None => out.push(new),
                    }
                }
                WlanFreeMemory(list as *const c_void);
            }
            // A lista dá o ponto de acesso mais forte da rede; na conectada vale o que está em uso.
            if let Some(l) = self.link(adapter) {
                if let Some(o) = out.iter_mut().find(|o| o.ssid == l.ssid) {
                    o.signal = Some(l.signal);
                }
            }
        }
        out.sort_by(|a, b| {
            (b.connected, b.profile.is_some(), b.signal).cmp(&(a.connected, a.profile.is_some(), a.signal))
        });
        Ok(out)
    }

    /// Redes salvas no Windows. Não depende da localização, então também não diz o sinal.
    fn saved(&self) -> Vec<Network> {
        // O nome da rede atual vem do gerenciador de redes, que não pede localização.
        let current = super::network::wifi_name();
        let mut out: Vec<Network> = Vec::new();
        for adapter in &self.adapters {
            for (name, raw) in self.profiles(adapter) {
                if out.iter().any(|o| o.ssid == name) {
                    continue;
                }
                let connected = current.as_deref() == Some(name.as_str());
                out.push(Network { ssid: name.clone(), signal: None, security: self.profile_security(adapter, &raw), connected, profile: Some(name) });
            }
        }
        out.sort_by_key(|n| !n.connected);
        out
    }

    /// Perfis salvos do adaptador: nome e a forma crua que o Wlan pede de volta.
    fn profiles(&self, adapter: &GUID) -> Vec<(String, [u16; 256])> {
        unsafe {
            let mut list: *mut WLAN_PROFILE_INFO_LIST = std::ptr::null_mut();
            if WlanGetProfileList(self.handle, adapter, None, &mut list) != 0 || list.is_null() {
                return Vec::new();
            }
            let n = (*list).dwNumberOfItems as usize;
            let out = std::slice::from_raw_parts((*list).ProfileInfo.as_ptr(), n)
                .iter()
                .map(|e| {
                    let end = e.strProfileName.iter().position(|c| *c == 0).unwrap_or(e.strProfileName.len());
                    (String::from_utf16_lossy(&e.strProfileName[..end]), e.strProfileName)
                })
                .collect();
            WlanFreeMemory(list as *const c_void);
            out
        }
    }

    /// Segurança escrita no perfil salvo.
    fn profile_security(&self, adapter: &GUID, name: &[u16; 256]) -> Security {
        unsafe {
            let mut xml = PWSTR::null();
            if WlanGetProfile(self.handle, adapter, PCWSTR(name.as_ptr()), None, &mut xml, None, None) != 0 || xml.is_null() {
                return Security::Other;
            }
            let text = xml.to_string().unwrap_or_default();
            WlanFreeMemory(xml.0 as *const c_void);
            security_of_xml(&text)
        }
    }

    fn scan(&self) {
        for a in &self.adapters {
            unsafe {
                WlanScan(self.handle, a, None, None, None);
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.handle, None);
        }
    }
}

fn security(enabled: bool, auth: DOT11_AUTH_ALGORITHM) -> Security {
    // DOT11_AUTH_ALGORITHM: 1 aberta, 7 WPA2-PSK, 9 WPA3-SAE, 10 OWE (aberta cifrada).
    match (enabled, auth.0) {
        (false, _) => Security::Open,
        (_, 7) => Security::Wpa2,
        (_, 9) => Security::Wpa3,
        _ => Security::Other,
    }
}

fn security_of_xml(xml: &str) -> Security {
    match xml.split_once("<authentication>").and_then(|(_, r)| r.split_once('<')).map(|(v, _)| v) {
        Some("open" | "OWE") => Security::Open,
        Some("WPA2PSK") => Security::Wpa2,
        Some("WPA3SAE") => Security::Wpa3,
        _ => Security::Other,
    }
}

/// A conexão Wi-Fi atual em detalhe.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
    /// "Wi-Fi 6 · 5 GHz · canal 36".
    pub radio: String,
    /// Recepção e envio, em Mbps.
    pub rates: (u32, u32),
    pub bssid: String,
}

fn band(khz: u32) -> Option<&'static str> {
    match khz / 1000 {
        2400..=2500 => Some("2,4 GHz"),
        4900..=5924 => Some("5 GHz"),
        5925..=7125 => Some("6 GHz"),
        _ => None,
    }
}

/// `DOT11_PHY_TYPE`: 7 = n, 8 = ac, 10 = ax, 11 = be.
fn generation(phy: i32) -> Option<&'static str> {
    match phy {
        7 => Some("Wi-Fi 4"),
        8 => Some("Wi-Fi 5"),
        10 => Some("Wi-Fi 6"),
        11 => Some("Wi-Fi 7"),
        _ => None,
    }
}

/// O gerenciador de redes numera as repetidas ("Casa 2"). Devolve o nome de verdade, conferindo com
/// os perfis salvos, que não dependem da localização.
pub fn without_copy_number(name: String, adapter: &GUID) -> String {
    if copy_base(&name).is_none() {
        return name;
    }
    let saved: Vec<String> = Client::open().map(|c| c.profiles(adapter).into_iter().map(|(n, _)| n).collect()).unwrap_or_default();
    real_name(name, &saved)
}

fn copy_base(name: &str) -> Option<&str> {
    let (base, n) = name.rsplit_once(' ')?;
    (!base.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(base)
}

fn real_name(name: String, saved: &[String]) -> String {
    match copy_base(&name) {
        Some(base) if !saved.contains(&name) && saved.iter().any(|s| s == base) => base.to_string(),
        _ => name,
    }
}

pub fn mac(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

/// Lê a conexão atual. Conta como acesso à localização: só com a página de rede aberta, junto da
/// lista. `None` = fora do Wi-Fi ou sem permissão.
pub fn link() -> Option<Link> {
    let c = Client::open()?;
    c.adapters.iter().find_map(|a| c.link(a))
}

impl Client {
    fn link(&self, adapter: &GUID) -> Option<Link> {
        unsafe {
            let mut size = 0u32;
            let mut data: *mut c_void = std::ptr::null_mut();
            if WlanQueryInterface(self.handle, adapter, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None) != 0 || data.is_null() {
                return None;
            }
            let a = *(data as *const WLAN_CONNECTION_ATTRIBUTES);
            WlanFreeMemory(data);
            if a.isState != wlan_interface_state_connected {
                return None;
            }
            let (assoc, sec) = (&a.wlanAssociationAttributes, &a.wlanSecurityAttributes);
            let mut channel = None;
            let mut data: *mut c_void = std::ptr::null_mut();
            if WlanQueryInterface(self.handle, adapter, wlan_intf_opcode_channel_number, None, &mut size, &mut data, None) == 0 && !data.is_null() {
                channel = Some(*(data as *const u32));
                WlanFreeMemory(data);
            }
            let mut khz = None;
            let mut list: *mut WLAN_BSS_LIST = std::ptr::null_mut();
            let secure = sec.bSecurityEnabled.as_bool();
            if WlanGetNetworkBssList(self.handle, adapter, Some(&assoc.dot11Ssid), assoc.dot11BssType, secure, None, &mut list) == 0 && !list.is_null() {
                let all = std::slice::from_raw_parts((*list).wlanBssEntries.as_ptr(), (*list).dwNumberOfItems as usize);
                khz = all.iter().find(|b| b.dot11Bssid == assoc.dot11Bssid).map(|b| b.ulChCenterFrequency);
                WlanFreeMemory(list as *const c_void);
            }
            let radio = [generation(assoc.dot11PhyType.0).map(String::from), khz.and_then(band).map(String::from), channel.map(|c| format!("canal {c}"))];
            Some(Link {
                ssid: String::from_utf8_lossy(&assoc.dot11Ssid.ucSSID[..(assoc.dot11Ssid.uSSIDLength as usize).min(32)]).to_string(),
                signal: assoc.wlanSignalQuality.min(100) as u8,
                security: security(secure, sec.dot11AuthAlgorithm).label().into(),
                radio: radio.into_iter().flatten().collect::<Vec<_>>().join(" · "),
                rates: (assoc.ulRxRate / 1000, assoc.ulTxRate / 1000),
                bssid: mac(&assoc.dot11Bssid),
            })
        }
    }
}

/// Mostra o pedido de permissão do Windows (uma vez por app). `true` = liberado.
pub fn request_location() -> mpsc::Receiver<bool> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-wlan".into()).spawn(move || {
        super::network::init_thread();
        let ok = !super::test_copy()
            && WiFiAdapter::RequestAccessAsync().and_then(|o| o.get()).is_ok_and(|s| s == WiFiAccessStatus::Allowed);
        let _ = tx.send(ok);
    });
    rx
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Perfil de rede no formato do Windows.
fn profile_xml(ssid: &str, security: Security, password: &str) -> String {
    let name = xml_escape(ssid);
    let (auth, enc) = match security {
        Security::Wpa2 => ("WPA2PSK", "AES"),
        Security::Wpa3 => ("WPA3SAE", "AES"),
        _ => ("open", "none"),
    };
    let key = if security == Security::Open {
        String::new()
    } else {
        format!("<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", xml_escape(password))
    };
    format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{name}</name><SSIDConfig><SSID><name>{name}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{enc}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>"
    )
}

fn connect_blocking(net: &Network, password: Option<&str>) -> Result<(), String> {
    let c = Client::open().ok_or("O Wi-Fi não respondeu")?;
    let adapter = *c.adapters.first().ok_or("Nenhum adaptador Wi-Fi")?;
    let mut created = false;
    let profile = match (&net.profile, password) {
        (Some(p), None) => p.clone(),
        _ => {
            let xml = HSTRING::from(profile_xml(&net.ssid, net.security, password.unwrap_or("")));
            let mut reason = 0u32;
            let rc = unsafe { WlanSetProfile(c.handle, &adapter, 0, &xml, PCWSTR::null(), true, None, &mut reason) };
            if rc != 0 {
                return Err("A senha não vale para esta rede".into());
            }
            created = net.profile.is_none();
            net.ssid.clone()
        }
    };
    let name = HSTRING::from(&profile);
    let params = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: wlan_connection_mode_profile,
        strProfile: PCWSTR(name.as_ptr()),
        pDot11Ssid: std::ptr::null_mut(),
        pDesiredBssidList: std::ptr::null_mut(),
        dot11BssType: dot11_BSS_type_infrastructure,
        dwFlags: 0,
    };
    let rc = unsafe { WlanConnect(c.handle, &adapter, &params, None) };
    if rc == 0 {
        // O Windows aceita o pedido e conecta depois: espera o resultado de verdade.
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(14) {
            std::thread::sleep(Duration::from_millis(400));
            if start.elapsed() > Duration::from_secs(1) && c.is_on(&adapter, &net.ssid) {
                return Ok(());
            }
        }
    }
    // Senha errada: o perfil novo não fica para trás.
    if created {
        unsafe { WlanDeleteProfile(c.handle, &adapter, &name, None) };
    }
    Err(if password.is_some() { "Não conectou. Confira a senha.".into() } else { "Não conectou a esta rede".into() })
}

/// Faz uma mudança numa thread; o canal recebe o resultado uma vez.
fn worker(job: impl FnOnce() -> Result<(), String> + Send + 'static) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-wlan".into()).spawn(move || {
        super::network::init_thread();
        let _ = tx.send(if super::test_copy() { Err("Cópia de teste".into()) } else { job() });
    });
    rx
}

/// Lista as redes; `fresh` manda o que já há e de novo depois de uma varredura (leva uns
/// segundos). O canal fecha no fim.
pub fn list(fresh: bool) -> mpsc::Receiver<Result<Vec<Network>, ScanError>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-wlan".into()).spawn(move || {
        super::network::init_thread();
        let Some(c) = Client::open() else {
            let _ = tx.send(Err(ScanError::NoAdapter));
            return;
        };
        if fresh {
            if let Ok(known) = c.list() {
                if !known.is_empty() {
                    let _ = tx.send(Ok(known));
                }
            }
            c.scan();
            std::thread::sleep(Duration::from_millis(3500));
        }
        let _ = tx.send(c.list());
    });
    rx
}

pub fn connect(net: Network, password: Option<String>) -> mpsc::Receiver<Result<(), String>> {
    worker(move || connect_blocking(&net, password.as_deref()))
}

pub fn disconnect() -> mpsc::Receiver<Result<(), String>> {
    worker(|| {
        let c = Client::open().ok_or("O Wi-Fi não respondeu")?;
        for a in &c.adapters {
            unsafe { WlanDisconnect(c.handle, a, None) };
        }
        std::thread::sleep(Duration::from_millis(600));
        Ok(())
    })
}

pub fn forget(profile: String) -> mpsc::Receiver<Result<(), String>> {
    worker(move || {
        let c = Client::open().ok_or("O Wi-Fi não respondeu")?;
        let name = HSTRING::from(&profile);
        let ok = c.adapters.iter().any(|a| unsafe { WlanDeleteProfile(c.handle, a, &name, None) } == 0);
        if ok { Ok(()) } else { Err("O Windows não deixou esquecer esta rede".into()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_escapes_and_picks_auth() {
        let x = profile_xml("Casa & <Jardim>", Security::Wpa2, "a\"b");
        assert!(x.contains("Casa &amp; &lt;Jardim&gt;") && x.contains("a&quot;b") && x.contains("WPA2PSK"));
        assert!(!profile_xml("x", Security::Open, "").contains("sharedKey"));
    }

    #[test]
    fn network_name_loses_only_the_copy_number() {
        let real = |n: &str, saved: &[&str]| real_name(n.into(), &saved.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(real("Casa 2", &["Casa"]), "Casa");
        assert_eq!(real("Casa 2", &["Casa", "Casa 2"]), "Casa 2");
        assert_eq!(real("Apto 302", &["Casa"]), "Apto 302");
        assert_eq!(real("Casa", &["Casa"]), "Casa");
    }

    #[test]
    fn saved_profile_keeps_its_security() {
        for s in [Security::Open, Security::Wpa2, Security::Wpa3] {
            assert_eq!(security_of_xml(&profile_xml("Casa", s, "12345678")), s);
        }
        assert_eq!(security_of_xml("<authentication>WPA2</authentication>"), Security::Other);
    }

    #[test]
    fn bands_and_generations() {
        assert_eq!((band(2_437_000), band(5_180_000), band(5_955_000)), (Some("2,4 GHz"), Some("5 GHz"), Some("6 GHz")));
        assert_eq!((generation(10), generation(4)), (Some("Wi-Fi 6"), None));
        assert_eq!(mac(&[0, 0xAB, 9]), "00:AB:09");
    }

    /// `cargo test -- --ignored --nocapture`: mostra o que o PC enxerga (só leitura).
    #[test]
    #[ignore]
    fn lists_networks_here() {
        let r = list(false).recv().unwrap();
        match r {
            Ok(v) => println!("{} redes, {} conectada(s)", v.len(), v.iter().filter(|n| n.connected).count()),
            Err(e) => println!("{e:?}"),
        }
    }
}
