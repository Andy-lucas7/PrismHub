//! Estado do aparelho, compartilhado pelos modos portátil e tela e pela sobreposição:
//! rede (tipo, sinal do Wi-Fi, acesso à internet), bateria (só se existir) e modo de energia
//! do Windows (Melhor eficiência / Equilibrado / Melhor desempenho).
//!
//! As leituras de rede e Wi-Fi podem levar dezenas de ms, então rodam numa thread que acorda a
//! cada poucos segundos; a UI só lê o último `DeviceStatus` (sem travar o quadro).

pub mod bt;
pub mod controls;
pub mod device;
pub mod network;
pub mod power;
pub mod radios;
pub mod wlan;

use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use network::{Connection, NetworkStatus};
pub use power::{Battery, PowerMode};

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
}

impl StatusMonitor {
    pub fn start(period: Duration, on_change: Arc<dyn Fn() + Send + Sync>) -> Self {
        let shared = Arc::new(Mutex::new(DeviceStatus::default()));
        let out = Arc::clone(&shared);
        let _ = std::thread::Builder::new().name("prismhub-status".into()).spawn(move || {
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
                std::thread::sleep(period);
            }
        });
        Self { shared }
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
