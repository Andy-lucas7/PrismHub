//! Ícone do exe em alta resolução (até 256 px) salvo como PNG, com cache em disco.
//!
//! `PrivateExtractIconsW` pede o tamanho exato e o Windows escolhe a melhor imagem do grupo de
//! ícones (a de 256 quando existe, senão escala a maior). O alpha vem do bitmap colorido de 32 bits;
//! ícones antigos sem alpha usam a máscara.

use std::path::{Path, PathBuf};

/// Lado pedido ao Windows.
pub const SIZE: u32 = 256;

/// Nome do arquivo de cache: muda quando o exe muda (caminho + data + tamanho).
pub fn cache_name(exe: &Path) -> Option<String> {
    let m = std::fs::metadata(exe).ok()?;
    let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let key = format!("{}|{}|{}", crate::util::fsx::norm_path(exe), mt, m.len());
    Some(format!("icon_{:016x}.png", super::fnv(key.as_bytes())))
}

/// PNG do ícone de `exe` em `dir` (extrai na primeira vez). `None` se o exe não tem ícone.
pub fn exe_icon(exe: &Path, dir: &Path) -> Option<PathBuf> {
    let out = dir.join(cache_name(exe)?);
    if out.is_file() {
        return Some(out);
    }
    let miss = out.with_extension("none");
    if miss.exists() {
        return None;
    }
    let _ = std::fs::create_dir_all(dir);
    match extract(exe) {
        Some((w, h, rgba)) => {
            let img = image::RgbaImage::from_raw(w, h, rgba)?;
            let tmp = out.with_extension("tmp");
            img.save_with_format(&tmp, image::ImageFormat::Png).ok()?;
            std::fs::rename(&tmp, &out).ok()?;
            Some(out)
        }
        None => {
            let _ = std::fs::write(&miss, b"");
            None
        }
    }
}

#[cfg(windows)]
fn extract(exe: &Path) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    let wide: Vec<u16> = exe.as_os_str().to_string_lossy().encode_utf16().collect();
    if wide.len() >= 260 {
        return None;
    }
    let mut name = [0u16; 260];
    name[..wide.len()].copy_from_slice(&wide);
    unsafe {
        let mut icons = [HICON::default(); 1];
        let mut id = 0u32;
        let n = PrivateExtractIconsW(&name, 0, SIZE as i32, SIZE as i32, Some(&mut icons), Some(&mut id), 0);
        if n == 0 || n == u32::MAX || icons[0].is_invalid() {
            return None;
        }
        let icon = icons[0];
        let mut info = ICONINFO::default();
        let r = GetIconInfo(icon, &mut info);
        let result = (|| {
            r.ok()?;
            let color = info.hbmColor;
            if color.is_invalid() {
                return None; // ícone monocromático: sem imagem útil
            }
            let mut bm = BITMAP::default();
            if GetObjectW(color, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
                return None;
            }
            let (w, h) = (bm.bmWidth.max(1) as u32, bm.bmHeight.max(1) as u32);
            let px = read_bits(color, w, h)?;
            let mut rgba = Vec::with_capacity(px.len());
            let mut any_alpha = false;
            for c in px.as_chunks::<4>().0 {
                any_alpha |= c[3] != 0;
                rgba.extend_from_slice(&[c[2], c[1], c[0], c[3]]);
            }
            if !any_alpha {
                // Sem alpha: a máscara (1 = transparente) diz o que é fundo.
                let mask = if info.hbmMask.is_invalid() { None } else { read_bits(info.hbmMask, w, h) };
                for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let transparent = mask.as_ref().is_some_and(|m| m[i * 4] != 0);
                    p[3] = if transparent { 0 } else { 255 };
                }
            }
            Some((w, h, rgba))
        })();
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask);
        }
        let _ = DestroyIcon(icon);
        result
    }
}

/// Pixels BGRA de cima para baixo de um bitmap.
#[cfg(windows)]
unsafe fn read_bits(bmp: windows::Win32::Graphics::Gdi::HBITMAP, w: u32, h: u32) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::*;
    let dc = GetDC(None);
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w as i32;
    bi.bmiHeader.biHeight = -(h as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB.0;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let lines = GetDIBits(dc, bmp, 0, h, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    (lines > 0).then_some(px)
}

#[cfg(not(windows))]
fn extract(_exe: &Path) -> Option<(u32, u32, Vec<u8>)> {
    None
}
