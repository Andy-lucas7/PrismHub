//! A onda da transmissão: quando o celular entra, a luz junta na borda de baixo do monitor, se espalha
//! entortando o que está na tela e o card do jogo cresce dela. Vale com o PrismHub em segundo plano:
//! é uma janela própria, por cima, que o mouse atravessa e que a captura não vê (o celular e a própria
//! onda enxergam a tela por baixo).
//!
//! A tela chega por Windows.Graphics.Capture, o desenho é um shader (`wave.hlsl`) numa cadeia de troca
//! do DirectComposition: só o que a onda toca deixa de ser a tela de verdade.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use prism_cat::sound::{sfx_samples, to_wav, Sfx, Theme};
use windows::core::{factory, s, w, Interface, PCSTR, PCWSTR};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{COLORREF, HANDLE, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_PURGE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A luz junta por este tempo antes de a onda sair.
const GATHER: f32 = 0.28;
/// Quando a gota do card nasce na borda, quando começa a voltar e quando tudo acaba (segundos).
const CARD: f32 = 0.70;
const LEAVE: f32 = 3.60;
const END: f32 = 4.15;
const CLASS: PCWSTR = w!("PrismHubWave");
const FONT_TITLE: &[u8] = include_bytes!("../assets/fonts/outfit-600.ttf");
const FONT_BODY: &[u8] = include_bytes!("../assets/fonts/inter-500.ttf");

/// A onda no ar: uma thread dona da janela. Largar o valor a tira da tela.
pub struct Wave {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Wave {
    /// `over` é chamado quando ela acaba (ou não pôde começar).
    /// `volume` é o ganho dos sons do hub (0 = desligados).
    pub fn start(title: String, cover: Option<PathBuf>, volume: f32, over: impl FnOnce() + Send + 'static) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let (done_tx, done) = std::sync::mpsc::channel::<()>();
        let join = std::thread::Builder::new()
            .name("onda".into())
            .spawn(move || {
                // Fecha o canal ao sair, antes de acordar quem espera.
                let alive = done_tx;
                if let Err(e) = unsafe { run(&title, cover, volume, &flag) } {
                    eprintln!("[prismhub] onda da transmissão: {e}");
                }
                flag.store(true, Relaxed);
                drop(alive);
                over();
            })
            .ok()?;
        drop(done);
        Some(Self { stop, join: Some(join) })
    }

    pub fn playing(&self) -> bool {
        !self.stop.load(Relaxed)
    }
}

impl Drop for Wave {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    size: [f32; 2],
    time: f32,
    card_on: f32,
    card: [f32; 4],
    cover_box: [f32; 4],
    text_box: [f32; 4],
    radius: f32,
    cover_radius: f32,
    text_alpha: f32,
    unit_px: f32,
    blur_step: [f32; 2],
    pad: [f32; 2],
}

/// Mola quase crítica: de 0 a 1 com um leve passar do ponto.
fn spring(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let (zeta, omega) = (0.74_f32, 13.0_f32);
    let damped = omega * (1.0 - zeta * zeta).sqrt();
    1.0 - (-zeta * omega * t).exp() * ((damped * t).cos() + zeta * omega / damped * (damped * t).sin())
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Medidas do card num monitor: o desenho é para 1080 linhas e acompanha a altura.
#[derive(Clone, Copy)]
struct Layout {
    u: f32,
    w: f32,
    h: f32,
    screen: [f32; 2],
}

impl Layout {
    fn new(width: u32, height: u32) -> Self {
        let u = (height as f32 / 1080.0).max(0.6);
        Self { u, w: 420.0 * u, h: 132.0 * u, screen: [width as f32, height as f32] }
    }

    fn cover_slot(&self) -> [f32; 2] {
        [68.0 * self.u, 102.0 * self.u]
    }

    /// O card em `t`: uma gota na borda de baixo que sobe, se alarga e vira o card; na saída, o caminho
    /// de volta, descendo para o celular.
    fn frame(&self, t: f32, c: &mut Constants) {
        let back = ((t - LEAVE) / (END - LEAVE)).clamp(0.0, 1.0);
        let back = back * back * (3.0 - 2.0 * back);
        let rise = spring(t - CARD) * (1.0 - back);
        let widen = spring(t - CARD - 0.10) * (1.0 - (back * 1.6).min(1.0));
        let u = self.u;
        let drop = 34.0 * u;
        let [sw, sh] = self.screen;
        let w = mix(drop, self.w, widen).max(1.0);
        let h = mix(drop, self.h, widen).max(1.0);
        let cx = sw * 0.5;
        let cy = mix(sh + drop, sh - self.h * 0.5 - 40.0 * u, rise);
        c.card_on = if t > CARD && t < END { 1.0 } else { 0.0 };
        c.card = [cx, cy, w * 0.5, h * 0.5];
        c.radius = mix(drop * 0.5, 30.0 * u, widen.clamp(0.0, 1.0));
        c.unit_px = u;
        // A capa nasce como o miolo da gota e vai para o seu lugar
        let k = widen.clamp(0.0, 1.0);
        let [aw, ah] = self.cover_slot();
        let slot = [cx - w * 0.5 + 15.0 * u, cy - h * 0.5 + 15.0 * u];
        c.cover_box = [mix(cx - w * 0.5, slot[0], k), mix(cy - h * 0.5, slot[1], k), mix(w, aw, k), mix(h, ah, k)];
        c.cover_radius = mix(drop * 0.5, 17.0 * u, k);
        let words = spring(t - CARD - 0.22).clamp(0.0, 1.0);
        c.text_box = [cx - w * 0.5 + (1.0 - words) * -18.0 * u, cy - h * 0.5, self.w, self.h];
        c.text_alpha = ((t - CARD - 0.22) / 0.22).clamp(0.0, 1.0) * (1.0 - back * 3.0).clamp(0.0, 1.0);
    }
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

unsafe fn window(r: RECT) -> windows::core::Result<Window> {
    let instance = HINSTANCE(GetModuleHandleW(None)?.0);
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wndproc),
        hInstance: instance,
        lpszClassName: CLASS,
        ..Default::default()
    };
    RegisterClassExW(&class);
    let win = Window(CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP,
        CLASS,
        w!("PrismHub (transmissão)"),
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
    SetLayeredWindowAttributes(win.0, COLORREF(0), 255, LWA_ALPHA)?;
    // Sem isto a onda capturaria a si mesma, e o celular a veria por cima do jogo.
    SetWindowDisplayAffinity(win.0, WDA_EXCLUDEFROMCAPTURE)?;
    Ok(win)
}

/// Compila um ponto de entrada de um HLSL embutido (também usado pela cobertura de privacidade).
pub(crate) unsafe fn compile(source: &str, entry: PCSTR, target: PCSTR) -> windows::core::Result<Vec<u8>> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    let result = D3DCompile(
        source.as_ptr().cast(),
        source.len(),
        PCSTR::null(),
        None,
        None,
        entry,
        target,
        D3DCOMPILE_OPTIMIZATION_LEVEL3,
        0,
        &mut code,
        Some(&mut errors),
    );
    let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec();
    if let (Err(_), Some(e)) = (&result, &errors) {
        eprintln!("[prismhub] {}", String::from_utf8_lossy(&bytes(e)));
    }
    result?;
    Ok(bytes(&code.ok_or_else(windows::core::Error::empty)?))
}

/// Vértice, redução, desfoque e desenho, compilados uma vez por execução: compilar na hora da onda
/// disputava o processador com o jogo abrindo.
fn shaders() -> windows::core::Result<&'static [Vec<u8>; 4]> {
    static CODE: OnceLock<windows::core::Result<[Vec<u8>; 4]>> = OnceLock::new();
    CODE.get_or_init(|| {
        const SOURCE: &str = include_str!("wave.hlsl");
        let ps = |entry: PCSTR| unsafe { compile(SOURCE, entry, s!("ps_5_0")) };
        let vertex = unsafe { compile(SOURCE, s!("vertex"), s!("vs_5_0")) }?;
        Ok([vertex, ps(s!("shrink"))?, ps(s!("blur"))?, ps(s!("main"))?])
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// Adianta a compilação quando o hub abre. Se falhar, a onda registra o erro na hora dela.
pub fn warm() {
    let _ = std::thread::Builder::new().name("onda-shaders".into()).spawn(|| {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        let _ = shaders();
    });
}

/// Textura que o shader lê; com `target`, também onde ele desenha.
struct Picture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    target: Option<ID3D11RenderTargetView>,
    width: u32,
    height: u32,
}

unsafe fn picture(d3d: &ID3D11Device, width: u32, height: u32, pixels: Option<&[u8]>, target: bool) -> windows::core::Result<Picture> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | if target { D3D11_BIND_RENDER_TARGET.0 } else { 0 }) as u32,
        ..Default::default()
    };
    let data = pixels.map(|p| D3D11_SUBRESOURCE_DATA { pSysMem: p.as_ptr().cast(), SysMemPitch: width * 4, SysMemSlicePitch: 0 });
    let mut texture = None;
    d3d.CreateTexture2D(&desc, data.as_ref().map(|d| d as *const _), Some(&mut texture))?;
    let texture = texture.ok_or_else(windows::core::Error::empty)?;
    let mut view = None;
    d3d.CreateShaderResourceView(&texture, None, Some(&mut view))?;
    let mut rtv = None;
    if target {
        d3d.CreateRenderTargetView(&texture, None, Some(&mut rtv))?;
    }
    Ok(Picture { texture, view: view.ok_or_else(windows::core::Error::empty)?, target: rtv, width, height })
}

