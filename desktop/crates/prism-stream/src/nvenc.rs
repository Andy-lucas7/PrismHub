//! NVENC direto pela `nvEncodeAPI64.dll` do driver. Só as estruturas usadas aqui, na forma da API 13.0
//! (o layout delas acompanha o crate `nvenc` 0.1.0, MIT). Um quadro entra, um quadro sai, na mesma thread.

use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;

use windows::core::{s, w, Interface, GUID};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use crate::Codec;

type P = *mut c_void;

const API: u32 = 13;
const fn ver(n: u32) -> u32 {
    API | n << 16 | 0x7 << 28
}
const EX: u32 = 1 << 31;

const CODEC_H264: GUID = GUID::from_u128(0x6bc82762_4e63_4ca4_aa85_1e50f321f6bf);
const CODEC_HEVC: GUID = GUID::from_u128(0x790cdc88_4522_4d7b_9425_bda9975f7603);
const PROFILE_HIGH: GUID = GUID::from_u128(0xe7cbc309_4f7a_4b89_af2a_d537c92be310);
const PROFILE_MAIN: GUID = GUID::from_u128(0xb514c39a_b55b_40fa_878f_f1253b4dfdec);
const PRESET_P4: GUID = GUID::from_u128(0x90a7b826_df06_4862_b9d2_cd6d73a08681);

const TUNING_ULTRA_LOW_LATENCY: u32 = 3;
const RC_CBR: u32 = 2;
const TWO_PASS_QUARTER: u32 = 1;
const FMT_NV12: u32 = 1;
const PIC_FORCE_IDR: u32 = 2;
const PIC_OUTPUT_SPSPPS: u32 = 4;
const PIC_TYPE_IDR: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy)]
struct Qp([u32; 3]);

