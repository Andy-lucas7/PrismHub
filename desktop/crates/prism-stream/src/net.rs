//! Descoberta dos celulares e conexão de controle (seções 3, 4 e 5 da especificação).

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use windows::Win32::Foundation::HWND;

use crate::capture;
use crate::crypto::{self, Cipher, Keys, Side, Spake};
use crate::links::Link;

pub const PORT: u16 = 47650;
const MAGIC: &[u8] = b"PRSM1";
const MAX_FRAME: usize = 1 << 20;
const PLAIN: u8 = 1;
const ART: u8 = 2;
const SEALED: u8 = 3;

/// O que o PC anuncia.
#[derive(Clone, PartialEq)]
pub struct Offer {
    pub title: String,
    /// Capa em JPEG.
    pub art: Option<Arc<Vec<u8>>>,
    /// Jogo já aberto; falso com o popup do código esperando.
    pub playing: bool,
    /// Janela do jogo (0: ainda não há); o monitor dela é o limite de resolução e hertz.
    pub window: isize,
}

impl Offer {
    fn hash(&self) -> Option<[u8; 8]> {
        use sha2::Digest;
        self.art.as_ref().map(|a| sha2::Sha256::digest(&a[..])[..8].try_into().unwrap())
    }
}

#[derive(Clone, Debug)]
pub struct Phone {
    pub id: String,
    pub name: String,
    pub addr: SocketAddr,
    pub waiting: bool,
    /// Celular emparelhado pedindo para este PC conectar.
    pub call: bool,
    salt: Vec<u8>,
    want: String,
    seen: Instant,
}

#[derive(Default)]
struct Air {
    offer: Option<Offer>,
    /// Muda a cada anúncio novo: dispara o `bye` do anterior.
    fast: bool,
    /// Celulares emparelhados: com algum, o PC se anuncia mesmo sem jogo.
    knows: Vec<String>,
    /// Último IP de cada um: Wi-Fi perde broadcast, e o envio direto chega (com confirmação do rádio).
    homes: Vec<Ipv4Addr>,
    phones: HashMap<String, Phone>,
    sent_art: HashMap<(String, String), Instant>,
    stop: bool,
}

/// Anuncia o jogo e guarda quem respondeu. Uma thread, que dorme sem nada a anunciar.
pub struct Radar {
    air: Arc<Mutex<Air>>,
    thread: std::thread::Thread,
}

pub struct Ident {
    pub id: String,
    pub name: String,
}

/// IP local, endereço de broadcast e prefixo de cada placa ligada a uma rede de verdade.
#[cfg(windows)]
fn interfaces() -> Vec<(Ipv4Addr, Ipv4Addr, u32)> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let mut size = 32 * 1024u32;
    let mut out = Vec::new();
    for _ in 0..3 {
        let mut buf = vec![0u64; size as usize / 8 + 1];
        let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let r = unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(head), &mut size) };
        if r == 111 {
            continue;
        }
        if r != 0 {
            break;
        }
        let mut p = head;
        while !p.is_null() {
            // SAFETY: lista encadeada preenchida pelo Windows dentro de `buf`.
            let a = unsafe { &*p };
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() && a.OperStatus == IfOperStatusUp && matches!(a.IfType, 6 | 71) {
                let un = unsafe { &*u };
                let sa = unsafe { &*un.Address.lpSockaddr.cast::<SOCKADDR_IN>() };
                let ip = Ipv4Addr::from(unsafe { sa.sin_addr.S_un.S_addr }.to_ne_bytes());
                let bits = (un.OnLinkPrefixLength as u32).min(32);
                // Placa virtual não tem gateway; a do ponto de acesso do Windows também não, mas conta.
                if (!a.FirstGatewayAddress.is_null() || ip.octets()[..3] == [192, 168, 137]) && bits < 31 {
                    let bcast = Ipv4Addr::from(u32::from(ip) | (u32::MAX >> bits));
                    out.push((ip, bcast, bits));
                }
                u = un.Next;
            }
            p = a.Next;
        }
        break;
    }
    out
}

