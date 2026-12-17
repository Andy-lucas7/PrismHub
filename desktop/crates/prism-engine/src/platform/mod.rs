//! Código de SO do motor. Por enquanto só a resolução de fontes do Windows (injetada no
//! `TextSystem` via `set_font_resolver`). O backend Linux entra aqui depois.

#[cfg(windows)]
pub mod windows;
