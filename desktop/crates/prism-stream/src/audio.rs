//! Som do PC (WASAPI loopback) em PCM de 48 kHz, estéreo, 16 bits, em pacotes de 5 ms.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// 5 ms a 48 kHz, estéreo, 16 bits.
pub const CHUNK: usize = 240 * 4;

/// Silencia os alto-falantes e devolve como estava no `Drop`. O loopback continua recebendo o som.
struct Mute(IAudioEndpointVolume);

impl Mute {
    fn new(dev: &IMMDevice) -> Option<Self> {
        unsafe {
            let v: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
            if v.GetMute().ok()?.as_bool() {
                return None;
            }
            v.SetMute(true, std::ptr::null()).ok()?;
            Some(Self(v))
        }
    }
}

impl Drop for Mute {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.SetMute(false, std::ptr::null());
        }
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Entrega o som em blocos de `CHUNK` até `stop`. Trocar o dispositivo padrão reabre a captura.
pub fn run(stop: impl Fn() -> bool, muted: impl Fn() -> bool, mut out: impl FnMut(&[u8])) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    while !stop() {
        if open(&stop, &muted, &mut out).is_err() {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    unsafe { CoUninitialize() };
}

fn default_id(e: &IMMDeviceEnumerator) -> windows::core::Result<(IMMDevice, String)> {
    unsafe {
        let d = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let p = d.GetId()?;
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        Ok((d, id))
    }
}

fn open(stop: &impl Fn() -> bool, muted: &impl Fn() -> bool, out: &mut impl FnMut(&[u8])) -> windows::core::Result<()> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let (dev, id) = default_id(&en)?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 192_000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            0,
            0,
            &fmt,
            None,
        )?;
        let ev = Event(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(ev.0)?;
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut mute = None;
        let mut pend: Vec<u8> = Vec::with_capacity(CHUNK * 8);
        let mut check = Instant::now();
        while !stop() {
            WaitForSingleObject(ev.0, 20);
            match (muted(), &mute) {
                (true, None) => mute = Some(Mute::new(&dev)),
                (false, Some(_)) => mute = None,
                _ => {}
            }
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    pend.resize(pend.len() + n as usize * 4, 0);
                } else {
                    pend.extend_from_slice(std::slice::from_raw_parts(p, n as usize * 4));
                }
                cap.ReleaseBuffer(n)?;
            }
            let whole = pend.len() / CHUNK * CHUNK;
            pend[..whole].as_chunks::<CHUNK>().0.iter().for_each(|c| out(c));
            pend.drain(..whole);
            if check.elapsed() > Duration::from_secs(1) {
                check = Instant::now();
                if default_id(&en)?.1 != id {
                    break;
                }
            }
        }
        let _ = client.Stop();
        Ok(())
    }
}
