//! Formato dos pacotes UDP (seção 6 da especificação). Inteiros em big-endian.

use crate::crypto::{Cipher, TAG};
use crate::fec;

pub const T_VIDEO: u8 = 1;
pub const T_AUDIO: u8 = 2;
pub const T_INPUT: u8 = 3;
pub const T_FEEDBACK: u8 = 4;
pub const T_CLOCK: u8 = 5;
/// Pacote vazio que mantém o firewall aberto para a volta.
pub const T_KEEP: u8 = 6;

pub const F_KEY: u8 = 1;
pub const F_PARITY: u8 = 2;
pub const F_RESEND: u8 = 4;

pub const HEAD: usize = 28;
pub const SHARD: usize = 1344;
pub const PACKET: usize = HEAD + SHARD;
/// Fragmentos de dados por bloco de paridade.
pub const BLOCK: usize = 100;

/// Fragmento que pede o quadro inteiro: nenhum pacote dele chegou.
pub const WHOLE: u16 = u16::MAX;

/// Bit do nonce que separa o áudio do vídeo e dos demais na chave de mídia.
pub const NONCE_VIDEO: u64 = 1 << 40;
pub const NONCE_CLOCK: u64 = 2 << 40;

/// Um quadro já cifrado e dividido em pacotes prontos, na ordem de envio.
pub struct Frame {
    pub id: u32,
    pub born: std::time::Instant,
    /// Pacotes de `PACKET` bytes em sequência, prontos para o envio segmentado.
    pub buf: Vec<u8>,
    /// Índice do fragmento em cada posição de envio.
    order: Vec<u16>,
}

pub struct FrameMeta {
    pub session: u32,
    pub id: u32,
    pub key: bool,
    pub stamp_us: u32,
    pub fec_percent: u32,
}

/// Como o quadro se divide em blocos. O celular chega à mesma conta pelo cabeçalho.
pub struct Layout {
    pub data: usize,
    pub blocks: usize,
    pub parity: usize,
}

impl Layout {
    pub fn new(size: usize, fec_percent: u32) -> Self {
        let data = size.div_ceil(SHARD).max(1);
        let blocks = data.div_ceil(BLOCK);
        let per = data.div_ceil(blocks);
        let parity = if fec_percent == 0 { 0 } else { (per * fec_percent as usize).div_ceil(100).min(fec::MAX_PARITY) };
        Self { data, blocks, parity }
    }

    pub fn total(&self) -> usize {
        self.data + self.blocks * self.parity
    }

    /// Dados no bloco `b`: o fragmento `i` do quadro fica no bloco `i % blocks`.
    pub fn in_block(&self, b: usize) -> usize {
        (self.data - b).div_ceil(self.blocks)
    }
}

