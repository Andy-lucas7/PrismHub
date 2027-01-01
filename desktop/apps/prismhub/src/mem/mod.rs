//! Para onde vai a memória (só com a feature `medir-memoria` e `PRISM_MEM=1`): a cada cinco segundos o
//! registro separa o que o app alocou, o que a wgpu reservou por nome, o que o driver e o Windows
//! puseram no processo e o que a placa diz ocupar.

pub mod faults;
pub mod floor;
pub mod resident;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO};
use windows::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, PAGE_WRITECOMBINE};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount, GetProcessTimes};

/// `PRISM_MEM` = milissegundos entre dois relatórios (menos de 100 = 5 s).
fn every() -> Duration {
    static EVERY: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| Duration::from_millis(std::env::var("PRISM_MEM").ok().and_then(|v| v.parse().ok()).filter(|n| *n >= 100).unwrap_or(5000)))
}

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
/// Alocações vivas de 64 KB ou mais: as que dá para achar pelo tamanho.
static BIG: AtomicUsize = AtomicUsize::new(0);
const BIG_FROM: usize = 64 << 10;

struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

fn grew(n: usize) {
    PEAK.fetch_max(LIVE.fetch_add(n, Relaxed) + n, Relaxed);
    if n >= BIG_FROM {
        BIG.fetch_add(n, Relaxed);
    }
}

fn shrank(n: usize) {
    LIVE.fetch_sub(n, Relaxed);
    if n >= BIG_FROM {
        BIG.fetch_sub(n, Relaxed);
    }
}

// SAFETY: repassa tudo ao alocador do sistema; só conta.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        grew(l.size());
        System.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        grew(l.size());
        System.alloc_zeroed(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        shrank(l.size());
        System.dealloc(p, l);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        shrank(l.size());
        grew(n);
        System.realloc(p, l, n)
    }
}

const fn mb(n: u64) -> f64 {
    n as f64 / 1_048_576.0
}

/// Chamar a cada volta do relógio da janela.
pub fn tick(gpu: Option<(&wgpu::Device, u64)>, state: &str) {
    thread_local!(static LAST: RefCell<Option<(Instant, u64)>> = const { RefCell::new(None) });
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("PRISM_MEM").is_some()) {
        return;
    }
    let cpu = cpu_time();
    let busy = LAST.with_borrow_mut(|l| {
        let before = *l;
        if before.is_some_and(|(t, _)| t.elapsed() < every()) {
            return None;
        }
        *l = Some((Instant::now(), cpu));
        Some(before.map_or(0.0, |(t, c)| (cpu - c) as f64 / 1e5 / t.elapsed().as_secs_f64()))
    });
    if let Some(busy) = busy {
        report(gpu, state, busy);
    }
}

/// Tempo de CPU do processo, em unidades de 100 ns.
fn cpu_time() -> u64 {
    let (mut a, mut b, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
    }
    let n = |f: windows::Win32::Foundation::FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    n(k) + n(u)
}

