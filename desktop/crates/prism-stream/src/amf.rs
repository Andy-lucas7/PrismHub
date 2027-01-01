//! AMF direto pela `amfrt64.dll` do driver da AMD: um quadro entra, o mesmo quadro sai, na mesma
//! thread, como no NVENC. Posições nas tabelas e valores conferidos nos cabeçalhos oficiais do AMF
//! (GPUOpen, MIT).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows::core::{s, w, Interface, GUID};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Multithread, ID3D11Texture2D};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use crate::nvenc::Settings;
use crate::Codec;

type P = *mut c_void;

/// Versão 1.4.30 da interface: nada aqui pede mais que isso, e drivers antigos a aceitam.
const VERSION: u64 = 1 << 48 | 4 << 32 | 30 << 16;
const IID_BUFFER: GUID = GUID::from_values(0xb04b7248, 0xb6f0, 0x4321, [0xb6, 0x91, 0xba, 0xa4, 0x74, 0x0f, 0x9f, 0xcb]);

const OK: i32 = 0;
const REPEAT: i32 = 24;
const NEED_MORE_INPUT: i32 = 44;
const DX11_0: i32 = 110;
const SURFACE_NV12: i32 = 1;

// Posição de cada função nas tabelas.
const RELEASE: usize = 1;
const QUERY_INTERFACE: usize = 2;
const SET_PROPERTY: usize = 3;
const GET_PROPERTY: usize = 4;
const FACTORY_CREATE_CONTEXT: usize = 0;
const FACTORY_CREATE_COMPONENT: usize = 1;
const CONTEXT_TERMINATE: usize = 13;
const CONTEXT_INIT_DX11: usize = 18;
const CONTEXT_SURFACE_FROM_DX11: usize = 49;
const COMPONENT_INIT: usize = 17;
const COMPONENT_TERMINATE: usize = 19;
const COMPONENT_SUBMIT: usize = 22;
const COMPONENT_QUERY: usize = 23;
const BUFFER_SIZE: usize = 24;
const BUFFER_NATIVE: usize = 25;

#[repr(C)]
#[derive(Clone, Copy)]
struct Variant {
    kind: i32,
    value: [u64; 2],
}

fn int(v: i64) -> Variant {
    Variant { kind: 2, value: [v as u64, 0] }
}

fn boolean(v: bool) -> Variant {
    Variant { kind: 1, value: [v as u64, 0] }
}

fn rate(num: u32, den: u32) -> Variant {
    Variant { kind: 7, value: [num as u64 | (den as u64) << 32, 0] }
}

/// Função `i` da tabela do objeto.
///
/// # Safety
/// `obj` precisa ser um objeto AMF vivo e `F` a assinatura da posição `i`.
unsafe fn method<F: Copy>(obj: P, i: usize) -> F {
    let table = *(obj as *const *const P);
    std::mem::transmute_copy(&*table.add(i))
}

/// Objeto com contagem de referências.
struct Obj(P);

impl Drop for Obj {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: referência própria.
            unsafe { method::<unsafe extern "system" fn(P) -> i32>(self.0, RELEASE)(self.0) };
        }
    }
}

impl Obj {
    unsafe fn set(&self, name: &str, v: Variant) -> i32 {
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        method::<unsafe extern "system" fn(P, *const u16, Variant) -> i32>(self.0, SET_PROPERTY)(self.0, name.as_ptr(), v)
    }
}

fn check(r: i32, what: &str) -> Result<(), String> {
    if r == OK {
        Ok(())
    } else {
        Err(format!("AMF, {what}: erro {r}"))
    }
}

pub struct Amf {
    // A ordem importa: o codificador sai antes do contexto.
    enc: Obj,
    ctx: Obj,
    input: ID3D11Texture2D,
    hevc: bool,
    fps: u32,
}

unsafe impl Send for Amf {}