impl Frame {
    /// Cifra `data` (que ganha a etiqueta no fim), calcula a paridade e monta os pacotes.
    pub fn build(data: &mut Vec<u8>, m: &FrameMeta, key: &Cipher, reuse: Vec<u8>) -> Self {
        let mut aad = [0u8; 9];
        aad[..4].copy_from_slice(&m.session.to_be_bytes());
        aad[4..8].copy_from_slice(&m.id.to_be_bytes());
        aad[8] = m.key as u8;
        let tag = key.seal(NONCE_VIDEO | m.id as u64, &aad, data);
        data.extend_from_slice(&tag);

        let l = Layout::new(data.len(), m.fec_percent);
        let total = l.total();
        let mut buf = reuse;
        buf.clear();
        buf.resize(total * PACKET, 0);
        for i in 0..total {
            let parity = i >= l.data;
            let h = &mut buf[i * PACKET..(i + 1) * PACKET];
            h[0] = T_VIDEO;
            h[1] = if m.key { F_KEY } else { 0 } | if parity { F_PARITY } else { 0 };
            h[2..6].copy_from_slice(&m.session.to_be_bytes());
            h[8..12].copy_from_slice(&m.id.to_be_bytes());
            h[12..16].copy_from_slice(&m.stamp_us.to_be_bytes());
            h[16..20].copy_from_slice(&(data.len() as u32).to_be_bytes());
            h[20..22].copy_from_slice(&(i as u16).to_be_bytes());
            h[22] = if parity { (i - l.data) % l.blocks } else { i % l.blocks } as u8;
            h[23] = l.blocks as u8;
            h[24] = l.parity as u8;
            if !parity {
                let part = &data[i * SHARD..((i + 1) * SHARD).min(data.len())];
                h[HEAD..HEAD + part.len()].copy_from_slice(part);
            }
        }
        if l.parity > 0 {
            let (d, p) = buf.split_at_mut(l.data * PACKET);
            for (n, out) in p.as_chunks_mut::<PACKET>().0.iter_mut().enumerate() {
                let (row, b) = (n / l.blocks, n % l.blocks);
                for j in 0..l.in_block(b) {
                    let i = b + j * l.blocks;
                    fec::mul_add(&mut out[HEAD..], &d[i * PACKET + HEAD..(i + 1) * PACKET], fec::coef(row, j));
                }
            }
        }
        Self { id: m.id, born: std::time::Instant::now(), buf, order: (0..total as u16).collect() }
    }

    pub fn count(&self) -> usize {
        self.order.len()
    }

    /// Marca a sequência de envio e o tempo gasto no PC logo antes de mandar.
    pub fn stamp(&mut self, seq: &mut u16, host_tenths: u16) {
        for p in self.buf.as_chunks_mut::<PACKET>().0 {
            p[6..8].copy_from_slice(&seq.to_be_bytes());
            p[26..28].copy_from_slice(&host_tenths.to_be_bytes());
            *seq = seq.wrapping_add(1);
        }
    }

    pub fn packet(&mut self, shard: u16, seq: &mut u16) -> Option<&[u8]> {
        let i = shard as usize;
        let p = self.buf.get_mut(i * PACKET..(i + 1) * PACKET)?;
        p[1] |= F_RESEND;
        p[6..8].copy_from_slice(&seq.to_be_bytes());
        *seq = seq.wrapping_add(1);
        Some(p)
    }
}

/// `cabeçalho (6) || contador (4) || cifrado || etiqueta`.
pub fn seal(kind: u8, session: u32, counter: u32, space: u64, key: &Cipher, body: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.push(kind);
    out.push(0);
    out.extend_from_slice(&session.to_be_bytes());
    out.extend_from_slice(&counter.to_be_bytes());
    out.extend_from_slice(body);
    let (head, data) = out.split_at_mut(10);
    let tag = key.seal(space | counter as u64, head, data);
    out.extend_from_slice(&tag);
}

/// Abre no lugar e devolve `(contador, conteúdo)`.
pub fn open<'a>(p: &'a mut [u8], session: u32, space: u64, key: &Cipher) -> Option<(u32, &'a [u8])> {
    if p.len() < 10 + TAG || p[2..6] != session.to_be_bytes() {
        return None;
    }
    let n = u32::from_be_bytes(p[6..10].try_into().unwrap());
    let (head, rest) = p.split_at_mut(10);
    let (data, tag) = rest.split_at_mut(rest.len() - TAG);
    key.open(space | n as u64, head, data, tag).then_some((n, &*data))
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Pad {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub axes: [i16; 4],
}

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    Pad(u8, Pad),
    PadGone(u8),
    /// O controle deste índice passa a ser um DualShock 4 (`true`) ou um Xbox 360.
    PadKind(u8, bool),
    MouseMove(i16, i16),
    MouseAt(u16, u16),
    MouseButton(u8, bool),
    Wheel(i16, i16),
    Key(u16, bool),
    Text(String),
}

struct Rd<'a>(&'a [u8]);

