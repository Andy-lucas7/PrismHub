//! Quick Sync direto pelo runtime que o driver da Intel instala: `libmfx64-gen.dll` (11ª geração em
//! diante e Arc) ou `libmfxhw64.dll` (anteriores). A imagem fica na memória de vídeo, um quadro entra
//! e o mesmo quadro sai.
//!
//! As estruturas são blocos de bytes com as posições tiradas dos cabeçalhos oficiais do VPL 2.x
//! (intel/libvpl, MIT), compilados para Windows de 64 bits.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

use crate::nvenc::Settings;
use crate::Codec;

type P = *mut c_void;

const INTEL: u32 = 0x8086;

const ERR_NONE: i32 = 0;
const ERR_UNSUPPORTED: i32 = -3;
const ERR_MEMORY_ALLOC: i32 = -4;
const WRN_DEVICE_BUSY: i32 = 2;
const WRN_PARTIAL_ACCELERATION: i32 = 4;

const FOURCC_NV12: u32 = 842_094_158;
const FOURCC_P8: u32 = 41;
const CODEC_AVC: u32 = 541_283_905;
const CODEC_HEVC: u32 = 1_129_727_304;
const HANDLE_D3D11: i32 = 3;
const ACCEL_D3D11: u32 = 0x300;
const ON: u16 = 0x10;
const OFF: u16 = 0x20;
const FRAME_I: u16 = 1;
const FRAME_REF: u16 = 64;
const FRAME_IDR: u16 = 128;
const EXT_VIDEO_SIGNAL: u32 = 1_313_428_310;
const EXT_RESET: u32 = 1_330_794_053;

// `mfxVideoParam`
const PAR_SIZE: usize = 208;
const PAR_ASYNC_DEPTH: usize = 14;
const PAR_LOW_POWER: usize = 44;
const PAR_MULTIPLIER: usize = 46;
const PAR_INFO: usize = 48;
const PAR_CODEC_ID: usize = 116;
const PAR_PROFILE: usize = 120;
const PAR_TARGET_USAGE: usize = 126;
const PAR_GOP_SIZE: usize = 128;
const PAR_GOP_DIST: usize = 130;
const PAR_RATE_CONTROL: usize = 136;
const PAR_INITIAL_DELAY: usize = 138;
const PAR_BUFFER_KB: usize = 140;
const PAR_TARGET_KBPS: usize = 142;
const PAR_MAX_KBPS: usize = 144;
const PAR_REF_FRAMES: usize = 148;
const PAR_IO_PATTERN: usize = 186;
const PAR_EXT: usize = 192;
const PAR_NUM_EXT: usize = 200;
// `mfxFrameInfo`
const INFO_SIZE: usize = 68;
const INFO_FOURCC: usize = 32;
const INFO_WIDTH: usize = 36;
const INFO_HEIGHT: usize = 38;
const INFO_CROP_W: usize = 44;
const INFO_CROP_H: usize = 46;
const INFO_RATE_N: usize = 48;
const INFO_RATE_D: usize = 52;
const INFO_PIC_STRUCT: usize = 62;
const INFO_CHROMA: usize = 64;
// `mfxFrameSurface1`, `mfxBitstream`, `mfxEncodeCtrl`
const SURF_SIZE: usize = 184;
const SURF_INFO: usize = 16;
const SURF_MEM_ID: usize = 168;
const BS_SIZE: usize = 72;
const BS_DATA: usize = 40;
const BS_OFFSET: usize = 48;
const BS_LENGTH: usize = 52;
const BS_MAX: usize = 56;
const BS_FRAME_TYPE: usize = 62;
const CTRL_SIZE: usize = 56;
const CTRL_FRAME_TYPE: usize = 32;
// `mfxFrameAllocRequest`, `mfxFrameAllocResponse`, `mfxFrameData`
const REQ_INFO: usize = 16;
const REQ_COUNT: usize = 88;
const RESP_MIDS: usize = 16;
const RESP_COUNT: usize = 24;
const FD_PITCH_HIGH: usize = 30;
const FD_PITCH_LOW: usize = 46;
const FD_Y: usize = 48;

/// Estrutura C alinhada em 8 bytes, acessada pela posição de cada campo.
struct Raw(Box<[u64]>);

impl Raw {
    fn new(size: usize) -> Self {
        Self(vec![0u64; size.div_ceil(8)].into_boxed_slice())
    }

