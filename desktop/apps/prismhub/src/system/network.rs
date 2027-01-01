//! Rede: qual conexão está em uso (cabo, Wi-Fi com intensidade, dados móveis ou nenhuma) e se
//! há acesso à internet de verdade (Network List Manager do Windows, o mesmo do ícone da barra).

use std::ffi::c_void;
use std::net::IpAddr;

use windows::core::GUID;
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GetIfEntry2, GET_ADAPTERS_ADDRESSES_FLAGS, MIB_IF_ROW2, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    wlan_interface_state_connected, wlan_intf_opcode_rssi, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

/// Tipos de interface (IANA ifType) que importam aqui.
const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_WIFI: u32 = 71;
const IF_TYPE_WWAN: u32 = 243;
const IF_TYPE_WWAN2: u32 = 244;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    None,
    Ethernet,
    /// Intensidade do sinal 0..=100.
    Wifi { signal: u8 },
    Mobile,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkStatus {
    pub connection: Connection,
    /// Conectado a uma rede, mas o Windows não vê a internet (portal cativo, sem sinal lá fora).
    pub internet: bool,
    /// Nome da rede Wi-Fi, quando houver.
    pub ssid: Option<String>,
}

impl NetworkStatus {
    /// Frase curta para o painel rápido e as configurações.
    pub fn describe(&self) -> String {
        let base = match self.connection {
            Connection::None => return "Sem conexão".into(),
            Connection::Ethernet => "Cabo".to_string(),
            Connection::Wifi { .. } => self.ssid.clone().unwrap_or_else(|| "Wi-Fi".into()),
            Connection::Mobile => "Dados móveis".to_string(),
        };
        if self.internet {
            base
        } else {
            format!("{base} · sem internet")
        }
    }
}

/// COM na thread de status (chamar uma vez nela).
pub fn init_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

pub fn read() -> NetworkStatus {
    let kinds = active_interface_kinds();
    let wifi = wifi_link();
    // Prioridade igual à do Windows: cabo > Wi-Fi > dados móveis.
    let connection = if kinds.ethernet {
        Connection::Ethernet
    } else if let Some((signal, _)) = &wifi {
        Connection::Wifi { signal: *signal }
    } else if kinds.wifi {
        Connection::Wifi { signal: 0 }
    } else if kinds.mobile {
        Connection::Mobile
    } else {
        Connection::None
    };
    let ssid = match connection {
        Connection::Wifi { .. } => wifi.and_then(|(_, ssid)| ssid),
        _ => None,
    };
    NetworkStatus { connection, internet: connection != Connection::None && has_internet(), ssid }
}

#[derive(Default)]
struct Kinds {
    ethernet: bool,
    wifi: bool,
    mobile: bool,
}

/// Uma placa em uso, em detalhe.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adapter {
    pub wifi: bool,
    pub name: String,
    pub ipv4: String,
    pub ipv6: String,
    pub gateway: String,
    pub dns: String,
    pub mac: String,
    /// Mbps.
    pub speed: u64,
    /// O endereço vem do roteador (DHCP) ou foi fixado à mão.
    pub automatic: bool,
}

/// As placas que levam à internet agora, com os endereços.
pub fn adapters() -> Vec<Adapter> {
    let mut out = Vec::new();
    each_active(GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST, |a| unsafe {
        let mut ip = Adapter {
            wifi: a.IfType == IF_TYPE_WIFI,
            name: a.Description.to_string().unwrap_or_default(),
            mac: super::wlan::mac(&a.PhysicalAddress[..(a.PhysicalAddressLength as usize).min(8)]),
            speed: if a.ReceiveLinkSpeed == u64::MAX { 0 } else { a.ReceiveLinkSpeed / 1_000_000 },
            // Bit 2 = Dhcpv4Enabled.
            automatic: a.Anonymous2.Flags & 0x4 != 0,
            ..Adapter::default()
        };
        let mut u = a.FirstUnicastAddress;
        while let Some(x) = u.as_ref() {
            match address(&x.Address) {
                Some(IpAddr::V4(v)) if ip.ipv4.is_empty() => ip.ipv4 = v.to_string(),
                // fe80:: só vale dentro da rede: não diz nada a quem olha.
                Some(IpAddr::V6(v)) if ip.ipv6.is_empty() && v.segments()[0] & 0xffc0 != 0xfe80 => ip.ipv6 = v.to_string(),
                _ => {}
            }
            u = x.Next;
        }
        let mut g = a.FirstGatewayAddress;
        while let Some(x) = g.as_ref() {
            if let (Some(IpAddr::V4(v)), true) = (address(&x.Address), ip.gateway.is_empty()) {
                ip.gateway = v.to_string();
            }
            g = x.Next;
        }
        let mut dns = Vec::new();
        let mut d = a.FirstDnsServerAddress;
        while let Some(x) = d.as_ref() {
            if let Some(IpAddr::V4(v)) = address(&x.Address) {
                dns.push(v.to_string());
            }
            d = x.Next;
        }
        ip.dns = dns.join(", ");
        out.push(ip);
    });
    out
}