impl Rd<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (a, b) = self.0.split_first()?;
        self.0 = b;
        Some(*a)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes([self.u8()?, self.u8()?]))
    }
    fn i16(&mut self) -> Option<i16> {
        Some(self.u16()? as i16)
    }
    fn u32(&mut self) -> Option<u32> {
        Some((self.u16()? as u32) << 16 | self.u16()? as u32)
    }
}

/// Eventos de um pacote de comandos: `(id do primeiro, eventos)`. `None` se algo não fecha.
pub fn read_events(b: &[u8]) -> Option<(u32, Vec<Event>)> {
    let mut r = Rd(b);
    let first = r.u32()?;
    let mut v = Vec::new();
    while !r.0.is_empty() {
        v.push(match r.u8()? {
            1 => Event::Pad(
                r.u8()?,
                Pad { buttons: r.u16()?, lt: r.u8()?, rt: r.u8()?, axes: [r.i16()?, r.i16()?, r.i16()?, r.i16()?] },
            ),
            2 => Event::PadGone(r.u8()?),
            3 => Event::MouseMove(r.i16()?, r.i16()?),
            4 => Event::MouseAt(r.u16()?, r.u16()?),
            5 => Event::MouseButton(r.u8()?, r.u8()? != 0),
            6 => Event::Wheel(r.i16()?, r.i16()?),
            7 => Event::Key(r.u16()?, r.u8()? != 0),
            8 => {
                let n = r.u8()? as usize;
                let s = std::str::from_utf8(r.0.get(..n)?).ok()?.to_owned();
                r.0 = &r.0[n..];
                Event::Text(s)
            }
            9 => Event::PadKind(r.u8()?, r.u8()? != 0),
            _ => return None,
        });
    }
    Some((first, v))
}

pub fn write_events(first: u32, events: &[Event]) -> Vec<u8> {
    let mut o = first.to_be_bytes().to_vec();
    for e in events {
        match e {
            Event::Pad(i, p) => {
                o.extend([1, *i]);
                o.extend(p.buttons.to_be_bytes());
                o.extend([p.lt, p.rt]);
                p.axes.iter().for_each(|a| o.extend(a.to_be_bytes()));
            }
            Event::PadGone(i) => o.extend([2, *i]),
            Event::PadKind(i, ps) => o.extend([9, *i, *ps as u8]),
            Event::MouseMove(x, y) => {
                o.push(3);
                o.extend(x.to_be_bytes());
                o.extend(y.to_be_bytes());
            }
            Event::MouseAt(x, y) => {
                o.push(4);
                o.extend(x.to_be_bytes());
                o.extend(y.to_be_bytes());
            }
            Event::MouseButton(b, d) => o.extend([5, *b, *d as u8]),
            Event::Wheel(v, h) => {
                o.push(6);
                o.extend(v.to_be_bytes());
                o.extend(h.to_be_bytes());
            }
            Event::Key(k, d) => {
                o.push(7);
                o.extend(k.to_be_bytes());
                o.push(*d as u8);
            }
            Event::Text(s) => {
                o.extend([8, s.len() as u8]);
                o.extend(s.as_bytes());
            }
        }
    }
    o
}

/// Separa o que é novo do que já foi aplicado. Reenvio e repetição de pacote gravado não passam.
#[derive(Default)]
pub struct EventGate {
    pub last: u32,
}

impl EventGate {
    /// Ids começam em 1. Um buraco (pacote que veio cedo demais) é recusado inteiro: o celular reenvia
    /// tudo desde o último confirmado, então o buraco não volta a aparecer.
    pub fn accept(&mut self, first: u32, events: Vec<Event>) -> Vec<Event> {
        if events.is_empty() || first == 0 || first > self.last + 1 {
            return Vec::new();
        }
        let skip = (self.last + 1 - first) as usize;
        if skip >= events.len() {
            return Vec::new();
        }
        self.last = first + events.len() as u32 - 1;
        events.into_iter().skip(skip).collect()
    }
}

