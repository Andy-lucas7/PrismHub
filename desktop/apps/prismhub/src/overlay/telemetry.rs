//! Números do PC para o painel de desempenho, todos lidos sem driver de kernel e sem tocar no jogo:
//! CPU e RAM pelo Windows, GPU pelos contadores e pelo WDDM (`D3DKMT`), watts pelo medidor de
//! energia do Windows, pela bateria e pela biblioteca do próprio driver ([`super::vendor`]).
//!
//! O que não houver como ler fica `None`: nada é estimado. A temperatura da CPU em especial só sai
//! de um driver de kernel; sem ele vale a que o driver da AMD informa ou a zona térmica da placa.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERADDRESS,
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_NODE_PERFDATA, D3DKMT_OPENADAPTERFROMLUID,
    D3DKMT_QUERYADAPTERINFO, KMTQAITYPE_ADAPTERADDRESS, KMTQAITYPE_ADAPTERPERFDATA, KMTQAITYPE_NODEPERFDATA,
    KMTQUERYADAPTERINFOTYPE,
};
use windows::Win32::Foundation::{FILETIME, LUID};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
};
use windows::Win32::System::Power::{CallNtPowerInformation, SystemBatteryState, SYSTEM_BATTERY_STATE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use super::vendor::{Vendor, NVIDIA};

/// Núcleos lógicos desenhados no painel completo.
pub const MAX_CORES: usize = 64;
const GB: f32 = 1024.0 * 1024.0 * 1024.0;
/// Sem o teto de 100: com turbo o desempenho passa da frequência base.
const NOCAP: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    /// Uso total da CPU, %.
    pub cpu: f32,
    /// Uso de cada núcleo lógico, %; valem os `ncores` primeiros.
    pub cores: [u8; MAX_CORES],
    pub ncores: usize,
    pub cpu_mhz: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    /// Temperatura da zona térmica da placa (ACPI): não é o sensor da CPU.
    pub board_temp: Option<f32>,
    pub gpu: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_hotspot: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mhz: Option<f32>,
    pub gpu_mem_mhz: Option<f32>,
    pub fan_rpm: Option<u32>,
    pub fan_percent: Option<u32>,
    /// Memória de vídeo dedicada em uso e total, e a RAM emprestada à GPU, em GB.
    pub vram_used: Option<f32>,
    pub vram_total: Option<f32>,
    pub vram_shared: Option<f32>,
    pub ram_used: f32,
    pub ram_total: f32,
    pub battery: Option<crate::system::Battery>,
    /// Consumo do aparelho inteiro, pela descarga da bateria (só fora da tomada).
    pub system_watts: Option<f32>,
    /// Quanto a bateria ainda dura, em segundos.
    pub battery_secs: Option<u32>,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            cores: [0; MAX_CORES],
            cpu: 0.0,
            ncores: 0,
            cpu_mhz: None,
            cpu_temp: None,
            cpu_watts: None,
            board_temp: None,
            gpu: None,
            gpu_temp: None,
            gpu_hotspot: None,
            gpu_watts: None,
            gpu_mhz: None,
            gpu_mem_mhz: None,
            fan_rpm: None,
            fan_percent: None,
            vram_used: None,
            vram_total: None,
            vram_shared: None,
            ram_used: 0.0,
            ram_total: 0.0,
            battery: None,
            system_watts: None,
            battery_secs: None,
        }
    }
}

impl Stats {
    /// Uma leitura de `depth`, com o que ela não trouxe como estava em `old`.
    pub fn over(self, old: &Self, depth: Depth) -> Self {
        let board_temp = if depth >= Depth::Basic { self.board_temp } else { old.board_temp };
        if depth == Depth::Full {
            return self;
        }
        if depth == Depth::Windows {
            return Self {
                gpu_hotspot: self.gpu_hotspot.or(old.gpu_hotspot),
                gpu_watts: self.gpu_watts.or(old.gpu_watts),
                fan_percent: self.fan_percent.or(old.fan_percent),
                ..self
            };
        }
        Self {
            cpu: self.cpu,
            cpu_temp: self.cpu_temp,
            board_temp,
            gpu: self.gpu,
            gpu_temp: self.gpu_temp,
            ram_used: self.ram_used,
            ram_total: self.ram_total,
            battery: self.battery,
            ..*old
        }
    }
}

