//! Temperatura, watts e relógios pela biblioteca que o driver de vídeo já instala: NVML na NVIDIA e
//! ADL na AMD. Carregadas só de `System32` e só quando o painel pede; sem elas, tudo fica `None`.

use std::ffi::c_void;

use windows::core::{PCSTR, PCWSTR};
use windows::Win32::System::Com::CoTaskMemAlloc;
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

pub const NVIDIA: u32 = 0x10DE;
const AMD: u32 = 0x1002;

#[derive(Default, Clone, Copy)]
pub struct Reading {
    pub gpu_temp: Option<f32>,
    pub gpu_hotspot: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mhz: Option<f32>,
    pub gpu_mem_mhz: Option<f32>,
    pub fan_rpm: Option<u32>,
    pub fan_percent: Option<u32>,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
}

/// Cada biblioteca é procurada uma vez (`Some(None)` = não há).
#[derive(Default)]
pub struct Vendor {
    nvml: Option<Option<Nvml>>,
    adl: Option<Option<Adl>>,
}

impl Vendor {
    /// Sem `full`, só as temperaturas (e o que vier na mesma leitura).
    pub fn read(&mut self, vendor: u32, bus: Option<u32>, full: bool) -> Reading {
        match vendor {
            NVIDIA => self.nvml.get_or_insert_with(Nvml::load).as_ref().map(|n| n.read(bus, full)),
            AMD => self.adl.get_or_insert_with(Adl::load).as_ref().map(|a| a.read(bus)),
            _ => None,
        }
        .unwrap_or_default()
    }
}

/// Carrega a DLL do sistema. Quem a usa a solta com `FreeLibrary`.
fn library(name: &str) -> Option<windows::Win32::Foundation::HMODULE> {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: nome terminado em zero; procurado só em System32.
    unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()
}

/// O símbolo como ponteiro de função do tipo `F`.
///
/// # Safety
/// `F` precisa ser a assinatura de `name` na DLL.
unsafe fn symbol<F: Copy>(lib: windows::Win32::Foundation::HMODULE, name: &[u8]) -> Option<F> {
    debug_assert_eq!(name.last(), Some(&0));
    let f = GetProcAddress(lib, PCSTR(name.as_ptr()))?;
    Some(std::mem::transmute_copy(&f))
}

// ───────────────────────── NVIDIA ─────────────────────────

type NvDevice = *mut c_void;
type NvValue = unsafe extern "C" fn(NvDevice, *mut u32) -> i32;
type NvTyped = unsafe extern "C" fn(NvDevice, u32, *mut u32) -> i32;

/// `nvmlPciInfo_t` (versão 3).
#[repr(C)]
struct NvPci {
    bus_id_legacy: [u8; 16],
    domain: u32,
    bus: u32,
    device: u32,
    pci_device_id: u32,
    pci_subsystem_id: u32,
    bus_id: [u8; 32],
}

struct Nvml {
    lib: windows::Win32::Foundation::HMODULE,
    end: unsafe extern "C" fn() -> i32,
    count: unsafe extern "C" fn(*mut u32) -> i32,
    by_index: unsafe extern "C" fn(u32, *mut NvDevice) -> i32,
    pci: unsafe extern "C" fn(NvDevice, *mut NvPci) -> i32,
    temperature: NvTyped,
    power: NvValue,
    clock: NvTyped,
    fan: NvValue,
}

// SAFETY: as funções são da biblioteca carregada por este valor e só são chamadas enquanto ele vive.
impl Drop for Nvml {
    /// Aberta, a biblioteca segura memória e um cliente do driver mesmo sem ninguém perguntando nada.
    fn drop(&mut self) {
        unsafe {
            (self.end)();
            let _ = FreeLibrary(self.lib);
        }
    }
}