impl Radar {
    pub fn new(me: Arc<Ident>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let air = Arc::new(Mutex::new(Air::default()));
        let a = air.clone();
        let t = std::thread::Builder::new().name("stream-radar".into()).spawn(move || scan(a, me, wake)).unwrap();
        Self { air, thread: t.thread().clone() }
    }

    pub fn announce(&self, offer: Option<Offer>, fast: bool) {
        let mut a = self.air.lock().unwrap();
        if a.offer != offer || a.fast != fast {
            a.offer = offer;
            a.fast = fast;
            drop(a);
            self.thread.unpark();
        }
    }

    /// Onde está agora o celular `id`, se ele respondeu há pouco (o IP muda quando o Wi-Fi volta).
    pub fn finder(&self) -> Box<dyn Fn(&str) -> Option<SocketAddr> + Send + Sync> {
        let air = self.air.clone();
        Box::new(move |id| air.lock().unwrap().phones.get(id).map(|p| p.addr))
    }

    pub fn knows(&self, ids: Vec<String>, homes: Vec<Ipv4Addr>) {
        let mut a = self.air.lock().unwrap();
        a.homes = homes;
        if a.knows != ids {
            a.knows = ids;
            drop(a);
            self.thread.unpark();
        }
    }

    pub fn phones(&self) -> Vec<Phone> {
        self.air.lock().unwrap().phones.values().cloned().collect()
    }
}

impl Drop for Radar {
    fn drop(&mut self) {
        self.air.lock().unwrap().stop = true;
        self.thread.unpark();
    }
}

