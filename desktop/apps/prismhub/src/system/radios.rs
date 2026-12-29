//! Rádios do aparelho (Wi-Fi e Bluetooth) pela API Windows.Devices.Radios: o mesmo liga/desliga
//! da central de ações do Windows. As chamadas são assíncronas no WinRT; aqui elas rodam numa
//! thread própria e esperam (`get`), e o resultado volta por canal.

use std::sync::mpsc;

use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

/// Estado dos rádios. `None` = o aparelho não tem esse rádio (ou o Windows não deixa mexer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioWhich {
    Wifi,
    Bluetooth,
}

fn kind(which: RadioWhich) -> RadioKind {
    match which {
        RadioWhich::Wifi => RadioKind::WiFi,
        RadioWhich::Bluetooth => RadioKind::Bluetooth,
    }
}

fn read_blocking() -> windows::core::Result<Radios> {
    let mut out = Radios::default();
    let list = Radio::GetRadiosAsync()?.get()?;
    for r in list {
        let on = r.State()? == RadioState::On;
        let k = r.Kind()?;
        if k == RadioKind::WiFi {
            out.wifi = Some(out.wifi.unwrap_or(false) || on);
        } else if k == RadioKind::Bluetooth {
            out.bluetooth = Some(out.bluetooth.unwrap_or(false) || on);
        }
    }
    Ok(out)
}

fn set_blocking(which: RadioWhich, on: bool) -> windows::core::Result<bool> {
    if Radio::RequestAccessAsync()?.get()? != RadioAccessStatus::Allowed {
        return Ok(false);
    }
    let want = if on { RadioState::On } else { RadioState::Off };
    let mut ok = false;
    for r in Radio::GetRadiosAsync()?.get()? {
        if r.Kind()? == kind(which) {
            ok |= r.SetStateAsync(want)?.get()? == RadioAccessStatus::Allowed;
        }
    }
    Ok(ok)
}

fn worker<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-radios".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _ = tx.send(job());
    });
    rx
}

/// Lê o estado numa thread. O canal recebe uma vez.
pub fn read() -> mpsc::Receiver<Radios> {
    worker(|| read_blocking().unwrap_or_default())
}

/// Liga/desliga um rádio numa thread; o canal recebe o estado novo (e se o Windows aceitou).
pub fn set(which: RadioWhich, on: bool) -> mpsc::Receiver<(Radios, bool)> {
    worker(move || {
        let ok = !super::test_copy() && set_blocking(which, on).unwrap_or(false);
        (read_blocking().unwrap_or_default(), ok)
    })
}