impl Nvml {
    fn load() -> Option<Self> {
        let lib = library("nvml.dll")?;
        // SAFETY: assinaturas do `nvml.h` da NVIDIA.
        unsafe {
            let init: unsafe extern "C" fn() -> i32 = symbol(lib, b"nvmlInit_v2\0")?;
            if init() != 0 {
                return None;
            }
            Some(Self {
                lib,
                end: symbol(lib, b"nvmlShutdown\0")?,
                count: symbol(lib, b"nvmlDeviceGetCount_v2\0")?,
                by_index: symbol(lib, b"nvmlDeviceGetHandleByIndex_v2\0")?,
                pci: symbol(lib, b"nvmlDeviceGetPciInfo_v3\0")?,
                temperature: symbol(lib, b"nvmlDeviceGetTemperature\0")?,
                power: symbol(lib, b"nvmlDeviceGetPowerUsage\0")?,
                clock: symbol(lib, b"nvmlDeviceGetClockInfo\0")?,
                fan: symbol(lib, b"nvmlDeviceGetFanSpeed\0")?,
            })
        }
    }

    /// A placa no barramento `bus`; com uma só, ela.
    fn device(&self, bus: Option<u32>) -> Option<NvDevice> {
        // SAFETY: saídas locais; `NvPci` tem o layout da biblioteca.
        unsafe {
            let mut n = 0;
            if (self.count)(&mut n) != 0 {
                return None;
            }
            (0..n).find_map(|i| {
                let mut d: NvDevice = std::ptr::null_mut();
                let mut pci: NvPci = std::mem::zeroed();
                let found = (self.by_index)(i, &mut d) == 0
                    && (n == 1 || ((self.pci)(d, &mut pci) == 0 && Some(pci.bus) == bus));
                found.then_some(d)
            })
        }
    }

    fn read(&self, bus: Option<u32>, full: bool) -> Reading {
        let Some(d) = self.device(bus) else { return Reading::default() };
        let value = |f: NvValue| {
            let mut v = 0;
            // SAFETY: dispositivo da própria biblioteca e saída local.
            (unsafe { f(d, &mut v) } == 0).then_some(v)
        };
        let typed = |f: NvTyped, kind: u32| {
            let mut v = 0;
            // SAFETY: idem.
            (unsafe { f(d, kind, &mut v) } == 0).then_some(v)
        };
        let gpu_temp = typed(self.temperature, 0).map(|t| t as f32);
        if !full {
            return Reading { gpu_temp, ..Reading::default() };
        }
        Reading {
            gpu_temp,
            gpu_watts: value(self.power).map(|mw| mw as f32 / 1000.0),
            gpu_mhz: typed(self.clock, 0).map(|c| c as f32),
            gpu_mem_mhz: typed(self.clock, 2).map(|c| c as f32),
            fan_percent: value(self.fan),
            ..Reading::default()
        }
    }
}

// ───────────────────────── AMD ─────────────────────────

/// `AdapterInfo` do ADL no Windows.
#[repr(C)]
#[derive(Clone, Copy)]
struct AdlAdapter {
    size: i32,
    index: i32,
    udid: [u8; 256],
    bus: i32,
    device: i32,
    function: i32,
    vendor: i32,
    adapter_name: [u8; 256],
    display_name: [u8; 256],
    present: i32,
    exist: i32,
    driver_path: [u8; 256],
    driver_path_ext: [u8; 256],
    pnp: [u8; 256],
    os_display_index: i32,
}

const SENSORS: usize = 256;

/// `ADLPMLogDataOutput`: pares (há, valor) indexados por `ADL_PMLOG_SENSORS`.
#[repr(C)]
struct AdlLog {
    size: i32,
    sensors: [[i32; 2]; SENSORS],
}

impl AdlLog {
    fn get(&self, i: usize) -> Option<f32> {
        let [supported, value] = self.sensors[i];
        (supported != 0 && value > 0).then_some(value as f32)
    }
}

mod sensor {
    pub const CLK_GFX: usize = 1;
    pub const CLK_MEM: usize = 2;
    pub const TEMP_EDGE: usize = 8;
    pub const FAN_RPM: usize = 14;
    pub const FAN_PERCENT: usize = 15;
    pub const ASIC_POWER: usize = 23;
    pub const TEMP_HOTSPOT: usize = 27;
    pub const TEMP_GFX: usize = 28;
    pub const GFX_POWER: usize = 30;
    pub const TEMP_CPU: usize = 32;
    pub const CPU_POWER: usize = 33;
    pub const BOARD_POWER: usize = 73;
}