unsafe fn address(a: &SOCKET_ADDRESS) -> Option<IpAddr> {
    let sa = a.lpSockaddr.as_ref()?;
    match sa.sa_family {
        AF_INET => Some(IpAddr::V4(u32::from_be((*(a.lpSockaddr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr).into())),
        AF_INET6 => Some(IpAddr::V6((*(a.lpSockaddr as *const SOCKADDR_IN6)).sin6_addr.u.Byte.into())),
        _ => None,
    }
}

/// Bytes recebidos e enviados até agora pelas placas que levam à internet.
pub fn traffic() -> (u64, u64) {
    let mut sum = (0u64, 0u64);
    each_active(GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, |a| {
        let mut row = MIB_IF_ROW2 { InterfaceLuid: a.Luid, ..Default::default() };
        if unsafe { GetIfEntry2(&mut row) }.0 == 0 {
            sum = (sum.0 + row.InOctets, sum.1 + row.OutOctets);
        }
    });
    sum
}

/// Nome da rede Wi-Fi em uso, sem contar como acesso à localização.
pub fn wifi_name() -> Option<String> {
    wifi_link().and_then(|(_, name)| name)
}

/// Interfaces ligadas e com gateway (as que de fato levam a algum lugar).
fn active_interface_kinds() -> Kinds {
    let mut kinds = Kinds::default();
    each_active(GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, |a| match a.IfType {
        IF_TYPE_ETHERNET => kinds.ethernet = true,
        IF_TYPE_WIFI => kinds.wifi = true,
        IF_TYPE_WWAN | IF_TYPE_WWAN2 => kinds.mobile = true,
        _ => {}
    });
    kinds
}

fn each_active(flags: GET_ADAPTERS_ADDRESSES_FLAGS, mut see: impl FnMut(&IP_ADAPTER_ADDRESSES_LH)) {
    let mut size: u32 = 16 * 1024;
    for _ in 0..3 {
        // u64 garante o alinhamento de IP_ADAPTER_ADDRESSES_LH.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let rc = unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(head), &mut size) };
        if rc == 111 {
            continue; // ERROR_BUFFER_OVERFLOW: `size` já tem o tamanho certo.
        }
        if rc != 0 {
            return;
        }
        let mut cur = head as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            let a = unsafe { &*cur };
            // Só placas de verdade: VPN e rede de máquina virtual se anunciam como cabo.
            if a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null() && is_hardware(a) {
                see(a);
            }
            cur = a.Next;
        }
        return;
    }
}

fn is_hardware(a: &IP_ADAPTER_ADDRESSES_LH) -> bool {
    let mut row = MIB_IF_ROW2 { InterfaceLuid: a.Luid, ..Default::default() };
    // Bit 0 = HardwareInterface.
    unsafe { GetIfEntry2(&mut row) }.0 == 0 && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0
}

/// Sinal (0..=100) e nome da rede do primeiro adaptador Wi-Fi conectado.
///
/// Roda a cada poucos segundos, então não pode pedir a conexão atual do Wlan: o Windows 11 conta
/// isso como acesso à localização. O sinal vem em dBm e o nome, do gerenciador de redes.
fn wifi_link() -> Option<(u8, Option<String>)> {
    unsafe {
        let mut version = 0u32;
        let mut handle = windows::Win32::Foundation::HANDLE::default();
        if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
            return None;
        }
        let mut result = None;
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, None, &mut list) == 0 && !list.is_null() {
            let count = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), count);
            if let Some(info) = items.iter().find(|i| i.isState == wlan_interface_state_connected) {
                let guid: GUID = info.InterfaceGuid;
                let mut size = 0u32;
                let mut data: *mut c_void = std::ptr::null_mut();
                let mut signal = 0;
                if WlanQueryInterface(handle, &guid, wlan_intf_opcode_rssi, None, &mut size, &mut data, None) == 0 && !data.is_null() {
                    signal = quality(*(data as *const i32));
                    WlanFreeMemory(data);
                }
                result = Some((signal, network_name(&guid).map(|n| super::wlan::without_copy_number(n, &guid))));
            }
            WlanFreeMemory(list as *const c_void);
        }
        WlanCloseHandle(handle, None);
        result
    }
}

/// dBm para 0..=100, a mesma escala do Wlan: -100 dBm é zero e -50 dBm é cheio.
fn quality(dbm: i32) -> u8 {
    ((dbm + 100) * 2).clamp(0, 100) as u8
}

/// Nome da rede ligada ao adaptador, como o Windows mostra.
fn network_name(adapter: &GUID) -> Option<String> {
    unsafe {
        let nlm = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        let all = nlm.GetNetworkConnections().ok()?;
        loop {
            let mut one = [None];
            let mut got = 0;
            all.Next(&mut one, Some(&mut got)).ok()?;
            let c = one[0].take()?;
            if c.GetAdapterId().is_ok_and(|id| id == *adapter) {
                let name = c.GetNetwork().ok()?.GetName().ok()?.to_string();
                return (!name.trim().is_empty()).then_some(name);
            }
        }
    }
}

/// O Windows vê a internet (IPv4 ou IPv6)?
fn has_internet() -> bool {
    unsafe {
        let Ok(nlm) = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL) else {
            return false;
        };
        match nlm.GetConnectivity() {
            Ok(c) => (c.0 & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0)) != 0,
            Err(_) => false,
        }
    }
}
