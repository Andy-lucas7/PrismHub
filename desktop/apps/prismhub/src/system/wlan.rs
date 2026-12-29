//! Redes Wi-Fi à vista: listar, conectar (com senha nova ou perfil salvo), desconectar e
//! esquecer, pela API de Wlan do Windows. As chamadas bloqueiam; rodam numa thread e o resultado
//! volta por canal.

use std::ffi::c_void;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_infrastructure, wlan_connection_mode_profile, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection, WlanCloseHandle, WlanConnect, WlanDeleteProfile, WlanDisconnect,
    WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle, WlanQueryInterface, WlanScan,
    WlanSetProfile, DOT11_AUTH_ALGORITHM, WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_ATTRIBUTES,
    WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
};

const CONNECTED: u32 = 1;
const HAS_PROFILE: u32 = 2;
const ACCESS_DENIED: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Open,
    Wpa2,
    Wpa3,
    /// Empresarial, WEP e outros: só pelas configurações do Windows.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// 0..=100.
    pub signal: u8,
    pub security: Security,
    pub connected: bool,
    /// Já há um perfil salvo no Windows (conecta sem pedir senha).
    pub profile: Option<String>,
}

#[derive(Debug)]
pub enum ScanError {
    /// O Windows 11 só lista redes com a localização ligada.
    NeedsLocation,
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
                    return Err(ScanError::NeedsLocation);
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
                        signal: e.wlanSignalQuality.min(100) as u8,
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
        }
        out.sort_by(|a, b| {
            (b.connected, b.profile.is_some(), b.signal).cmp(&(a.connected, a.profile.is_some(), a.signal))
        });
        Ok(out)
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
            if start.elapsed() > Duration::from_secs(1) && c.current(&adapter).as_deref() == Some(net.ssid.as_str()) {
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
        let _ = tx.send(if super::test_copy() { Err("Cópia de teste".into()) } else { job() });
    });
    rx
}

/// Lista as redes; `fresh` manda o que já há e de novo depois de uma varredura (leva uns
/// segundos). O canal fecha no fim.
pub fn list(fresh: bool) -> mpsc::Receiver<Result<Vec<Network>, ScanError>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-wlan".into()).spawn(move || {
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
