//! Motion tokens shared with PrismView and the Android app (`motion.tokens.json`).
//! The file is embedded at build time; edit the source of truth and copy it here.

use serde::Deserialize;
use std::sync::OnceLock;

const EMBEDDED: &str = include_str!("../assets/motion.tokens.json");

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct SpringSpec {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Durations {
    pub instant: u32,
    pub fast: u32,
    pub base: u32,
    pub slow: u32,
    pub hero: u32,
    pub intro: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Easings {
    pub emphasized: [f32; 4],
    pub decelerate: [f32; 4],
    pub accelerate: [f32; 4],
    pub press: [f32; 4],
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Springs {
    pub tactile: SpringSpec,
    pub carousel: SpringSpec,
    pub expand: SpringSpec,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Blur {
    pub enter: f32,
    pub exit: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Scales {
    pub enter: f32,
    pub exit: f32,
    pub carousel_side: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Gesture {
    pub commit_distance: f32,
    pub commit_velocity: f32,
    pub rubber_band: f32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Colors {
    pub pure_black: String,
    pub carbon: String,
    pub surface: String,
    pub muted_zinc: String,
    pub track_zinc: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MotionTokens {
    pub version: u32,
    pub duration: Durations,
    pub easing: Easings,
    pub spring: Springs,
    pub blur: Blur,
    pub scale: Scales,
    pub gesture: Gesture,
    pub color: Colors,
}

impl MotionTokens {
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Tokens embedded in the binary, parsed once.
    pub fn get() -> &'static MotionTokens {
        static TOKENS: OnceLock<MotionTokens> = OnceLock::new();
        TOKENS.get_or_init(|| Self::parse(EMBEDDED).expect("embedded motion.tokens.json is valid"))
    }
}

/// Parses `#RRGGBB` or `#RRGGBBAA` into linear-ish `[r, g, b, a]` in 0..=1 (sRGB values, not converted).
pub fn hex_color(hex: &str) -> Option<[f32; 4]> {
    let h = hex.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|v| v as f32 / 255.0);
    match h.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 1.0]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}
