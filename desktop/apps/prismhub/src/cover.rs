//! Privacidade ao transmitir: uma janela por cima de todos os monitores, fora da captura
//! (`WDA_EXCLUDEFROMCAPTURE`), então o celular continua vendo o jogo. Não toma o foco nem o mouse:
//! o que o celular manda chega ao jogo por baixo. Ctrl+Shift+P no PC descobre a tela.
//!
//! O efeito é desenhado uma vez (manchas de luz pequenas, ampliadas) e quem as move é o próprio
//! compositor do Windows, com animações do DirectComposition: nenhum quadro é desenhado pelo app.

use std::thread::JoinHandle;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Off,
    Glow,
    Black,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Off, Style::Glow, Style::Black];

    pub fn label(self) -> &'static str {
        match self {
            Style::Off => "Desligada",
            Style::Glow => "Luzes",
            Style::Black => "Tela preta",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Style::Off => "desligada",
            Style::Glow => "luzes",
            Style::Black => "preta",
        }
    }
}

/// A cobertura no ar: uma thread dona da janela. Largar o valor a tira da tela.
pub struct Cover {
    pub style: Style,
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Cover {
    /// `failed` é chamado se o Windows não deixar tirar a janela da captura (nada é coberto).
    pub fn start(style: Style, failed: impl FnOnce() + Send + 'static) -> Option<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let join = std::thread::Builder::new()
            .name("cobertura".into())
            .spawn(move || unsafe {
                // Cria a fila de mensagens antes de publicar o id: o WM_QUIT não se perde.
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_NOREMOVE);
                let _ = tx.send(GetCurrentThreadId());
                if let Err(e) = run(style) {
                    eprintln!("[prismhub] cobertura de privacidade: {e}");
                    failed();
                }
            })
            .ok()?;
        Some(Self { style, thread: rx.recv().ok()?, join: Some(join) })
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

const CLASS: PCWSTR = w!("PrismHubCover");
const HOTKEY: i32 = 1;
const TICK: usize = 1;

fn screen() -> RECT {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) }
    }
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(self.0, HOTKEY);
            let _ = DestroyWindow(self.0);
        }
    }
}