fn report(gpu: Option<(&wgpu::Device, u64)>, state: &str, busy: f64) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    let mut handles = 0;
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), m.cb);
        let _ = GetProcessHandleCount(GetCurrentProcess(), &mut handles);
    }
    let (private, combined, mapped, image, top) = regions();
    eprintln!(
        "[mem] {state}: privada {:.1} MB, residente {:.1}; nossa {:.1} (pico {:.1}, blocos grandes {:.1}); páginas privadas {private:.1}, write-combine {combined:.1}, mapeadas {mapped:.1}, dlls {image:.1}; handles {handles}; cpu {busy:.2}% de um núcleo",
        mb(m.PrivateUsage as u64),
        mb(m.WorkingSetSize as u64),
        mb(LIVE.load(Relaxed) as u64),
        mb(PEAK.swap(LIVE.load(Relaxed), Relaxed) as u64),
        mb(BIG.load(Relaxed) as u64),
    );
    eprintln!("[mem]   maiores regiões privadas (MB): {top}");
    for (name, local, shared) in video() {
        eprintln!("[mem]   {name}: placa {:.1} MB, compartilhada {:.1}", mb(local), mb(shared));
    }
    let Some((device, images)) = gpu else { return };
    let n = device.get_internal_counters().hal;
    eprintln!(
        "[mem]   vivos: {} encoders, {} pipelines, {} texturas, {} views, {} buffers, {} grupos, {} alocações",
        n.command_encoders.read(), n.render_pipelines.read(), n.textures.read(), n.texture_views.read(), n.buffers.read(), n.bind_groups.read(), n.memory_allocations.read(),
    );
    let Some(r) = device.generate_allocator_report() else { return };
    let mut by: HashMap<&str, (u32, u64)> = HashMap::new();
    for a in &r.allocations {
        let e = by.entry(if a.name.is_empty() { "--" } else { &a.name }).or_default();
        e.0 += 1;
        e.1 += a.size;
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_unstable_by_key(|b| std::cmp::Reverse(b.1 .1));
    let list: Vec<String> = by.iter().take(14).map(|(n, (c, s))| format!("{n} {c}x {:.1}", mb(*s))).collect();
    eprintln!("[mem]   wgpu: usa {:.1} MB de {:.1} em {} blocos; cache de imagens {:.1}; {}", mb(r.total_allocated_bytes), mb(r.total_reserved_bytes), r.blocks.len(), mb(images), list.join(", "));
}

/// MB confirmados: privados, desses os write-combine (o driver e os buffers da GPU), mapeados e dlls.
fn regions() -> (f64, f64, f64, f64, String) {
    let (mut private, mut combined, mut mapped, mut image) = (0u64, 0u64, 0u64, 0u64);
    let mut by_base: HashMap<usize, u64> = HashMap::new();
    let mut at = 0usize;
    let mut i = MEMORY_BASIC_INFORMATION::default();
    while unsafe { VirtualQuery(Some(at as *const _), &mut i, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } != 0 {
        let n = i.RegionSize as u64;
        if i.State == MEM_COMMIT {
            if i.Type == MEM_IMAGE {
                image += n;
            } else if i.Type == MEM_MAPPED {
                mapped += n;
            } else {
                private += n;
                if i.Protect.0 & PAGE_WRITECOMBINE.0 != 0 {
                    combined += n;
                }
                *by_base.entry(i.AllocationBase as usize).or_default() += n;
            }
        }
        let Some(next) = (i.BaseAddress as usize).checked_add(i.RegionSize) else { break };
        at = next;
    }
    let mut top: Vec<u64> = by_base.into_values().collect();
    top.sort_unstable_by_key(|n| std::cmp::Reverse(*n));
    let list: Vec<String> = top.iter().take(16).map(|n| format!("{:.1}", mb(*n))).collect();
    (mb(private), mb(combined), mb(mapped), mb(image), list.join(" "))
}

/// O que cada placa diz que este processo ocupa nela e na memória do PC.
fn video() -> Vec<(String, u64, u64)> {
    thread_local!(static CARDS: Vec<(String, IDXGIAdapter3)> = cards());
    fn cards() -> Vec<(String, IDXGIAdapter3)> {
        let Ok(f) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return Vec::new() };
        (0..)
            .map_while(|i| unsafe { f.EnumAdapters1(i) }.ok())
            .filter_map(|a| {
                let d = unsafe { a.GetDesc1() }.ok()?;
                let name = String::from_utf16_lossy(&d.Description);
                Some((name.trim_end_matches('\0').to_string(), a.cast().ok()?))
            })
            .collect()
    }
    CARDS.with(|cards| {
        cards
            .iter()
            .map(|(name, a)| {
                let used = |group| {
                    let mut i = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                    unsafe { a.QueryVideoMemoryInfo(0, group, &mut i) }.map_or(0, |()| i.CurrentUsage)
                };
                (name.clone(), used(DXGI_MEMORY_SEGMENT_GROUP_LOCAL), used(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL))
            })
            .filter(|v| v.1 + v.2 > 0)
            .collect()
    })
}
