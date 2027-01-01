//! FPS e frametime sem hook no jogo: escuta, por ETW, os avisos de Present que o próprio Windows
//! emite (o mesmo caminho do PresentMon). `Present_Start` do DXGI cobre DirectX 10, 11 e 12;
//! `Present_Info` do DxgKrnl cobre o que não passa por ele (Vulkan, OpenGL e DirectX 9).
//!
//! A sobreposição pausa o jogo ao abrir, então os quadros têm de ter sido contados antes: a sessão fica
//! aberta com o hub acordado ou com um jogo aberto ([`keep`]). Dormindo na área de trabalho ela fecha,
//! ou o Windows acordaria o hub a cada segundo para contar os quadros do navegador. Só o evento de
//! Present é entregue (filtro por id no próprio Windows).
//!
//! Sessões de tempo real pedem o PrismHub como administrador ou o usuário no grupo "Usuários de log
//! de desempenho" ([`super::perflog`] põe o usuário lá).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW, CONTROLTRACE_HANDLE,
    ENABLE_TRACE_PARAMETERS, ENABLE_TRACE_PARAMETERS_VERSION_2, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
    EVENT_FILTER_DESCRIPTOR, EVENT_FILTER_TYPE_EVENT_ID, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP,
    EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Microsoft-Windows-DXGI, `Present_Start`.
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const DXGI_PRESENT: u16 = 42;
/// Microsoft-Windows-DxgKrnl, `Present_Info` (palavra-chave `Present`).
const DXGKRNL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const KERNEL_PRESENT: u16 = 184;
const KERNEL_KEYWORD: u64 = 0x0800_0000;
const SESSION: &str = "PrismHub-FPS";
/// Quadros guardados por processo: 10 s a 240 fps.
const KEEP: usize = 2400;
/// Quadros desenhados no gráfico de frametime.
pub const GRAPH: usize = 120;

const OFF: u8 = 0;
const STARTING: u8 = 1;
const RUNNING: u8 = 2;
const DENIED: u8 = 3;
const FAILED: u8 = 4;

static STATE: AtomicU8 = AtomicU8::new(OFF);
static CONTROL: Mutex<Option<u64>> = Mutex::new(None);
static FRAMES: Mutex<Option<HashMap<u32, Process>>> = Mutex::new(None);

/// Carimbos (QPC) dos Presents de um processo, por origem.
#[derive(Default)]
struct Process {
    dxgi: VecDeque<i64>,
    kernel: VecDeque<i64>,
}

impl Process {
    fn last(&self) -> i64 {
        self.dxgi.back().copied().max(self.kernel.back().copied()).unwrap_or(0)
    }
}

fn frequency() -> i64 {
    let mut f = 0i64;
    // SAFETY: saída local.
    let _ = unsafe { QueryPerformanceFrequency(&mut f) };
    f.max(1)
}

/// O relógio dos carimbos.
pub fn now() -> i64 {
    let mut t = 0i64;
    // SAFETY: saída local.
    let _ = unsafe { QueryPerformanceCounter(&mut t) };
    t
}

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    let Some(r) = rec.as_ref() else { return };
    let h = &r.EventHeader;
    let kernel = match h.EventDescriptor.Id {
        DXGI_PRESENT if h.ProviderId == DXGI => false,
        KERNEL_PRESENT if h.ProviderId == DXGKRNL => true,
        _ => return,
    };
    let Ok(mut frames) = FRAMES.lock() else { return };
    let map = frames.get_or_insert_with(HashMap::new);
    if !map.contains_key(&h.ProcessId) {
        // Processo novo: esquece os que pararam de apresentar há meio minuto.
        let old = h.TimeStamp - 30 * frequency();
        map.retain(|_, p| p.last() >= old);
    }
    let p = map.entry(h.ProcessId).or_default();
    let q = if kernel { &mut p.kernel } else { &mut p.dxgi };
    if q.len() == KEEP {
        q.pop_front();
    }
    q.push_back(h.TimeStamp);
}

#[derive(Debug, Clone, Copy)]
pub struct FrameStats {
    /// Média do último segundo.
    pub fps: f32,
    pub frame_ms: f32,
    /// FPS do 1% de quadros mais lentos dos últimos 10 s.
    pub low: f32,
    /// Frametimes mais recentes, em ms; valem os `len` primeiros, do mais antigo ao mais novo.
    pub graph: [f32; GRAPH],
    pub len: usize,
}

