//! Janela de teste: contador de quadros, barra em movimento e ruído, para medir com imagem difícil.
//! Uso: `stream-pattern [largura] [altura] [segundos]`.

use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn wnd(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

fn main() {
    let a: Vec<i32> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let at = |i: usize, d: i32| a.get(i).copied().unwrap_or(d);
    let (w, h, secs) = (at(0, 1280), at(1, 720), at(2, 6));
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None).unwrap();
        let c = WNDCLASSW { lpfnWndProc: Some(wnd), hInstance: inst.into(), lpszClassName: w!("PrismPattern"), ..Default::default() };
        RegisterClassW(&c);
        let ex = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let win = CreateWindowExW(ex, w!("PrismPattern"), w!("Teste de imagem"), WS_POPUP | WS_VISIBLE, 0, 0, w, h, None, None, inst, None).unwrap();
        let dc = GetDC(win);
        let mut px = vec![0u32; (w * h) as usize];
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let start = Instant::now();
        let (mut n, mut r) = (0u32, 1u32);
        while start.elapsed() < Duration::from_secs(secs as u64) {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            // Fundo em gradiente que corre, com um quarto da imagem em ruído.
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) as usize;
                    px[i] = if x > w / 2 && y > h / 2 {
                        r ^= r << 13;
                        r ^= r >> 17;
                        r ^= r << 5;
                        r & 0xffffff
                    } else {
                        let v = (x + n as i32 * 6) as u32;
                        (v & 255) << 16 | ((y as u32 + n) & 255) << 8 | ((v / 4) & 255)
                    };
                }
            }
            // Contador em binário no canto, legível por programa: 32 quadrados de 16 px.
            for b in 0..32 {
                let c = if n >> b & 1 == 1 { 0xffffff } else { 0 };
                for y in 0..16 {
                    for x in 0..16 {
                        px[(y * w + b * 16 + x) as usize] = c;
                    }
                }
            }
            StretchDIBits(dc, 0, 0, w, h, 0, 0, w, h, Some(px.as_ptr().cast()), &bi, DIB_RGB_COLORS, SRCCOPY);
            let _ = DwmFlush();
            n += 1;
        }
        println!("{:.1} fps desenhados", n as f64 / start.elapsed().as_secs_f64());
        let _ = DestroyWindow(win);
    }
}
