//! Tela ao vivo para o fundo da sobreposição: a mesma Desktop Duplication da transmissão, reduzida
//! na GPU a um quarto e desfocada na CPU. A janela que mostra o resultado precisa estar fora da
//! captura (`WDA_EXCLUDEFROMCAPTURE`), senão ela captura a si mesma.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;

use crate::capture::find_output;

/// Imagem RGBA opaca.
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Um quadro do fundo: os dois desfoques e, quando pedida, a imagem nítida.
pub struct Frost {
    pub weak: Image,
    pub strong: Image,
    pub sharp: Option<Image>,
}

impl Frost {
    /// De uma imagem já reduzida a um quarto.
    pub fn new(quarter: Image, sharp: Option<Image>) -> Self {
        let mut strong = half(&quarter);
        for _ in 0..3 {
            box_blur(&mut strong, 3);
        }
        let mut weak = quarter;
        box_blur(&mut weak, 1);
        Self { weak, strong, sharp }
    }

    /// De uma foto parada da tela (quando não há captura ao vivo).
    pub fn still(w: u32, h: u32, rgba: Vec<u8>) -> Self {
        let full = Image { w, h, rgba };
        Self::new(half(&half(&full)), Some(full))
    }
}

/// Metade do tamanho, média de 2×2.
fn half(src: &Image) -> Image {
    let (w, h) = ((src.w / 2).max(1), (src.h / 2).max(1));
    let mut out = vec![255u8; (w * h * 4) as usize];
    let row = src.w as usize * 4;
    let (dx, dy) = (if src.w > 1 { 4 } else { 0 }, if src.h > 1 { row } else { 0 });
    for (y, line) in out.chunks_exact_mut(w as usize * 4).enumerate() {
        for (x, px) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let i = y * 2 * row + x * 8;
            for c in 0..3 {
                let s = src.rgba[i + c] as u16 + src.rgba[i + dx + c] as u16 + src.rgba[i + dy + c] as u16 + src.rgba[i + dy + dx + c] as u16;
                px[c] = ((s + 2) / 4) as u8;
            }
        }
    }
    Image { w, h, rgba: out }
}

/// Média móvel de raio `r`, na horizontal e na vertical.
fn box_blur(img: &mut Image, r: usize) {
    let (w, h) = (img.w as usize, img.h as usize);
    let stride = w * 4;
    // Divisão por multiplicação, arredondada, em 16 bits: assim o compilador faz 8 canais por instrução.
    let k = ((1u32 << 16) / (2 * r as u32 + 1)) as u16;
    let mean = |sum: u16| (((u32::from(sum) * u32::from(k)) >> 16) as u16 + (sum.wrapping_mul(k) >> 15)) as u8;
    let mut mid = vec![0u8; img.rgba.len()];
    let mut sum = vec![0u16; stride];
    // Na horizontal, a linha com a borda repetida, somada a ela mesma deslocada: até 7 somas de uma vez saem
    // mais baratas que a média móvel, que depende do pixel anterior.
    let mut line = vec![0u8; stride + 8 * r];
    for (from, to) in img.rgba.chunks_exact(stride).zip(mid.chunks_exact_mut(stride)) {
        line[4 * r..][..stride].copy_from_slice(from);
        for i in 0..r {
            line[4 * i..][..4].copy_from_slice(&from[..4]);
            line[4 * r + stride + 4 * i..][..4].copy_from_slice(&from[stride - 4..]);
        }
        sum.fill(0);
        for d in 0..=2 * r {
            for (s, v) in sum.iter_mut().zip(&line[4 * d..]) {
                *s += *v as u16;
            }
        }
        for (o, s) in to.iter_mut().zip(&sum) {
            *o = mean(*s);
        }
    }
    // Na vertical, a linha inteira de uma vez: coluna por coluna, cada pixel sairia de outra linha de cache.
    let row = |i: usize| {
        let y = i.saturating_sub(r).min(h - 1);
        &mid[y * stride..][..stride]
    };
    sum.fill(0);
    for i in 0..=2 * r {
        for (s, v) in sum.iter_mut().zip(row(i)) {
            *s += *v as u16;
        }
    }
    for (y, out) in img.rgba.chunks_exact_mut(stride).enumerate() {
        for (((o, s), a), b) in out.iter_mut().zip(&mut sum).zip(row(y + 2 * r + 1)).zip(row(y)) {
            *o = mean(*s);
            *s = (*s + *a as u16).wrapping_sub(*b as u16);
        }
    }
}