unsafe fn run(style: Style) -> windows::core::Result<()> {
    let instance = HINSTANCE(GetModuleHandleW(None)?.0);
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wndproc),
        hInstance: instance,
        hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
        lpszClassName: CLASS,
        ..Default::default()
    };
    RegisterClassExW(&class);
    // Em camadas + transparente: o mouse (o do celular também) atravessa a janela.
    let mut ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    if style == Style::Glow {
        ex |= WS_EX_NOREDIRECTIONBITMAP;
    }
    let r = screen();
    let win = Window(CreateWindowExW(
        ex,
        CLASS,
        w!("PrismHub (privacidade)"),
        WS_POPUP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        HWND::default(),
        HMENU::default(),
        instance,
        None,
    )?);
    let hwnd = win.0;
    SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
    // Antes de mostrar: sem isto o celular veria a cobertura no lugar do jogo.
    SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)?;
    // Falhando o efeito, fica o preto: a privacidade não depende da GPU.
    let mut glow = None;
    if style == Style::Glow {
        match Glow::new(hwnd, r) {
            Ok(g) => glow = Some(g),
            Err(e) => {
                eprintln!("[prismhub] efeito da cobertura: {e}");
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex.0 & !WS_EX_NOREDIRECTIONBITMAP.0) as isize);
                let _ = SetWindowPos(hwnd, HWND::default(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            }
        }
    }
    let _ = RegisterHotKey(hwnd, HOTKEY, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'P'));
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetTimer(hwnd, TICK, 250, None);

    let mut shown = r;
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
        match msg.message {
            WM_HOTKEY => break,
            WM_TIMER => {
                let now = screen();
                if now != shown {
                    shown = now;
                    if let Some(g) = &glow {
                        g.layout(now)?;
                    }
                }
                // Por cima de quem também é "sempre no topo" (a sobreposição, o teclado, o jogo).
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, now.left, now.top, now.right - now.left, now.bottom - now.top, SWP_NOACTIVATE);
            }
            _ => {
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Lado das texturas das manchas: ampliadas com filtro, continuam lisas.
const SIDE: u32 = 128;

/// Mancha: cor, diâmetro e centro (frações da tela), alcance da deriva e período em segundos.
struct Blob {
    rgb: [u8; 3],
    size: f32,
    at: [f32; 2],
    drift: [f32; 2],
    period: [f32; 2],
}

const BLOBS: [Blob; 4] = [
    Blob { rgb: [124, 92, 255], size: 0.85, at: [0.25, 0.30], drift: [0.20, 0.18], period: [17.0, 23.0] },
    Blob { rgb: [0, 196, 255], size: 0.70, at: [0.75, 0.65], drift: [0.20, 0.18], period: [21.0, 14.0] },
    Blob { rgb: [255, 77, 166], size: 0.55, at: [0.70, 0.20], drift: [0.18, 0.22], period: [27.0, 19.0] },
    Blob { rgb: [38, 224, 176], size: 0.50, at: [0.25, 0.80], drift: [0.24, 0.14], period: [29.0, 23.0] },
];

/// Opacidade no centro de cada mancha.
const PEAK: f32 = 0.62;

const BASE: [u8; 4] = [20, 9, 10, 255]; // BGRA: azul muito escuro

struct Glow {
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual2,
    base: IDCompositionVisual2,
    blobs: Vec<IDCompositionVisual2>,
}

impl Glow {
    unsafe fn new(hwnd: HWND, r: RECT) -> windows::core::Result<Self> {
        let (mut d3d, mut ctx) = (None, None);
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            Some(&mut ctx),
        )?;
        let (d3d, ctx): (ID3D11Device, ID3D11DeviceContext) = (d3d.unwrap(), ctx.unwrap());
        let dxgi: IDXGIDevice = d3d.cast()?;
        let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(&dxgi)?;
        let target = device.CreateTargetForHwnd(hwnd, BOOL(1))?;

        let surface = |side: u32, pixels: &[u8]| -> windows::core::Result<IDCompositionSurface> {
            let s = device.cast::<IDCompositionDevice2>()?.CreateSurface(side, side, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut at = POINT::default();
            let tex: ID3D11Texture2D = s.BeginDraw(None, &mut at)?;
            let area = D3D11_BOX { left: at.x as u32, top: at.y as u32, front: 0, right: at.x as u32 + side, bottom: at.y as u32 + side, back: 1 };
            ctx.UpdateSubresource(&tex, 0, Some(&area), pixels.as_ptr().cast(), side * 4, 0);
            s.EndDraw()?;
            Ok(s)
        };
        let visual = |content: &IDCompositionSurface| -> windows::core::Result<IDCompositionVisual2> {
            let v = device.CreateVisual()?;
            v.SetContent(content)?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            Ok(v)
        };

        let root = device.CreateVisual()?;
        let base = visual(&surface(4, &BASE.repeat(16))?)?;
        root.AddVisual(&base, false, None::<&IDCompositionVisual>)?;
        let mut blobs = Vec::with_capacity(BLOBS.len());
        for b in &BLOBS {
            let v = visual(&surface(SIDE, &blob_pixels(b.rgb))?)?;
            // Sem referência, `insertAbove = false` põe por cima de todos os irmãos; com `true`
            // a mancha iria para trás do fundo opaco e não apareceria.
            root.AddVisual(&v, false, None::<&IDCompositionVisual>)?;
            blobs.push(v);
        }
        target.SetRoot(&root)?;
        let glow = Self { device, _target: target, root, base, blobs };
        glow.layout(r)?;
        Ok(glow)
    }

    /// Posições e animações para o tamanho atual da área de trabalho.
    unsafe fn layout(&self, r: RECT) -> windows::core::Result<()> {
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let scale = |v: &IDCompositionVisual2, sx: f32, sy: f32| v.SetTransform2(&windows::Foundation::Numerics::Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: 0.0, M32: 0.0 });
        scale(&self.base, w / 4.0, h / 4.0)?;
        for (b, v) in BLOBS.iter().zip(&self.blobs) {
            let side = b.size * w.max(h);
            scale(v, side / SIDE as f32, side / SIDE as f32)?;
            let wave = |center: f32, reach: f32, period: f32, phase: f32| -> windows::core::Result<IDCompositionAnimation> {
                let a = self.device.cast::<IDCompositionDevice2>()?.CreateAnimation()?;
                a.AddSinusoidal(0.0, center, reach, 1.0 / period, phase)?;
                Ok(a)
            };
            v.SetOffsetX(&wave(b.at[0] * w - side / 2.0, b.drift[0] * w, b.period[0], 0.0)?)?;
            v.SetOffsetY(&wave(b.at[1] * h - side / 2.0, b.drift[1] * h, b.period[1], 90.0)?)?;
        }
        let _ = &self.root;
        self.device.cast::<IDCompositionDevice2>()?.Commit()
    }
}

/// Disco de luz suave em BGRA pré-multiplicado, com um fio de ruído contra faixas no degradê.
fn blob_pixels(rgb: [u8; 3]) -> Vec<u8> {
    let half = SIDE as f32 / 2.0;
    let mut out = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = ((x as f32 + 0.5 - half) / half, (y as f32 + 0.5 - half) / half);
            let fall = (1.0 - (dx * dx + dy * dy).sqrt()).max(0.0);
            let smooth = fall * fall * (3.0 - 2.0 * fall);
            let noise = ((x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 16) as f32 / 16.0;
            let a = if fall > 0.0 { (smooth * PEAK * 255.0 + noise).min(255.0) } else { 0.0 };
            let mul = |c: u8| (c as f32 * a / 255.0) as u8;
            out.extend_from_slice(&[mul(rgb[2]), mul(rgb[1]), mul(rgb[0]), a as u8]);
        }
    }
    out
}