#[repr(C)]
#[derive(Clone, Copy)]
struct RcParams {
    version: u32,
    mode: u32,
    const_qp: Qp,
    average: u32,
    max: u32,
    vbv_size: u32,
    vbv_initial: u32,
    /// bit 3: AQ espacial; bits 12..15: força.
    flags: u32,
    min_qp: Qp,
    max_qp: Qp,
    initial_qp: Qp,
    temporal_mask: u32,
    temporal_qp: [u8; 8],
    target_quality: u8,
    target_quality_lsb: u8,
    lookahead: u16,
    key_frame_scale: u8,
    dc_offsets: [i8; 3],
    qp_map_mode: u32,
    multi_pass: u32,
    alpha_ratio: u32,
    cb_cr: [i8; 2],
    rsvd2: u16,
    lookahead_level: u32,
    views: [u8; 7],
    rsvd3: u8,
    rsvd1: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vui {
    overscan_present: u32,
    overscan: u32,
    signal_present: u32,
    format: u32,
    full_range: u32,
    color_present: u32,
    primaries: u32,
    transfer: u32,
    matrix: u32,
    chroma_loc: [u32; 3],
    restriction: u32,
    timing_present: u32,
    ticks: u32,
    time_scale: u32,
    rsvd: [u32; 12],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct H264 {
    /// bit 12: SPS/PPS em todo IDR.
    flags: u32,
    level: u32,
    idr_period: u32,
    separate_planes: u32,
    deblock: u32,
    temporal_layers: u32,
    sps_pps: [u32; 2],
    modes: [u32; 5],
    intra_refresh: [u32; 2],
    max_refs: u32,
    slice_mode: u32,
    slice_data: u32,
    vui: Vui,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Hevc {
    level: u32,
    tier: u32,
    cu: [u32; 2],
    /// bit 7: VPS/SPS/PPS em todo IDR; bits 9-10: formato de cor.
    flags: u32,
    idr_period: u32,
    intra_refresh: u32,
    max_refs: u32,
    ltr: u32,
    ids: [u32; 3],
    slice_mode: u32,
    slice_data: u32,
    max_layers: u32,
    vui: Vui,
}

/// Tamanho da união por codec. O maior membro é o H.264: 320 `u32` e 64 ponteiros.
const CODEC_CONFIG: usize = 1792;

#[repr(C)]
struct Config {
    version: u32,
    profile: GUID,
    gop: u32,
    frame_interval: i32,
    mono: u32,
    field: u32,
    mv: u32,
    rc: RcParams,
    codec: [u8; CODEC_CONFIG],
    rsvd: [u32; 278],
    rsvd2: [P; 64],
}

#[repr(C)]
struct PresetConfig {
    version: u32,
    rsvd: u32,
    cfg: Config,
    rsvd1: [u32; 256],
    rsvd2: [P; 64],
}

#[repr(C)]
struct InitParams {
    version: u32,
    encode: GUID,
    preset: GUID,
    size: [u32; 2],
    dar: [u32; 2],
    fps: [u32; 2],
    async_mode: u32,
    ptd: u32,
    flags: u32,
    priv_size: u32,
    rsvd: u32,
    priv_data: P,
    config: *mut Config,
    max_size: [u32; 2],
    me_hints: [[u32; 4]; 2],
    tuning: u32,
    buffer_format: u32,
    state_buffers: u32,
    stats_level: u32,
    rsvd1: [u32; 284],
    rsvd2: [P; 64],
}

#[repr(C)]
struct Reconfigure {
    version: u32,
    rsvd: u32,
    init: InitParams,
    flags: u32,
    rsvd2: u32,
}

#[repr(C)]
struct PicParams {
    version: u32,
    size: [u32; 2],
    pitch: u32,
    flags: u32,
    idx: u32,
    stamp: u64,
    duration: u64,
    input: P,
    output: P,
    event: P,
    format: u32,
    structure: u32,
    kind: u32,
    /// Parâmetros por codec, dicas de movimento e reservados: tudo zero.
    rest: [u64; 512],
}

#[repr(C)]
struct LockBitstream {
    version: u32,
    flags: u32,
    output: P,
    slice_offsets: *mut u32,
    idx: u32,
    status: u32,
    slices: u32,
    size: u32,
    stamp: u64,
    duration: u64,
    data: P,
    kind: u32,
    structure: u32,
    qp: u32,
    rest: [u64; 256],
}

#[repr(C)]
struct CreateBitstream {
    version: u32,
    size: u32,
    heap: u32,
    rsvd: u32,
    buffer: P,
    ptr: P,
    rsvd1: [u32; 58],
    rsvd2: [P; 64],
}

#[repr(C)]
struct Register {
    version: u32,
    kind: u32,
    size: [u32; 2],
    pitch: u32,
    sub: u32,
    resource: P,
    registered: P,
    format: u32,
    usage: u32,
    fence: P,
    chroma: [u32; 4],
    rsvd1: [u32; 244],
    rsvd2: [P; 61],
}

#[repr(C)]
struct MapInput {
    version: u32,
    sub: u32,
    resource: P,
    registered: P,
    mapped: P,
    format: u32,
    rsvd1: [u32; 251],
    rsvd: [P; 63],
}

#[repr(C)]
struct OpenSession {
    version: u32,
    kind: u32,
    device: P,
    rsvd: P,
    api: u32,
    rsvd1: [u32; 253],
    rsvd2: [P; 64],
}

#[repr(C)]
struct CapsParam {
    version: u32,
    cap: u32,
    rsvd: [u32; 62],
}

#[repr(C)]
struct Table {
    version: u32,
    rsvd: u32,
    f: [P; 318],
}

// Posição de cada função na tabela.
const GET_GUID_COUNT: usize = 1;
const GET_GUIDS: usize = 4;
const GET_CAPS: usize = 7;
const INITIALIZE: usize = 11;
const CREATE_BITSTREAM: usize = 14;
const DESTROY_BITSTREAM: usize = 15;
const ENCODE: usize = 16;
const LOCK: usize = 17;
const UNLOCK: usize = 18;
const MAP: usize = 25;
const UNMAP: usize = 26;
const DESTROY: usize = 27;
const OPEN_EX: usize = 29;
const REGISTER: usize = 30;
const UNREGISTER: usize = 31;
const RECONFIGURE: usize = 32;
const LAST_ERROR: usize = 37;
const PRESET_EX: usize = 39;

type Fn1 = unsafe extern "system" fn(P) -> i32;
type Fn2 = unsafe extern "system" fn(P, P) -> i32;

pub struct Nvenc {
    t: Box<Table>,
    enc: P,
    config: Box<Config>,
    init: Box<InitParams>,
    bitstream: P,
    registered: P,
    mapped: P,
    size: [u32; 2],
    idx: u32,
    /// O registro no NVENC não segura a textura: ela precisa viver aqui.
    _input: ID3D11Texture2D,
}

unsafe impl Send for Nvenc {}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub codec: Codec,
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub kbps: u32,
}

fn zeroed<T>() -> Box<T> {
    // SAFETY: só estruturas C cujo valor zero é válido.
    unsafe { Box::new(std::mem::zeroed()) }
}

fn library() -> Result<Box<Table>, String> {
    unsafe {
        let lib = LoadLibraryExW(w!("nvEncodeAPI64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            .map_err(|_| "sem o NVENC da NVIDIA".to_string())?;
        let create = GetProcAddress(lib, s!("NvEncodeAPICreateInstance")).ok_or("NVENC sem ponto de entrada")?;
        let mut t: Box<Table> = zeroed();
        t.version = ver(2);
        let create: Fn1 = std::mem::transmute(create);
        match create((&mut *t as *mut Table).cast()) {
            0 => Ok(t),
            e => Err(format!("driver da NVIDIA antigo para o NVENC (erro {e})")),
        }
    }
}

impl Nvenc {
    pub fn new(device: &ID3D11Device, input: &ID3D11Texture2D, s: Settings) -> Result<Self, String> {
        let t = library()?;
        let mut open: Box<OpenSession> = zeroed();
        open.version = ver(1);
        open.kind = 0; // DirectX
        open.device = device.as_raw();
        open.api = API;
        let mut enc: P = null_mut();
        unsafe {
            let f: unsafe extern "system" fn(*mut OpenSession, *mut P) -> i32 = std::mem::transmute(t.f[OPEN_EX]);
            let e = f(&mut *open, &mut enc);
            if e != 0 || enc.is_null() {
                return Err(format!("o NVENC não abriu a sessão (erro {e})"));
            }
        }
        // A partir daqui o `Drop` fecha a sessão em qualquer falha.
        let mut me = Self {
            t,
            enc,
            config: zeroed(),
            init: zeroed(),
            bitstream: null_mut(),
            registered: null_mut(),
            mapped: null_mut(),
            size: [s.w, s.h],
            idx: 0,
            _input: input.clone(),
        };
        me.setup(input, s)?;
        Ok(me)
    }

    unsafe fn call<T>(&self, f: usize, arg: *mut T) -> Result<(), String> {
        let func: Fn2 = std::mem::transmute(self.t.f[f]);
        self.check(func(self.enc, arg.cast()), f)
    }

    unsafe fn check(&self, e: i32, f: usize) -> Result<(), String> {
        if e == 0 {
            return Ok(());
        }
        let last: unsafe extern "system" fn(P) -> *const c_char = std::mem::transmute(self.t.f[LAST_ERROR]);
        let p = last(self.enc);
        let msg = if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
        Err(format!("NVENC, função {f}: erro {e} {msg}"))
    }

    fn supports(&self, codec: &GUID) -> bool {
        unsafe {
            let count: unsafe extern "system" fn(P, *mut u32) -> i32 = std::mem::transmute(self.t.f[GET_GUID_COUNT]);
            let get: unsafe extern "system" fn(P, *mut GUID, u32, *mut u32) -> i32 =
                std::mem::transmute(self.t.f[GET_GUIDS]);
            let mut n = 0;
            count(self.enc, &mut n);
            let mut v = vec![GUID::zeroed(); n as usize];
            get(self.enc, v.as_mut_ptr(), n, &mut n);
            v.contains(codec)
        }
    }

    fn cap(&self, codec: GUID, cap: u32) -> i32 {
        unsafe {
            let f: unsafe extern "system" fn(P, GUID, *mut CapsParam, *mut i32) -> i32 =
                std::mem::transmute(self.t.f[GET_CAPS]);
            let mut p = CapsParam { version: ver(1), cap, rsvd: [0; 62] };
            let mut v = 0;
            f(self.enc, codec, &mut p, &mut v);
            v
        }
    }

    fn setup(&mut self, input: &ID3D11Texture2D, s: Settings) -> Result<(), String> {
        let hevc = s.codec == Codec::Hevc;
        let codec = if hevc { CODEC_HEVC } else { CODEC_H264 };
        if !self.supports(&codec) {
            return Err(format!("a placa de vídeo não codifica {}", s.codec.name()));
        }
        // 16 e 17 são largura e altura máximas.
        if self.cap(codec, 16) < s.w as i32 || self.cap(codec, 17) < s.h as i32 {
            return Err(format!("a placa de vídeo não codifica {}x{}", s.w, s.h));
        }
        unsafe {
            let mut preset: Box<PresetConfig> = zeroed();
            preset.version = ver(5) | EX;
            preset.cfg.version = ver(9) | EX;
            let f: unsafe extern "system" fn(P, GUID, GUID, u32, *mut PresetConfig) -> i32 =
                std::mem::transmute(self.t.f[PRESET_EX]);
            let e = f(self.enc, codec, PRESET_P4, TUNING_ULTRA_LOW_LATENCY, &mut *preset);
            self.check(e, PRESET_EX)?;
            std::ptr::copy_nonoverlapping(&preset.cfg, &mut *self.config, 1);

            let c = &mut *self.config;
            c.version = ver(9) | EX;
            c.profile = if hevc { PROFILE_MAIN } else { PROFILE_HIGH };
            c.gop = u32::MAX;
            c.frame_interval = 1;
            c.rc.mode = RC_CBR;
            c.rc.multi_pass = TWO_PASS_QUARTER;
            c.rc.flags = 1 << 3;
            c.rc.lookahead = 0;
            let vui = Vui {
                signal_present: 1,
                format: 5,
                full_range: 0,
                color_present: 1,
                primaries: 1,
                transfer: 1,
                matrix: 1,
                restriction: 1,
                ..std::mem::zeroed()
            };
            if hevc {
                let h = &mut *c.codec.as_mut_ptr().cast::<Hevc>();
                // O 4:2:0 que a predefinição já traz confirma que os campos estão no lugar.
                if h.flags >> 9 & 3 != 1 {
                    return Err("versão do NVENC desconhecida".into());
                }
                h.flags |= 1 << 7;
                h.idr_period = u32::MAX;
                h.max_refs = 1;
                h.vui = vui;
            } else {
                let h = &mut *c.codec.as_mut_ptr().cast::<H264>();
                h.flags |= 1 << 12;
                h.idr_period = u32::MAX;
                h.max_refs = 1;
                h.vui = vui;
            }
            self.rate(s.kbps, s.fps);

            let i = &mut *self.init;
            i.version = ver(7) | EX;
            i.encode = codec;
            i.preset = PRESET_P4;
            i.size = [s.w, s.h];
            i.dar = [s.w, s.h];
            i.max_size = [s.w, s.h];
            i.fps = [s.fps, 1];
            i.ptd = 1;
            i.tuning = TUNING_ULTRA_LOW_LATENCY;
            i.config = &mut *self.config;
            let p: *mut InitParams = &mut *self.init;
            self.call(INITIALIZE, p)?;

            let mut b: Box<CreateBitstream> = zeroed();
            b.version = ver(1);
            self.call(CREATE_BITSTREAM, &mut *b as *mut _)?;
            self.bitstream = b.buffer;

            let mut r: Box<Register> = zeroed();
            r.version = ver(5);
            r.kind = 0; // DirectX
            r.size = [s.w, s.h];
            r.resource = input.as_raw();
            r.format = FMT_NV12;
            self.call(REGISTER, &mut *r as *mut _)?;
            self.registered = r.registered;
        }
        Ok(())
    }

    /// CBR com VBV de um quadro.
    fn rate(&mut self, kbps: u32, fps: u32) {
        let bps = kbps.saturating_mul(1000);
        let rc = &mut self.config.rc;
        rc.average = bps;
        rc.max = bps;
        rc.vbv_size = bps / fps.max(1);
        rc.vbv_initial = rc.vbv_size;
    }

    /// Muda o bitrate sem quadro completo nem interrupção.
    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        let fps = self.init.fps[0];
        self.rate(kbps, fps);
        let mut r: Box<Reconfigure> = zeroed();
        r.version = ver(2) | EX;
        unsafe {
            std::ptr::copy_nonoverlapping(&*self.init, &mut r.init, 1);
            r.init.config = &mut *self.config;
            self.call(RECONFIGURE, &mut *r as *mut _)
        }
    }

    /// Codifica o que está na textura de entrada e acrescenta o resultado em `out`. Devolve se o quadro é
    /// completo.
    pub fn encode(&mut self, idr: bool, out: &mut Vec<u8>) -> Result<bool, String> {
        unsafe {
            let mut m: Box<MapInput> = zeroed();
            m.version = ver(4);
            m.registered = self.registered;
            self.call(MAP, &mut *m as *mut _)?;
            self.mapped = m.mapped;

            let mut p: Box<PicParams> = zeroed();
            p.version = ver(7) | EX;
            p.size = self.size;
            p.pitch = self.size[0];
            p.flags = if idr { PIC_FORCE_IDR | PIC_OUTPUT_SPSPPS } else { 0 };
            p.idx = self.idx;
            p.stamp = self.idx as u64;
            p.input = self.mapped;
            p.output = self.bitstream;
            p.format = m.format;
            p.structure = 1;
            self.idx = self.idx.wrapping_add(1);
            self.call(ENCODE, &mut *p as *mut _)?;

            let mut l: Box<LockBitstream> = zeroed();
            l.version = ver(2) | EX;
            l.output = self.bitstream;
            self.call(LOCK, &mut *l as *mut _)?;
            out.extend_from_slice(std::slice::from_raw_parts(l.data.cast::<u8>(), l.size as usize));
            let key = l.kind == PIC_TYPE_IDR;
            self.call(UNLOCK, self.bitstream)?;
            self.unmap();
            Ok(key)
        }
    }

    unsafe fn unmap(&mut self) {
        if !self.mapped.is_null() {
            let _ = self.call(UNMAP, self.mapped);
            self.mapped = null_mut();
        }
    }
}

impl Drop for Nvenc {
    fn drop(&mut self) {
        unsafe {
            self.unmap();
            if !self.registered.is_null() {
                let _ = self.call(UNREGISTER, self.registered);
            }
            if !self.bitstream.is_null() {
                let _ = self.call(DESTROY_BITSTREAM, self.bitstream);
            }
            let f: Fn1 = std::mem::transmute(self.t.f[DESTROY]);
            f(self.enc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// Tamanhos da API 13.0 em 64 bits: mexer num campo por engano quebra aqui, e não no driver.
    #[test]
    fn layout() {
        assert_eq!(size_of::<RcParams>(), 128);
        assert_eq!(size_of::<Vui>(), 112);
        assert_eq!(size_of::<Config>(), 3584);
        assert_eq!(size_of::<PresetConfig>(), 5128);
        assert_eq!(size_of::<InitParams>(), 1800);
        assert_eq!(offset_of!(Config, codec) % 8, 0);
        assert_eq!(size_of::<Table>(), 8 + 318 * 8);
    }
}