fn scan(air: Arc<Mutex<Air>>, me: Arc<Ident>, wake: Arc<dyn Fn() + Send + Sync>) {
    let peer: Option<SocketAddr> = std::env::var("PRISM_STREAM_PEER").ok().and_then(|s| s.parse().ok());
    let mut socks: Vec<(UdpSocket, SocketAddrV4, u32)> = Vec::new();
    let mut listed = None::<Instant>;
    let mut next = Instant::now();
    let mut quiet_since = Instant::now();
    let mut swept = false;
    let mut last: Option<Offer> = None;
    let mut screen = Value::Null;
    let mut buf = [0u8; 1024];
    loop {
        let (offer, fast, knows, homes, stop) = {
            let a = air.lock().unwrap();
            (a.offer.clone(), a.fast, a.knows.clone(), a.homes.clone(), a.stop)
        };
        let send = |socks: &[(UdpSocket, SocketAddrV4, u32)], v: &Value| {
            let m = [MAGIC, v.to_string().as_bytes()].concat();
            for (s, to, _) in socks {
                let _ = s.send_to(&m, to);
            }
            if let (Some(p), Some((s, ..))) = (peer, socks.last()) {
                let _ = s.send_to(&m, p);
            }
        };
        if (offer.is_none() && knows.is_empty()) || stop {
            if last.take().is_some() {
                for _ in 0..3 {
                    send(&socks, &json!({"v": 1, "pc": me.id, "state": "bye"}));
                    std::thread::sleep(Duration::from_millis(50));
                }
                air.lock().unwrap().phones.clear();
            }
            if stop {
                return;
            }
            socks.clear();
            listed = None;
            std::thread::park();
            quiet_since = Instant::now();
            next = quiet_since;
            swept = false;
            continue;
        }
        // Sem jogo: só a presença, para o celular emparelhado poder chamar.
        let idle = offer.is_none();
        let o = offer.unwrap_or(Offer { title: String::new(), art: None, playing: false, window: 0 });
        if last.as_ref() != Some(&o) {
            next = Instant::now();
            last = Some(o.clone());
        }
        // A pessoa pode trocar de rede com o jogo aberto.
        if listed.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
            listed = Some(Instant::now());
            let now = interfaces();
            socks.retain(|(s, ..)| matches!(s.local_addr(), Ok(SocketAddr::V4(a)) if now.iter().any(|n| n.0 == *a.ip())));
            for (ip, bcast, bits) in now {
                if socks.iter().any(|(s, ..)| s.local_addr().is_ok_and(|a| a.ip() == IpAddr::V4(ip))) {
                    continue;
                }
                if let Ok(s) = UdpSocket::bind((ip, 0)) {
                    let _ = s.set_broadcast(true);
                    let _ = s.set_nonblocking(true);
                    socks.push((s, SocketAddrV4::new(bcast, PORT), bits));
                }
            }
            if peer.is_some() && !socks.iter().any(|(_, to, _)| to.ip().is_loopback()) {
                if let Ok(s) = UdpSocket::bind("127.0.0.1:0") {
                    let _ = s.set_nonblocking(true);
                    socks.push((s, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 9), 32));
                }
            }
        }
        let now = Instant::now();
        if now >= next {
            // Lido a cada anúncio: a pessoa pode mudar a resolução com o jogo aberto.
            screen = capture::describe(capture::monitor_of(HWND(o.window as *mut _))).map_or(Value::Null, |m| m.json());
        }
        let hash = o.hash().map(|h| crypto::hex(&h)).unwrap_or_default();
        let msg = json!({"v": 1, "pc": me.id, "name": me.name, "title": o.title, "art": hash,
            "state": if idle { "idle" } else if o.playing { "playing" } else { "offer" }, "monitor": screen, "knows": knows});
        if now >= next {
            send(&socks, &msg);
            let m = [MAGIC, msg.to_string().as_bytes()].concat();
            for ip in &homes {
                for (s, ..) in &socks {
                    let _ = s.send_to(&m, (*ip, PORT));
                }
            }
            next = now + Duration::from_millis(if fast { 250 } else if idle { 1500 } else { 1000 });
        }
        // Roteador que descarta broadcast: pergunta a cada endereço da sub-rede, uma vez.
        if fast && !swept && quiet_since.elapsed() > Duration::from_millis(1500) && air.lock().unwrap().phones.is_empty() {
            swept = true;
            let m = [MAGIC, msg.to_string().as_bytes()].concat();
            for (s, to, bits) in socks.iter().filter(|s| (24..31).contains(&s.2)) {
                let base = u32::from(*to.ip()) & !(u32::MAX >> bits);
                for h in 1..(u32::MAX >> bits) {
                    let _ = s.send_to(&m, (Ipv4Addr::from(base + h), PORT));
                }
            }
        }
        let mut changed = false;
        for (s, ..) in &socks {
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                if let Some(p) = read_hello(&buf[..n], from, &me.id) {
                    let mut a = air.lock().unwrap();
                    if p.want == hash && !hash.is_empty() {
                        let k = (p.id.clone(), hash.clone());
                        if a.sent_art.get(&k).map_or(true, |t| t.elapsed() > Duration::from_secs(3)) {
                            a.sent_art.insert(k, Instant::now());
                            if let Some(art) = o.art.clone() {
                                push_art(p.addr, art, o.hash().unwrap());
                            }
                        }
                    }
                    if a.phones.len() < 32 || a.phones.contains_key(&p.id) {
                        let old = a.phones.insert(p.id.clone(), p.clone());
                        changed |= old.map_or(true, |o| o.waiting != p.waiting || o.call != p.call);
                    }
                }
            }
        }
        {
            let mut a = air.lock().unwrap();
            let n = a.phones.len();
            a.phones.retain(|_, p| p.seen.elapsed() < Duration::from_secs(4));
            changed |= n != a.phones.len();
        }
        if changed {
            wake();
        }
        std::thread::park_timeout(Duration::from_millis(if fast { 15 } else if idle { 150 } else { 60 }));
    }
}