/// Números a partir dos carimbos até `at`; `None` se o processo não apresentava mais ali.
fn stats(q: &VecDeque<i64>, at: i64, freq: i64) -> Option<FrameStats> {
    let end = q.partition_point(|t| *t <= at);
    let last = *q.get(end.checked_sub(1)?)?;
    // O Windows entrega os eventos em lotes de até um segundo.
    if at - last > freq * 5 / 2 {
        return None;
    }
    let from = |seconds: i64| q.partition_point(|t| *t < last - seconds * freq);
    let ms = |a: usize| (q[a] - q[a - 1]) as f32 * 1000.0 / freq as f32;
    let first = from(1);
    if end - first < 2 {
        return None;
    }
    let span = (last - q[first]) as f32 / freq as f32;
    let fps = (end - first - 1) as f32 / span.max(1e-3);

    let mut slow: Vec<f32> = (from(10) + 1..end).map(ms).collect();
    slow.sort_unstable_by(|a, b| b.total_cmp(a));
    let worst = &slow[..(slow.len() / 100).max(1)];
    let low = 1000.0 / (worst.iter().sum::<f32>() / worst.len() as f32).max(1e-3);

    let mut graph = [0.0; GRAPH];
    let start = end.saturating_sub(GRAPH).max(1);
    for (out, i) in graph.iter_mut().zip(start..end) {
        *out = ms(i);
    }
    Some(FrameStats { fps, frame_ms: 1000.0 / fps.max(1e-3), low, graph, len: end - start })
}

/// FPS do processo `pid` no instante `at` (de [`now`]).
pub fn sample(pid: u32, at: i64) -> Option<FrameStats> {
    let frames = FRAMES.lock().ok()?;
    let p = frames.as_ref()?.get(&pid)?;
    let freq = frequency();
    stats(&p.dxgi, at, freq).or_else(|| stats(&p.kernel, at, freq))
}

/// Processos apresentando em `at`, com o FPS de cada (diagnóstico do teste `reads_this_pc`).
#[cfg(test)]
pub fn active(at: i64) -> Vec<(u32, f32)> {
    let pids: Vec<u32> = FRAMES.lock().ok().and_then(|f| f.as_ref().map(|m| m.keys().copied().collect())).unwrap_or_default();
    pids.into_iter().filter_map(|p| Some((p, sample(p, at)?.fps))).collect()
}

/// O Windows recusou a sessão por falta de permissão.
pub fn denied() -> bool {
    STATE.load(Ordering::Relaxed) == DENIED
}

/// A sessão não abriu por outro motivo.
pub fn failed() -> bool {
    STATE.load(Ordering::Relaxed) == FAILED
}

fn props_buf() -> Vec<u64> {
    let name: Vec<u16> = SESSION.encode_utf16().chain(std::iter::once(0)).collect();
    let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name.len() * 2;
    // Em palavras de 8 bytes: a estrutura precisa estar alinhada.
    let mut buf = vec![0u64; size.div_ceil(8)];
    let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    // SAFETY: o buffer comporta a estrutura.
    unsafe {
        (*p).Wnode.BufferSize = size as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1; // carimbos em QPC
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*p).FlushTimer = 1;
        (*p).LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    buf
}

/// `EVENT_FILTER_EVENT_ID` com um id só.
#[repr(C)]
struct OneEvent {
    filter_in: u8,
    reserved: u8,
    count: u16,
    id: u16,
}

/// Liga o provedor pedindo só o evento `id`.
unsafe fn enable(session: CONTROLTRACE_HANDLE, provider: &GUID, keyword: u64, id: u16) -> bool {
    let only = OneEvent { filter_in: 1, reserved: 0, count: 1, id };
    let mut filter = EVENT_FILTER_DESCRIPTOR {
        Ptr: std::ptr::from_ref(&only) as u64,
        Size: std::mem::size_of::<OneEvent>() as u32,
        Type: EVENT_FILTER_TYPE_EVENT_ID,
    };
    let params = ENABLE_TRACE_PARAMETERS {
        Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
        EnableFilterDesc: &mut filter,
        FilterDescCount: 1,
        ..Default::default()
    };
    EnableTraceEx2(session, provider, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, 4, keyword, 0, 0, Some(&params)) == ERROR_SUCCESS
}