/// A capa no tamanho do seu lugar, em BGRA pré-multiplicado. Sem arte, um vidro claro.
fn cover_pixels(path: Option<PathBuf>, w: u32, h: u32) -> Vec<u8> {
    let art = path.and_then(|p| image::open(p).ok());
    match art {
        Some(img) => {
            let mut out = img.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3).to_rgba8().into_raw();
            for px in out.chunks_exact_mut(4) {
                let a = px[3] as u16;
                let (r, g, b) = (px[0] as u16, px[1] as u16, px[2] as u16);
                px.copy_from_slice(&[(b * a / 255) as u8, (g * a / 255) as u8, (r * a / 255) as u8, a as u8]);
            }
            out
        }
        None => [24u8, 24, 24, 24].repeat((w * h) as usize),
    }
}

/// Nome e aviso, desenhados pelo GDI com as fontes do app. O GDI não dá transparência: escreve em branco
/// sobre preto e o claro de cada ponto vira a cobertura.
unsafe fn words(title: &str, l: Layout) -> windows::core::Result<Vec<u8>> {
    let (w, h) = (l.w.round() as i32, l.h.round() as i32);
    let mut added = [HANDLE::default(); 2];
    for (slot, font) in added.iter_mut().zip([FONT_TITLE, FONT_BODY]) {
        let mut count = 0u32;
        *slot = AddFontMemResourceEx(font.as_ptr().cast(), font.len() as u32, None, &raw mut count);
    }
    let dc = CreateCompatibleDC(None);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
    let previous = SelectObject(dc, bitmap);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(0x00FF_FFFF));
    let px = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
    let mut out = vec![0u8; px.len()];
    let lines: [(&str, PCWSTR, f32, f32, f32); 2] = [
        (title, w!("Outfit Thin"), 27.0, 34.0, 1.0),
        ("Transmitindo para o celular", w!("Inter"), 17.0, 74.0, 0.68),
    ];
    for (text, face, size, top, strength) in lines {
        px.fill(0);
        let font = CreateFontW(
            -(size * l.u).round() as i32,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0.into(),
            OUT_TT_PRECIS.0.into(),
            CLIP_DEFAULT_PRECIS.0.into(),
            ANTIALIASED_QUALITY.0.into(),
            0,
            face,
        );
        let old = SelectObject(dc, font);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut area = RECT { left: (101.0 * l.u) as i32, top: (top * l.u) as i32, right: w - (18.0 * l.u) as i32, bottom: h };
        DrawTextW(dc, &mut wide, &mut area, DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        let _ = GdiFlush();
        for (dst, src) in out.chunks_exact_mut(4).zip(px.chunks_exact(4)) {
            let ink = (src[1] as f32 * strength) as u8;
            if ink > dst[3] {
                dst.fill(ink);
            }
        }
        SelectObject(dc, old);
        let _ = DeleteObject(font);
    }
    SelectObject(dc, previous);
    let _ = DeleteObject(bitmap);
    let _ = DeleteDC(dc);
    for h in added {
        let _ = RemoveFontMemResourceEx(h);
    }
    Ok(out)
}

