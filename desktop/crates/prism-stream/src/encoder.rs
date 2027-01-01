//! Escolhe o codificador: o direto do fabricante da placa (NVENC, AMF ou Quick Sync) e, se ele não
//! abrir ou falhar, o de hardware que o Windows oferecer.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;

use crate::amf::Amf;
use crate::capture::Capture;
use crate::mft::Mft;
use crate::nvenc::{Nvenc, Settings};
use crate::qsv::Qsv;
use crate::Codec;

const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;

/// O AMF ou o Quick Sync falhou no meio de uma transmissão: até o programa fechar, vale o do Windows.
static NATIVE_FAILED: AtomicBool = AtomicBool::new(false);

pub enum Encoder {
    Nvenc(Nvenc),
    Amf(Amf),
    Qsv(Qsv),
    Mft(Mft),
}

/// Um quadro completo só serve ao celular se começar pelos cabeçalhos do vídeo (ou por um
/// delimitador, que vem antes deles).
fn starts_with_headers(codec: Codec, data: &[u8]) -> bool {
    let Some(&nal) = data.strip_prefix(&[0, 0, 1]).or_else(|| data.strip_prefix(&[0, 0, 0, 1])).and_then(<[u8]>::first) else {
        return false;
    };
    match codec {
        Codec::H264 => matches!(nal & 0x1f, 7 | 9),
        Codec::Hevc => matches!(nal >> 1 & 0x3f, 32 | 35),
    }
}

/// O codificador direto da AMD ou da Intel, já provado com um quadro completo.
fn native(cap: &Capture, s: Settings) -> Result<Encoder, String> {
    let mut e = match vendor(&cap.dev) {
        Some(AMD) => Encoder::Amf(Amf::new(&cap.dev, &cap.nv12, s)?),
        Some(INTEL) => Encoder::Qsv(Qsv::new(&cap.dev, &cap.nv12, s)?),
        _ => return Err("sem codificador direto para esta placa".into()),
    };
    let mut first = Vec::new();
    if !e.encode(true, &mut first)? || !starts_with_headers(s.codec, &first) {
        return Err("o codificador direto não entregou um quadro completo válido".into());
    }
    e.set_bitrate(s.kbps)?;
    Ok(e)
}

fn vendor(dev: &ID3D11Device) -> Option<u32> {
    let d = dev.cast::<IDXGIDevice>().ok()?;
    // SAFETY: consulta do próprio dispositivo.
    unsafe { d.GetAdapter().and_then(|a| a.GetDesc()) }.ok().map(|d| d.VendorId)
}

impl Encoder {
    /// O primeiro codec da lista do celular que a placa aceitar.
    pub fn open(cap: &Capture, codecs: &[Codec], fps: u32, kbps: u32) -> Result<(Self, Codec), String> {
        // Só para os testes: exercita o caminho do Windows.
        let skip = std::env::var_os("PRISM_STREAM_MFT").is_some();
        let mut why = String::new();
        for &codec in codecs {
            let s = Settings { codec, w: cap.out[0], h: cap.out[1], fps, kbps };
            if !skip {
                match Nvenc::new(&cap.dev, &cap.nv12, s) {
                    Ok(n) => return Ok((Self::Nvenc(n), codec)),
                    Err(e) => why = e,
                }
                if !NATIVE_FAILED.load(Relaxed) {
                    match native(cap, s) {
                        Ok(e) => return Ok((e, codec)),
                        Err(e) => why = format!("{why}; {e}"),
                    }
                }
            }
            match Mft::new(&cap.dev, &cap.nv12, s) {
                Ok(m) => return Ok((Self::Mft(m), codec)),
                Err(e) => why = format!("{why}; {e}"),
            }
        }
        Err(format!("Sem codificador de vídeo na placa: {}.", why.trim_start_matches("; ")))
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Nvenc(_) => "NVENC",
            Self::Amf(_) => "AMF",
            Self::Qsv(_) => "Quick Sync",
            Self::Mft(_) => "codificador do Windows",
        }
    }

    /// Depois de um erro: se era o AMF ou o Quick Sync, aposenta-os e diz que vale tentar de novo.
    pub fn fall_back(&self) -> bool {
        let native = matches!(self, Self::Amf(_) | Self::Qsv(_));
        if native {
            NATIVE_FAILED.store(true, Relaxed);
        }
        native
    }

    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        match self {
            Self::Nvenc(n) => n.set_bitrate(kbps),
            Self::Amf(a) => a.set_bitrate(kbps),
            Self::Qsv(q) => q.set_bitrate(kbps),
            Self::Mft(m) => m.set_bitrate(kbps),
        }
    }

    /// Quadro que o codificador soltou atrasado, além do já devolvido por [`Self::encode`]. Só o do
    /// Windows pode ter; os diretos entregam um por um.
    pub fn take(&mut self, out: &mut Vec<u8>) -> Option<bool> {
        match self {
            Self::Mft(m) => m.take(out),
            _ => None,
        }
    }

    /// Acrescenta o quadro codificado em `out` (vazio se o codificador ainda não soltou) e diz se é completo.
    pub fn encode(&mut self, idr: bool, out: &mut Vec<u8>) -> Result<bool, String> {
        match self {
            Self::Nvenc(n) => n.encode(idr, out),
            Self::Amf(a) => a.encode(idr, out),
            Self::Qsv(q) => q.encode(idr, out),
            Self::Mft(m) => m.encode(idr, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_frames_start_with_headers() {
        assert!(starts_with_headers(Codec::H264, &[0, 0, 0, 1, 0x67, 1]));
        assert!(starts_with_headers(Codec::H264, &[0, 0, 1, 0x09, 0x10]));
        assert!(starts_with_headers(Codec::Hevc, &[0, 0, 0, 1, 0x40, 1]));
        assert!(starts_with_headers(Codec::Hevc, &[0, 0, 0, 1, 0x46, 1]));
        assert!(!starts_with_headers(Codec::H264, &[0, 0, 0, 1, 0x65]));
        assert!(!starts_with_headers(Codec::Hevc, &[0, 0, 0, 1, 0x26]));
        assert!(!starts_with_headers(Codec::H264, &[1, 2, 3]));
    }
}