/// Abre a sessão numa thread própria; chamar de novo com ela aberta não faz nada.
pub fn start() {
    if crate::system::test_offscreen() {
        return;
    }
    let state = STATE.load(Ordering::Relaxed);
    if state == STARTING || state == RUNNING || STATE.compare_exchange(state, STARTING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new().name("prismhub-fps".into()).spawn(|| {
        // Bloqueia até a sessão parar; os eventos chegam em `on_event`.
        let end = run();
        STATE.store(end, Ordering::Relaxed);
    });
    if spawned.is_err() {
        STATE.store(FAILED, Ordering::Relaxed);
    }
}

/// Devolve o estado em que a sessão terminou.
fn run() -> u8 {
    let mut name: Vec<u16> = SESSION.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: os buffers vivem durante as chamadas que os usam.
    unsafe {
        let mut buf = props_buf();
        let mut handle = CONTROLTRACE_HANDLE::default();
        let mut r = StartTraceW(&mut handle, PCWSTR(name.as_ptr()), buf.as_mut_ptr().cast());
        if r == ERROR_ALREADY_EXISTS {
            // Sessão esquecida por uma execução anterior: para e abre de novo.
            let mut stop = props_buf();
            let _ = ControlTraceW(CONTROLTRACE_HANDLE::default(), PCWSTR(name.as_ptr()), stop.as_mut_ptr().cast(), EVENT_TRACE_CONTROL_STOP);
            buf = props_buf();
            r = StartTraceW(&mut handle, PCWSTR(name.as_ptr()), buf.as_mut_ptr().cast());
        }
        if r != ERROR_SUCCESS {
            eprintln!("[prismhub] fps: ETW {}", r.0);
            return if r == ERROR_ACCESS_DENIED { DENIED } else { FAILED };
        }
        if let Ok(mut c) = CONTROL.lock() {
            *c = Some(handle.Value);
        }
        let dxgi = enable(handle, &DXGI, 0, DXGI_PRESENT);
        let kernel = enable(handle, &DXGKRNL, KERNEL_KEYWORD, KERNEL_PRESENT);

        let mut lf = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(name.as_mut_ptr()), ..Default::default() };
        lf.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        lf.Anonymous2.EventRecordCallback = Some(on_event);
        let trace = if dxgi || kernel { OpenTraceW(&mut lf) } else { PROCESSTRACE_HANDLE { Value: u64::MAX } };
        if trace.Value == u64::MAX {
            stop();
            return FAILED;
        }
        STATE.store(RUNNING, Ordering::Relaxed);
        let _ = ProcessTrace(&[trace], None, None);
        let _ = CloseTrace(trace);
    }
    if let Ok(mut f) = FRAMES.lock() {
        *f = None;
    }
    OFF
}

/// Deixa a sessão aberta só com `wanted`. Chamar de tempos em tempos: fechar leva um instante, e um pedido
/// que chegue no meio vale na volta seguinte.
pub fn keep(wanted: bool) {
    match (wanted, STATE.load(Ordering::Relaxed)) {
        (true, OFF) => start(),
        (false, RUNNING) => stop(),
        _ => {}
    }
}

/// Fecha a sessão (ela sobreviveria ao programa).
pub fn stop() {
    let handle = CONTROL.lock().ok().and_then(|mut c| c.take());
    if let Some(h) = handle {
        let mut buf = props_buf();
        // SAFETY: sessão aberta por este processo.
        let _ = unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: h }, PCWSTR::null(), buf.as_mut_ptr().cast(), EVENT_TRACE_CONTROL_STOP) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_and_one_percent_low() {
        // 1000 "ticks" por segundo: 99 quadros de 10 ms e um de 100 ms.
        let mut q: VecDeque<i64> = (0..100).map(|i| i * 10).collect();
        q.push_back(990 + 100);
        let s = stats(&q, 1100, 1000).unwrap();
        assert!((s.low - 10.0).abs() < 0.1, "{}", s.low);
        assert_eq!(s.len, 100);
        assert_eq!(s.graph[99], 100.0);
        assert!(s.fps > 80.0 && s.fps < 100.0, "{}", s.fps);
    }

    #[test]
    fn frozen_at_the_moment_asked_and_silent_after() {
        let q: VecDeque<i64> = (0..=100).map(|i| i * 10).collect();
        assert!((stats(&q, 500, 1000).unwrap().fps - 100.0).abs() < 0.1);
        assert!(stats(&q, 4000, 1000).is_none());
    }
}