fn read_hello(b: &[u8], from: SocketAddr, pc: &str) -> Option<Phone> {
    let v: Value = serde_json::from_slice(b.strip_prefix(MAGIC)?).ok()?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(48).collect::<String>();
    let id = s("phone");
    if v["v"] != 1 || id.is_empty() {
        return None;
    }
    Some(Phone {
        id,
        name: s("name"),
        addr: SocketAddr::new(from.ip(), u16::try_from(v["tcp"].as_u64()?).ok()?),
        waiting: v["code"] == true,
        call: v["call"].as_str() == Some(pc),
        salt: crypto::unhex(&s("salt")).unwrap_or_default(),
        want: s("want"),
        seen: Instant::now(),
    })
}

fn push_art(to: SocketAddr, art: Arc<Vec<u8>>, hash: [u8; 8]) {
    std::thread::spawn(move || {
        if let Ok(mut s) = dial(to) {
            let _ = write_frame(&mut s, ART, &[&hash[..], &art].concat());
        }
    });
}

fn dial(to: SocketAddr) -> io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&to, Duration::from_secs(3))?;
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(s)
}

pub fn write_frame(s: &mut impl Write, kind: u8, body: &[u8]) -> io::Result<()> {
    let mut b = Vec::with_capacity(body.len() + 5);
    b.extend_from_slice(&(body.len() as u32).to_be_bytes());
    b.push(kind);
    b.extend_from_slice(body);
    s.write_all(&b)
}

pub fn read_frame(s: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut h = [0u8; 5];
    s.read_exact(&mut h)?;
    let n = u32::from_be_bytes(h[..4].try_into().unwrap()) as usize;
    if n > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut b = vec![0u8; n];
    s.read_exact(&mut b)?;
    Ok((h[4], b))
}

fn bad() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn write_json(s: &mut TcpStream, v: Value) -> io::Result<()> {
    write_frame(s, PLAIN, v.to_string().as_bytes())
}

