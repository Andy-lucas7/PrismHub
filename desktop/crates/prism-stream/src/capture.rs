//! Captura do monitor (DXGI Desktop Duplication) e conversão para NV12 na GPU. A imagem nunca passa
//! pela memória principal.

use std::mem::{size_of, ManuallyDrop};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::{BOOL, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{DeleteObject, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO,
};

pub struct Monitor {
    pub handle: HMONITOR,
    pub rect: RECT,
    pub hz: u32,
}

/// O monitor onde está a janela (o principal, sem janela).
pub fn monitor_of(hwnd: HWND) -> HMONITOR {
    unsafe {
        let m = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        // Janela que acabou de fechar não tem monitor.
        if m.is_invalid() { MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY) } else { m }
    }
}

#[derive(Debug)]
pub enum Lost {
    /// Troca de modo, tela segura do Windows ou monitor desligado: refazer a captura.
    Again,
    Fatal(String),
}

impl From<windows::core::Error> for Lost {
    fn from(e: windows::core::Error) -> Self {
        match e.code() {
            DXGI_ERROR_ACCESS_LOST | DXGI_ERROR_SESSION_DISCONNECTED | DXGI_ERROR_INVALID_CALL => Lost::Again,
            windows::Win32::Foundation::E_ACCESSDENIED => Lost::Again,
            _ => Lost::Fatal(e.message()),
        }
    }
}

pub struct Capture {
    pub dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dupl: IDXGIOutputDuplication,
    /// Última imagem da área de trabalho, sem cursor.
    desk: ID3D11Texture2D,
    desk_view: ID3D11VideoProcessorInputView,
    /// Cópia com o cursor por cima, usada só com ele visível.
    work: ID3D11Texture2D,
    work_view: ID3D11VideoProcessorInputView,
    work_dc: IDXGISurface1,
    pub nv12: ID3D11Texture2D,
    out_view: ID3D11VideoProcessorOutputView,
    vctx: ID3D11VideoContext1,
    vp: ID3D11VideoProcessor,
    pub monitor: Monitor,
    pub out: [u32; 2],
    /// Imagens que a tela mostrou desde a última leitura, pegas ou não.
    pub presents: u32,
    cursor: (isize, i32, i32),
    ready: bool,
}

unsafe impl Send for Capture {}

pub(crate) fn find_output(mon: HMONITOR) -> Result<(IDXGIAdapter1, IDXGIOutput1, DXGI_OUTPUT_DESC), Lost> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        for a in 0.. {
            let Ok(ad) = f.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(out) = ad.EnumOutputs(o) else { break };
                let d = out.GetDesc()?;
                if d.Monitor == mon {
                    return Ok((ad, out.cast()?, d));
                }
            }
        }
    }
    Err(Lost::Again)
}

/// `device` = nome da tela no Windows (`\\.\DISPLAY1`), terminado em zero.
fn refresh(device: &[u16; 32]) -> u32 {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        let _ = EnumDisplaySettingsW(PCWSTR(device.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m);
    }
    if m.dmDisplayFrequency < 24 { 60 } else { m.dmDisplayFrequency }
}

impl Monitor {
    pub fn json(&self) -> serde_json::Value {
        let r = &self.rect;
        serde_json::json!({"w": r.right - r.left, "h": r.bottom - r.top, "hz": self.hz})
    }
}

/// Tamanho e hertz atuais do monitor, para o celular só oferecer o que cabe nele. Sem DXGI: isto roda
/// a cada anúncio na rede, e enumerar as placas de vídeo pode segurar os quadros de quem está na tela.
pub fn describe(mon: HMONITOR) -> Option<Monitor> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFOEXW};
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(mon, &mut info.monitorInfo) }.as_bool().then(|| Monitor { handle: mon, rect: info.monitorInfo.rcMonitor, hz: refresh(&info.szDevice) })
}

/// Largura e altura pares para a altura pedida, sem passar do monitor.
pub fn fit(rect: &RECT, height: u32) -> [u32; 2] {
    let (w, h) = ((rect.right - rect.left).max(2) as u32, (rect.bottom - rect.top).max(2) as u32);
    if height >= h {
        return [w & !1, h & !1];
    }
    [((w * height + h / 2) / h + 1) & !1, height & !1]
}