    fn ptr(&mut self) -> *mut u8 {
        self.0.as_mut_ptr().cast()
    }

    fn put<T: Copy>(&mut self, at: usize, v: T) {
        assert!(at + size_of::<T>() <= self.0.len() * 8);
        // SAFETY: dentro do bloco, conferido acima.
        unsafe { self.ptr().add(at).cast::<T>().write_unaligned(v) }
    }

    fn get<T: Copy>(&mut self, at: usize) -> T {
        assert!(at + size_of::<T>() <= self.0.len() * 8);
        // SAFETY: idem; os tipos lidos aceitam qualquer padrão de bits.
        unsafe { self.ptr().add(at).cast::<T>().read_unaligned() }
    }
}

/// Recurso de vídeo que o runtime conhece por um ponteiro para isto.
struct Mid(ID3D11Resource);

/// Alocador que o runtime usa para as superfícies internas.
struct Memory {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    /// Cada pedido: os `Mid` e o vetor de ponteiros devolvido ao runtime.
    sets: Vec<(Vec<Box<Mid>>, Box<[P]>)>,
}

impl Memory {
    fn texture(&self, w: u32, h: u32, bind: u32) -> windows::core::Result<ID3D11Texture2D> {
        let d = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut t = None;
        // SAFETY: descrição completa e saída local.
        unsafe { self.dev.CreateTexture2D(&d, None, Some(&mut t))? };
        Ok(t.unwrap())
    }