/// Retorno do celular (tipo 4).
#[derive(Default, Debug, PartialEq, Clone)]
pub struct Feedback {
    /// Relógio do celular em µs, devolvido no pacote de relógio.
    pub clock_us: u32,
    /// Pede um quadro completo.
    pub key: bool,
    /// Perda no último segundo, em décimos de %.
    pub loss: u16,
    /// Fragmentos que faltam: `(quadro, fragmento)`.
    pub missing: Vec<(u32, u16)>,
}

pub fn read_feedback(b: &[u8]) -> Option<Feedback> {
    let mut r = Rd(b);
    let mut f = Feedback { clock_us: r.u32()?, key: r.u8()? != 0, loss: r.u16()?, missing: Vec::new() };
    while !r.0.is_empty() {
        let frame = r.u32()?;
        for _ in 0..r.u8()? {
            f.missing.push((frame, r.u16()?));
        }
    }
    Some(f)
}

pub fn write_feedback(f: &Feedback) -> Vec<u8> {
    let mut o = f.clock_us.to_be_bytes().to_vec();
    o.push(f.key as u8);
    o.extend(f.loss.to_be_bytes());
    for (frame, shard) in &f.missing {
        o.extend(frame.to_be_bytes());
        o.push(1);
        o.extend(shard.to_be_bytes());
    }
    o
}

/// Cabeçalho de vídeo já lido.
#[derive(Clone, Copy, Debug)]
pub struct VideoHead {
    pub key: bool,
    pub seq: u16,
    pub frame: u32,
    pub stamp_us: u32,
    pub size: usize,
    pub shard: usize,
    pub blocks: usize,
    pub parity: usize,
    pub host_tenths: u16,
}

pub fn read_video(p: &[u8], session: u32) -> Option<VideoHead> {
    if p.len() != PACKET || p[0] != T_VIDEO || p[2..6] != session.to_be_bytes() {
        return None;
    }
    let w = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
    let d = |i: usize| u32::from_be_bytes(p[i..i + 4].try_into().unwrap());
    Some(VideoHead {
        key: p[1] & F_KEY != 0,
        seq: w(6),
        frame: d(8),
        stamp_us: d(12),
        size: d(16) as usize,
        shard: w(20) as usize,
        blocks: p[23] as usize,
        parity: p[24] as usize,
        host_tenths: w(26),
    })
}