impl Capture {
    pub fn new(mon: HMONITOR, height: u32) -> Result<Self, Lost> {
        unsafe {
            let (adapter, output, desc) = find_output(mon)?;
            let mut dev = None;
            let mut ctx = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            // O jogo costuma ocupar a GPU inteira: a captura precisa passar na frente.
            if let Ok(d) = dev.cast::<IDXGIDevice1>() {
                let _ = d.SetGPUThreadPriority(7);
                let _ = d.SetMaximumFrameLatency(1);
            }
            // DuplicateOutput1 com BGRA pede a conversão de um monitor HDR para SDR.
            let dupl = match output.cast::<IDXGIOutput5>() {
                Ok(o5) => o5
                    .DuplicateOutput1(&dev, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM])
                    .or_else(|_| output.DuplicateOutput(&dev))?,
                Err(_) => output.DuplicateOutput(&dev)?,
            };
            let mode = dupl.GetDesc().ModeDesc;
            let rect = desc.DesktopCoordinates;
            let out = fit(&rect, height);

            let tex = |w, h, format, bind: D3D11_BIND_FLAG, misc: D3D11_RESOURCE_MISC_FLAG| {
                let d = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: bind.0 as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: misc.0 as u32,
                };
                let mut t = None;
                dev.CreateTexture2D(&d, None, Some(&mut t)).map(|_| t.unwrap())
            };
            let none = D3D11_RESOURCE_MISC_FLAG(0);
            let bgra = DXGI_FORMAT_B8G8R8A8_UNORM;
            let desk = tex(mode.Width, mode.Height, bgra, D3D11_BIND_RENDER_TARGET, none)?;
            let work = tex(mode.Width, mode.Height, bgra, D3D11_BIND_RENDER_TARGET, D3D11_RESOURCE_MISC_GDI_COMPATIBLE)?;
            let nv12 = tex(out[0], out[1], DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET, none)?;

            let vdev: ID3D11VideoDevice = dev.cast()?;
            let vctx: ID3D11VideoContext1 = ctx.cast()?;
            let hz = refresh(&desc.DeviceName);
            let rate = DXGI_RATIONAL { Numerator: hz, Denominator: 1 };
            let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: mode.Width,
                InputHeight: mode.Height,
                OutputFrameRate: rate,
                OutputWidth: out[0],
                OutputHeight: out[1],
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let en = vdev.CreateVideoProcessorEnumerator(&content)?;
            let vp = vdev.CreateVideoProcessor(&en, 0)?;
            vctx.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
            vctx.VideoProcessorSetStreamFrameFormat(&vp, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            vctx.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            vctx.VideoProcessorSetOutputColorSpace1(&vp, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);

            let view = |t: &ID3D11Texture2D| {
                let d = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    FourCC: 0,
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                };
                let mut v = None;
                vdev.CreateVideoProcessorInputView(t, &en, &d, Some(&mut v)).map(|_| v.unwrap())
            };
            let desk_view = view(&desk)?;
            let work_view = view(&work)?;
            let mut out_view = None;
            let od = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            vdev.CreateVideoProcessorOutputView(&nv12, &en, &od, Some(&mut out_view))?;

