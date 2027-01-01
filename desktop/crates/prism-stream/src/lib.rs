//! Transmissão de jogos para o celular. Especificação: `docs/streaming.md`.

pub mod adapt;
pub mod crypto;
pub mod fec;
pub mod links;
pub mod meter;
pub mod wide;
pub mod wire;

pub mod net;

#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod encoder;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod live;
#[cfg(windows)]
mod amf;
#[cfg(windows)]
mod mft;
#[cfg(windows)]
pub mod nvenc;
#[cfg(windows)]
mod qsv;
#[cfg(windows)]
pub mod session;
#[cfg(windows)]
pub mod vdisplay;
#[cfg(windows)]
pub mod vdriver;
#[cfg(windows)]
pub mod vhid;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    Hevc,
    H264,
}

impl Codec {
    pub fn name(self) -> &'static str {
        match self {
            Codec::Hevc => "hevc",
            Codec::H264 => "h264",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "hevc" => Some(Codec::Hevc),
            "h264" => Some(Codec::H264),
            _ => None,
        }
    }
}
