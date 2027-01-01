//! Codificador de hardware pelo Media Foundation: o caminho de quem não tem NVIDIA (AMD e Intel).

use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};

use windows::core::{Interface, GUID, VARIANT};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D, D3D11_TEXTURE2D_DESC,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;

use crate::nvenc::Settings;
use crate::Codec;

/// Texturas que o codificador pode segurar ao mesmo tempo; passou disso, ele descartou algum quadro.
const HELD: usize = 8;

pub struct Mft {
    t: IMFTransform,
    ev: IMFMediaEventGenerator,
    api: ICodecAPI,
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    /// Onde a captura escreve cada quadro.
    input: ID3D11Texture2D,
    /// Cópias entregues ao codificador e ainda sem saída, da mais antiga à mais nova. O codificador
    /// lê depois do `ProcessInput`: sem cópia própria, o quadro seguinte escreveria por cima.
    busy: VecDeque<ID3D11Texture2D>,
    free: Vec<ID3D11Texture2D>,
    /// Quadros codificados que ainda não foram entregues, com a marca de quadro completo.
    ready: VecDeque<(Vec<u8>, bool)>,
    /// Saídas já retiradas do codificador.
    produced: u64,
    _mgr: IMFDXGIDeviceManager,
    /// Pedidos de entrada ainda não atendidos.
    needs: u32,
    fps: u32,
    n: i64,
    /// Cabeçalhos do vídeo, para o quadro completo que vier sem eles.
    head: Vec<u8>,
}

unsafe impl Send for Mft {}

/// Buffer de um quadro, em **bytes** (no NVENC o `vbv_size` é em bits).
fn frame_bytes(kbps: u32, fps: u32) -> u32 {
    kbps.saturating_mul(125) / fps.max(1)
}

fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

fn e(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {}", e.message())
}

