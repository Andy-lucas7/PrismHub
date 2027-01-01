//! Estado do aparelho, compartilhado pelos modos portátil e tela e pela sobreposição:
//! rede (tipo, sinal do Wi-Fi, acesso à internet), bateria (só se existir) e modo de energia
//! do Windows (Melhor eficiência / Equilibrado / Melhor desempenho).
//!
//! As leituras de rede e Wi-Fi podem levar dezenas de ms, então rodam numa thread que acorda a
//! cada poucos segundos; a UI só lê o último `DeviceStatus` (sem travar o quadro).

pub mod audio;
pub mod bt;
pub mod clock;
pub mod controls;
pub mod device;
pub mod display;
pub mod network;
pub mod playtime;
pub mod power;
pub mod radios;
pub mod slim;
pub mod trial;
pub mod wlan;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use network::{Connection, NetworkStatus};
pub use power::{Battery, PowerMode};

/// Cópia de teste (`PRISM_TESTE=1`), para medir ao lado do PrismHub instalado: não lê controles e não
/// mexe em energia, rádios, Wi-Fi, Bluetooth nem na inicialização do Windows.
pub fn test_copy() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("PRISM_TESTE").is_some())
}

/// Cópia de teste que mede sem aparecer (`PRISM_TESTE=fora`): a janela fica fora dos monitores, não toma a
/// frente e desenha como se estivesse nela. As teclas chegam por mensagem.
pub fn test_offscreen() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("PRISM_TESTE").is_some_and(|v| v == "fora"))
}

/// Responde ao `WM_WINDOWPOSCHANGING` das janelas do hub: na cópia que mede sem aparecer, nenhum pedido de
/// posição a traz para um monitor nem para a frente, venha de onde vier.
///
/// # Safety
/// `lparam` tem de ser o dessa mensagem.
pub unsafe fn keep_offscreen(lparam: windows::Win32::Foundation::LPARAM) {
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, WINDOWPOS};
    if test_offscreen() {
        let pos = &mut *(lparam.0 as *mut WINDOWPOS);
        (pos.x, pos.y) = (-20000, 0);
        pos.flags |= SWP_NOACTIVATE | SWP_NOZORDER;
    }
}

/// Devolve ao Windows as páginas que os heaps do processo guardam vazias (o compilador de shaders deixa
/// muitas). Percorre todos eles, então roda numa thread.
pub fn trim_heaps() {
    use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    use windows::Win32::System::SystemServices::{HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION};
    let _ = std::thread::Builder::new().name("prismhub-heaps".into()).spawn(|| {
        let what = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
        let size = std::mem::size_of_val(&what);
        // SAFETY: sem heap indicado, vale para todos do processo; a estrutura é a que a classe pede.
        if let Err(e) = unsafe { HeapSetInformation(None, HeapOptimizeResources, Some((&raw const what).cast()), size) } {
            eprintln!("[prismhub] heaps: {e}");
        }
    });
}

/// Altura da área de trabalho, com todos os monitores.
pub fn desktop_height() -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CYVIRTUALSCREEN};
    u32::try_from(unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }).unwrap_or(0)
}

/// Fotografia do estado do aparelho.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceStatus {
    pub network: NetworkStatus,
    /// `None` = o aparelho não tem bateria (desktop): nada de bateria na tela.
    pub battery: Option<Battery>,
    /// `None` = o aparelho não oferece modos de energia (sem bateria ou Windows sem suporte).
    pub power_mode: Option<PowerMode>,
}

/// Lê o estado agora (bloqueia; use na thread de status).
pub fn read_now() -> DeviceStatus {
    let battery = power::battery();
    let power_mode = battery.as_ref().and_then(|_| power::current_mode());
    DeviceStatus { network: network::read(), battery, power_mode }
}

/// Estado vivo: uma thread atualiza a cada `period` e chama `on_change` quando algo muda.
#[derive(Clone)]
pub struct StatusMonitor {
    shared: Arc<Mutex<DeviceStatus>>,
    resting: Arc<AtomicBool>,
    thread: Option<std::thread::Thread>,
}

impl StatusMonitor {
    pub fn start(period: Duration, on_change: Arc<dyn Fn() + Send + Sync>) -> Self {
        let shared = Arc::new(Mutex::new(DeviceStatus::default()));
        let out = Arc::clone(&shared);
        let resting = Arc::new(AtomicBool::new(false));
        let rest = Arc::clone(&resting);
        let thread = std::thread::Builder::new().name("prismhub-status".into()).spawn(move || {
            network::init_thread();
            loop {
                let now = read_now();
                let changed = match out.lock() {
                    Ok(mut cur) if *cur != now => {
                        *cur = now;
                        true
                    }
                    _ => false,
                };
                if changed {
                    on_change();
                }
                // Dormindo ninguém está vendo: a próxima leitura é a de acordar.
                if rest.load(Ordering::Relaxed) {
                    std::thread::park();
                } else {
                    std::thread::park_timeout(period);
                }
            }
        });
        Self { shared, resting, thread: thread.ok().map(|t| t.thread().clone()) }
    }

    /// Com o hub dormindo quase não lê; ao acordar lê na hora.
    pub fn rest(&self, on: bool) {
        if self.resting.swap(on, Ordering::Relaxed) && !on {
            if let Some(t) = &self.thread {
                t.unpark();
            }
        }
    }

    pub fn get(&self) -> DeviceStatus {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Troca o modo de energia e já reflete na fotografia (sem esperar a próxima leitura).
    pub fn set_power_mode(&self, mode: PowerMode) -> bool {
        let ok = power::set_mode(mode);
        if ok {
            if let Ok(mut s) = self.shared.lock() {
                s.power_mode = power::current_mode().or(Some(mode));
            }
        }
        ok
    }
}