// ───────────────────────── Contadores do Windows ─────────────────────────

/// Uma coleta lê todos os contadores da consulta, usados ou não: cada grupo tem a sua, aberta só quando
/// alguém mostra o que ela traz.
struct Counters<const N: usize> {
    query: isize,
    all: [Option<isize>; N],
}

/// Uso da GPU por motor.
fn engines() -> Option<Counters<1>> {
    Counters::open([w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage")])
}

/// Memória de vídeo dedicada e compartilhada, uso de cada núcleo e relógio da CPU.
fn details() -> Option<Counters<4>> {
    Counters::open([
        w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
        w!("\\GPU Adapter Memory(*)\\Shared Usage"),
        w!("\\Processor Information(*)\\% Processor Utility"),
        w!("\\Processor Information(_Total)\\% Processor Performance"),
    ])
}

/// Consumo da CPU.
fn energy() -> Option<Counters<1>> {
    Counters::open([w!("\\Energy Meter(*)\\Power")])
}

/// Temperatura da placa (ACPI).
fn thermal() -> Option<Counters<1>> {
    Counters::open([w!("\\Thermal Zone Information(*)\\High Precision Temperature")])
}

/// Temperatura e consumo da CPU mudam devagar, e perguntar por eles passa pelo firmware.
const SLOW: Duration = Duration::from_secs(2);
/// Depois disto sem amostras, a próxima mediria o tempo todo em que ninguém olhava.
const STALE: Duration = Duration::from_secs(3);
const FRESH: Duration = Duration::from_millis(120);

/// Lugar de cada contador em [`details`].
const DEDICATED: usize = 0;
const SHARED: usize = 1;
const CORES: usize = 2;
const PERFORMANCE: usize = 3;

/// Quanto da leitura alguém está mostrando.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Depth {
    /// Uso, memória, bateria e temperatura da GPU (Início da sobreposição).
    Summary,
    /// Mais a temperatura da placa (HUD básico).
    Basic,
    /// Tudo o que se sabe sem a biblioteca da NVIDIA (a leitura adiantada ao abrir a sobreposição).
    Windows,
    /// Tudo (aba Desempenho e HUD completo).
    Full,
}

impl<const N: usize> Counters<N> {
    fn open(paths: [PCWSTR; N]) -> Option<Self> {
        let mut query = 0isize;
        // SAFETY: consulta nova, fechada no `Drop`.
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: PCWSTR| {
            let mut c = 0isize;
            // SAFETY: caminho terminado em zero e consulta aberta.
            (unsafe { PdhAddEnglishCounterW(query, path, 0, &mut c) } == 0).then_some(c)
        };
        let me = Self { query, all: paths.map(add) };
        me.collect();
        Some(me)
    }

    fn collect(&self) {
        // SAFETY: consulta aberta.
        unsafe { PdhCollectQueryData(self.query) };
    }

    /// Nome e valor de cada instância do contador.
    fn read(&self, i: usize) -> Vec<(String, f64)> {
        let Some(c) = self.all[i] else { return Vec::new() };
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: a primeira chamada só mede; o buffer da segunda tem ao menos `size` bytes e está
        // alinhado como o item. Os nomes apontam para dentro dele.
        unsafe {
            let _ = PdhGetFormattedCounterArrayW(c, NOCAP, &mut size, &mut count, None);
            if size == 0 {
                return Vec::new();
            }
            let n = size as usize / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1;
            let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity(n);
            if PdhGetFormattedCounterArrayW(c, NOCAP, &mut size, &mut count, Some(buf.as_mut_ptr())) != 0 {
                return Vec::new();
            }
            buf.set_len(count as usize);
            buf.iter()
                // 0 = válido, 1 = válido e novo.
                .filter(|it| it.FmtValue.CStatus <= 1)
                .map(|it| (it.szName.to_string().unwrap_or_default(), it.FmtValue.Anonymous.doubleValue))
                .collect()
        }
    }
}

impl<const N: usize> Drop for Counters<N> {
    fn drop(&mut self) {
        // SAFETY: consulta aberta por este valor.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// `pid_4_luid_0x00000000_0x0000D1B5_phys_0_…` → o LUID do adaptador num número só.
fn luid_of(instance: &str) -> Option<u64> {
    let mut parts = instance.split_once("luid_")?.1.split('_');
    let mut hex = || u64::from_str_radix(parts.next()?.trim_start_matches("0x"), 16).ok();
    Some(hex()? << 32 | hex()?)
}

/// Uso 3D por adaptador: cada motor soma os processos, e vale o motor mais ocupado.
fn usage_by_adapter(items: &[(String, f64)]) -> HashMap<u64, f32> {
    let mut engines: HashMap<(u64, &str), f64> = HashMap::new();
    for (name, v) in items {
        let (Some(luid), Some(eng)) = (luid_of(name), name.split_once("_eng_")) else { continue };
        *engines.entry((luid, eng.1)).or_default() += v;
    }
    let mut out: HashMap<u64, f32> = HashMap::new();
    for ((luid, _), v) in engines {
        let best = out.entry(luid).or_default();
        *best = best.max(v.min(100.0) as f32);
    }
    out
}

/// `"0,3"` (grupo, núcleo) em ordem; os totais ficam de fora.
fn cores_in_order(items: &[(String, f64)]) -> Vec<u8> {
    let mut cores: Vec<((u32, u32), u8)> = items
        .iter()
        .filter_map(|(name, v)| {
            let (group, core) = name.split_once(',')?;
            Some(((group.parse().ok()?, core.parse().ok()?), v.clamp(0.0, 100.0).round() as u8))
        })
        .collect();
    cores.sort_unstable();
    cores.into_iter().map(|(_, v)| v).collect()
}

/// Décimos de kelvin → a zona mais quente, em °C.
fn hottest_zone(items: &[(String, f64)]) -> Option<f32> {
    items.iter().map(|(_, v)| (*v / 10.0 - 273.15) as f32).filter(|t| (10.0..=120.0).contains(t)).max_by(f32::total_cmp)
}

/// Milliwatts do pacote da CPU (as instâncias `…_PKG`, uma por soquete).
fn package_watts(items: &[(String, f64)]) -> Option<f32> {
    let mw: f64 = items.iter().filter(|(n, _)| n.to_ascii_uppercase().ends_with("_PKG")).map(|(_, v)| *v).sum();
    (mw > 0.0).then_some((mw / 1000.0) as f32)
}

// ───────────────────────── Adaptadores ─────────────────────────

struct Adapter {
    luid: u64,
    vendor: u32,
    dedicated: u64,
    /// Handle do `D3DKMT` (0 = não abriu).
    kmt: u32,
    /// Barramento PCI, para achar a mesma placa na biblioteca do driver.
    bus: Option<u32>,
}

impl Adapter {
    fn list() -> Vec<Self> {
        let mut out = Vec::new();
        // SAFETY: só consulta; cada handle do `D3DKMT` é fechado no `Drop`.
        unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
            let mut i = 0;
            while let Ok(a) = factory.EnumAdapters1(i) {
                i += 1;
                let Ok(d) = a.GetDesc1() else { continue };
                if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let mut open = D3DKMT_OPENADAPTERFROMLUID {
                    AdapterLuid: LUID { LowPart: d.AdapterLuid.LowPart, HighPart: d.AdapterLuid.HighPart },
                    ..Default::default()
                };
                let kmt = if D3DKMTOpenAdapterFromLuid(&mut open).is_ok() { open.hAdapter } else { 0 };
                let mut me = Self {
                    luid: (d.AdapterLuid.HighPart as u32 as u64) << 32 | d.AdapterLuid.LowPart as u64,
                    vendor: d.VendorId,
                    dedicated: d.DedicatedVideoMemory as u64,
                    kmt,
                    bus: None,
                };
                // Tela virtual repete a placa com o barramento todo em 1.
                let address = me.query(KMTQAITYPE_ADAPTERADDRESS, D3DKMT_ADAPTERADDRESS::default());
                me.bus = address.map(|a| a.BusNumber).filter(|b| *b != u32::MAX);
                out.push(me);
            }
        }
        out
    }

    fn query<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, mut data: T) -> Option<T> {
        if self.kmt == 0 {
            return None;
        }
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.kmt,
            Type: kind,
            pPrivateDriverData: std::ptr::from_mut(&mut data).cast(),
            PrivateDriverDataSize: std::mem::size_of::<T>() as u32,
        };
        // SAFETY: o buffer é a própria `data`, com o tamanho informado.
        unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok().then_some(data)
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        if self.kmt != 0 {
            // SAFETY: handle aberto por este valor.
            let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.kmt }) };
        }
    }
}