struct Capture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Capture {
    unsafe fn monitor(monitor: HMONITOR, dxgi: &IDXGIDevice) -> windows::core::Result<(Self, u32, u32)> {
        let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(monitor)?;
        let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(dxgi)?.cast()?;
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        // O ponteiro de verdade continua por cima; a moldura amarela só existe em Windows antigos.
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok((Self { pool, session }, size.Width as u32, size.Height as u32))
    }

    /// Copia o quadro novo para `into`, se houver um.
    unsafe fn take(&self, ctx: &ID3D11DeviceContext, into: &ID3D11Texture2D) -> bool {
        let mut got = false;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            let texture = frame
                .Surface()
                .and_then(|s| s.cast::<IDirect3DDxgiInterfaceAccess>())
                .and_then(|a| a.GetInterface::<ID3D11Texture2D>());
            if let Ok(t) = texture {
                ctx.CopyResource(into, &t);
                got = true;
            }
            let _ = frame.Close();
        }
        got
    }
}

/// Para o som ao sair, antes de o WAV dele ser solto.
struct Silence;

impl Drop for Silence {
    fn drop(&mut self) {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_PURGE);
        }
    }
}

/// O que a onda custou: quadros, preparo até o primeiro deles e o maior intervalo entre dois.
#[derive(Default)]
struct Stats {
    frames: u32,
    setup: Duration,
    worst: Duration,
}