            Ok(Self {
                work_dc: work.cast()?,
                dev,
                ctx,
                dupl,
                desk,
                desk_view,
                work,
                work_view,
                nv12,
                out_view: out_view.unwrap(),
                vctx,
                vp,
                monitor: Monitor { handle: mon, rect, hz },
                out,
                presents: 0,
                cursor: (0, 0, 0),
                ready: false,
            })
        }
    }

    /// Pega o que houver de novo na tela em até `wait`. Verdadeiro se a imagem mudou.
    fn grab(&mut self, wait: Duration) -> Result<bool, Lost> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            match self.dupl.AcquireNextFrame(wait.as_millis() as u32, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                Err(e) => return Err(e.into()),
            }
            let fresh = info.LastPresentTime != 0 || !self.ready;
            self.presents += info.AccumulatedFrames;
            let copied = match (fresh, res) {
                (true, Some(r)) => {
                    let t: ID3D11Texture2D = r.cast()?;
                    self.ctx.CopyResource(&self.desk, &t);
                    self.ready = true;
                    true
                }
                _ => false,
            };
            self.dupl.ReleaseFrame()?;
            Ok(copied)
        }
    }

    /// Espera o próximo quadro. `due` é a hora a partir da qual ele interessa e `limit` o quanto esperar
    /// por imagem nova depois disso. Verdadeiro se algo mudou (imagem ou cursor).
    pub fn wait(&mut self, due: Instant, limit: Duration) -> Result<bool, Lost> {
        let now = Instant::now();
        let early = due > now;
        if early {
            precise_sleep(due - now);
        }
        let mut changed = self.grab(Duration::ZERO)?;
        // Atrasado (codificar passou de um quadro do monitor): o que já chegou é o mais novo que há. Esperar
        // o seguinte joga um quadro fora a cada volta e a transmissão cai para metade ou um terço.
        if !early && changed && self.ready {
            return Ok(true);
        }
        // O que se acumulou antes da hora é velho: vale só se nada mais novo chegar logo.
        let frame = Duration::from_millis(1000 / self.monitor.hz.max(1) as u64 + 1);
        let end = Instant::now() + if changed { frame.min(limit) } else { limit };
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            // Fatias curtas: o movimento do cursor também conta como mudança.
            if self.grab(left.min(frame))? {
                changed = true;
                break;
            }
            if self.cursor_now() != self.cursor {
                changed = true;
                break;
            }
        }
        Ok(changed && self.ready)
    }

    fn cursor_now(&self) -> (isize, i32, i32) {
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        let r = &self.monitor.rect;
        unsafe {
            if GetCursorInfo(&mut c).is_err() || c.flags.0 & CURSOR_SHOWING.0 == 0 {
                return (0, 0, 0);
            }
        }
        let p = c.ptScreenPos;
        if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom {
            return (0, 0, 0);
        }
        (c.hCursor.0 as isize, p.x - r.left, p.y - r.top)
    }

    /// Converte a imagem atual para `nv12`, com o cursor se ele estiver à mostra.
    pub fn convert(&mut self) -> Result<(), Lost> {
        self.cursor = self.cursor_now();
        let (icon, x, y) = self.cursor;
        let view = if icon != 0 && self.draw_cursor(icon, x, y).is_ok() { &self.work_view } else { &self.desk_view };
        unsafe {
            let mut s = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: BOOL(1),
                pInputSurface: ManuallyDrop::new(Some(view.clone())),
                ..Default::default()
            };
            let r = self.vctx.VideoProcessorBlt(&self.vp, &self.out_view, 0, std::slice::from_ref(&s));
            ManuallyDrop::drop(&mut s.pInputSurface);
            r?;
            self.ctx.Flush();
        }
        Ok(())
    }

    fn draw_cursor(&self, icon: isize, x: i32, y: i32) -> windows::core::Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::HICON;
        let icon = HICON(icon as *mut _);
        unsafe {
            let mut info = ICONINFO::default();
            GetIconInfo(icon, &mut info)?;
            let _ = DeleteObject(info.hbmMask);
            let _ = DeleteObject(info.hbmColor);
            self.ctx.CopyResource(&self.work, &self.desk);
            let dc = self.work_dc.GetDC(false)?;
            let r = DrawIconEx(dc, x - info.xHotspot as i32, y - info.yHotspot as i32, icon, 0, 0, 0, None, DI_NORMAL);
            self.work_dc.ReleaseDC(None)?;
            r
        }
    }
}

/// O `sleep` do Windows erra por mais de 1 ms: dorme quase tudo e cede a vez no fim.
pub fn precise_sleep(d: Duration) {
    let end = Instant::now() + d;
    if d > Duration::from_millis(2) {
        std::thread::sleep(d - Duration::from_millis(1));
    }
    // Girando, sem ceder a vez: com o processador lotado, ceder custa uma fatia inteira do Windows.
    while Instant::now() < end {
        std::hint::spin_loop();
    }
}