/// Remonta um quadro. Existe no PC só para o teste ponta a ponta: no app ele é Kotlin.
pub fn assemble(shards: &[Option<Vec<u8>>], h: &VideoHead, session: u32, key: &Cipher) -> Option<Vec<u8>> {
    let l = Layout { data: h.size.div_ceil(SHARD), blocks: h.blocks, parity: h.parity };
    let mut out = vec![0u8; l.data * SHARD];
    for b in 0..l.blocks {
        let k = l.in_block(b);
        let mut set: Vec<_> = (0..k)
            .map(|j| shards[b + j * l.blocks].clone())
            .chain((0..l.parity).map(|r| shards[l.data + r * l.blocks + b].clone()))
            .collect();
        if !fec::recover(&mut set, k) {
            return None;
        }
        for (j, s) in set.into_iter().take(k).enumerate() {
            let i = b + j * l.blocks;
            out[i * SHARD..(i + 1) * SHARD].copy_from_slice(&s?);
        }
    }
    out.truncate(h.size);
    let tag = out.split_off(h.size.checked_sub(TAG)?);
    let mut aad = [0u8; 9];
    aad[..4].copy_from_slice(&session.to_be_bytes());
    aad[4..8].copy_from_slice(&h.frame.to_be_bytes());
    aad[8] = h.key as u8;
    key.open(NONCE_VIDEO | h.frame as u64, &aad, &mut out, &tag).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::Keys;

    #[test]
    fn quadro_com_perda_volta_igual() {
        let k = Keys::derive(&[3; 16]).media;
        for size in [1usize, 1327, 1328, 1329, 50_000, 400_000] {
            let src: Vec<u8> = (0..size).map(|i| (i * 7 + i / 255) as u8).collect();
            let mut data = src.clone();
            let m = FrameMeta { session: 99, id: 12, key: true, stamp_us: 5, fec_percent: 10 };
            let f = Frame::build(&mut data, &m, &k, Vec::new());
            let l = Layout::new(size + TAG, 10);
            assert_eq!(f.count(), l.total());
            let mut got = vec![None; f.count()];
            let mut head = None;
            for (i, p) in f.buf.as_chunks::<PACKET>().0.iter().enumerate() {
                let h = read_video(p, 99).unwrap();
                assert_eq!(h.shard, i);
                head = Some(h);
                // Rajada de perda do tamanho que a paridade cobre.
                if i >= l.blocks * l.parity {
                    got[i] = Some(p[HEAD..].to_vec());
                }
            }
            assert_eq!(assemble(&got, &head.unwrap(), 99, &k).unwrap(), src, "tamanho {size}");
        }
    }

    #[test]
    fn eventos_ida_e_volta() {
        let v = vec![
            Event::Pad(1, Pad { buttons: 0x1234, lt: 9, rt: 255, axes: [-32768, 32767, 0, -1] }),
            Event::PadGone(2),
            Event::PadKind(1, true),
            Event::MouseMove(-5, 300),
            Event::MouseAt(65535, 1),
            Event::MouseButton(1, true),
            Event::Wheel(-120, 0),
            Event::Key(17, false),
            Event::Text("Ação".into()),
        ];
        let b = write_events(7, &v);
        assert_eq!(read_events(&b), Some((7, v)));
        for n in 0..b.len() {
            let _ = read_events(&b[..n]);
        }
        assert!(read_events(&[0, 0, 0, 1, 99]).is_none());
    }

    /// Os mesmos bytes que o teste `overlayButtonHoldsHomeWhileTheFingerLeaves` do celular produz.
    #[test]
    fn sobreposicao_do_celular() {
        let home = |x| Event::Pad(0, Pad { buttons: 0x400, lt: 0, rt: 0, axes: [x, 0, 0, 0] });
        let solto = Event::Pad(0, Pad { buttons: 0, lt: 0, rt: 0, axes: [256, 0, 0, 0] });
        let hex = "00000002010004000000000000000000000001000400000001000000000000000100000000000100000000000000";
        let b: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        assert_eq!(read_events(&b), Some((2, vec![home(0), home(256), solto])));
    }

    #[test]
    fn comando_nem_perde_nem_repete() {
        let ev = |r: std::ops::RangeInclusive<u16>| r.map(|k| Event::Key(k, true)).collect::<Vec<_>>();
        let mut g = EventGate::default();
        assert_eq!(g.accept(1, ev(1..=2)), ev(1..=2));
        assert_eq!(g.accept(1, ev(1..=2)), vec![]);
        // O pacote do 3 se perdeu: o seguinte traz 3 e 4.
        assert_eq!(g.accept(3, ev(3..=4)), ev(3..=4));
        assert_eq!(g.accept(2, ev(2..=5)), ev(5..=5));
        assert_eq!(g.accept(8, ev(8..=8)), vec![]);
        assert_eq!(g.last, 5);
    }

    #[test]
    fn selado_e_retorno() {
        let k = Keys::derive(&[1; 16]).input;
        let f = Feedback { clock_us: 77, key: true, loss: 12, missing: vec![(5, 6), (5, 9)] };
        let mut p = Vec::new();
        seal(T_FEEDBACK, 4, 1, 0, &k, &write_feedback(&f), &mut p);
        assert!(open(&mut p.clone(), 5, 0, &k).is_none());
        let mut bad = p.clone();
        bad[12] ^= 1;
        assert!(open(&mut bad, 4, 0, &k).is_none());
        assert_eq!(read_feedback(open(&mut p, 4, 0, &k).unwrap().1), Some(f));
    }
}