impl Amf {
    pub fn new(dev: &ID3D11Device, input: &ID3D11Texture2D, s: Settings) -> Result<Self, String> {
        let hevc = s.codec == Codec::Hevc;
        // SAFETY: assinaturas dos cabeçalhos do AMF; cada objeto é solto pelo `Obj`.
        unsafe {
            let lib = LoadLibraryExW(w!("amfrt64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|_| "sem o AMF da AMD".to_string())?;
            let init = GetProcAddress(lib, s!("AMFInit")).ok_or("AMF sem AMFInit")?;
            let init: unsafe extern "C" fn(u64, *mut P) -> i32 = std::mem::transmute(init);
            let mut factory = null_mut();
            check(init(VERSION, &mut factory), "início")?;

            let mut ctx = Obj(null_mut());
            check(method::<unsafe extern "system" fn(P, *mut P) -> i32>(factory, FACTORY_CREATE_CONTEXT)(factory, &mut ctx.0), "contexto")?;
            // O codificador usa o dispositivo em threads próprias.
            if let Ok(m) = dev.cast::<ID3D11Multithread>() {
                let _ = m.SetMultithreadProtected(true);
            }
            check(method::<unsafe extern "system" fn(P, P, i32) -> i32>(ctx.0, CONTEXT_INIT_DX11)(ctx.0, dev.as_raw(), DX11_0), "Direct3D")?;

            let id = if hevc { w!("AMFVideoEncoderHW_HEVC") } else { w!("AMFVideoEncoderVCE_AVC") };
            let mut enc = Obj(null_mut());
            let create = method::<unsafe extern "system" fn(P, P, *const u16, *mut P) -> i32>(factory, FACTORY_CREATE_COMPONENT);
            check(create(factory, ctx.0, id.as_ptr(), &mut enc.0), "codificador")?;
            let me = Self { enc, ctx, input: input.clone(), hevc, fps: s.fps.max(1) };

            // O uso vem primeiro: ele redefine todos os outros ajustes.
            let prefix = if hevc { "Hevc" } else { "" };
            let name = |n: &str| format!("{prefix}{n}");
            check(me.enc.set(&name("Usage"), int(1)), "uso de latência mínima")?;
            let required = [
                ("RateControlMethod", int(if hevc { 3 } else { 1 })), // CBR
                ("FrameRate", rate(me.fps, 1)),
            ];
            for (n, v) in required {
                check(me.enc.set(&name(n), v), n)?;
            }
            me.set_rate(s.kbps)?;
            // Daqui em diante, o que a placa não conhecer fica no padrão do uso escolhido.
            me.enc.set("LowLatencyInternal", boolean(true));
            me.enc.set(&name("FillerDataEnable"), boolean(false));
            me.enc.set(&name("MaxNumRefFrames"), int(1));
            me.enc.set(&name("OutColorProfile"), int(1)); // BT.709, faixa de estúdio
            me.enc.set(&name("OutColorPrimaries"), int(1));
            me.enc.set(&name("OutColorTransferChar"), int(1));
            me.enc.set(&name("QueryTimeout"), int(50));
            if hevc {
                me.enc.set("HevcProfile", int(1));
                me.enc.set("HevcQualityPreset", int(10)); // velocidade
                me.enc.set("HevcGOPSize", int(i32::MAX as i64));
                me.enc.set("HevcHeaderInsertionMode", int(2)); // a cada quadro completo
            } else {
                me.enc.set("Profile", int(100));
                me.enc.set("QualityPreset", int(1)); // velocidade
                me.enc.set("IDRPeriod", int(i32::MAX as i64));
                me.enc.set("BPicturesPattern", int(0));
            }
            let start = method::<unsafe extern "system" fn(P, i32, i32, i32) -> i32>(me.enc.0, COMPONENT_INIT);
            check(start(me.enc.0, SURFACE_NV12, s.w as i32, s.h as i32), "abrir")?;
            Ok(me)
        }
    }

    /// CBR com VBV de um quadro, em bits.
    unsafe fn set_rate(&self, kbps: u32) -> Result<(), String> {
        let prefix = if self.hevc { "Hevc" } else { "" };
        let bps = kbps as i64 * 1000;
        for (n, v) in [("TargetBitrate", bps), ("PeakBitrate", bps), ("VBVBufferSize", bps / self.fps as i64)] {
            check(self.enc.set(&format!("{prefix}{n}"), int(v)), n)?;
        }
        Ok(())
    }

    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        // SAFETY: codificador aberto.
        unsafe { self.set_rate(kbps) }
    }

    pub fn encode(&mut self, idr: bool, out: &mut Vec<u8>) -> Result<bool, String> {
        // SAFETY: assinaturas dos cabeçalhos do AMF; a textura vive em `self` e a saída é esperada
        // antes de a captura escrever nela de novo.
        unsafe {
            let mut surface = Obj(null_mut());
            let wrap = method::<unsafe extern "system" fn(P, P, *mut P, P) -> i32>(self.ctx.0, CONTEXT_SURFACE_FROM_DX11);
            check(wrap(self.ctx.0, self.input.as_raw(), &mut surface.0, null_mut()), "quadro")?;
            if idr {
                if self.hevc {
                    surface.set("HevcForcePictureType", int(2));
                    surface.set("HevcInsertHeader", boolean(true));
                } else {
                    surface.set("ForcePictureType", int(2));
                    surface.set("InsertSPS", boolean(true));
                    surface.set("InsertPPS", boolean(true));
                }
            }
            let r = method::<unsafe extern "system" fn(P, P) -> i32>(self.enc.0, COMPONENT_SUBMIT)(self.enc.0, surface.0);
            if r != OK && r != NEED_MORE_INPUT {
                return Err(format!("AMF, quadro recusado: erro {r}"));
            }
            drop(surface);

            let query = method::<unsafe extern "system" fn(P, *mut P) -> i32>(self.enc.0, COMPONENT_QUERY);
            let end = Instant::now() + Duration::from_millis(500);
            let data = loop {
                let mut data = Obj(null_mut());
                let r = query(self.enc.0, &mut data.0);
                if !data.0.is_null() {
                    break data;
                }
                if r != OK && r != REPEAT && r != NEED_MORE_INPUT {
                    return Err(format!("AMF, saída: erro {r}"));
                }
                if Instant::now() > end {
                    return Err("o AMF não devolveu o quadro".into());
                }
                std::thread::sleep(Duration::from_micros(200));
            };

            let kind_name: Vec<u16> = if self.hevc { "HevcOutputDataType" } else { "OutputDataType" }.encode_utf16().chain(Some(0)).collect();
            let mut kind = int(-1);
            let get = method::<unsafe extern "system" fn(P, *const u16, *mut Variant) -> i32>(data.0, GET_PROPERTY);
            check(get(data.0, kind_name.as_ptr(), &mut kind), "tipo do quadro")?;

            let mut buffer = Obj(null_mut());
            let cast = method::<unsafe extern "system" fn(P, *const GUID, *mut P) -> i32>(data.0, QUERY_INTERFACE);
            check(cast(data.0, &IID_BUFFER, &mut buffer.0), "saída")?;
            let size = method::<unsafe extern "system" fn(P) -> usize>(buffer.0, BUFFER_SIZE)(buffer.0);
            let ptr = method::<unsafe extern "system" fn(P) -> *const u8>(buffer.0, BUFFER_NATIVE)(buffer.0);
            if ptr.is_null() {
                return Err("AMF, saída vazia".into());
            }
            out.extend_from_slice(std::slice::from_raw_parts(ptr, size));
            // 0 = IDR.
            Ok(kind.value[0] as i64 == 0)
        }
    }
}

impl Drop for Amf {
    fn drop(&mut self) {
        // SAFETY: objetos vivos; são soltos em seguida pelos `Obj`.
        unsafe {
            method::<unsafe extern "system" fn(P) -> i32>(self.enc.0, COMPONENT_TERMINATE)(self.enc.0);
            // O codificador precisa ser solto antes de o contexto encerrar.
            drop(std::mem::replace(&mut self.enc, Obj(null_mut())));
            method::<unsafe extern "system" fn(P) -> i32>(self.ctx.0, CONTEXT_TERMINATE)(self.ctx.0);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn layout() {
        assert_eq!(std::mem::size_of::<super::Variant>(), 24);
        assert_eq!(std::mem::offset_of!(super::Variant, value), 8);
    }
}
