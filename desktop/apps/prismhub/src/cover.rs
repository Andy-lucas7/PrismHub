//! Privacidade ao transmitir: uma janela por cima de todos os monitores, fora da captura
//! (`WDA_EXCLUDEFROMCAPTURE`), então o celular continua vendo o jogo. Não toma o foco nem o mouse:
//! o que o celular manda chega ao jogo por baixo. Ctrl+Shift+P no PC descobre a tela.
//!
//! O modo Luzes é a dança de luzes da entrada do app (`prism_cat::ambient_lights`), num shader
//! (`cover.hlsl`) que desenha 30 quadros pequenos por segundo; o compositor do Windows amplia. O mar
//! de pontos desenha no tamanho real, um disco por célula, com a espuma calculada no vértice.

use std::thread::JoinHandle;
use std::time::Instant;

use prism_cat::{ambient_lights, AMBIENT_LIGHTS, AMBIENT_SECS};
use windows::core::{s, w, Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, COLORREF, HANDLE, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, RECT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetStockObject, InvalidateRect, BLACK_BRUSH, HBRUSH, HDC, HMONITOR};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentThreadId, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::wave::compile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Off,
    Glow,
    Sea,
    Black,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Off, Style::Glow, Style::Sea, Style::Black];

    pub fn label(self) -> &'static str {
        match self {
            Style::Off => "Desligada",
            Style::Glow => "Luzes",
            Style::Sea => "Mar de pontos",
            Style::Black => "Tela preta",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Style::Off => "desligada",
            Style::Glow => "luzes",
            Style::Sea => "mar",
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
    if style != Style::Black {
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
    if style != Style::Black {
        match Glow::new(hwnd, r, style).and_then(|mut g| g.draw().map(|()| g)) {
            Ok(g) => glow = Some((g, FrameTimer::new()?)),
            Err(e) => {
                eprintln!("[prismhub] efeito da cobertura: {e}");
                plain_black(hwnd, ex);
            }
        }
    }
    let _ = RegisterHotKey(hwnd, HOTKEY, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'P'));
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetTimer(hwnd, TICK, 250, None);

    let mut shown = r;
    let mut msg = MSG::default();
    loop {
        let timer = glow.as_ref().map(|(_, t)| [t.0]);
        let woke = MsgWaitForMultipleObjects(timer.as_ref().map(<[HANDLE; 1]>::as_slice), false, INFINITE, QS_ALLINPUT);
        if woke == WAIT_FAILED {
            return Err(windows::core::Error::from_win32());
        }
        let mut broken = None;
        if timer.is_some() && woke == WAIT_OBJECT_0 {
            if let Some((g, t)) = &mut glow {
                broken = g.draw().and_then(|()| t.arm()).err();
            }
        }
        while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
            match msg.message {
                WM_QUIT | WM_HOTKEY => return Ok(()),
                WM_TIMER => {
                    let now = screen();
                    if now != shown {
                        shown = now;
                        if let Some((g, t)) = glow.take() {
                            // O alvo da janela é um só: solta o antigo antes de criar o do novo tamanho.
                            drop(g);
                            match Glow::new(hwnd, now, style) {
                                Ok(g) => glow = Some((g, t)),
                                Err(e) => broken = Some(e),
                            }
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
        if let Some(e) = broken {
            eprintln!("[prismhub] efeito da cobertura: {e}");
            glow = None;
            plain_black(hwnd, ex);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Linhas do menor monitor no quadro das luzes: são gaussianas largas, a ampliação não aparece.
const GLOW_LINES: f32 = 360.0;
/// Fileiras de pontos do mar na altura do menor monitor.
const SEA_ROWS: f32 = 120.0;
/// Água sem espuma.
const NIGHT: [f32; 4] = [3.0 / 255.0, 7.0 / 255.0, 14.0 / 255.0, 1.0];
/// Um quadro a cada tanto (30 por segundo), em unidades de 100 ns.
const FRAME: i64 = 333_333;
const MONITORS: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Light {
    /// Centro (a partir do meio do monitor) e desvios, em frações do menor lado.
    place: [f32; 4],
    /// Cosseno e seno da rotação.
    turn: [f32; 4],
    /// Cor e força.
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    /// Cada monitor no quadro reduzido: x, y, largura, altura.
    monitors: [[f32; 4]; MONITORS],
    lights: [Light; AMBIENT_LIGHTS],
    /// Monitores, lado da célula do mar (0 = luzes), monitor sendo desenhado.
    count: [u32; 4],
    /// Fração da volta (0..1).
    time: [f32; 4],
}

unsafe extern "system" fn add_monitor(_: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> BOOL {
    let list = &mut *(list.0 as *mut Vec<RECT>);
    list.push(*r);
    true.into()
}

/// As luzes da entrada do app, desenhadas pequenas numa cadeia de troca que o compositor amplia.
struct Glow {
    ctx: ID3D11DeviceContext,
    d3d: ID3D11Device,
    chain: IDXGISwapChain1,
    constants: ID3D11Buffer,
    frame: Constants,
    began: Instant,
    /// Destino de cada desenho do mar: um por monitor.
    views: Vec<D3D11_VIEWPORT>,
    _composition: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual2,
}

impl Glow {
    unsafe fn new(hwnd: HWND, r: RECT, style: Style) -> windows::core::Result<Self> {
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

        let mut screens: Vec<RECT> = Vec::new();
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(add_monitor), LPARAM(std::ptr::from_mut(&mut screens) as isize));
        screens.truncate(MONITORS);
        let lines = screens.iter().map(|m| m.bottom - m.top).min().unwrap_or(r.bottom - r.top);
        let sea = style == Style::Sea;
        // Os pontos são desenhados no tamanho real; as luzes, pequenas.
        let shrink = if sea { 1.0 } else { (lines as f32 / GLOW_LINES).max(1.0) };
        let cell = if sea { ((lines as f32 / SEA_ROWS).round() as u32).max(5) } else { 0 };
        let (width, height) = (((r.right - r.left) as f32 / shrink).ceil() as u32, ((r.bottom - r.top) as f32 / shrink).ceil() as u32);
        let mut frame = Constants { count: [screens.len() as u32, cell, 0, 0], ..Default::default() };
        for (slot, m) in frame.monitors.iter_mut().zip(&screens) {
            *slot = [(m.left - r.left) as f32, (m.top - r.top) as f32, (m.right - m.left) as f32, (m.bottom - m.top) as f32].map(|v| v / shrink);
        }

        const SOURCE: &str = include_str!("cover.hlsl");
        let (mut vertex, mut pixel) = (None, None);
        let (vs, ps) = if sea { (s!("dot_vertex"), s!("dot_pixel")) } else { (s!("vertex"), s!("main")) };
        d3d.CreateVertexShader(&compile(SOURCE, vs, s!("vs_5_0"))?, None, Some(&mut vertex))?;
        d3d.CreatePixelShader(&compile(SOURCE, ps, s!("ps_5_0"))?, None, Some(&mut pixel))?;
        let mut constants = None;
        d3d.CreateBuffer(
            &D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<Constants>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            },
            None,
            Some(&mut constants),
        )?;
        let constants = constants.ok_or_else(windows::core::Error::empty)?;

        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let chain = factory.CreateSwapChainForComposition(
            &d3d,
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            },
            None,
        )?;
        let composition: IDCompositionDesktopDevice = DCompositionCreateDevice2(&dxgi)?;
        let target = composition.CreateTargetForHwnd(hwnd, true)?;
        let visual = composition.CreateVisual()?;
        visual.SetContent(&chain)?;
        visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
        visual.SetTransform2(&windows::Foundation::Numerics::Matrix3x2 { M11: shrink, M12: 0.0, M21: 0.0, M22: shrink, M31: 0.0, M32: 0.0 })?;
        target.SetRoot(&visual)?;
        composition.cast::<IDCompositionDevice2>()?.Commit()?;

        ctx.VSSetShader(vertex.as_ref(), None);
        ctx.PSSetShader(pixel.as_ref(), None);
        ctx.IASetPrimitiveTopology(if sea { D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP } else { D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST });
        ctx.VSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
        ctx.PSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
        let view = |x: f32, y: f32, w: f32, h: f32| D3D11_VIEWPORT { TopLeftX: x, TopLeftY: y, Width: w, Height: h, MinDepth: 0.0, MaxDepth: 1.0 };
        let views = if sea {
            frame.monitors[..screens.len()].iter().map(|&[x, y, w, h]| view(x, y, w, h)).collect()
        } else {
            vec![view(0.0, 0.0, width as f32, height as f32)]
        };

        Ok(Self { ctx, d3d, chain, constants, frame, began: Instant::now(), views, _composition: composition, _target: target, _visual: visual })
    }

    unsafe fn draw(&mut self) -> windows::core::Result<()> {
        let secs = self.began.elapsed().as_secs_f64() % f64::from(AMBIENT_SECS);
        self.frame.time[0] = (secs / f64::from(AMBIENT_SECS)) as f32;
        for (slot, l) in self.frame.lights.iter_mut().zip(ambient_lights(secs as f32)) {
            *slot = Light {
                place: [l.pos[0], l.pos[1], l.sigma[0], l.sigma[1]],
                turn: [l.angle.cos(), l.angle.sin(), 0.0, 0.0],
                color: [l.color[0], l.color[1], l.color[2], l.strength],
            };
        }
        let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
        let mut target = None;
        self.d3d.CreateRenderTargetView(&back, None, Some(&mut target))?;
        let target = target.ok_or_else(windows::core::Error::empty)?;
        self.ctx.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
        let cell = self.frame.count[1];
        if cell > 0 {
            self.ctx.ClearRenderTargetView(&target, &NIGHT);
        }
        for (m, view) in self.views.iter().enumerate() {
            self.frame.count[2] = m as u32;
            self.ctx.UpdateSubresource(&self.constants, 0, None, (&raw const self.frame).cast(), 0, 0);
            self.ctx.RSSetViewports(Some(&[*view]));
            if cell > 0 {
                let dots = (view.Width as u32).div_ceil(cell) * (view.Height as u32).div_ceil(cell);
                self.ctx.DrawInstanced(4, dots, 0, 0);
            } else {
                self.ctx.Draw(3, 0);
            }
        }
        self.chain.Present(0, DXGI_PRESENT(0)).ok()
    }
}

/// Temporizador de alta resolução: o `SetTimer` erra o quadro em até 16 ms.
struct FrameTimer(HANDLE);

impl FrameTimer {
    unsafe fn new() -> windows::core::Result<Self> {
        let timer = Self(CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)?);
        timer.arm()?;
        Ok(timer)
    }

    unsafe fn arm(&self) -> windows::core::Result<()> {
        SetWaitableTimer(self.0, &(-FRAME), 0, None, None, false)
    }
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Sem GPU no meio do caminho (driver reiniciado, falha ao criar): a janela continua, preta.
unsafe fn plain_black(hwnd: HWND, ex: WINDOW_EX_STYLE) {
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex.0 & !WS_EX_NOREDIRECTIONBITMAP.0) as isize);
    let _ = SetWindowPos(hwnd, HWND::default(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    let _ = InvalidateRect(hwnd, None, true);
}