    /// Buffer lido pela CPU, onde o codificador deixa o vídeo.
    fn buffer(&self, size: u32) -> windows::core::Result<ID3D11Buffer> {
        let d = D3D11_BUFFER_DESC {
            ByteWidth: size,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut b = None;
        // SAFETY: idem.
        unsafe { self.dev.CreateBuffer(&d, None, Some(&mut b))? };
        Ok(b.unwrap())
    }
}

unsafe extern "C" fn alloc(this: P, request: *mut u8, response: *mut u8) -> i32 {
    let memory = &mut *this.cast::<Memory>();
    let info = request.add(REQ_INFO);
    let fourcc = info.add(INFO_FOURCC).cast::<u32>().read_unaligned();
    let w = info.add(INFO_WIDTH).cast::<u16>().read_unaligned() as u32;
    let h = info.add(INFO_HEIGHT).cast::<u16>().read_unaligned() as u32;
    let count = request.add(REQ_COUNT).cast::<u16>().read_unaligned();
    let mut mids = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let resource: windows::core::Result<ID3D11Resource> = match fourcc {
            FOURCC_P8 => memory.buffer(w * h).and_then(|b| b.cast()),
            FOURCC_NV12 => memory
                .texture(w, h, (D3D11_BIND_DECODER.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32)
                .or_else(|_| memory.texture(w, h, D3D11_BIND_DECODER.0 as u32))
                .and_then(|t| t.cast()),
            _ => return ERR_UNSUPPORTED,
        };
        let Ok(resource) = resource else { return ERR_MEMORY_ALLOC };
        mids.push(Box::new(Mid(resource)));
    }
    let list: Box<[P]> = mids.iter_mut().map(|m| (&mut **m as *mut Mid).cast()).collect();
    response.cast::<u32>().write_unaligned(request.cast::<u32>().read_unaligned()); // AllocId
    response.add(RESP_MIDS).cast::<*const P>().write_unaligned(list.as_ptr());
    response.add(RESP_COUNT).cast::<u16>().write_unaligned(count);
    memory.sets.push((mids, list));
    ERR_NONE
}

unsafe extern "C" fn lock(this: P, mid: P, data: *mut u8) -> i32 {
    let memory = &*this.cast::<Memory>();
    let resource = &(*mid.cast::<Mid>()).0;
    // Só os buffers são lidos pela CPU; as imagens ficam na memória de vídeo.
    if resource.cast::<ID3D11Buffer>().is_err() {
        return ERR_UNSUPPORTED;
    }
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    if memory.ctx.Map(resource, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_err() {
        return ERR_MEMORY_ALLOC;
    }
    data.add(FD_Y).cast::<P>().write_unaligned(m.pData);
    data.add(FD_PITCH_LOW).cast::<u16>().write_unaligned(m.RowPitch as u16);
    data.add(FD_PITCH_HIGH).cast::<u16>().write_unaligned((m.RowPitch >> 16) as u16);
    ERR_NONE
}

unsafe extern "C" fn unlock(this: P, mid: P, _data: *mut u8) -> i32 {
    let memory = &*this.cast::<Memory>();
    memory.ctx.Unmap(&(*mid.cast::<Mid>()).0, 0);
    ERR_NONE
}

/// No Direct3D 11 a saída é um par: o recurso e o índice dentro dele.
unsafe extern "C" fn handle(_this: P, mid: P, pair: *mut P) -> i32 {
    pair.write((*mid.cast::<Mid>()).0.as_raw());
    pair.add(1).write(null_mut());
    ERR_NONE
}

unsafe extern "C" fn free(this: P, response: *mut u8) -> i32 {
    let memory = &mut *this.cast::<Memory>();
    let mids = response.add(RESP_MIDS).cast::<*const P>().read_unaligned();
    memory.sets.retain(|(_, list)| list.as_ptr() != mids);
    ERR_NONE
}

/// `mfxFrameAllocator`.
#[repr(C)]
struct Allocator {
    reserved: [u32; 4],
    this: *mut Memory,
    alloc: unsafe extern "C" fn(P, *mut u8, *mut u8) -> i32,
    lock: unsafe extern "C" fn(P, P, *mut u8) -> i32,
    unlock: unsafe extern "C" fn(P, P, *mut u8) -> i32,
    handle: unsafe extern "C" fn(P, P, *mut P) -> i32,
    free: unsafe extern "C" fn(P, *mut u8) -> i32,
}

/// `mfxInitializationParam` (runtime novo).
#[repr(C)]
struct Initialize {
    acceleration: u32,
    reserved: [u16; 3],
    num_ext: u16,
    ext: P,
    adapter: u32,
    reserved2: [u32; 3],
}

/// `mfxInitParam` (runtime antigo).
#[repr(C)]
struct InitEx {
    implementation: i32,
    version: u32,
    rest: [u64; 9],
}

type Session = P;

#[derive(Clone, Copy)]
struct Api {
    close: unsafe extern "C" fn(Session) -> i32,
    set_handle: unsafe extern "C" fn(Session, i32, P) -> i32,
    set_allocator: unsafe extern "C" fn(Session, *mut Allocator) -> i32,
    sync: unsafe extern "C" fn(Session, P, u32) -> i32,
    init: unsafe extern "C" fn(Session, *mut u8) -> i32,
    reset: unsafe extern "C" fn(Session, *mut u8) -> i32,
    stop: unsafe extern "C" fn(Session) -> i32,
    encode: unsafe extern "C" fn(Session, *mut u8, *mut u8, *mut u8, *mut P) -> i32,
}

/// Caminhos do runtime, do mais novo ao mais antigo. O `bool` diz se é o runtime novo.
fn runtimes() -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (value, dll, new) in [("DriverStorePathForVPL", "libmfx64-gen.dll", true), ("DriverStorePathForMediaSDK", "libmfxhw64.dll", false)] {
        let value: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        // A classe de adaptadores de vídeo; só os da Intel têm estes valores.
        for i in 0..32 {
            let key: Vec<u16> = format!("SYSTEM\\CurrentControlSet\\Control\\Class\\{{4d36e968-e325-11ce-bfc1-08002be10318}}\\{i:04}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let mut buf = [0u16; 520];
            let mut size = size_of_val(&buf) as u32;
            // SAFETY: nomes terminados em zero e o buffer com o tamanho informado.
            let r = unsafe {
                RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
            };
            if r.is_ok() {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
                let dir = String::from_utf16_lossy(&buf[..len]);
                let path = format!("{}\\{dll}", dir.trim_end_matches('\\'));
                if !out.iter().any(|(p, _)| *p == path) {
                    out.push((path, new));
                }
            }
        }
    }
    out.push(("libmfxhw64.dll".into(), false));
    out
}

/// Posição da placa de `dev` entre as da Intel.
fn intel_index(dev: &ID3D11Device) -> Result<u32, String> {
    let fail = |e: windows::core::Error| e.message();
    // SAFETY: só consultas ao DXGI.
    unsafe {
        let mine = dev.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()).and_then(|a| a.GetDesc()).map_err(fail)?.AdapterLuid;
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(fail)?;
        let mut index = 0;
        for i in 0.. {
            let Ok(a) = factory.EnumAdapters1(i) else { break };
            let d = a.GetDesc1().map_err(fail)?;
            if d.VendorId != INTEL {
                continue;
            }
            if d.AdapterLuid.LowPart == mine.LowPart && d.AdapterLuid.HighPart == mine.HighPart {
                return Ok(index);
            }
            index += 1;
        }
    }
    Ok(0)
}

/// O símbolo como ponteiro de função do tipo `F`.
///
/// # Safety
/// `F` precisa ser a assinatura de `name` (terminado em zero) na biblioteca.
unsafe fn symbol<F: Copy>(lib: HMODULE, name: &str) -> Option<F> {
    let f = GetProcAddress(lib, PCSTR(name.as_ptr()))?;
    Some(std::mem::transmute_copy(&f))
}

/// Carrega o runtime e abre uma sessão na placa `adapter`.
fn session(adapter: u32) -> Result<(Api, Session), String> {
    let mut why = "sem o Quick Sync da Intel".to_string();
    for (path, new) in runtimes() {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let flags = if path.contains('\\') { LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32 } else { LOAD_LIBRARY_SEARCH_SYSTEM32 };
        // SAFETY: caminho terminado em zero, vindo do registro da máquina ou de System32. As
        // assinaturas são as de `mfxvideo.h` e `mfxsession.h`.
        unsafe {
            let Ok(lib) = LoadLibraryExW(PCWSTR(wide.as_ptr()), None, flags) else { continue };
            macro_rules! load {
                ($name:literal) => {
                    match symbol(lib, concat!($name, "\0")) {
                        Some(f) => f,
                        None => continue,
                    }
                };
            }
            let api = Api {
                close: load!("MFXClose"),
                set_handle: load!("MFXVideoCORE_SetHandle"),
                set_allocator: load!("MFXVideoCORE_SetFrameAllocator"),
                sync: load!("MFXVideoCORE_SyncOperation"),
                init: load!("MFXVideoENCODE_Init"),
                reset: load!("MFXVideoENCODE_Reset"),
                stop: load!("MFXVideoENCODE_Close"),
                encode: load!("MFXVideoENCODE_EncodeFrameAsync"),
            };
            let mut s: Session = null_mut();
            let r = if new {
                let init: unsafe extern "C" fn(Initialize, *mut Session) -> i32 = load!("MFXInitialize");
                init(Initialize { acceleration: ACCEL_D3D11, reserved: [0; 3], num_ext: 0, ext: null_mut(), adapter, reserved2: [0; 3] }, &mut s)
            } else {
                let init: unsafe extern "C" fn(InitEx, *mut Session) -> i32 = load!("MFXInitEx");
                // Hardware, da primeira à quarta placa, por Direct3D 11.
                let which = [2, 5, 6, 7][adapter.min(3) as usize];
                init(InitEx { implementation: which | ACCEL_D3D11 as i32, version: 1 << 16, rest: [0; 9] }, &mut s)
            };
            if r == ERR_NONE && !s.is_null() {
                return Ok((api, s));
            }
            why = format!("Quick Sync, início: erro {r}");
        }
    }
    Err(why)
}

pub struct Qsv {
    api: Api,
    session: Session,
    par: Raw,
    /// `mfxExtVideoSignalInfo` e a lista de extensões que o runtime lê em cada ajuste.
    _signal: Raw,
    ext: Box<[P; 2]>,
    surface: Raw,
    bs: Raw,
    data: Vec<u8>,
    ctrl: Raw,
    /// Textura no tamanho alinhado que o codificador pede, e o `Mid` dela.
    frame: Box<Mid>,
    source: ID3D11Texture2D,
    allocator: Box<Allocator>,
    memory: *mut Memory,
    ctx: ID3D11DeviceContext,
}

unsafe impl Send for Qsv {}

impl Qsv {
    pub fn new(dev: &ID3D11Device, input: &ID3D11Texture2D, s: Settings) -> Result<Self, String> {
        let fail = |e: windows::core::Error| e.message();
        let (api, session_) = session(intel_index(dev)?)?;
        // SAFETY: só consultas e ajustes do próprio dispositivo.
        let (ctx, memory, frame) = unsafe {
            let prepared = (|| {
                if let Ok(m) = dev.cast::<ID3D11Multithread>() {
                    let _ = m.SetMultithreadProtected(true);
                }
                let ctx = dev.GetImmediateContext().map_err(fail)?;
                let memory = Memory { dev: dev.clone(), ctx: ctx.clone(), sets: Vec::new() };
                let (w, h) = (s.w.next_multiple_of(16), s.h.next_multiple_of(16));
                let texture = memory.texture(w, h, D3D11_BIND_RENDER_TARGET.0 as u32).map_err(fail)?;
                let frame = Box::new(Mid(texture.cast().map_err(fail)?));
                Ok::<_, String>((ctx, memory, frame))
            })();
            match prepared {
                Ok(p) => p,
                Err(e) => {
                    (api.close)(session_);
                    return Err(e);
                }
            }
        };
        let memory = Box::into_raw(Box::new(memory));
        let allocator = Box::new(Allocator { reserved: [0; 4], this: memory, alloc, lock, unlock, handle, free });

        let hevc = s.codec == Codec::Hevc;
        let mut signal = Raw::new(20);
        signal.put(0, EXT_VIDEO_SIGNAL);
        signal.put(4, 20u32);
        // Formato não especificado, faixa de estúdio, BT.709.
        for (at, v) in [(8, 5u16), (10, 0), (12, 1), (14, 1), (16, 1), (18, 1)] {
            signal.put(at, v);
        }
        let ext = Box::new([signal.ptr().cast(), null_mut()]);

        let mut par = Raw::new(PAR_SIZE);
        par.put(PAR_ASYNC_DEPTH, 1u16);
        par.put(PAR_IO_PATTERN, 1u16); // entrada na memória de vídeo
        par.put(PAR_CODEC_ID, if hevc { CODEC_HEVC } else { CODEC_AVC });
        par.put(PAR_PROFILE, if hevc { 1u16 } else { 100 });
        par.put(PAR_TARGET_USAGE, 7u16); // velocidade
        par.put(PAR_GOP_SIZE, u16::MAX);
        par.put(PAR_GOP_DIST, 1u16); // sem quadros B
        par.put(PAR_RATE_CONTROL, 1u16); // CBR
        par.put(PAR_REF_FRAMES, 1u16);
        par.put(PAR_LOW_POWER, ON);
        for (at, v) in [
            (INFO_WIDTH, s.w.next_multiple_of(16) as u16),
            (INFO_HEIGHT, s.h.next_multiple_of(16) as u16),
            (INFO_CROP_W, s.w as u16),
            (INFO_CROP_H, s.h as u16),
            (INFO_PIC_STRUCT, 1),
            (INFO_CHROMA, 1),
        ] {
            par.put(PAR_INFO + at, v);
        }
        par.put(PAR_INFO + INFO_FOURCC, FOURCC_NV12);
        par.put(PAR_INFO + INFO_RATE_N, s.fps.max(1));
        par.put(PAR_INFO + INFO_RATE_D, 1u32);

        let mut data = vec![0u8; (s.w * s.h * 2) as usize];
        let mut bs = Raw::new(BS_SIZE);
        bs.put(BS_DATA, data.as_mut_ptr());
        bs.put(BS_MAX, data.len() as u32);

        let mut me = Self {
            api,
            session: session_,
            par,
            _signal: signal,
            ext,
            surface: Raw::new(SURF_SIZE),
            bs,
            data,
            ctrl: Raw::new(CTRL_SIZE),
            frame,
            source: input.clone(),
            allocator,
            memory,
            ctx,
        };
        me.par.put(PAR_EXT, me.ext.as_mut_ptr());
        me.par.put(PAR_NUM_EXT, 1u16);
        me.set_rate(s.kbps, s.fps);
        for at in 0..INFO_SIZE {
            let b: u8 = me.par.get(PAR_INFO + at);
            me.surface.put(SURF_INFO + at, b);
        }
        let mid: *mut Mid = &mut *me.frame;
        me.surface.put(SURF_MEM_ID, mid);

        // SAFETY: sessão aberta; o alocador e os parâmetros vivem em `me`.
        unsafe {
            let check = |r: i32, what: &str| if r == ERR_NONE { Ok(()) } else { Err(format!("Quick Sync, {what}: erro {r}")) };
            check((me.api.set_handle)(me.session, HANDLE_D3D11, dev.as_raw()), "Direct3D")?;
            check((me.api.set_allocator)(me.session, &mut *me.allocator), "memória")?;
            let mut r = (me.api.init)(me.session, me.par.ptr());
            if r < 0 {
                // Nem toda geração tem o modo de baixo consumo neste codec.
                me.par.put(PAR_LOW_POWER, 0u16);
                r = (me.api.init)(me.session, me.par.ptr());
            }
            // Positivo é aviso; o de aceleração parcial significa codificar na CPU.
            if r < 0 || r == WRN_PARTIAL_ACCELERATION {
                return Err(format!("Quick Sync, abrir: erro {r}"));
            }
        }
        Ok(me)
    }

