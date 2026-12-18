//! FPS e frametime sem hook no jogo: escuta, por ETW, o evento `Present_Start` do provedor
//! Microsoft-Windows-DXGI (o mesmo caminho do PresentMon). Cada chamada de Present do jogo vira
//! um carimbo de tempo; FPS e frametime saem dos intervalos do processo em primeiro plano.
//!
//! Limites: cobre jogos DirectX 10, 11 e 12 (e Vulkan/OpenGL quando o driver apresenta por DXGI).
//! Sessões ETW de tempo real pedem o PrismHub como administrador ou o usuário no grupo
//! "Usuários de log de desempenho"; sem isso [`Fps::start`] devolve o motivo.
//!
//! A sessão só existe enquanto o HUD ou a sobreposição precisam dela: parada, não custa nada.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW, CONTROLTRACE_HANDLE,
    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE, PROCESS_TRACE_MODE_EVENT_RECORD,
    PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Microsoft-Windows-DXGI.
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
/// `Present_Start`.
const PRESENT_START: u16 = 42;
const SESSION: &str = "PrismHub-FPS";
/// Janela de cálculo: últimos ~2 s de quadros.
const KEEP: usize = 480;

static TARGET: AtomicU32 = AtomicU32::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

fn stamps() -> &'static Mutex<VecDeque<i64>> {
    static S: OnceLock<Mutex<VecDeque<i64>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(VecDeque::with_capacity(KEEP)))
}

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    let Some(r) = rec.as_ref() else { return };
    let h = &r.EventHeader;
    if h.EventDescriptor.Id != PRESENT_START || h.ProviderId != DXGI || h.ProcessId != TARGET.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut q) = stamps().lock() {
        if q.len() == KEEP {
            q.pop_front();
        }
        q.push_back(h.TimeStamp);
    }
}

/// Números do último segundo.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameStats {
    pub fps: f32,
    /// Frametime médio e o pior (1% mais lento), em ms.
    pub frame_ms: f32,
    pub worst_ms: f32,
}

#[derive(Default)]
pub struct Fps {
    control: Option<CONTROLTRACE_HANDLE>,
    trace: Option<PROCESSTRACE_HANDLE>,
    pub error: Option<String>,
}

fn props_buf() -> Vec<u8> {
    let name: Vec<u16> = SESSION.encode_utf16().chain(std::iter::once(0)).collect();
    let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name.len() * 2;
    let mut buf = vec![0u8; size];
    let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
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

impl Fps {
    pub fn running(&self) -> bool {
        self.trace.is_some()
    }

    /// Passa a medir o processo `pid`.
    pub fn target(&self, pid: u32) {
        if TARGET.swap(pid, Ordering::Relaxed) != pid {
            if let Ok(mut q) = stamps().lock() {
                q.clear();
            }
        }
    }

    /// Abre a sessão ETW (uma vez). `Err` com o motivo legível.
    pub fn start(&mut self) -> Result<(), String> {
        if self.trace.is_some() {
            return Ok(());
        }
        let name: Vec<u16> = SESSION.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut buf = props_buf();
            let mut handle = CONTROLTRACE_HANDLE::default();
            let mut r: WIN32_ERROR = StartTraceW(&mut handle, PCWSTR(name.as_ptr()), buf.as_mut_ptr().cast());
            if r == ERROR_ALREADY_EXISTS {
                // Sessão esquecida por uma execução anterior: para e abre de novo.
                let mut stop = props_buf();
                let _ = ControlTraceW(CONTROLTRACE_HANDLE::default(), PCWSTR(name.as_ptr()), stop.as_mut_ptr().cast(), EVENT_TRACE_CONTROL_STOP);
                buf = props_buf();
                r = StartTraceW(&mut handle, PCWSTR(name.as_ptr()), buf.as_mut_ptr().cast());
            }
            if r != ERROR_SUCCESS {
                let msg = if r.0 == 5 {
                    "O contador de FPS precisa do PrismHub aberto como administrador".to_string()
                } else {
                    format!("Contador de FPS indisponível (ETW {})", r.0)
                };
                self.error = Some(msg.clone());
                return Err(msg);
            }
            let e = EnableTraceEx2(handle, &DXGI, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, 4, 0, 0, 0, None);
            if e != ERROR_SUCCESS {
                let mut stop = props_buf();
                let _ = ControlTraceW(handle, PCWSTR::null(), stop.as_mut_ptr().cast(), EVENT_TRACE_CONTROL_STOP);
                return Err(format!("Contador de FPS indisponível (provedor {})", e.0));
            }
            self.control = Some(handle);

            let mut logger: Vec<u16> = name.clone();
            let mut lf = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(logger.as_mut_ptr()), ..Default::default() };
            lf.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            lf.Anonymous2.EventRecordCallback = Some(on_event);
            let th = OpenTraceW(&mut lf);
            if th.Value == u64::MAX {
                self.stop();
                return Err("Contador de FPS indisponível (OpenTrace)".into());
            }
            self.trace = Some(th);
            RUNNING.store(true, Ordering::Relaxed);
            let raw = th.Value;
            let _ = std::thread::Builder::new().name("prismhub-fps".into()).spawn(move || {
                // Bloqueia até a sessão parar; os eventos chegam em `on_event`.
                let _ = ProcessTrace(&[PROCESSTRACE_HANDLE { Value: raw }], None, None);
                RUNNING.store(false, Ordering::Relaxed);
            });
        }
        self.error = None;
        Ok(())
    }

    pub fn stop(&mut self) {
        unsafe {
            if let Some(h) = self.control.take() {
                let mut buf = props_buf();
                let _ = ControlTraceW(h, PCWSTR::null(), buf.as_mut_ptr().cast(), EVENT_TRACE_CONTROL_STOP);
            }
            if let Some(t) = self.trace.take() {
                let _ = CloseTrace(t);
            }
        }
        if let Ok(mut q) = stamps().lock() {
            q.clear();
        }
    }

    /// FPS e frametime do último segundo do processo alvo (`None` se ele não apresentou nada).
    pub fn sample(&self) -> Option<FrameStats> {
        if self.trace.is_none() {
            return None;
        }
        let mut freq = 0i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut freq);
        }
        if freq <= 0 {
            return None;
        }
        let mut now = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut now);
        }
        let q = stamps().lock().ok()?;
        let last = *q.back()?;
        if now - last > freq {
            return None; // o jogo parou de apresentar (menu pausado, minimizado)
        }
        let window = freq; // 1 s
        let recent: Vec<i64> = q.iter().copied().filter(|t| last - *t <= window).collect();
        if recent.len() < 2 {
            return None;
        }
        let mut deltas: Vec<f32> = recent.windows(2).map(|w| (w[1] - w[0]) as f32 * 1000.0 / freq as f32).collect();
        let span = (recent[recent.len() - 1] - recent[0]) as f32 / freq as f32;
        let fps = (recent.len() - 1) as f32 / span.max(1e-3);
        let avg = deltas.iter().sum::<f32>() / deltas.len() as f32;
        deltas.sort_by(|a, b| b.total_cmp(a));
        let worst = deltas[(deltas.len() / 100).min(deltas.len() - 1)];
        Some(FrameStats { fps, frame_ms: avg, worst_ms: worst })
    }
}

impl Drop for Fps {
    fn drop(&mut self) {
        self.stop();
    }
}