fn read_json(s: &mut TcpStream) -> io::Result<Value> {
    match read_frame(s)? {
        (PLAIN, b) => serde_json::from_slice(&b).map_err(|_| bad()),
        _ => Err(bad()),
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum PairError {
    WrongCode,
    Network,
}

/// Tenta o código com um celular. Só o que gerou o código confirma.
pub fn pair(me: &Ident, phone: &Phone, code: &str) -> Result<(TcpStream, Keys, [u8; 32]), PairError> {
    let net = |_| PairError::Network;
    let mut s = dial(phone.addr).map_err(net)?;
    let w = crypto::code_secret(code, &phone.salt, &me.id, &phone.id);
    let sp = Spake::new(Side::Pc, w);
    write_json(&mut s, json!({"t": "pair", "v": 1, "pc": me.id, "name": me.name, "pa": crypto::hex(&sp.share)})).map_err(net)?;
    let r = read_json(&mut s).map_err(net)?;
    let pb = r["pb"].as_str().and_then(crypto::unhex).ok_or(PairError::WrongCode)?;
    let c = sp
        .finish(&pb, &format!("prismhub-pc:{}", me.id), &format!("prismhub-phone:{}", phone.id))
        .ok_or(PairError::WrongCode)?;
    write_json(&mut s, json!({"t": "confirm", "c": crypto::hex(&c.mine)})).map_err(net)?;
    let r = read_json(&mut s).map_err(|_| PairError::WrongCode)?;
    let cb = r["c"].as_str().and_then(crypto::unhex).ok_or(PairError::WrongCode)?;
    if !crypto::same(&cb, &c.theirs) {
        return Err(PairError::WrongCode);
    }
    Ok((s, Keys::derive(&c.ke), crypto::link_key(&c.ke)))
}

/// Conecta num celular emparelhado, sem código (seção 4.1): as duas pontas provam que têm a chave.
pub fn call(me: &Ident, phone: &Phone, link: &Link) -> io::Result<(TcpStream, Keys)> {
    let mut s = dial(phone.addr)?;
    let na = crypto::random::<16>();
    write_json(&mut s, json!({"t": "hi", "v": 1, "pc": me.id, "name": me.name, "n": crypto::hex(&na)}))?;
    let r = read_json(&mut s)?;
    let nb = r["n"].as_str().and_then(crypto::unhex).filter(|n| n.len() == 16).ok_or_else(bad)?;
    let theirs = r["c"].as_str().and_then(crypto::unhex).ok_or_else(bad)?;
    if !crypto::same(&theirs, &crypto::link_proof(&link.key, "phone", &na, &nb, &me.id, &phone.id)) {
        return Err(bad());
    }
    let mine = crypto::link_proof(&link.key, "pc", &na, &nb, &me.id, &phone.id);
    write_json(&mut s, json!({"t": "confirm", "c": crypto::hex(&mine)}))?;
    Ok((s, crypto::link_session(&link.key, &na, &nb)))
}

/// Capa na conexão de controle: 8 bytes do hash e o JPEG.
pub fn write_art(s: &mut impl Write, art: &[u8]) -> io::Result<()> {
    write_frame(s, ART, &[&art_hash(art)[..], art].concat())
}

pub fn art_hash(art: &[u8]) -> [u8; 8] {
    use sha2::Digest;
    sha2::Sha256::digest(art)[..8].try_into().unwrap()
}

/// Volta à mesma sessão depois de uma queda.
pub fn resume(addr: SocketAddr, session: u32) -> io::Result<TcpStream> {
    let mut s = dial(addr)?;
    write_json(&mut s, json!({"t": "resume", "session": session}))?;
    Ok(s)
}

/// Metade de escrita do controle cifrado. Pode ser usada de qualquer thread.
pub struct Outbox {
    sock: Mutex<Option<TcpStream>>,
    key: Cipher,
    next: AtomicU64,
}

impl Outbox {
    pub fn new(s: &TcpStream, key: Cipher) -> Self {
        Self { sock: Mutex::new(s.try_clone().ok()), key, next: AtomicU64::new(1) }
    }

    pub fn replace(&self, s: Option<&TcpStream>) {
        *self.sock.lock().unwrap() = s.and_then(|s| s.try_clone().ok());
    }

    pub fn close(&self) {
        if let Some(s) = self.sock.lock().unwrap().take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }

    pub fn send(&self, v: Value) {
        let mut g = self.sock.lock().unwrap();
        let Some(s) = g.as_mut() else { return };
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = write_frame(s, SEALED, &seal_control(&self.key, n, v.to_string().as_bytes()));
    }
}

pub fn seal_control(key: &Cipher, n: u64, text: &[u8]) -> Vec<u8> {
    let mut b = n.to_be_bytes().to_vec();
    b.extend_from_slice(text);
    let tag = key.seal(n, b"", &mut b[8..]);
    b.extend_from_slice(&tag);
    b
}

/// Lê a próxima mensagem cifrada. `last` recusa repetição.
pub fn read_control(s: &mut impl Read, key: &Cipher, last: &mut u64) -> io::Result<Value> {
    let (kind, mut b) = read_frame(s)?;
    if kind != SEALED || b.len() < 8 + crypto::TAG {
        return Err(bad());
    }
    let n = u64::from_be_bytes(b[..8].try_into().unwrap());
    let cut = b.len() - crypto::TAG;
    let (head, tag) = b.split_at_mut(cut);
    if n <= *last || !key.open(n, b"", &mut head[8..], tag) {
        return Err(bad());
    }
    *last = n;
    serde_json::from_slice(&head[8..]).map_err(|_| bad())
}

/// O lado do celular, em Rust, para os testes e o receptor de medição. No app ele é Kotlin.
pub mod phone {
    use super::*;

    pub fn hello(id: &str, tcp: u16, code: bool, salt: &[u8], want: &str) -> Vec<u8> {
        let v = json!({"v": 1, "phone": id, "name": "Celular de teste", "tcp": tcp, "want": want, "code": code, "salt": crypto::hex(salt)});
        [MAGIC, v.to_string().as_bytes()].concat()
    }

    pub fn beacon(b: &[u8]) -> Option<Value> {
        serde_json::from_slice(b.strip_prefix(MAGIC)?).ok()
    }

    /// Responde a um pareamento. `None` se o código não bate.
    pub fn accept(s: &mut TcpStream, id: &str, code: &str, salt: &[u8]) -> io::Result<Option<Keys>> {
        let r = read_json(s)?;
        let pc = r["pc"].as_str().ok_or_else(bad)?.to_owned();
        let pa = r["pa"].as_str().and_then(crypto::unhex).ok_or_else(bad)?;
        let sp = Spake::new(Side::Phone, crypto::code_secret(code, salt, &pc, id));
        let c = sp.finish(&pa, &format!("prismhub-pc:{pc}"), &format!("prismhub-phone:{id}")).ok_or_else(bad)?;
        write_json(s, json!({"t": "pair", "pb": crypto::hex(&sp.share)}))?;
        let ca = read_json(s)?["c"].as_str().and_then(crypto::unhex).ok_or_else(bad)?;
        if !crypto::same(&ca, &c.theirs) {
            write_json(s, json!({"t": "no"}))?;
            return Ok(None);
        }
        write_json(s, json!({"t": "confirm", "c": crypto::hex(&c.mine)}))?;
        Ok(Some(Keys::derive(&c.ke)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn phone_at(code: &'static str) -> (Phone, std::thread::JoinHandle<Option<Keys>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let salt = crypto::random::<16>().to_vec();
        let p = Phone {
            id: "cel".into(),
            name: String::new(),
            addr: l.local_addr().unwrap(),
            waiting: true,
            call: false,
            salt: salt.clone(),
            want: String::new(),
            seen: Instant::now(),
        };
        (p, std::thread::spawn(move || phone::accept(&mut l.accept().unwrap().0, "cel", code, &salt).unwrap()))
    }

    #[test]
    fn so_o_celular_do_codigo_conecta() {
        let me = Ident { id: "pc".into(), name: "PC".into() };
        let (a, ta) = phone_at("K7M2QX");
        let (b, tb) = phone_at("9ABCDE");
        assert_eq!(pair(&me, &a, "9ABCDE").err(), Some(PairError::WrongCode));
        let (_, k, _) = pair(&me, &b, "9ABCDE").unwrap();
        assert!(ta.join().unwrap().is_none());
        let kb = tb.join().unwrap().unwrap();
        assert_eq!(k.session, kb.session);
        let m = seal_control(&k.control_down, 3, br#"{"t":"bye"}"#);
        let mut f = Vec::new();
        write_frame(&mut f, SEALED, &m).unwrap();
        let mut last = 2;
        assert_eq!(read_control(&mut &f[..], &kb.control_down, &mut last).unwrap()["t"], "bye");
        // Repetida ou na chave errada: recusada.
        assert!(read_control(&mut &f[..], &kb.control_down, &mut last).is_err());
        assert!(read_control(&mut &f[..], &kb.control_up, &mut 0).is_err());
    }

    #[test]
    fn resposta_malformada() {
        let from = "10.0.0.2:5".parse().unwrap();
        for b in [&b""[..], b"PRSM1", b"PRSM1{}", b"PRSM1{\"v\":1,\"phone\":\"a\",\"tcp\":99999999}", b"xx{\"v\":1}"] {
            assert!(read_hello(b, from, "pc").is_none());
        }
        let h = phone::hello("a", 80, true, &[1, 2], "");
        assert_eq!(read_hello(&h, from, "pc").unwrap().addr, "10.0.0.2:80".parse().unwrap());
        assert!(read_frame(&mut &[0xff, 0xff, 0xff, 0xff, 1][..]).is_err());
    }
}