    /// CBR com buffer de um quadro. Os campos têm 16 bits: acima disso entra o multiplicador.
    fn set_rate(&mut self, kbps: u32, fps: u32) {
        let mult = kbps / u16::MAX as u32 + 1;
        let target = (kbps / mult) as u16;
        let frame_kb = (kbps / 8 / fps.max(1) / mult).max(1) as u16;
        self.par.put(PAR_MULTIPLIER, mult as u16);
        self.par.put(PAR_TARGET_KBPS, target);
        self.par.put(PAR_MAX_KBPS, target);
        self.par.put(PAR_BUFFER_KB, frame_kb);
        self.par.put(PAR_INITIAL_DELAY, frame_kb);
    }

    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        let fps = self.par.get(PAR_INFO + INFO_RATE_N);
        self.set_rate(kbps, fps);
        // Sem começar sequência nova: nada de quadro completo a cada ajuste.
        let mut reset = Raw::new(32);
        reset.put(0, EXT_RESET);
        reset.put(4, 32u32);
        reset.put(8, OFF);
        self.ext[1] = reset.ptr().cast();
        self.par.put(PAR_NUM_EXT, 2u16);
        // SAFETY: sessão aberta; as extensões vivem até o fim da chamada.
        let r = unsafe { (self.api.reset)(self.session, self.par.ptr()) };
        self.par.put(PAR_NUM_EXT, 1u16);
        self.ext[1] = null_mut();
        if r < 0 {
            return Err(format!("Quick Sync, bitrate: erro {r}"));
        }
        Ok(())
    }