/// Toca a onda no monitor principal.
unsafe fn run(title: &str, cover: Option<PathBuf>, volume: f32, stop: &AtomicBool) -> windows::core::Result<Stats> {
    let began = Instant::now();
    // O jogo está carregando ao mesmo tempo: sem prioridade a onda perde quadros. O laço dorme no
    // `Present`, então não tira o processador dele.
    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    RoInitialize(RO_INIT_MULTITHREADED)?;
    let _apartment = Apartment;

    let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(monitor, &mut info);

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
    let _ = dxgi.SetGPUThreadPriority(7);

    let (capture, width, height) = Capture::monitor(monitor, &dxgi)?;
    let layout = Layout::new(width, height);

    let screen = picture(&d3d, width, height, None, false)?;
    let quarter = picture(&d3d, (width / 4).max(1), (height / 4).max(1), None, true)?;
    let small = [
        picture(&d3d, (width / 8).max(1), (height / 8).max(1), None, true)?,
        picture(&d3d, (width / 8).max(1), (height / 8).max(1), None, true)?,
    ];
    let [aw, ah] = layout.cover_slot().map(|v| v.round() as u32);
    let art = picture(&d3d, aw, ah, Some(&cover_pixels(cover, aw, ah)), false)?;
    let text = picture(&d3d, layout.w.round() as u32, layout.h.round() as u32, Some(&words(title, layout)?), false)?;

    let [vertex_code, shrink_code, blur_code, main_code] = shaders()?;
    let mut vertex = None;
    d3d.CreateVertexShader(vertex_code, None, Some(&mut vertex))?;
    let pixel = |code: &[u8]| -> windows::core::Result<ID3D11PixelShader> {
        let mut shader = None;
        d3d.CreatePixelShader(code, None, Some(&mut shader))?;
        shader.ok_or_else(windows::core::Error::empty)
    };
    let (shrink, blur, main) = (pixel(shrink_code)?, pixel(blur_code)?, pixel(main_code)?);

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
    let mut sampler = None;
    d3d.CreateSamplerState(
        &D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        },
        Some(&mut sampler),
    )?;

    let win = window(info.rcMonitor)?;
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
    let target = composition.CreateTargetForHwnd(win.0, true)?;
    let visual = composition.CreateVisual()?;
    visual.SetContent(&chain)?;
    target.SetRoot(&visual)?;
    composition.cast::<IDCompositionDevice2>()?.Commit()?;

    ctx.VSSetShader(vertex.as_ref(), None);
    ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    ctx.PSSetSamplers(0, Some(&[sampler]));
    ctx.PSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
    ctx.VSSetConstantBuffers(0, Some(&[Some(constants.clone())]));

    let draw = |shader: &ID3D11PixelShader, into: &ID3D11RenderTargetView, w: u32, h: u32, views: &[Option<ID3D11ShaderResourceView>], c: &Constants| {
        ctx.UpdateSubresource(&constants, 0, None, (c as *const Constants).cast(), 0, 0);
        ctx.OMSetRenderTargets(Some(&[Some(into.clone())]), None);
        ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
        ctx.PSSetShader(shader, None);
        ctx.PSSetShaderResources(0, Some(views));
        ctx.Draw(3, 0);
        // Solta as texturas: a que foi lida agora pode ser o próximo alvo.
        ctx.PSSetShaderResources(0, Some(&[None, None, None, None]));
        ctx.OMSetRenderTargets(None, None);
    };

    // O som vai direto ao Windows: com o hub dormindo na bandeja o mixer dele não está no ar. O WAV
    // vive até a thread acabar, bem depois de ele terminar de tocar.
    let sound = (volume > 0.0).then(|| {
        let samples = sfx_samples(Theme::Modern, Sfx::Burst);
        to_wav(&samples.iter().map(|v| (v * volume).clamp(-1.0, 1.0)).collect::<Vec<f32>>())
    });
    let _silence = Silence;
    let mut started: Option<Instant> = None;
    let waiting = Instant::now();
    let mut stats = Stats::default();
    let mut last: Option<Instant> = None;
    let mut msg = MSG::default();
    while !stop.load(Relaxed) {
        while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
        let fresh = capture.take(&ctx, &screen.texture);
        let Some(start) = started else {
            // A janela só aparece com a primeira imagem na mão: antes dela não há o que mostrar.
            if fresh {
                started = Some(Instant::now());
            } else if waiting.elapsed().as_secs() >= 2 {
                return Err(windows::core::Error::empty());
            } else {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            continue;
        };
        let t = start.elapsed().as_secs_f32();
        if t >= END {
            break;
        }
        let mut c = Constants { size: layout.screen, time: t - GATHER, ..Default::default() };
        layout.frame(t, &mut c);

        if c.card_on > 0.0 {
            // Desfoque enorme e barato: reduz a um oitavo e borra três vezes em cada direção, cada vez
            // mais largo (perto de 90 px num monitor de 1080 linhas).
            let target_of = |p: &Picture| p.target.clone().ok_or_else(windows::core::Error::empty);
            draw(&shrink, &target_of(&quarter)?, quarter.width, quarter.height, &[Some(screen.view.clone())], &c);
            draw(&shrink, &target_of(&small[0])?, small[0].width, small[0].height, &[Some(quarter.view.clone())], &c);
            for spread in [1.0_f32, 1.6, 2.2].map(|s| s * layout.u) {
                c.blur_step = [spread / small[0].width as f32, 0.0];
                draw(&blur, &target_of(&small[1])?, small[1].width, small[1].height, &[Some(small[0].view.clone())], &c);
                c.blur_step = [0.0, spread / small[0].height as f32];
                draw(&blur, &target_of(&small[0])?, small[0].width, small[0].height, &[Some(small[1].view.clone())], &c);
            }
        }

        let back: ID3D11Texture2D = chain.GetBuffer(0)?;
        let mut view = None;
        d3d.CreateRenderTargetView(&back, None, Some(&mut view))?;
        let view = view.ok_or_else(windows::core::Error::empty)?;
        let views = [Some(screen.view.clone()), Some(small[0].view.clone()), Some(art.view.clone()), Some(text.view.clone())];
        draw(&main, &view, width, height, &views, &c);
        chain.Present(1, DXGI_PRESENT(0)).ok()?;
        let now = Instant::now();
        if let Some(before) = last.replace(now) {
            stats.worst = stats.worst.max(now - before);
        }
        stats.frames += 1;
        if stats.frames == 1 {
            stats.setup = now - began;
            let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
            if let Some(wav) = &sound {
                let _ = PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
            }
        }
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_starts_and_ends_at_the_bottom_edge() {
        let l = Layout::new(1920, 1080);
        let mut c = Constants::default();
        l.frame(CARD + 0.001, &mut c);
        assert!(c.card[1] > 1080.0, "nasce abaixo da borda");
        l.frame(2.5, &mut c);
        assert!((c.card[2] * 2.0 - l.w).abs() < 2.0 && c.card[1] < 1080.0 - l.h * 0.5, "no meio do caminho é o card inteiro");
        l.frame(END - 0.001, &mut c);
        assert!(c.card[1] > 1080.0, "volta para baixo da borda");
        assert_eq!(std::mem::size_of::<Constants>() % 16, 0);
    }

    /// Toca de verdade no monitor e mede os quadros: `cargo test -p prismhub plays -- --ignored --nocapture`.
    #[test]
    #[ignore = "mostra a onda na tela por quatro segundos"]
    fn plays() {
        // Duas vezes: a primeira paga a compilação dos shaders, a segunda é o que o jogador vê.
        for round in 1..=2 {
            let s = unsafe { run("Crimson Desert", None, 1.0, &AtomicBool::new(false)) }.expect("a onda tocou");
            let fps = s.frames as f32 / (END - s.setup.as_secs_f32().min(1.0));
            eprintln!("onda {round}: preparo {:?}, {} quadros (~{fps:.0} fps), pior intervalo {:?}", s.setup, s.frames, s.worst);
            assert!(s.frames > 60);
        }
    }
}
