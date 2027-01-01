//! Aparelhos Bluetooth: listar (pareados e, na procura, novos), conectar, desconectar, parear e
//! remover. A lista e o pareamento são WinRT. Fones e caixas conectam pelo driver de áudio (o mesmo
//! pedido do "Conectar" do Windows); os demais aparelhos é que chamam o PC. Tudo bloqueia e roda
//! numa thread; o resultado volta por canal, e cada falha diz o motivo.

use std::sync::mpsc;
use std::time::Duration;

use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationCustomPairing, DeviceInformationKind, DevicePairingKinds,
    DevicePairingRequestedEventArgs, DevicePairingResultStatus,
};
use windows::Foundation::Collections::IIterable;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindFirstRadio, BluetoothFindRadioClose, BluetoothSetServiceState, BLUETOOTH_DEVICE_INFO,
    BLUETOOTH_FIND_RADIO_PARAMS,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{eAll, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSPROPERTY_BTAUDIO, KSPROPERTY_ONESHOT_DISCONNECT, KSPROPERTY_ONESHOT_RECONNECT,
    KSPROPERTY_TYPE_GET, KSPROPSETID_BtAudio,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToGUID;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

const IS_CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CONTAINER_ID: &str = "System.Devices.Aep.ContainerId";
const DISCONNECT_IOCTL: u32 = 0x0041_000C;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Controller,
    Keyboard,
    Mouse,
    Phone,
    Computer,
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Audio => "Áudio",
            Kind::Controller => "Controle",
            Kind::Keyboard => "Teclado",
            Kind::Mouse => "Mouse",
            Kind::Phone => "Celular",
            Kind::Computer => "Computador",
            Kind::Other => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub paired: bool,
    pub connected: bool,
    pub low_energy: bool,
    /// O aparelho físico: é por ele que se acham as saídas de som e o microfone de um fone.
    pub container: Option<u128>,
}

fn connected(info: &DeviceInformation) -> bool {
    info.Properties()
        .and_then(|p| p.Lookup(&HSTRING::from(IS_CONNECTED)))
        .and_then(|v| v.cast::<IPropertyValue>())
        .and_then(|v| v.GetBoolean())
        .unwrap_or(false)
}

fn container(info: &DeviceInformation) -> Option<u128> {
    let v = info.Properties().and_then(|p| p.Lookup(&HSTRING::from(CONTAINER_ID))).and_then(|v| v.cast::<IPropertyValue>()).ok()?;
    v.GetGuid().ok().map(|g| g.to_u128())
}

const COD_MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const COD_MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
const LE_CATEGORY: &str = "System.Devices.Aep.Bluetooth.Le.Appearance.Category";
const LE_SUBCATEGORY: &str = "System.Devices.Aep.Bluetooth.Le.Appearance.Subcategory";

fn number(info: &DeviceInformation, key: &str) -> Option<u32> {
    let v = info.Properties().and_then(|p| p.Lookup(&HSTRING::from(key))).and_then(|v| v.cast::<IPropertyValue>()).ok()?;
    v.GetUInt16().map(u32::from).or_else(|_| v.GetUInt32()).ok()
}

/// O tipo sai das propriedades que a própria listagem já traz: abrir cada aparelho para perguntar
/// fazia o Windows chamar os desligados, e a lista levava quase 40 s na primeira vez.
fn kind_of(info: &DeviceInformation, low_energy: bool) -> Kind {
    if low_energy {
        // Categoria 0x0F = HID; subcategoria 1 teclado, 2 mouse, 3 joystick, 4 gamepad.
        return match (number(info, LE_CATEGORY), number(info, LE_SUBCATEGORY)) {
            (Some(0x0F), Some(1)) => Kind::Keyboard,
            (Some(0x0F), Some(2)) => Kind::Mouse,
            (Some(0x0F), _) => Kind::Controller,
            (Some(0x01), _) => Kind::Phone,
            (Some(0x02), _) => Kind::Computer,
            (Some(0x21..=0x25), _) => Kind::Audio,
            _ => Kind::Other,
        };
    }
    match number(info, COD_MAJOR) {
        Some(4) => Kind::Audio,
        Some(2) => Kind::Phone,
        Some(1) => Kind::Computer,
        // Periférico: bits 4-5 = teclado/mouse; o resto do menor = controle.
        Some(5) => match (number(info, COD_MINOR).unwrap_or(0) >> 4) & 0x3 {
            1 => Kind::Keyboard,
            2 => Kind::Mouse,
            _ => Kind::Controller,
        },
        _ => Kind::Other,
    }
}