/// Ordem de preferência entre adaptadores: uso, endereço PCI real, memória própria.
fn rank(usage: Option<f32>, bus: Option<u32>, dedicated: u64) -> (u32, bool, u64) {
    (usage.unwrap_or(0.0).round() as u32, bus.is_some(), dedicated)
}

// ───────────────────────── Amostra ─────────────────────────

fn base_mhz() -> Option<f32> {
    let mut v = 0u32;
    let mut len = 4u32;
    // SAFETY: valor DWORD no buffer de 4 bytes.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            w!("~MHz"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut v).cast()),
            Some(&mut len),
        )
    };
    (r.is_ok() && v > 0).then_some(v as f32)
}

fn battery_state() -> Option<SYSTEM_BATTERY_STATE> {
    let mut s = SYSTEM_BATTERY_STATE::default();
    // SAFETY: o buffer de saída tem o tamanho informado.
    let r = unsafe {
        CallNtPowerInformation(
            SystemBatteryState,
            None,
            0,
            Some(std::ptr::from_mut(&mut s).cast()),
            std::mem::size_of::<SYSTEM_BATTERY_STATE>() as u32,
        )
    };
    r.is_ok().then_some(s)
}

fn filetime(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

pub struct Probe {
    last: Option<(u64, u64)>,
    engines: Option<Counters<1>>,
    details: Lazy<4>,
    energy: Lazy<1>,
    thermal: Lazy<1>,
    /// Última leitura do que muda devagar: consumo da CPU e temperatura da placa.
    cpu_watts: Option<f32>,
    board_temp: Option<f32>,
    /// Quando cada profundidade foi lida pela última vez.
    read: [Option<Instant>; 4],
    adapters: Vec<Adapter>,
    vendor: Vendor,
    base_mhz: Option<f32>,
}

/// Um grupo de contadores aberto no primeiro uso. `Some(None)` = este Windows não o tem.
struct Lazy<const N: usize> {
    open: fn() -> Option<Counters<N>>,
    counters: Option<Option<Counters<N>>>,
    at: Option<Instant>,
}

impl<const N: usize> Lazy<N> {
    fn new(open: fn() -> Option<Counters<N>>) -> Self {
        Self { open, counters: None, at: None }
    }

    /// Lê de novo, se já passou `every` da última vez.
    fn collect(&mut self, every: Duration) -> Option<&Counters<N>> {
        if self.at.is_some_and(|t| t.elapsed() < every) {
            return None;
        }
        self.at = Some(Instant::now());
        let c = self.counters.get_or_insert_with(self.open).as_ref()?;
        c.collect();
        Some(c)
    }
}

impl Probe {
    pub fn new() -> Self {
        Self {
            last: None,
            engines: engines(),
            details: Lazy::new(details),
            energy: Lazy::new(energy),
            thermal: Lazy::new(thermal),
            cpu_watts: None,
            board_temp: None,
            read: [None; 4],
            adapters: Adapter::list(),
            vendor: Vendor::default(),
            base_mhz: base_mhz(),
        }
    }

    /// Só CPU, RAM e uso da GPU: barato e sem acordar a placa dedicada (widgets do Início).
    pub fn usage(&mut self) -> Stats {
        self.light().0
    }

    fn light(&mut self) -> (Stats, HashMap<u64, f32>) {
        let mut s = Stats::default();
        self.cpu_and_ram(&mut s);
        let mut usage = HashMap::new();
        if let Some(c) = &self.engines {
            c.collect();
            usage = usage_by_adapter(&c.read(0));
        }
        s.gpu = self.adapter(&usage).and_then(|a| usage.get(&a.luid).copied());
        (s, usage)
    }

    /// O mesmo, com a temperatura da GPU. Só pergunta a uma placa que já está trabalhando: perguntar
    /// a uma dedicada parada a acordaria.
    pub fn usage_with_temp(&mut self) -> Stats {
        let (mut s, usage) = self.light();
        if s.gpu.is_some_and(|u| u >= 1.0) {
            self.gpu(&mut s, &usage, Depth::Summary);
        }
        s
    }

    /// O que `depth` mostra, medido desde a última vez. Sem uma leitura recente dela, mede agora um
    /// intervalo curto: o outro contaria o tempo todo em que ninguém olhava.
    pub fn sample(&mut self, depth: Depth) -> Stats {
        // A mais funda inclui as outras.
        let recent = self.read[depth as usize..].iter().flatten().any(|t| t.elapsed() < STALE);
        if !recent {
            self.take(depth, Duration::ZERO);
            std::thread::sleep(FRESH);
        }
        self.read[depth as usize] = Some(Instant::now());
        self.take(depth, if recent { SLOW } else { Duration::ZERO })
    }

    fn take(&mut self, depth: Depth, slow: Duration) -> Stats {
        let full = depth >= Depth::Windows;
        let (mut s, usage) = self.light();
        if let Some(c) = full.then(|| self.details.collect(Duration::ZERO)).flatten() {
            let cores = cores_in_order(&c.read(CORES));
            s.ncores = cores.len().min(MAX_CORES);
            s.cores[..s.ncores].copy_from_slice(&cores[..s.ncores]);
            let perf = c.read(PERFORMANCE).first().map(|p| p.1 as f32);
            s.cpu_mhz = self.base_mhz.zip(perf).filter(|p| p.1 > 0.0).map(|(base, p)| base * p / 100.0);
        }
        if full {
            if let Some(c) = self.energy.collect(slow) {
                self.cpu_watts = package_watts(&c.read(0));
            }
            s.cpu_watts = self.cpu_watts;
        }
        if depth >= Depth::Basic {
            if let Some(c) = self.thermal.collect(slow) {
                self.board_temp = hottest_zone(&c.read(0));
            }
            s.board_temp = self.board_temp;
        }
        self.gpu(&mut s, &usage, depth);
        s.battery = crate::system::power::battery();
        if full && s.battery.is_some() {
            if let Some(b) = battery_state() {
                // `Rate` é um inteiro com sinal, em mW; negativo = descarregando.
                let rate = b.Rate as i32;
                if b.Discharging.0 != 0 && rate < 0 && rate != i32::MIN {
                    s.system_watts = Some(-rate as f32 / 1000.0);
                    s.battery_secs = (b.EstimatedTime != u32::MAX && b.EstimatedTime > 0).then_some(b.EstimatedTime);
                }
            }
        }
        s
    }

    fn cpu_and_ram(&mut self, s: &mut Stats) {
        // SAFETY: estruturas locais com o tamanho certo.
        unsafe {
            let (mut idle, mut kern, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut idle), Some(&mut kern), Some(&mut user)).is_ok() {
                let (i, t) = (filetime(idle), filetime(kern) + filetime(user));
                if let Some((li, lt)) = self.last {
                    let dt = t.saturating_sub(lt).max(1);
                    s.cpu = (100.0 * (1.0 - i.saturating_sub(li) as f32 / dt as f32)).clamp(0.0, 100.0);
                }
                self.last = Some((i, t));
            }
            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                s.ram_total = m.ullTotalPhys as f32 / GB;
                s.ram_used = (m.ullTotalPhys - m.ullAvailPhys) as f32 / GB;
            }
        }
    }

    /// A placa mais ocupada (a do jogo); empatadas, a de verdade e com mais memória própria.
    fn adapter(&self, usage: &HashMap<u64, f32>) -> Option<&Adapter> {
        self.adapters.iter().max_by_key(|a| rank(usage.get(&a.luid).copied(), a.bus, a.dedicated))
    }

    /// `full` = tudo o que a placa informa; senão, só as temperaturas.
    fn gpu(&mut self, s: &mut Stats, usage: &HashMap<u64, f32>, depth: Depth) {
        let full = depth >= Depth::Windows;
        let Some(a) = self.adapter(usage) else { return };
        if let Some(c) = self.details.counters.as_ref().and_then(Option::as_ref).filter(|_| full) {
            let of = |i| c.read(i).into_iter().find(|(n, _)| luid_of(n) == Some(a.luid)).map(|(_, v)| v as f32 / GB);
            s.vram_used = of(DEDICATED);
            s.vram_shared = of(SHARED);
        }
        s.vram_total = (a.dedicated > 0).then_some(a.dedicated as f32 / GB);
        if let Some(p) = a.query(KMTQAITYPE_ADAPTERPERFDATA, D3DKMT_ADAPTER_PERFDATA::default()) {
            // Zero = o driver não informa.
            s.gpu_temp = (p.Temperature > 0).then_some(p.Temperature as f32 / 10.0);
            s.fan_rpm = (p.FanRPM > 0).then_some(p.FanRPM);
            s.gpu_mem_mhz = (p.MemoryFrequency > 0).then_some((p.MemoryFrequency / 1_000_000) as f32);
        }
        if let Some(n) = full.then(|| a.query(KMTQAITYPE_NODEPERFDATA, D3DKMT_NODE_PERFDATA::default())).flatten() {
            s.gpu_mhz = (n.Frequency > 0).then_some((n.Frequency / 1_000_000) as f32);
        }
        // A biblioteca da NVIDIA deixa 20 MB no programa até ele sair, e a temperatura o Windows já deu.
        if a.vendor == NVIDIA && depth != Depth::Full && s.gpu_temp.is_some() {
            return;
        }
        // O que a biblioteca do driver souber vale mais que o número genérico do Windows.
        let (vendor, bus) = (a.vendor, a.bus);
        let v = self.vendor.read(vendor, bus, full);
        s.gpu_temp = v.gpu_temp.or(s.gpu_temp);
        s.gpu_hotspot = v.gpu_hotspot;
        s.gpu_watts = v.gpu_watts;
        s.gpu_mhz = v.gpu_mhz.or(s.gpu_mhz);
        s.gpu_mem_mhz = v.gpu_mem_mhz.or(s.gpu_mem_mhz);
        s.fan_rpm = v.fan_rpm.or(s.fan_rpm);
        s.fan_percent = v.fan_percent;
        s.cpu_temp = v.cpu_temp;
        s.cpu_watts = s.cpu_watts.or(v.cpu_watts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shallow_reading_keeps_what_it_did_not_read() {
        let old = Stats { cpu: 10.0, board_temp: Some(40.0), cpu_watts: Some(30.0), gpu_temp: Some(50.0), ncores: 8, ..Stats::default() };
        let new = Stats { cpu: 20.0, ..Stats::default() };
        let s = new.over(&old, Depth::Summary);
        assert_eq!((s.cpu, s.gpu_temp, s.board_temp, s.cpu_watts, s.ncores), (20.0, None, Some(40.0), Some(30.0), 8));
        assert_eq!(new.over(&old, Depth::Basic).board_temp, None);
        assert_eq!(new.over(&old, Depth::Full).ncores, 0);
        let old = Stats { gpu_watts: Some(90.0), ..old };
        let s = new.over(&old, Depth::Windows);
        assert_eq!((s.gpu_watts, s.ncores), (Some(90.0), 0));
    }

    fn thread_cpu_ms() -> f64 {
        let mut t = [FILETIME::default(); 4];
        let [a, b, kernel, user] = &mut t;
        // SAFETY: saídas locais; a thread é a atual.
        let _ = unsafe { windows::Win32::System::Threading::GetThreadTimes(windows::Win32::System::Threading::GetCurrentThread(), a, b, kernel, user) };
        (filetime(*kernel) + filetime(*user)) as f64 / 10_000.0
    }

    fn items(v: &[(&str, f64)]) -> Vec<(String, f64)> {
        v.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    /// `cargo test -- --ignored --nocapture reads_this_pc`: mostra o que este PC informa.
    #[test]
    #[ignore]
    fn reads_this_pc() {
        use super::super::fps;
        fps::start();
        let mut p = Probe::new();
        for a in &p.adapters {
            println!("placa {:04X} dedicada {} MB kmt {} barramento {:?} luid {:X}", a.vendor, a.dedicated >> 20, a.kmt != 0, a.bus, a.luid);
        }
        // Quanto de CPU custa cada profundidade, por leitura (a 2 por segundo, 10 ms são 2% de um núcleo).
        for depth in [Depth::Summary, Depth::Basic, Depth::Windows, Depth::Full] {
            p.sample(depth);
            let before = thread_cpu_ms();
            let n = 20;
            for _ in 0..n {
                std::thread::sleep(Duration::from_millis(100));
                p.sample(depth);
            }
            println!("{depth:?}: {:.2} ms de CPU por leitura", (thread_cpu_ms() - before) / f64::from(n));
        }
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_secs(2));
            println!("{:#?}", p.sample(Depth::Full));
        }
        println!("fps: negado={} falhou={}", fps::denied(), fps::failed());
        let front = super::super::sys::foreground();
        if let Some(f) = front {
            println!("na frente: {:?} {:?}", f.exe, fps::sample(f.pid, fps::now()).map(|s| (s.fps, s.low)));
        }
        println!("apresentando: {:?}", fps::active(fps::now()));
        fps::stop();
    }

    #[test]
    fn busiest_engine_of_each_adapter() {
        let u = usage_by_adapter(&items(&[
            ("pid_1_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D", 30.0),
            ("pid_2_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D", 25.0),
            ("pid_1_luid_0x00000000_0x0000AAAA_phys_0_eng_1_engtype_3D", 10.0),
            ("pid_1_luid_0x00000001_0x0000BBBB_phys_0_eng_0_engtype_3D", 140.0),
        ]));
        assert_eq!(u[&0xAAAA], 55.0);
        assert_eq!(u[&0x1_0000_BBBB], 100.0);
    }

    #[test]
    fn idle_virtual_display_does_not_take_the_place_of_the_card() {
        assert!(rank(Some(0.0), Some(43), 8) > rank(None, None, 8));
        assert!(rank(Some(30.0), None, 0) > rank(Some(0.0), Some(43), 8));
    }

    #[test]
    fn cores_sorted_without_totals() {
        let c = cores_in_order(&items(&[("0,10", 10.0), ("_Total", 50.0), ("0,2", 2.0), ("0,_Total", 50.0), ("1,0", 130.0)]));
        assert_eq!(c, [2, 10, 100]);
    }

    #[test]
    fn thermal_zone_and_package_power() {
        let t = hottest_zone(&items(&[("a", 3232.0), ("b", 0.0), ("c", 3012.0)])).unwrap();
        assert!((t - 50.05).abs() < 0.1);
        assert_eq!(package_watts(&items(&[("RAPL_Package0_PKG", 15500.0), ("RAPL_Package0_PP0", 9000.0)])), Some(15.5));
        assert_eq!(package_watts(&items(&[("Battery", 5.0)])), None);
    }
}