/// Captura contínua de uma região da tela numa thread. Largar o valor para a captura.
pub struct Live<T> {
    stop: Arc<AtomicBool>,
    sharp: Arc<AtomicBool>,
    out: Arc<Mutex<Option<T>>>,
}

impl<T: Send + 'static> Live<T> {
    /// `region` em coordenadas da área de trabalho, dentro do monitor. `ready` roda na thread da
    /// captura e devolve o que [`Live::take`] entrega; `wake` avisa de quadro novo.
    pub fn start(monitor: HMONITOR, region: RECT, ready: impl Fn(Frost) -> T + Send + 'static, wake: impl Fn() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let sharp = Arc::new(AtomicBool::new(false));
        let out = Arc::new(Mutex::new(None));
        let (s, sh, o) = (stop.clone(), sharp.clone(), out.clone());
        let mon = monitor.0 as isize;
        let _ = std::thread::Builder::new().name("fundo-ao-vivo".into()).spawn(move || {
            // Uma captura anterior pode ainda estar saindo: o Windows só deixa uma por vez.
            let mut tries = 0;
            while !s.load(Relaxed) && tries < 20 {
                if let Err(e) = run(HMONITOR(mon as *mut _), region, &s, &sh, &|f| *o.lock().unwrap_or_else(|e| e.into_inner()) = Some(ready(f)), &wake) {
                    eprintln!("[prismhub] fundo ao vivo: {e}");
                }
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        Self { stop, sharp, out }
    }

    pub fn take(&self) -> Option<T> {
        self.out.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// Passa a mandar também a imagem nítida (para o fundo voltar ao foco ao fechar).
    pub fn set_sharp(&self, on: bool) {
        self.sharp.store(on, Relaxed);
    }
}

impl<T> Drop for Live<T> {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

fn run(mon: HMONITOR, region: RECT, stop: &AtomicBool, sharp: &AtomicBool, put: &impl Fn(Frost), wake: &impl Fn()) -> Result<(), String> {
    let fail = |e: windows::core::Error| e.message();
    unsafe {
        let (adapter, output, desc) = find_output(mon).map_err(|e| format!("{e:?}"))?;
        if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
            return Err("tela girada".into());
        }
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)).map_err(fail)?;
        let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.ok_or("sem device")?, ctx.ok_or("sem contexto")?);
        let dupl = match output.cast::<IDXGIOutput5>() {
            Ok(o) => o.DuplicateOutput1(&dev, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM]).or_else(|_| output.DuplicateOutput(&dev)),
            Err(_) => output.DuplicateOutput(&dev),
        }
        .map_err(fail)?;

        let desk = desc.DesktopCoordinates;
        let left = (region.left - desk.left).max(0);
        let top = (region.top - desk.top).max(0);
        let w = (region.right.min(desk.right) - desk.left - left).max(4) as u32;
        let h = (region.bottom.min(desk.bottom) - desk.top - top).max(4) as u32;
        let area = D3D11_BOX { left: left as u32, top: top as u32, front: 0, right: left as u32 + w, bottom: top as u32 + h, back: 1 };

        let tex = |w: u32, h: u32, mips: u32, usage: D3D11_USAGE, bind: u32, cpu: u32, misc: u32| {
            let d = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: mips,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: usage,
                BindFlags: bind,
                CPUAccessFlags: cpu,
                MiscFlags: misc,
            };
            let mut t = None;
            dev.CreateTexture2D(&d, None, Some(&mut t)).map(|_| t.unwrap())
        };
        let mips = tex(w, h, 3, D3D11_USAGE_DEFAULT, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, 0, D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32).map_err(fail)?;
        let mut view = None;
        dev.CreateShaderResourceView(&mips, None, Some(&mut view)).map_err(fail)?;
        let view = view.ok_or("sem view")?;
        let (qw, qh) = ((w / 4).max(1), (h / 4).max(1));
        let small = tex(qw, qh, 1, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0).map_err(fail)?;
        let full = tex(w, h, 1, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0).map_err(fail)?;

        let read = |t: &ID3D11Texture2D, w: u32, h: u32| -> Result<Image, String> {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(t, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(fail)?;
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for (y, line) in rgba.chunks_exact_mut(w as usize * 4).enumerate() {
                let src = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize * 4);
                for (d, s) in line.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
                    d.copy_from_slice(&[s[2], s[1], s[0], 255]);
                }
            }
            ctx.Unmap(t, 0);
            Ok(Image { w, h, rgba })
        };

        let mut have = false;
        let mut sent_sharp = false;
        // O último quarto mandado: muitos programas apresentam quadros iguais, e cada um custaria os
        // desfoques, o envio e um desenho da sobreposição inteira para mostrar a mesma coisa.
        let mut last = Vec::new();
        while !stop.load(Relaxed) {
            let began = Instant::now();
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            let mut fresh = false;
            match dupl.AcquireNextFrame(16, &mut info, &mut res) {
                Ok(()) => {
                    // Só o cursor mexendo não muda a imagem.
                    if info.LastPresentTime != 0 || !have {
                        if let Some(r) = res {
                            let t: ID3D11Texture2D = r.cast().map_err(fail)?;
                            ctx.CopySubresourceRegion(&mips, 0, 0, 0, 0, &t, 0, Some(&area));
                            fresh = true;
                            have = true;
                        }
                    }
                    dupl.ReleaseFrame().map_err(fail)?;
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                Err(e) => return Err(e.message()),
            }
            let want = sharp.load(Relaxed);
            if have && (fresh || (want && !sent_sharp)) {
                ctx.GenerateMips(&view);
                ctx.CopySubresourceRegion(&small, 0, 0, 0, 0, &mips, 2, None);
                let quarter = read(&small, qw, qh)?;
                if !want && !sent_sharp && quarter.rgba == last {
                    std::thread::sleep(Duration::from_millis(16).saturating_sub(began.elapsed()));
                    continue;
                }
                last.clone_from(&quarter.rgba);
                let sharp = if want {
                    ctx.CopySubresourceRegion(&full, 0, 0, 0, 0, &mips, 0, None);
                    Some(read(&full, w, h)?)
                } else {
                    None
                };
                sent_sharp = want;
                put(Frost::new(quarter, sharp));
                wake();
                // Teto de 60 quadros por segundo.
                std::thread::sleep(Duration::from_millis(16).saturating_sub(began.elapsed()));
            }
            if !want {
                sent_sharp = false;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada pixel é a média da vizinhança, com a borda repetida: na horizontal e depois na vertical.
    #[test]
    fn blur_is_the_plain_mean_of_the_neighbors() {
        for (w, h, r) in [(23usize, 17usize, 3usize), (16, 9, 1), (2, 5, 3), (1, 1, 3)] {
            let rgba: Vec<u8> = (0..w * h * 4).map(|i| if i % 4 == 3 { 255 } else { (i * 7919 % 251) as u8 }).collect();
            let k = (1u32 << 16) / (2 * r as u32 + 1);
            let pass = |src: &[u8], dx: isize, dy: isize| -> Vec<u8> {
                let at = |x: isize, y: isize, c: usize| src[(y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize) * 4 + c] as u32;
                (0..w * h * 4)
                    .map(|i| {
                        let (x, y) = ((i / 4 % w) as isize, (i / 4 / w) as isize);
                        let sum: u32 = (-(r as isize)..=r as isize).map(|d| at(x + d * dx, y + d * dy, i % 4)).sum();
                        ((sum * k + (1 << 15)) >> 16) as u8
                    })
                    .collect()
            };
            let want = pass(&pass(&rgba, 1, 0), 0, 1);
            let mut got = Image { w: w as u32, h: h as u32, rgba };
            box_blur(&mut got, r);
            assert_eq!(got.rgba, want, "{w}x{h} raio {r}");
        }
    }

    #[test]
    fn blur_keeps_flat_color_and_spreads_a_dot() {
        let mut flat = Image { w: 9, h: 7, rgba: [10, 20, 30, 255].repeat(63) };
        box_blur(&mut flat, 3);
        assert!(flat.rgba.as_chunks::<4>().0.iter().all(|p| *p == [10, 20, 30, 255]));
        let mut dot = Image { w: 5, h: 5, rgba: [0, 0, 0, 255].repeat(25) };
        dot.rgba[12 * 4] = 255;
        box_blur(&mut dot, 1);
        assert!(dot.rgba[12 * 4] < 40 && dot.rgba[6 * 4] > 0);
    }
}