fn find(selector: HSTRING, paired: bool, low_energy: bool, out: &mut Vec<Device>) -> windows::core::Result<()> {
    let keys: &[&str] = if low_energy { &[IS_CONNECTED, LE_CATEGORY, LE_SUBCATEGORY] } else { &[IS_CONNECTED, CONTAINER_ID, COD_MAJOR, COD_MINOR] };
    let props: IIterable<HSTRING> = keys.iter().map(|k| HSTRING::from(*k)).collect::<Vec<_>>().try_into()?;
    let list = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&selector, &props, DeviceInformationKind::AssociationEndpoint)?.get()?;
    for info in list {
        let name = info.Name()?.to_string();
        if name.trim().is_empty() {
            continue;
        }
        let id = info.Id()?;
        let connected = connected(&info);
        // O mesmo aparelho pode aparecer no clássico e no LE: fica um só.
        if let Some(d) = out.iter_mut().find(|d| d.name == name) {
            d.connected |= connected;
            continue;
        }
        let kind = kind_of(&info, low_energy);
        out.push(Device { id: id.to_string(), name, kind, paired, connected, low_energy, container: container(&info) });
    }
    Ok(())
}

fn sorted(list: &[Device]) -> Vec<Device> {
    let mut out = list.to_vec();
    out.sort_by(|a, b| (b.paired, b.connected).cmp(&(a.paired, a.connected)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// Manda os pareados assim que saem e, procurando, de novo a cada leva de aparelhos novos.
fn list_blocking(discover: bool, tx: &mpsc::Sender<Vec<Device>>) -> windows::core::Result<()> {
    let mut out = Vec::new();
    find(BluetoothDevice::GetDeviceSelectorFromPairingState(true)?, true, false, &mut out)?;
    find(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?, true, true, &mut out)?;
    let _ = tx.send(sorted(&out));
    if discover {
        find(BluetoothDevice::GetDeviceSelectorFromPairingState(false)?, false, false, &mut out)?;
        let _ = tx.send(sorted(&out));
        find(BluetoothLEDevice::GetDeviceSelectorFromPairingState(false)?, false, true, &mut out)?;
        let _ = tx.send(sorted(&out));
    }
    Ok(())
}

fn address(d: &Device) -> windows::core::Result<u64> {
    let id = HSTRING::from(&d.id);
    if d.low_energy {
        BluetoothLEDevice::FromIdAsync(&id)?.get()?.BluetoothAddress()
    } else {
        BluetoothDevice::FromIdAsync(&id)?.get()?.BluetoothAddress()
    }
}

/// Roda `job` com o primeiro rádio Bluetooth aberto.
fn with_radio<T>(job: impl FnOnce(HANDLE) -> T) -> Option<T> {
    unsafe {
        let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = HANDLE::default();
        let find = BluetoothFindFirstRadio(&params, &mut radio).ok()?;
        let out = job(radio);
        let _ = BluetoothFindRadioClose(find);
        let _ = CloseHandle(radio);
        Some(out)
    }
}

const RADIO_OFF: &str = "O Bluetooth do PC está desligado";
const GONE: &str = "O Windows não achou o aparelho. Remova e pareie de novo";
/// Controles, teclados, mouses e celulares: o Windows não tem como chamá-los.
const CALLS_THE_PC: &str = "Este aparelho é que chama o PC: ligue-o ou aperte um botão dele";

/// O endereço de um aparelho clássico está ligado agora?
fn is_up(d: &Device) -> bool {
    BluetoothDevice::FromIdAsync(&HSTRING::from(&d.id))
        .and_then(|o| o.get())
        .and_then(|b| b.ConnectionStatus())
        .is_ok_and(|s| s == BluetoothConnectionStatus::Connected)
}

/// Espera a conexão chegar (ou cair) por até `seconds`.
fn wait_for(d: &Device, up: bool, seconds: u64) -> bool {
    for _ in 0..seconds * 4 {
        if is_up(d) == up {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

fn endpoint_container(device: &IMMDevice) -> Option<u128> {
    // PKEY_Device_ContainerId.
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&key).ok()?;
        PropVariantToGUID(&value).ok().map(|g| g.to_u128())
    }
}

/// O filtro do driver de áudio Bluetooth por trás de uma saída ou microfone.
fn filter_of(en: &IMMDeviceEnumerator, endpoint: &IMMDevice) -> windows::core::Result<IKsControl> {
    unsafe {
        let topology: IDeviceTopology = endpoint.Activate(CLSCTX_ALL, None)?;
        let id = topology.GetConnector(0)?.GetDeviceIdConnectedTo()?;
        let filter = en.GetDevice(PCWSTR(id.0));
        CoTaskMemFree(Some(id.0 as _));
        filter?.Activate(CLSCTX_ALL, None)
    }
}

/// Pede ao driver para conectar ou soltar o fone. Devolve quantas saídas e microfones dele
/// aceitaram o pedido; zero = o Windows não tem nenhum deste aparelho.
fn audio_request(container: u128, what: KSPROPERTY_BTAUDIO) -> windows::core::Result<usize> {
    let request = KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 { Set: KSPROPSETID_BtAudio, Id: what.0 as u32, Flags: KSPROPERTY_TYPE_GET },
        },
    };
    let mut sent = 0;
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        // Todos os estados: o fone desconectado aparece como "desplugado".
        let list = en.EnumAudioEndpoints(eAll, DEVICE_STATE(0xF))?;
        for i in 0..list.GetCount()? {
            let endpoint = list.Item(i)?;
            if endpoint_container(&endpoint) != Some(container) {
                continue;
            }
            let Ok(filter) = filter_of(&en, &endpoint) else { continue };
            let mut returned = 0u32;
            let size = std::mem::size_of::<KSIDENTIFIER>() as u32;
            if filter.KsProperty(&request, size, std::ptr::null_mut(), 0, &mut returned).is_ok() {
                sent += 1;
            }
        }
    }
    Ok(sent)
}

/// Liga os serviços de som de um fone cujo driver o Windows ainda não montou (ou foi desligado).
/// Só liga: desligar antes deixava o fone sem serviço quando o religamento falhava.
fn enable_audio(d: &Device) -> Result<(), &'static str> {
    const SINK: GUID = GUID::from_u128(0x0000110b_0000_1000_8000_00805f9b34fb);
    const HANDSFREE: GUID = GUID::from_u128(0x0000111e_0000_1000_8000_00805f9b34fb);
    let addr = address(d).map_err(|_| GONE)?;
    with_radio(|radio| unsafe {
        let mut info = BLUETOOTH_DEVICE_INFO { dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        info.Address.Anonymous.ullLong = addr;
        for service in [SINK, HANDSFREE] {
            BluetoothSetServiceState(radio, &info, &service, 1);
        }
    })
    .ok_or(RADIO_OFF)
}

fn disconnect_blocking(d: &Device) -> Result<(), String> {
    if d.low_energy {
        return Err("Este aparelho só desconecta quando é desligado".into());
    }
    if let (Kind::Audio, Some(c)) = (d.kind, d.container) {
        if audio_request(c, KSPROPERTY_ONESHOT_DISCONNECT).unwrap_or(0) > 0 && wait_for(d, false, 4) {
            return Ok(());
        }
    }
    let addr = address(d).map_err(|_| GONE)?;
    let ok = with_radio(|radio| unsafe {
        let mut returned = 0u32;
        DeviceIoControl(radio, DISCONNECT_IOCTL, Some((&addr as *const u64).cast()), 8, None, 0, Some(&mut returned), None)
    });
    match ok {
        None => Err(RADIO_OFF.into()),
        Some(Err(e)) => Err(format!("O Windows não deixou desconectar (erro {:#010x})", e.code().0)),
        Some(Ok(())) => {
            std::thread::sleep(Duration::from_millis(800));
            Ok(())
        }
    }
}

fn connect_blocking(d: &Device) -> Result<(), String> {
    if with_radio(|_| ()).is_none() {
        return Err(RADIO_OFF.into());
    }
    if d.kind != Kind::Audio || d.low_energy {
        return Err(CALLS_THE_PC.into());
    }
    let ask = || d.container.map_or(0, |c| audio_request(c, KSPROPERTY_ONESHOT_RECONNECT).unwrap_or(0));
    if ask() == 0 {
        enable_audio(d)?;
        // O Windows leva um instante para criar as saídas de som.
        std::thread::sleep(Duration::from_millis(1500));
        ask();
    }
    if wait_for(d, true, 10) {
        return Ok(());
    }
    Err("Sem resposta: ligue o fone, deixe-o perto e solto de outro aparelho".into())
}

fn pairing_failure(status: DevicePairingResultStatus) -> String {
    use DevicePairingResultStatus as S;
    let why = match status {
        S::NotReadyToPair | S::NotPaired => "Ele não está em modo de pareamento",
        S::ConnectionRejected => "O aparelho recusou a conexão",
        S::TooManyConnections => "Ele ou o PC já está no limite de conexões",
        S::HardwareFailure => "O adaptador Bluetooth falhou. Desligue e ligue o Bluetooth",
        S::AuthenticationTimeout => "O tempo para confirmar acabou",
        S::AuthenticationNotAllowed | S::AccessDenied => "O Windows não permitiu o pareamento",
        S::AuthenticationFailure => "O número ou PIN não conferiu",
        S::NoSupportedProfiles => "O Windows não tem suporte para este tipo de aparelho",
        S::ProtectionLevelCouldNotBeMet => "O aparelho não oferece a segurança que o Windows exige",
        S::PairingCanceled | S::RejectedByHandler => "Pareamento cancelado",
        S::RequiredHandlerNotRegistered => "Ele pede um tipo de pareamento que o PrismHub não faz",
        S::OperationAlreadyInProgress => "O Windows já está pareando. Espere um pouco",
        _ => return format!("Não pareou (código {}). Deixe-o em modo de pareamento", status.0),
    };
    why.into()
}

/// Pareamento sem as janelas do Windows. `code` recebe o número que o aparelho mostra, para a
/// pessoa conferir ou digitar.
fn pair_blocking(d: &Device, code: mpsc::Sender<(String, bool)>, answer: mpsc::Receiver<bool>) -> Result<(), String> {
    if with_radio(|_| ()).is_none() {
        return Err(RADIO_OFF.into());
    }
    let answer = std::sync::Mutex::new(answer);
    let fail = |e: windows::core::Error| format!("O aparelho sumiu. Procure de novo (erro {:#010x})", e.code().0);
    let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(&d.id)).and_then(|o| o.get()).map_err(fail)?;
    let custom = info.Pairing().and_then(|p| p.Custom()).map_err(fail)?;
    let handler = TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(move |_, args| {
        let Some(args) = args.as_ref() else { return Ok(()) };
        let kind = args.PairingKind()?;
        if kind == DevicePairingKinds::ConfirmOnly {
            args.Accept()?;
        } else if kind == DevicePairingKinds::DisplayPin {
            let _ = code.send((format!("Digite {} no aparelho", args.Pin()?), false));
            args.Accept()?;
        } else if kind == DevicePairingKinds::ProvidePin {
            // Aparelhos antigos, sem tela nem botões: o PIN de fábrica, como o Windows tenta.
            args.AcceptWithPin(&HSTRING::from("0000"))?;
        } else if kind == DevicePairingKinds::ConfirmPinMatch {
            // Só aceita se a pessoa disser que o número é o mesmo; sem resposta, não pareia.
            let _ = code.send((args.Pin()?.to_string(), true));
            if answer.lock().is_ok_and(|a| a.recv_timeout(Duration::from_secs(30)) == Ok(true)) {
                args.Accept()?;
            }
        }
        Ok(())
    });
    let token = custom.PairingRequested(&handler).map_err(fail)?;
    let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ProvidePin | DevicePairingKinds::ConfirmPinMatch;
    let result = custom.PairAsync(kinds).and_then(|o| o.get()).and_then(|r| r.Status());
    let _ = custom.RemovePairingRequested(token);
    match result.map_err(fail)? {
        DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => {}
        status => return Err(pairing_failure(status)),
    }
    // Um fone recém-pareado nem sempre conecta sozinho.
    if d.kind == Kind::Audio && !d.low_energy && !wait_for(d, true, 4) {
        connect_blocking(d).map_err(|why| format!("Pareado, mas não conectou. {why}"))?;
    }
    Ok(())
}