type AdlContext = *mut c_void;
type AdlAlloc = unsafe extern "system" fn(i32) -> *mut c_void;

unsafe extern "system" fn adl_alloc(size: i32) -> *mut c_void {
    CoTaskMemAlloc(size.max(0) as usize)
}

struct Adl {
    context: AdlContext,
    count: unsafe extern "C" fn(AdlContext, *mut i32) -> i32,
    info: unsafe extern "C" fn(AdlContext, *mut AdlAdapter, i32) -> i32,
    log: unsafe extern "C" fn(AdlContext, i32, *mut AdlLog) -> i32,
}

impl Adl {
    fn load() -> Option<Self> {
        let lib = library("atiadlxx.dll")?;
        // SAFETY: assinaturas do `adl_sdk` (display-library) da AMD.
        unsafe {
            let create: unsafe extern "C" fn(AdlAlloc, i32, *mut AdlContext) -> i32 = symbol(lib, b"ADL2_Main_Control_Create\0")?;
            let mut context: AdlContext = std::ptr::null_mut();
            // 1 = só as placas presentes.
            if create(adl_alloc, 1, &mut context) != 0 {
                return None;
            }
            Some(Self {
                context,
                count: symbol(lib, b"ADL2_Adapter_NumberOfAdapters_Get\0")?,
                info: symbol(lib, b"ADL2_Adapter_AdapterInfo_Get\0")?,
                log: symbol(lib, b"ADL2_New_QueryPMLogData_Get\0")?,
            })
        }
    }

    /// Índices ADL da placa no barramento `bus` (há um por saída de vídeo).
    fn indices(&self, bus: Option<u32>) -> Vec<i32> {
        // SAFETY: o vetor tem `n` entradas do tamanho informado.
        unsafe {
            let mut n = 0;
            if (self.count)(self.context, &mut n) != 0 || n <= 0 {
                return Vec::new();
            }
            let mut all = vec![std::mem::zeroed::<AdlAdapter>(); n as usize];
            let bytes = n * std::mem::size_of::<AdlAdapter>() as i32;
            if (self.info)(self.context, all.as_mut_ptr(), bytes) != 0 {
                return Vec::new();
            }
            all.iter().filter(|a| bus.is_none_or(|b| a.bus == b as i32)).map(|a| a.index).collect()
        }
    }

    fn read(&self, bus: Option<u32>) -> Reading {
        use sensor::*;
        for i in self.indices(bus) {
            // SAFETY: estrutura do tamanho que a biblioteca preenche.
            let mut log: AdlLog = unsafe { std::mem::zeroed() };
            log.size = std::mem::size_of::<AdlLog>() as i32;
            // SAFETY: contexto aberto e saída local.
            if unsafe { (self.log)(self.context, i, &mut log) } != 0 {
                continue;
            }
            return Reading {
                gpu_temp: log.get(TEMP_EDGE).or_else(|| log.get(TEMP_GFX)),
                gpu_hotspot: log.get(TEMP_HOTSPOT),
                gpu_watts: log.get(BOARD_POWER).or_else(|| log.get(ASIC_POWER)).or_else(|| log.get(GFX_POWER)),
                gpu_mhz: log.get(CLK_GFX),
                gpu_mem_mhz: log.get(CLK_MEM),
                fan_rpm: log.get(FAN_RPM).map(|v| v as u32),
                fan_percent: log.get(FAN_PERCENT).map(|v| v as u32),
                cpu_temp: log.get(TEMP_CPU),
                cpu_watts: log.get(CPU_POWER),
            };
        }
        Reading::default()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn layouts_match_the_driver_headers() {
        assert_eq!(std::mem::size_of::<super::AdlAdapter>(), 1572);
        assert_eq!(std::mem::offset_of!(super::AdlAdapter, bus), 264);
        assert_eq!(std::mem::size_of::<super::AdlLog>(), 2052);
        assert_eq!(std::mem::offset_of!(super::NvPci, bus), 20);
    }
}