    pub fn encode(&mut self, idr: bool, out: &mut Vec<u8>) -> Result<bool, String> {
        self.bs.put(BS_OFFSET, 0u32);
        self.bs.put(BS_LENGTH, 0u32);
        self.ctrl.put(CTRL_FRAME_TYPE, FRAME_I | FRAME_IDR | FRAME_REF);
        let ctrl = if idr { self.ctrl.ptr() } else { null::<u8>().cast_mut() };
        // SAFETY: sessão aberta; superfície, saída e textura vivem em `self`, e a operação termina
        // antes de a função voltar.
        unsafe {
            let size = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: self.par.get::<u16>(PAR_INFO + INFO_CROP_W) as u32,
                bottom: self.par.get::<u16>(PAR_INFO + INFO_CROP_H) as u32,
                back: 1,
            };
            self.ctx.CopySubresourceRegion(&self.frame.0, 0, 0, 0, 0, &self.source, 0, Some(&size));
            let end = Instant::now() + Duration::from_millis(500);
            let mut sync: P = null_mut();
            loop {
                let r = (self.api.encode)(self.session, ctrl, self.surface.ptr(), self.bs.ptr(), &mut sync);
                if r == WRN_DEVICE_BUSY && Instant::now() < end {
                    std::thread::sleep(Duration::from_micros(500));
                    continue;
                }
                if r < 0 || sync.is_null() {
                    return Err(format!("Quick Sync, quadro: erro {r}"));
                }
                break;
            }
            let r = (self.api.sync)(self.session, sync, 500);
            if r != ERR_NONE {
                return Err(format!("Quick Sync, saída: erro {r}"));
            }
        }
        let at = self.bs.get::<u32>(BS_OFFSET) as usize;
        let len = self.bs.get::<u32>(BS_LENGTH) as usize;
        out.extend_from_slice(self.data.get(at..at + len).ok_or("Quick Sync, saída fora do buffer")?);
        Ok(self.bs.get::<u16>(BS_FRAME_TYPE) & FRAME_IDR != 0)
    }
}

impl Drop for Qsv {
    fn drop(&mut self) {
        // SAFETY: sessão aberta por este valor; o alocador só é solto depois dela.
        unsafe {
            (self.api.stop)(self.session);
            (self.api.close)(self.session);
            drop(Box::from_raw(self.memory));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        assert_eq!(size_of::<Allocator>(), 64);
        assert_eq!(std::mem::offset_of!(Allocator, this), 16);
        assert_eq!(size_of::<Initialize>(), 40);
        assert_eq!(std::mem::offset_of!(Initialize, adapter), 24);
        assert_eq!(size_of::<InitEx>(), 80);
    }
}