impl Mft {
    pub fn new(dev: &ID3D11Device, input: &ID3D11Texture2D, s: Settings) -> Result<Self, String> {
        let sub = if s.codec == Codec::Hevc { MFVideoFormat_HEVC } else { MFVideoFormat_H264 };
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(e("Media Foundation"))?;
            // O codificador usa o dispositivo em threads próprias.
            if let Ok(m) = dev.cast::<ID3D11Multithread>() {
                let _ = m.SetMultithreadProtected(true);
            }
            let act = Self::find(dev, sub)?;
            let t: IMFTransform = act.ActivateObject().map_err(e("codificador"))?;
            let at = t.GetAttributes().map_err(e("codificador"))?;
            at.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1).map_err(e("codificador"))?;
            let _ = at.SetUINT32(&MF_LOW_LATENCY, 1);
            let (mut token, mut mgr) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut mgr).map_err(e("dispositivo"))?;
            let mgr = mgr.unwrap();
            mgr.ResetDevice(dev, token).map_err(e("dispositivo"))?;
            t.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr.as_raw() as usize).map_err(e("dispositivo"))?;

            let api: ICodecAPI = t.cast().map_err(e("ajustes"))?;
            let set = |k: &GUID, v: VARIANT| {
                let _ = api.SetValue(k, &v);
            };
            set(&CODECAPI_AVEncCommonRateControlMode, (eAVEncCommonRateControlMode_CBR.0 as u32).into());
            set(&CODECAPI_AVEncCommonMeanBitRate, (s.kbps * 1000).into());
            set(&CODECAPI_AVEncCommonBufferSize, frame_bytes(s.kbps, s.fps).into());
            set(&CODECAPI_AVLowLatencyMode, true.into());
            set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into());
            set(&CODECAPI_AVEncMPVGOPSize, 0x7fff_ffffu32.into());

            let kind = |sub: &GUID| -> windows::core::Result<IMFMediaType> {
                let m = MFCreateMediaType()?;
                m.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                m.SetGUID(&MF_MT_SUBTYPE, sub)?;
                m.SetUINT64(&MF_MT_FRAME_SIZE, pair(s.w, s.h))?;
                m.SetUINT64(&MF_MT_FRAME_RATE, pair(s.fps, 1))?;
                m.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                m.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                m.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                m.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                m.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                m.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(m)
            };
            let out = kind(&sub).map_err(e("formato"))?;
            let _ = out.SetUINT32(&MF_MT_AVG_BITRATE, s.kbps * 1000);
            if s.codec == Codec::H264 {
                let _ = out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32);
            }
            t.SetOutputType(0, &out, 0).map_err(e("formato de saída"))?;
            t.SetInputType(0, &kind(&MFVideoFormat_NV12).map_err(e("formato"))?, 0).map_err(e("formato de entrada"))?;
            let mut head = Vec::new();
            if let Ok(cur) = t.GetOutputCurrentType(0) {
                if let Ok(n) = cur.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) {
                    head.resize(n as usize, 0);
                    let _ = cur.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut head, None);
                }
            }
            t.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(e("início"))?;
            t.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(e("início"))?;
            let ev = t.cast().map_err(e("eventos"))?;
            Ok(Self {
                t,
                ev,
                api,
                dev: dev.clone(),
                ctx: dev.GetImmediateContext().map_err(e("dispositivo"))?,
                input: input.clone(),
                busy: VecDeque::new(),
                free: Vec::new(),
                ready: VecDeque::new(),
                produced: 0,
                _mgr: mgr,
                needs: 0,
                fps: s.fps,
                n: 0,
                head,
            })
        }
    }

    /// O codificador da mesma placa que captura.
    unsafe fn find(dev: &ID3D11Device, sub: GUID) -> Result<IMFActivate, String> {
        let luid = dev.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()).and_then(|a| a.GetDesc()).map_err(e("placa"))?.AdapterLuid;
        let mut at = None;
        MFCreateAttributes(&mut at, 1).map_err(e("placa"))?;
        let at = at.unwrap();
        let bytes = std::slice::from_raw_parts((&luid as *const windows::Win32::Foundation::LUID).cast::<u8>(), 8);
        at.SetBlob(&MFT_ENUM_ADAPTER_LUID, bytes).map_err(e("placa"))?;
        let i = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_NV12 };
        let o = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: sub };
        let (mut list, mut n) = (std::ptr::null_mut(), 0);
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&i),
            Some(&o),
            &at,
            &mut list,
            &mut n,
        )
        .map_err(e("codificador"))?;
        let all: Vec<Option<IMFActivate>> = (0..n as usize).map(|k| std::ptr::read(list.add(k))).collect();
        CoTaskMemFree(Some(list.cast()));
        all.into_iter().flatten().next().ok_or_else(|| "nenhum codificador de hardware nesta placa".into())
    }

    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        unsafe {
            let _ = self.api.SetValue(&CODECAPI_AVEncCommonBufferSize, &frame_bytes(kbps, self.fps).into());
            self.api.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &(kbps * 1000).into()).map_err(e("bitrate"))
        }
    }

    /// Trata um evento, se houver. A saída pronta é retirada na hora, seja o que for que se esteja
    /// esperando: um aviso descartado deixaria o codificador parado com o quadro dentro.
    unsafe fn pump(&mut self) -> Result<bool, String> {
        match self.ev.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
            Ok(v) => {
                let k = MF_EVENT_TYPE(v.GetType().map_err(e("eventos"))? as i32);
                if k == METransformNeedInput {
                    self.needs += 1;
                } else if k == METransformHaveOutput {
                    self.pull()?;
                }
                Ok(true)
            }
            Err(x) if x.code() == MF_E_NO_EVENTS_AVAILABLE => Ok(false),
            Err(x) => Err(e("eventos")(x)),
        }
    }

    /// Lê eventos até `done`. Falso se o tempo acabar.
    unsafe fn until(&mut self, done: impl Fn(&Self) -> bool, wait: Duration) -> Result<bool, String> {
        let end = Instant::now() + wait;
        while !done(self) {
            if !self.pump()? {
                if Instant::now() > end {
                    return Ok(false);
                }
                std::thread::sleep(Duration::from_micros(200));
            }
        }
        Ok(true)
    }

    /// Copia o quadro atual para uma textura que o codificador não esteja lendo.
    unsafe fn copy_input(&mut self) -> Result<ID3D11Texture2D, String> {
        let spare = if self.busy.len() < HELD { self.free.pop() } else { self.busy.pop_front() };
        let t = match spare {
            Some(t) => t,
            None => {
                let mut d = D3D11_TEXTURE2D_DESC::default();
                self.input.GetDesc(&mut d);
                let mut t = None;
                self.dev.CreateTexture2D(&d, None, Some(&mut t)).map_err(e("quadro"))?;
                t.ok_or("quadro: sem textura")?
            }
        };
        self.ctx.CopyResource(&t, &self.input);
        self.ctx.Flush();
        self.busy.push_back(t.clone());
        Ok(t)
    }

    /// Acrescenta em `out` o quadro codificado mais antigo à espera e diz se é completo.
    pub fn take(&mut self, out: &mut Vec<u8>) -> Option<bool> {
        let (mut data, key) = self.ready.pop_front()?;
        out.append(&mut data);
        Some(key)
    }

    pub fn encode(&mut self, idr: bool, out: &mut Vec<u8>) -> Result<bool, String> {
        unsafe {
            // Saídas que atrasaram desde o quadro anterior.
            while self.pump()? {}
            if !self.until(|m| m.needs > 0, Duration::from_millis(500))? {
                return Err("o codificador parou de aceitar quadros".into());
            }
            self.needs -= 1;
            if idr {
                let _ = self.api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1u32.into());
            }
            let frame = self.copy_input()?;
            let b = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &frame, 0, false).map_err(e("quadro"))?;
            if let Ok(b2) = b.cast::<IMF2DBuffer>() {
                let _ = b.SetCurrentLength(b2.GetContiguousLength().unwrap_or(0));
            }
            let s = MFCreateSample().map_err(e("quadro"))?;
            s.AddBuffer(&b).map_err(e("quadro"))?;
            let dur = 10_000_000 / self.fps as i64;
            let _ = s.SetSampleTime(self.n * dur);
            let _ = s.SetSampleDuration(dur);
            self.n += 1;
            let next = self.produced + 1;
            self.t.ProcessInput(0, &s, 0).map_err(e("quadro"))?;
            // Alguns codificadores seguram o primeiro quadro: ele sai junto do próximo.
            self.until(|m| m.produced >= next, Duration::from_millis(60))?;
            Ok(self.take(out).unwrap_or(false))
        }
    }

    unsafe fn pull(&mut self) -> Result<(), String> {
        let mut d = [MFT_OUTPUT_DATA_BUFFER::default()];
        let mut st = 0;
        let r = self.t.ProcessOutput(0, &mut d, &mut st);
        let sample = ManuallyDrop::take(&mut d[0].pSample);
        drop(ManuallyDrop::take(&mut d[0].pEvents));
        r.map_err(e("saída"))?;
        let Some(s) = sample else { return Ok(()) };
        let key = s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
        let b = s.ConvertToContiguousBuffer().map_err(e("saída"))?;
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        b.Lock(&mut p, None, Some(&mut n)).map_err(e("saída"))?;
        let data = std::slice::from_raw_parts(p, n as usize);
        let mut out = Vec::with_capacity(data.len() + self.head.len());
        if key && !self.head.is_empty() && !data.windows(self.head.len().min(16)).take(64).any(|w| self.head.starts_with(w)) {
            out.extend_from_slice(&self.head);
        }
        out.extend_from_slice(data);
        let _ = b.Unlock();
        self.ready.push_back((out, key));
        self.produced += 1;
        self.free.extend(self.busy.pop_front());
        Ok(())
    }
}

impl Drop for Mft {
    fn drop(&mut self) {
        unsafe {
            let _ = self.t.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(s) = self.t.cast::<IMFShutdown>() {
                let _ = s.Shutdown();
            }
        }
    }
}
