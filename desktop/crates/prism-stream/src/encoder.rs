//! Escolhe o codificador: NVENC direto e, sem ele, o de hardware que o Windows oferecer.

use crate::capture::Capture;
use crate::mft::Mft;
use crate::nvenc::{Nvenc, Settings};
use crate::Codec;

pub enum Encoder {
    Nvenc(Nvenc),
    Mft(Mft),
}

impl Encoder {
    /// O primeiro codec da lista do celular que a placa aceitar.
    pub fn open(cap: &Capture, codecs: &[Codec], fps: u32, kbps: u32) -> Result<(Self, Codec), String> {
        // Só para os testes: exercita o caminho de AMD e Intel numa NVIDIA.
        let skip = std::env::var_os("PRISM_STREAM_MFT").is_some();
        let mut why = String::new();
        for &codec in codecs {
            let s = Settings { codec, w: cap.out[0], h: cap.out[1], fps, kbps };
            if !skip {
                match Nvenc::new(&cap.dev, &cap.nv12, s) {
                    Ok(n) => return Ok((Self::Nvenc(n), codec)),
                    Err(e) => why = e,
                }
            }
            match Mft::new(&cap.dev, &cap.nv12, s) {
                Ok(m) => return Ok((Self::Mft(m), codec)),
                Err(e) => why = format!("{why}; {e}"),
            }
        }
        Err(format!("Sem codificador de vídeo na placa: {}.", why.trim_start_matches("; ")))
    }

    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        match self {
            Self::Nvenc(n) => n.set_bitrate(kbps),
            Self::Mft(m) => m.set_bitrate(kbps),
        }
    }

    /// Quadro que o codificador soltou atrasado, além do já devolvido por [`Self::encode`]. O NVENC
    /// entrega um por um e nunca tem.
    pub fn take(&mut self, out: &mut Vec<u8>) -> Option<bool> {
        match self {
            Self::Nvenc(_) => None,
            Self::Mft(m) => m.take(out),
        }
    }

    /// Acrescenta o quadro codificado em `out` (vazio se o codificador ainda não soltou) e diz se é completo.
    pub fn encode(&mut self, idr: bool, out: &mut Vec<u8>) -> Result<bool, String> {
        match self {
            Self::Nvenc(n) => n.encode(idr, out),
            Self::Mft(m) => m.encode(idr, out),
        }
    }
}
