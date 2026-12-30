//! Saídas e entradas de áudio do Windows: lista os aparelhos ativos e escolhe o padrão.

use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{eCapture, eConsole, eRender, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

/// Aparelhos ativos (id, nome) e qual deles é o padrão.
#[derive(Clone, Debug, Default)]
pub struct Endpoints {
    pub list: Vec<(String, String)>,
    pub current: usize,
}

impl Endpoints {
    pub fn name(&self) -> Option<&str> {
        self.list.get(self.current).map(|d| d.1.as_str())
    }
}

pub fn outputs() -> Endpoints {
    endpoints(eRender)
}

pub fn inputs() -> Endpoints {
    endpoints(eCapture)
}

fn endpoints(flow: EDataFlow) -> Endpoints {
    let mut out = Endpoints::default();
    unsafe {
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return out };
        let default = en.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| device_id(&d));
        let Ok(list) = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return out };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(dev) = list.Item(i) else { continue };
            let Some(id) = device_id(&dev) else { continue };
            let name = dev
                .OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                .map(|v| v.to_string())
                .unwrap_or_else(|_| "Aparelho de áudio".into());
            if Some(&id) == default.as_ref() {
                out.current = out.list.len();
            }
            out.list.push((id, name));
        }
    }
    out
}

unsafe fn device_id(d: &IMMDevice) -> Option<String> {
    let p = d.GetId().ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Ponteiro de uma interface COM sem binding no crate `windows`, chamada pela vtable.
unsafe fn raw_interface(clsid: GUID, iid: GUID) -> Option<windows::core::IUnknown> {
    let unk: windows::core::IUnknown = CoCreateInstance(&clsid, None, CLSCTX_ALL).ok()?;
    let mut out = std::ptr::null_mut();
    unk.query(&iid, &mut out).ok().ok()?;
    (!out.is_null()).then(|| windows::core::IUnknown::from_raw(out))
}

/// Torna `id` (saída ou entrada) o padrão do Windows. Usa a `IPolicyConfig` (a mesma do painel de
/// som, sem binding público): `SetDefaultEndpoint` é o 14º método da vtable.
pub fn set_default(id: &str) -> bool {
    if super::test_copy() {
        return false;
    }
    unsafe {
        let Some(cfg) = raw_interface(
            GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8),
        ) else {
            return false;
        };
        let this = cfg.as_raw();
        let vtbl = *(this as *const *const usize);
        let set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, i32) -> windows::core::HRESULT = std::mem::transmute(*vtbl.add(13));
        let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
        // Console, multimídia e comunicações: o mesmo que "Definir como padrão". Tenta os três,
        // mesmo que um seja recusado.
        let mut ok = false;
        for role in 0..3 {
            ok |= set(this, PCWSTR(wide.as_ptr()), role).is_ok();
        }
        ok
    }
}