fn unpair_blocking(d: &Device) -> Result<(), String> {
    let fail = |_| "O Windows não deixou remover".to_string();
    let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(&d.id)).and_then(|o| o.get()).map_err(fail)?;
    info.Pairing().and_then(|p| p.UnpairAsync()).and_then(|o| o.get()).map_err(fail)?;
    Ok(())
}

/// Faz uma mudança numa thread; o canal recebe o resultado uma vez.
fn worker(job: impl FnOnce() -> Result<(), String> + Send + 'static) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-bt".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _ = tx.send(if super::test_copy() { Err("Cópia de teste".into()) } else { job() });
    });
    rx
}

/// `discover` procura também os que ainda não foram pareados (leva uns segundos). O canal recebe
/// mais de uma vez e fecha no fim.
pub fn list(discover: bool) -> mpsc::Receiver<Vec<Device>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-bt".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if list_blocking(discover, &tx).is_err() {
            let _ = tx.send(Vec::new());
        }
    });
    rx
}

pub fn connect(d: Device) -> mpsc::Receiver<Result<(), String>> {
    worker(move || connect_blocking(&d))
}

pub fn disconnect(d: Device) -> mpsc::Receiver<Result<(), String>> {
    worker(move || disconnect_blocking(&d))
}

pub fn unpair(d: Device) -> mpsc::Receiver<Result<(), String>> {
    worker(move || unpair_blocking(&d))
}

/// Parear; o segundo canal traz o texto a mostrar e, com `true`, pede a resposta no terceiro.
pub fn pair(d: Device) -> (mpsc::Receiver<Result<(), String>>, mpsc::Receiver<(String, bool)>, mpsc::Sender<bool>) {
    let (tx, code) = mpsc::channel();
    let (answer, ask) = mpsc::channel();
    (worker(move || pair_blocking(&d, tx, ask)), code, answer)
}

#[cfg(test)]
mod tests {
    /// `cargo test -- --ignored --nocapture`: mostra o que o PC enxerga (só leitura).
    #[test]
    #[ignore]
    fn lists_devices_here() {
        let v = super::list(false).recv().unwrap();
        println!("{} aparelhos: {:?}", v.len(), v.iter().map(|d| (d.kind, d.connected)).collect::<Vec<_>>());
    }
}
