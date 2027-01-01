//! O lado do PC de uma transmissão: junta descoberta, pareamento, captura, envio, som e comandos.

use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;

use crate::adapt::{self, Adapt};
use crate::capture::{self, Capture, Lost};
use crate::crypto::Keys;
use crate::encoder::Encoder;
use crate::input::Injector;
use crate::links::{self, Link, Links};
use crate::meter::{Log, Meter, Stage, Watch};
use crate::net::{self, Ident, Offer, Outbox, PairError, Phone, Radar};
use crate::wire::{self, Frame, FrameMeta};
use crate::vdisplay::Screen;
use crate::{audio, input, vdriver, wide, Codec};

pub type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Pairing,
    Failed(Failure),
    /// Conectado. `live` depois que a primeira imagem saiu.
    On { phone: String, live: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// Ninguém respondeu na rede.
    NoPhone,
    /// Há celular, mas nenhum com código na tela.
    NoCode,
    WrongCode,
    Network,
    Other(String),
}

/// Um jogo da biblioteca, como o celular o vê.
pub struct Item {
    pub id: String,
    pub title: String,
    /// Capa em JPEG, lida só quando a lista é pedida.
    pub art: Box<dyn Fn() -> Option<Vec<u8>> + Send>,
}

/// Monta a biblioteca fora da thread da tela: as capas são lidas e reduzidas na hora.
pub type Catalog = Box<dyn FnOnce() -> Vec<Item> + Send>;

/// O que o celular pediu.
#[derive(Clone, Debug, PartialEq)]
struct Wish {
    codecs: Vec<Codec>,
    height: u32,
    fps: u32,
    kbps: u32,
    fec: u32,
    audio: bool,
    mute: bool,
    /// Há controle físico no celular: o teclado de tela é o do PC.
    pad: bool,
    /// Tela do celular quando ele pede o ultrawide (beta).
    wide: Option<(u32, u32)>,
}

impl Wish {
    fn read(v: &Value) -> Self {
        let n = |k: &str, d: u64, lo: u64, hi: u64| v[k].as_u64().unwrap_or(d).clamp(lo, hi) as u32;
        let codecs: Vec<Codec> =
            v["codecs"].as_array().into_iter().flatten().filter_map(|c| Codec::parse(c.as_str()?)).collect();
        Self {
            codecs: if codecs.is_empty() { vec![Codec::H264] } else { codecs },
            height: n("height", 1080, 144, 4320),
            fps: n("fps", 60, 10, 240),
            kbps: n("kbps", 40_000, 500, 300_000),
            fec: n("fec", 10, 0, 30),
            audio: v["audio"].as_bool().unwrap_or(true),
            mute: v["mute"].as_bool().unwrap_or(false),
            pad: v["pad"].as_bool().unwrap_or(false),
            wide: v["wide"].as_bool().unwrap_or(false).then(|| {
                let side = |k: &str| v["screen"][k].as_u64().unwrap_or(0).min(16_384) as u32;
                (side("w"), side("h"))
            }),
        }
    }
}

/// Pedido do celular sobre o driver do monitor virtual.
pub enum DriverAsk {
    /// Instalar, ou reinstalar, oferecendo estas resoluções (largura, altura).
    Install(Vec<(u32, u32)>),
    Remove,
}

struct Live {
    stop: AtomicBool,
    paused: AtomicBool,
    /// Quando a pessoa saiu do app no celular (ms desde `born`); zero enquanto está nele.
    left: AtomicU64,
    /// O controle caiu e o celular ainda não deu prova de vida.
    down: AtomicBool,
    keys: Keys,
    out: Outbox,
    sock: UdpSocket,
    wish: Mutex<Wish>,
    /// Muda quando o pedido exige refazer a captura (não só o bitrate).
    rebuild: AtomicU32,
    idr: AtomicBool,
    /// O driver do monitor virtual mudou: vale tentar de novo.
    retry: AtomicBool,
    /// Última perda informada pelo celular, em décimos de %.
    loss: AtomicU32,
    /// Último atraso de rede informado pelo celular, em ms.
    late: AtomicU32,
    /// Quadros codificados ainda não enviados.
    queued: AtomicU32,
    /// Milissegundos desde `born` do último pacote do celular.
    heard: AtomicU64,
    born: Instant,
    screen: Mutex<windows::Win32::Foundation::RECT>,
    clock: AtomicU32,
    log: Log,
    watch: Watch,
}

impl Live {
    fn over(&self) -> bool {
        self.stop.load(Relaxed)
    }
    fn us(&self) -> u32 {
        self.born.elapsed().as_micros() as u32
    }
    fn ms(&self) -> u64 {
        self.born.elapsed().as_millis() as u64
    }
    fn at(&self, stage: Stage) {
        self.watch.enter(stage, self.ms());
    }
}

struct Shared {
    me: Arc<Ident>,
    status: Mutex<Status>,
    /// Janela do jogo; zero enquanto ele abre.
    window: AtomicIsize,
    title: Mutex<String>,
    live: Mutex<Option<Arc<Live>>>,
    /// Cada tentativa de conexão tem um número: a que a pessoa cancelou não muda mais nada.
    attempt: AtomicI64,
    wake: Waker,
    text_focus: AtomicBool,
    /// Jogo em primeiro plano como administrador: o que o celular manda não chega nele.
    admin: Mutex<Option<String>>,
    /// Jogo da biblioteca que está na imagem (id, título, plataforma): o celular escolhe o controle por ele.
    game: Mutex<Option<[String; 3]>>,
    /// O celular pediu para o PrismHub reabrir como administrador.
    elevate: AtomicBool,
    /// Instalar ou remover o driver do monitor virtual, a pedido do celular.
    driver: Mutex<Option<DriverAsk>>,
    /// Resolução que o driver instalado não ofereceu: entra na próxima instalação.
    missing: Mutex<Option<(u32, u32)>>,
    /// O celular encerrou pedindo para fechar o jogo que ele abriu.
    close_game: AtomicBool,
    seen: Box<dyn Fn(&str) -> Option<SocketAddr> + Send + Sync>,
    links: Mutex<Links>,
    /// `transmissao.log`.
    log: std::path::PathBuf,
    /// A sessão veio de um celular emparelhado; dentro, o jogo que ele escolheu.
    called: Mutex<Option<Option<String>>>,
    /// Chamada em andamento: o celular repete o pedido até a conexão chegar.
    dialing: Mutex<Option<String>>,
}

impl Shared {
    fn set(&self, s: Status) {
        let mut g = self.status.lock().unwrap();
        if *g != s {
            *g = s;
            drop(g);
            (self.wake)();
        }
    }
}

impl Shared {
    /// Só a sessão atual pode dizer que está no ar: a que acabou de ser parada ainda solta um quadro.
    fn on_air(&self, l: &Live, phone: &str) {
        let g = self.live.lock().unwrap();
        if g.as_ref().is_some_and(|x| std::ptr::eq(&**x, l)) {
            self.set(Status::On { phone: phone.to_owned(), live: true });
        }
    }
}

/// Ponto de entrada do app. Barato parado: uma thread estacionada.
pub struct Host {
    radar: Radar,
    sh: Arc<Shared>,
}

impl Host {
    pub fn new(id: String, name: String, wake: Waker, links: std::path::PathBuf) -> Self {
        let me = Arc::new(Ident { id, name });
        let log = links.with_file_name("transmissao.log");
        let links = Links::load(links);
        let radar = Radar::new(me.clone(), wake.clone());
        tell(&radar, &links);
        let seen = radar.finder();
        Self {
            radar,
            sh: Arc::new(Shared {
                me,
                status: Mutex::new(Status::Idle),
                window: AtomicIsize::new(0),
                title: Mutex::default(),
                live: Mutex::new(None),
                attempt: AtomicI64::new(0),
                wake,
                text_focus: AtomicBool::new(false),
                admin: Mutex::default(),
                game: Mutex::default(),
                elevate: AtomicBool::new(false),
                driver: Mutex::default(),
                missing: Mutex::default(),
                close_game: AtomicBool::new(false),
                seen,
                links: Mutex::new(links),
                log,
                called: Mutex::new(None),
                dialing: Mutex::new(None),
            }),
        }
    }

    /// Os celulares emparelhados, do mais recente ao mais antigo.
    pub fn links(&self) -> Vec<Link> {
        self.sh.links.lock().unwrap().all().to_vec()
    }

    /// Esquece o celular: a próxima conexão pede o código de novo. Se ele está no ar, encerra.
    pub fn forget(&self, id: &str) {
        let name = self.sh.links.lock().unwrap().get(id).map(|l| l.name);
        self.sh.links.lock().unwrap().forget(id);
        self.share_links();
        if matches!(self.status(), Status::On { phone, .. } if Some(&phone) == name.as_ref()) {
            self.stop();
        }
    }

    fn share_links(&self) {
        tell(&self.radar, &self.sh.links.lock().unwrap());
    }

    /// Uma vez por encerramento: o celular pediu para fechar o jogo.
    pub fn take_close(&self) -> bool {
        self.sh.close_game.swap(false, Relaxed)
    }

    /// Celular emparelhado pedindo conexão agora.
    pub fn caller(&self) -> Option<Phone> {
        let links = self.sh.links.lock().unwrap();
        if links.all().is_empty() {
            return None;
        }
        let dialing = self.sh.dialing.lock().unwrap().is_some();
        self.radar.phones().into_iter().find(|p| !dialing && p.call && links.get(&p.id).is_some())
    }

    /// Atende o celular: manda a biblioteca ou começa a transmitir, conforme o que ele pedir.
    /// `playing` é o título do jogo aberto, para quando o celular só quer entrar nele.
    pub fn answer(&self, phone: Phone, playing: String, catalog: Catalog) {
        let Some(link) = self.sh.links.lock().unwrap().get(&phone.id) else { return };
        {
            let mut d = self.sh.dialing.lock().unwrap();
            if d.is_some() {
                return;
            }
            *d = Some(phone.id.clone());
        }
        let sh = self.sh.clone();
        std::thread::spawn(move || {
            let free = || *sh.dialing.lock().unwrap() = None;
            let Ok((mut tcp, keys)) = net::call(&sh.me, &phone, &link) else {
                // Pausa para um celular que já esqueceu este PC não ser discado sem parar.
                std::thread::sleep(Duration::from_secs(2));
                return free();
            };
            let mut last = 0u64;
            let Ok(first) = net::read_control(&mut tcp, &keys.control_up, &mut last) else { return free() };
            sh.links.lock().unwrap().keep(Link { last: links::now(), ip: ipv4(phone.addr), ..link });
            match first["t"].as_str() {
                Some("library") => {
                    let _ = send_library(&mut tcp, &keys, &first, catalog());
                    (sh.wake)();
                    free();
                }
                Some("client") => {
                    // O mesmo celular pedindo de novo troca a sessão; outro celular espera a vez.
                    let other = matches!(&*sh.status.lock().unwrap(), Status::On { phone: p, .. } if *p != phone.name);
                    if other {
                        let out = Outbox::new(&tcp, keys.control_down.clone());
                        out.send(json!({"t": "state", "s": "ended", "why": "O PC já está transmitindo para outro celular."}));
                        return free();
                    }
                    let asked = first["game"].as_str().map(str::to_owned);
                    let title = asked.as_ref().and_then(|id| catalog().into_iter().find(|i| &i.id == id)).map_or(playing, |i| i.title);
                    let attempt = sh.attempt.fetch_add(1, Relaxed) + 1;
                    if let Some(l) = sh.live.lock().unwrap().take() {
                        l.out.send(json!({"t": "bye"}));
                        l.stop.store(true, Relaxed);
                        l.out.close();
                    }
                    *sh.title.lock().unwrap() = title;
                    sh.window.store(0, Relaxed);
                    *sh.called.lock().unwrap() = Some(asked);
                    sh.set(Status::Idle);
                    free();
                    run(sh, attempt, phone, tcp, keys, first, last);
                }
                _ => free(),
            }
        });
    }

    /// Depois de `Status::On`: `Some` se a sessão veio de um celular emparelhado.
    pub fn take_called(&self) -> Option<Option<String>> {
        self.sh.called.lock().unwrap().take()
    }

    /// O que os celulares veem. `asking`: o popup do código está aberto.
    pub fn announce(&self, offer: Option<Offer>, asking: bool) {
        // Um código digitado agora emparelha em outra thread: a lista vai junto a cada anúncio.
        self.share_links();
        self.radar.announce(offer, asking);
    }

    pub fn phones(&self) -> Vec<Phone> {
        self.radar.phones()
    }

    pub fn status(&self) -> Status {
        self.sh.status.lock().unwrap().clone()
    }

    pub fn streaming(&self) -> bool {
        matches!(self.status(), Status::On { .. })
    }

    /// Há alguém olhando no celular: fora do app ou sem conexão, o PC não fica coberto.
    pub fn watching(&self) -> bool {
        self.sh.live.lock().unwrap().as_ref().is_some_and(|l| l.left.load(Relaxed) == 0 && !l.down.load(Relaxed))
    }

    /// Janela a transmitir. Nula mostra "abrindo" no celular.
    pub fn set_window(&self, hwnd: isize) {
        self.sh.window.store(hwnd, Relaxed);
    }

    /// O celular conectado tem controle físico.
    pub fn phone_has_pad(&self) -> bool {
        self.sh.live.lock().unwrap().as_ref().is_some_and(|l| l.wish.lock().unwrap().pad)
    }

    /// Um campo de texto ganhou ou perdeu o foco no PC.
    pub fn text_focus(&self, on: bool) {
        if self.sh.text_focus.swap(on, Relaxed) != on {
            if let Some(l) = &*self.sh.live.lock().unwrap() {
                l.out.send(json!({"t": "text", "on": on}));
            }
        }
    }

    /// Jogo da biblioteca na imagem: id, título e chave da plataforma.
    pub fn showing(&self, game: Option<[&str; 3]>) {
        let mut now = self.sh.game.lock().unwrap();
        if now.as_ref().map(|g| g.each_ref().map(String::as_str)) == game {
            return;
        }
        *now = game.map(|g| g.map(str::to_owned));
        if let Some(l) = &*self.sh.live.lock().unwrap() {
            l.out.send(game_message(game));
        }
    }

    /// Uma vez por pedido do celular: instalar ou remover o monitor virtual.
    pub fn take_driver(&self) -> Option<DriverAsk> {
        self.sh.driver.lock().unwrap().take()
    }

    /// Andamento desse pedido: "downloading", "waiting", "done", "refused" ou "failed".
    pub fn driver_report(&self, step: &str, why: &str) {
        if let Some(l) = &*self.sh.live.lock().unwrap() {
            let vdd = (step == "done").then(vdriver::state);
            l.out.send(json!({"t": "vdd", "s": step, "why": why, "vdd": vdd}));
            if step == "done" {
                l.retry.store(true, Relaxed);
                l.rebuild.fetch_add(1, Relaxed);
            }
        }
    }

    /// `blocked`: o título do jogo elevado que está na frente, se houver.
    pub fn admin_block(&self, blocked: Option<&str>) {
        let mut now = self.sh.admin.lock().unwrap();
        if now.as_deref() == blocked {
            return;
        }
        *now = blocked.map(str::to_owned);
        if let Some(l) = &*self.sh.live.lock().unwrap() {
            l.out.send(admin_message(blocked, false));
        }
    }

    /// Uma vez por pedido do celular.
    pub fn take_elevate(&self) -> bool {
        self.sh.elevate.swap(false, Relaxed)
    }

    /// O Windows recusou a permissão: o celular volta a oferecer.
    pub fn elevate_refused(&self) {
        let now = self.sh.admin.lock().unwrap();
        if let Some(l) = &*self.sh.live.lock().unwrap() {
            l.out.send(admin_message(now.as_deref(), true));
        }
    }

    /// Este processo vai dar lugar ao elevado: o celular encerra e pede a transmissão de novo.
    pub fn restarting(&self) {
        if let Some(l) = &*self.sh.live.lock().unwrap() {
            l.out.send(json!({"t": "restart"}));
        }
        self.stop();
    }

    pub fn clear_failure(&self) {
        if matches!(self.status(), Status::Failed(_)) {
            self.sh.set(Status::Idle);
        }
    }

    /// Tenta o código, ao mesmo tempo, com todos os celulares que mostram um.
    pub fn connect(&self, code: &str, title: &str) {
        if matches!(self.status(), Status::On { .. } | Status::Pairing) {
            return;
        }
        *self.sh.title.lock().unwrap() = title.to_owned();
        let all = self.radar.phones();
        let waiting: Vec<Phone> = all.iter().filter(|p| p.waiting).cloned().collect();
        if waiting.is_empty() {
            self.sh.set(Status::Failed(if all.is_empty() { Failure::NoPhone } else { Failure::NoCode }));
            return;
        }
        // A janela da sessão anterior não vale para esta: o app informa a nova ao ver `On`.
        self.sh.window.store(0, Relaxed);
        let me = self.sh.attempt.fetch_add(1, Relaxed) + 1;
        self.sh.set(Status::Pairing);
        let (sh, code) = (self.sh.clone(), code.to_owned());
        std::thread::spawn(move || {
            let (tx, rx) = mpsc::channel();
            for p in waiting {
                let (tx, sh, code) = (tx.clone(), sh.clone(), code.clone());
                std::thread::spawn(move || {
                    let r = net::pair(&sh.me, &p, &code);
                    let _ = tx.send((p, r));
                });
            }
            drop(tx);
            let mut fail = Failure::WrongCode;
            for (p, r) in rx {
                if sh.attempt.load(Relaxed) != me {
                    return;
                }
                match r {
                    Ok((mut s, k, key)) => {
                        sh.links.lock().unwrap().keep(Link { id: p.id.clone(), name: p.name.clone(), key, last: links::now(), ip: ipv4(p.addr) });
                        let mut last = 0;
                        return match net::read_control(&mut s, &k.control_up, &mut last) {
                            Ok(first) if first["t"] == "client" => run(sh, me, p, s, k, first, last),
                            _ => sh.set(Status::Failed(Failure::Network)),
                        };
                    }
                    Err(PairError::Network) => fail = Failure::Network,
                    Err(PairError::WrongCode) => {}
                }
            }
            sh.set(Status::Failed(fail));
        });
    }

    pub fn stop(&self) {
        self.sh.attempt.fetch_add(1, Relaxed);
        if let Some(l) = self.sh.live.lock().unwrap().take() {
            l.out.send(json!({"t": "bye"}));
            l.stop.store(true, Relaxed);
            l.out.close();
        }
        self.sh.set(Status::Idle);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

fn tell(radar: &Radar, links: &Links) {
    radar.knows(links.all().iter().map(|l| l.id.clone()).collect(), links.all().iter().filter_map(|l| l.ip).collect());
}

fn ipv4(a: SocketAddr) -> Option<std::net::Ipv4Addr> {
    match a.ip() {
        std::net::IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
}

/// Envia a lista e, depois dela, as capas que o celular ainda não tem.
fn send_library(tcp: &mut std::net::TcpStream, keys: &Keys, ask: &Value, items: Vec<Item>) -> std::io::Result<()> {
    let have: std::collections::HashSet<&str> = ask["have"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let hash = |a: &Vec<u8>| crate::crypto::hex(&net::art_hash(a));
    let arts: Vec<Option<Vec<u8>>> = items.iter().map(|i| (i.art)()).collect();
    let games: Vec<Value> = items.iter().zip(&arts).map(|(i, a)| json!({"id": i.id, "title": i.title, "art": a.as_ref().map(hash)})).collect();
    let out = Outbox::new(tcp, keys.control_down.clone());
    out.send(json!({"t": "library", "games": games}));
    for art in arts.iter().flatten() {
        if !have.contains(hash(art).as_str()) {
            net::write_art(tcp, art)?;
        }
    }
    out.send(json!({"t": "end"}));
    Ok(())
}

fn run(sh: Arc<Shared>, attempt: i64, phone: Phone, mut tcp: std::net::TcpStream, keys: Keys, first: Value, mut last: u64) {
    let udp = first["udp"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(0);
    let peer = SocketAddr::new(phone.addr.ip(), udp);
    let Ok(sock) = open_udp(peer) else { return sh.set(Status::Failed(Failure::Network)) };
    let live = Arc::new(Live {
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        left: AtomicU64::new(0),
        down: AtomicBool::new(false),
        out: Outbox::new(&tcp, keys.control_down.clone()),
        keys,
        sock,
        wish: Mutex::new(Wish::read(&first)),
        rebuild: AtomicU32::new(0),
        idr: AtomicBool::new(true),
        retry: AtomicBool::new(false),
        loss: AtomicU32::new(0),
        late: AtomicU32::new(0),
        queued: AtomicU32::new(0),
        heard: AtomicU64::new(0),
        born: Instant::now(),
        screen: Mutex::default(),
        clock: AtomicU32::new(1),
        log: Log::open(sh.log.clone()),
        watch: Watch::default(),
    });
    live.log.line(&format!("--- sessão com {}", phone.name));
    {
        let mut g = sh.live.lock().unwrap();
        if sh.attempt.load(Relaxed) != attempt {
            return;
        }
        *g = Some(live.clone());
    }
    sh.set(Status::On { phone: phone.name.clone(), live: false });
    if sh.text_focus.load(Relaxed) {
        live.out.send(json!({"t": "text", "on": true}));
    }
    sh.elevate.store(false, Relaxed);
    if let Some(title) = sh.admin.lock().unwrap().as_deref() {
        live.out.send(admin_message(Some(title), false));
    }
    if let Some(g) = sh.game.lock().unwrap().as_ref() {
        live.out.send(game_message(Some(g.each_ref().map(String::as_str))));
    }

    let (tx, rx) = mpsc::channel::<Job>();
    let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| {
        std::thread::Builder::new().name(name.into()).spawn(f).unwrap()
    };
    sh.close_game.store(false, Relaxed);
    let (l, tx2, s) = (live.clone(), tx.clone(), sh.clone());
    let hear = spawn("stream-in", Box::new(move || listen(l, tx2, &s.close_game, &s.wake)));
    let l = live.clone();
    let send = spawn("stream-out", Box::new(move || deliver(l, rx)));
    let l = live.clone();
    let sound = spawn("stream-som", Box::new(move || sound(l)));
    let (l, s, name) = (live.clone(), sh.clone(), phone.name.clone());
    let video = spawn("stream-video", Box::new(move || {
        if let Err(e) = film(&s, &l, &tx, &name) {
            l.out.send(json!({"t": "state", "s": "ended", "why": e}));
            if s.attempt.load(Relaxed) == attempt {
                s.set(Status::Failed(Failure::Other(e)));
            }
            l.stop.store(true, Relaxed);
            l.out.close();
        }
    }));

    // Esta thread segue como a leitora do controle, inclusive reconectando.
    let _ = tcp.set_read_timeout(None);
    // Desde quando o controle está fora, e quando voltou pela última vez.
    let mut lost = None::<Instant>;
    let mut resumed = Instant::now();
    while !live.over() {
        let read = net::read_control(&mut tcp, &live.keys.control_up, &mut last);
        if read.is_ok() {
            lost = None;
            live.down.store(false, Relaxed);
        }
        match read {
            Ok(v) => match v["t"].as_str() {
                Some("config") => reconfigure(&live, Wish::read(&v)),
                Some("pause") => {
                    live.paused.store(true, Relaxed);
                    // Sem `left` é o editor de controles: a pessoa continua no app.
                    let left = if v["left"] == true { live.ms().max(1) } else { 0 };
                    live.left.store(left, Relaxed);
                    (sh.wake)();
                }
                Some("resume") => {
                    live.paused.store(false, Relaxed);
                    live.left.store(0, Relaxed);
                    live.idr.store(true, Relaxed);
                }
                Some("bye") => {
                    if v["close"] == true {
                        sh.close_game.store(true, Relaxed);
                        (sh.wake)();
                    }
                    break;
                }
                Some("elevate") => {
                    sh.elevate.store(true, Relaxed);
                    (sh.wake)();
                }
                Some("vdd") => {
                    let ask = if v["do"] == "remove" {
                        DriverAsk::Remove
                    } else {
                        let side = |k: &str| v["screen"][k].as_u64().unwrap_or(0).min(16_384) as u32;
                        let (w, h) = (side("w"), side("h"));
                        let mut modes = wide::modes((w.max(h), w.min(h)));
                        modes.extend(sh.missing.lock().unwrap().filter(|m| !modes.contains(m)));
                        DriverAsk::Install(modes)
                    };
                    *sh.driver.lock().unwrap() = Some(ask);
                    (sh.wake)();
                }
                Some("stats") => {
                    live.late.store(v["rede_ms"].as_u64().unwrap_or(0).min(10_000) as u32, Relaxed);
                    live.log.line(&format!("fone {v}"));
                }
                _ => {}
            },
            Err(_) if live.over() => break,
            Err(e) => {
                live.log.line(&format!("conexão de controle caiu: {e}"));
                live.down.store(true, Relaxed);
                live.out.replace(None);
                (sh.wake)();
                // Celular que já encerrou atende e desliga na hora: só uma volta que durou zera o prazo,
                // senão ele seria discado para sempre.
                if resumed.elapsed() > SETTLED {
                    lost = None;
                }
                let gone = *lost.get_or_insert_with(Instant::now);
                let back = loop {
                    if live.over() || gone.elapsed() > AWAY {
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    // O celular pode ter voltado ao Wi-Fi com outro IP.
                    let addr = (sh.seen)(&phone.id).unwrap_or(phone.addr);
                    if let Ok(s) = net::resume(addr, live.keys.session) {
                        let _ = live.sock.connect(SocketAddr::new(addr.ip(), udp));
                        break Some(s);
                    }
                };
                let Some(s) = back else { break };
                resumed = Instant::now();
                tcp = s;
                let _ = tcp.set_read_timeout(None);
                live.out.replace(Some(&tcp));
                live.rebuild.fetch_add(1, Relaxed);
            }
        }
    }
    live.stop.store(true, Relaxed);
    live.out.close();
    for t in [send, hear, sound] {
        let _ = t.join();
    }
    // A de vídeo pode estar presa numa chamada ao driver: a sessão não espera por ela para acabar.
    let until = Instant::now() + Duration::from_secs(1);
    while !video.is_finished() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    if video.is_finished() {
        let _ = video.join();
    }
    let mut g = sh.live.lock().unwrap();
    if g.as_ref().is_some_and(|l| Arc::ptr_eq(l, &live)) {
        *g = None;
        drop(g);
        if !matches!(*sh.status.lock().unwrap(), Status::Failed(_)) {
            sh.status.lock().map(|mut s| *s = Status::Idle).ok();
        }
        (sh.wake)();
    }
}

fn reconfigure(l: &Live, new: Wish) {
    let mut w = l.wish.lock().unwrap();
    // Bitrate, paridade e som mudam andando. O resto pede captura e codificador novos.
    if (w.height, w.fps, &w.codecs, w.wide) != (new.height, new.fps, &new.codecs, new.wide) {
        l.rebuild.fetch_add(1, Relaxed);
    }
    *w = new;
}

fn open_udp(peer: SocketAddr) -> std::io::Result<UdpSocket> {
    let s = socket2::Socket::new(socket2::Domain::for_address(peer), socket2::Type::DGRAM, None)?;
    let any: SocketAddr = if peer.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }.parse().unwrap();
    s.bind(&any.into())?;
    let _ = s.set_send_buffer_size(4 << 20);
    let _ = s.set_recv_buffer_size(1 << 20);
    s.connect(&peer.into())?;
    let s: UdpSocket = s.into();
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    Ok(s)
}

/// Deixa o Windows cortar um envio grande em pacotes de `PACKET` bytes (USO). Falso em sistema antigo.
fn enable_segmentation(s: &UdpSocket) -> bool {
    use windows::Win32::Networking::WinSock::{setsockopt, IPPROTO_UDP, SOCKET};
    const UDP_SEND_MSG_SIZE: i32 = 2;
    let v = (wire::PACKET as u32).to_ne_bytes();
    unsafe { setsockopt(SOCKET(s.as_raw_socket() as usize), IPPROTO_UDP.0, UDP_SEND_MSG_SIZE, Some(&v)) == 0 }
}

enum Job {
    Video { data: Vec<u8>, key: bool, stamp: u32, at: Instant, fec: u32, gap: Duration },
    Resend(Vec<(u32, u16)>),
}

/// Prioridade de jogo no agendador do Windows enquanto a thread viver.
fn boost(critical: bool) {
    use windows::core::w;
    use windows::Win32::System::Threading::*;
    unsafe {
        let mut i = 0;
        if let Ok(h) = AvSetMmThreadCharacteristicsW(w!("Games"), &mut i) {
            let _ = AvSetMmThreadPriority(h, if critical { AVRT_PRIORITY_CRITICAL } else { AVRT_PRIORITY_HIGH });
        }
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// Põe o processo na frente do jogo na fila da placa de vídeo enquanto transmite: com a placa ocupada, a
/// captura e a codificação deixam de esperar a vez atrás dele. O trabalho por quadro é pequeno, então o
/// jogo quase não sente.
///
/// Numa NVIDIA para na classe alta: na de tempo real o driver tem uma falha em que o NVENC trava sem volta
/// (ou o próprio driver cai), mais comum com o agendamento de GPU por hardware, jogo em DirectX 12 ou a
/// memória de vídeo quase cheia. A imagem congela no celular e o PC pode travar junto. O Sunshine faz o
/// mesmo (`src/platform/windows/display_base.cpp`).
struct GpuFirst {
    class: i32,
}

#[link(name = "gdi32")]
extern "system" {
    fn D3DKMTSetProcessSchedulingPriorityClass(process: windows::Win32::Foundation::HANDLE, class: i32) -> i32;
}

impl GpuFirst {
    const NORMAL: i32 = 2;
    const HIGH: i32 = 4;
    const REALTIME: i32 = 5;
    const NVIDIA: u32 = 0x10DE;

    fn set(class: i32) -> bool {
        unsafe { D3DKMTSetProcessSchedulingPriorityClass(windows::Win32::System::Threading::GetCurrentProcess(), class) == 0 }
    }

    /// `dev` é a placa que captura e codifica.
    fn new(dev: &ID3D11Device) -> Self {
        let vendor = dev.cast::<IDXGIDevice>().and_then(|d| unsafe { d.GetAdapter()?.GetDesc() }).map(|d| d.VendorId);
        // Placa que não se identifica conta como NVIDIA: errar para a alta custa pouco, para a outra trava.
        let safe = vendor.map_or(true, |v| v == Self::NVIDIA);
        // Onde o Windows recusar a de tempo real, fica a alta.
        let class = if !safe && Self::set(Self::REALTIME) {
            Self::REALTIME
        } else if Self::set(Self::HIGH) {
            Self::HIGH
        } else {
            Self::NORMAL
        };
        Self { class }
    }

    fn name(&self) -> &'static str {
        match self.class {
            Self::REALTIME => "tempo real",
            Self::HIGH => "alta",
            _ => "normal (o Windows recusou subir)",
        }
    }
}

impl Drop for GpuFirst {
    fn drop(&mut self) {
        Self::set(Self::NORMAL);
    }
}

/// Sem jogo reconhecido, `id` vai vazio.
fn game_message(game: Option<[&str; 3]>) -> Value {
    let [id, title, platform] = game.unwrap_or_default();
    json!({"t": "game", "id": id, "title": title, "platform": platform})
}

fn admin_message(blocked: Option<&str>, refused: bool) -> Value {
    json!({"t": "admin", "on": blocked.is_some(), "game": blocked.unwrap_or_default(), "refused": refused})
}

/// Quanto se espera por um celular que sumiu ou saiu do app (o mesmo minuto do Android).
const AWAY: Duration = Duration::from_secs(60);
/// Conexão de volta que durou isto voltou de verdade.
const SETTLED: Duration = Duration::from_secs(5);

/// Vídeo parado há mais que isto não volta sozinho.
const GIVE_UP_MS: u64 = 8_000;

/// Um vídeo por vez no processo.
static SCREEN: Mutex<()> = Mutex::new(());

/// O monitor virtual do ultrawide (beta) enquanto a sessão dura.
struct Virtual {
    mark: std::path::PathBuf,
    screen: Option<Screen>,
    /// O monitor do PC como era antes de o virtual entrar.
    physical: Option<capture::Monitor>,
    /// Último pedido que não deu certo: não se tenta de novo até ele mudar.
    failed: Option<[u32; 3]>,
    hz: u32,
    /// O driver instalado por aqui não tem a resolução pedida.
    missing: Option<(u32, u32)>,
}

impl Virtual {
    fn new(mark: std::path::PathBuf) -> Self {
        Self { mark, screen: None, physical: None, failed: None, hz: 0, missing: None }
    }

    fn follow(&mut self, wish: &Wish, hwnd: isize, log: &Log) {
        let Some(phone) = wish.wide else {
            (self.screen, self.failed, self.missing) = (None, None, None);
            return;
        };
        if self.screen.is_none() {
            self.physical = capture::describe(capture::monitor_of(HWND(hwnd as *mut _)));
        }
        let Some(pc) = &self.physical else { return };
        let (w, h) = ((pc.rect.right - pc.rect.left).max(2) as u32, (pc.rect.bottom - pc.rect.top).max(2) as u32);
        let height = wish.height.min(h) & !1;
        let Some(width) = wide::width(height, phone, (w, h)) else {
            (self.screen, self.missing) = (None, None);
            return;
        };
        let hz = wide::rate(wish.fps.min(pc.hz), pc.hz);
        let want = [width, height, hz];
        if self.screen.as_ref().is_some_and(|s| s.size == [width, height] && self.hz == hz) || self.failed == Some(want) {
            return;
        }
        // Um monitor por vez: o anterior sai antes.
        self.screen = None;
        match Screen::open(width, height, hz, self.mark.clone()) {
            Ok(s) => {
                log.line(&format!("ultrawide: monitor virtual {width}x{height} a {hz} Hz"));
                (self.screen, self.hz, self.failed, self.missing) = (Some(s), hz, None, None);
            }
            Err(e) => {
                log.line(&format!("ultrawide indisponível: {}", e.why));
                self.missing = (e.no_mode && vdriver::state() == "ours").then_some((width, height));
                self.failed = Some(want);
            }
        }
    }
}

/// Captura e codifica até a sessão acabar.
fn film(sh: &Shared, l: &Live, tx: &mpsc::Sender<Job>, phone: &str) -> Result<(), String> {
    boost(true);
    // A sessão que esta substitui pode ainda estar saindo, e o Windows recusa duas capturas da mesma tela
    // no processo. A trava também deixa a prioridade na placa com um dono só.
    l.at(Stage::Turn);
    let waited = Instant::now();
    let _screen = loop {
        match SCREEN.try_lock() {
            Ok(g) => break g,
            Err(TryLockError::Poisoned(p)) => break p.into_inner(),
            Err(TryLockError::WouldBlock) if l.over() => return Ok(()),
            Err(TryLockError::WouldBlock) if waited.elapsed() > Duration::from_secs(5) => {
                return Err("A captura anterior travou. Feche e abra o PrismHub no PC.".into());
            }
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let told = std::cell::Cell::new("");
    let say = |s: &'static str| {
        if told.get() != s {
            told.set(s);
            l.out.send(json!({"t": "state", "s": s}));
        }
    };
    let mut trouble = None::<Instant>;
    let mut adapt = Adapt::default();
    let mut sampled = Instant::now();
    let mut blocked = Duration::ZERO;
    let mut virt = Virtual::new(sh.log.with_file_name("tela-virtual.txt"));
    while !l.over() {
        // Sem celular do outro lado, nem captura nem monitor virtual são refeitos.
        if l.down.load(Relaxed) {
            l.at(Stage::Idle);
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        let hwnd = sh.window.load(Relaxed);
        let wish = l.wish.lock().unwrap().clone();
        // Antes de o jogo abrir: com o monitor virtual já principal, ele nasce lá.
        if l.retry.swap(false, Relaxed) {
            virt.failed = None;
        }
        // Ligar o monitor virtual leva segundos: não conta como vídeo travado.
        l.at(Stage::Idle);
        virt.follow(&wish, hwnd, &l.log);
        *sh.missing.lock().unwrap() = virt.missing;
        if hwnd == 0 {
            l.at(Stage::Idle);
            say("launching");
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        let gen = l.rebuild.load(Relaxed);
        let brought = virt.screen.as_mut().is_some_and(|s| s.bring(hwnd));
        let mon = capture::monitor_of(HWND(hwnd as *mut _));
        l.at(Stage::OpenCapture);
        let mut cap = match Capture::new(mon, wish.height) {
            Ok(c) => c,
            Err(Lost::Fatal(e)) => return Err(format!("Não deu para capturar a tela: {e}")),
            Err(Lost::Again) => {
                let since = *trouble.get_or_insert_with(Instant::now);
                l.at(Stage::Idle);
                if since.elapsed() > Duration::from_secs(1) {
                    say("paused");
                }
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
        };
        // Antes de abrir o codificador, e pela placa desta captura: trocar de monitor pode trocar de placa.
        let priority = GpuFirst::new(&cap.dev);
        l.log.line(&format!("prioridade na placa: {}", priority.name()));
        let fps = wish.fps.min(cap.monitor.hz);
        let start_kbps = adapt.kbps(wish.kbps);
        l.at(Stage::OpenEncoder);
        let (mut enc, codec) = Encoder::open(&cap, &wish.codecs, fps, start_kbps)?;
        l.log.line(&format!("captura {}x{} {} por {} a {fps} fps, monitor {} Hz", cap.out[0], cap.out[1], codec.name(), enc.name(), cap.monitor.hz));
        let mut meter = Meter::default();
        let r = cap.monitor.rect;
        *l.screen.lock().unwrap() = r;
        // Com o monitor virtual, o celular continua sabendo do monitor de verdade.
        let physical = virt.physical.as_ref().filter(|_| brought).unwrap_or(&cap.monitor);
        let mh = (physical.rect.bottom - physical.rect.top) as u32;
        let mut limits = Vec::new();
        if wish.height > mh {
            limits.push("height");
        }
        if wish.fps > fps {
            limits.push("fps");
        }
        // Tela que não é mais larga que o monitor não perde nada sem o virtual.
        let size = |m: &capture::Monitor| ((m.rect.right - m.rect.left).max(0) as u32, (m.rect.bottom - m.rect.top).max(0) as u32);
        if !brought && wish.wide.is_some_and(|phone| wide::width(cap.out[1], phone, size(physical)).is_some()) {
            limits.push("wide");
        }
        l.out.send(json!({"t": "stream", "codec": codec.name(), "w": cap.out[0], "h": cap.out[1], "fps": fps,
            "kbps": wish.kbps, "title": *sh.title.lock().unwrap(), "pad": input::has_pad_driver(), "ds4": true, "limits": limits,
            "monitor": physical.json(), "vdd": if virt.missing.is_some() { "stale" } else { vdriver::state() }}));
        told.set("");

        let gap = Duration::from_secs_f64(1.0 / fps as f64);
        let tick = Duration::from_secs_f64(1.0 / cap.monitor.hz as f64);
        // Fps que divide os hertz do monitor (60 em 120): trava na fase dele em vez de escorregar.
        let ratio = gap.as_secs_f64() / tick.as_secs_f64();
        let locked = (ratio - ratio.round()).abs() < 0.05;
        let mut ideal = Instant::now();
        let mut moved = Instant::now();
        let mut sent = Instant::now();
        let mut kbps = start_kbps;
        let mut checked = Instant::now();
        l.idr.store(true, Relaxed);
        loop {
            if l.over() || l.rebuild.load(Relaxed) != gen {
                break;
            }
            if l.paused.load(Relaxed) || l.down.load(Relaxed) {
                l.at(Stage::Idle);
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            // Rede ou envio atrasado: perde-se o quadro, não se acumula atraso.
            if l.queued.load(Relaxed) > 1 {
                l.watch.stay(Stage::Send, l.ms());
                meter.busy();
                let held = Instant::now();
                std::thread::sleep(Duration::from_micros(300));
                blocked += held.elapsed();
                continue;
            }
            let still = moved.elapsed() > Duration::from_millis(500);
            l.at(Stage::Capture);
            let changed = match cap.wait(ideal - tick / 2, if still { gap.max(Duration::from_millis(16)) } else { gap }) {
                Ok(c) => c,
                Err(Lost::Again) => {
                    l.log.line("captura perdida: refazendo");
                    trouble = Some(Instant::now());
                    break;
                }
                Err(Lost::Fatal(e)) => return Err(format!("A captura parou: {e}")),
            };
            let now = Instant::now();
            if changed {
                moved = now;
            } else if still && sent.elapsed() < Duration::from_millis(100) && !l.idr.load(Relaxed) {
                continue;
            }
            ideal = if locked || now > ideal + gap { now + gap } else { ideal + gap };
            if checked.elapsed() > Duration::from_secs(1) {
                checked = now;
                let h = sh.window.load(Relaxed);
                if h != 0 && capture::monitor_of(HWND(h as *mut _)) != mon {
                    break;
                }
            }
            let (want, fec) = {
                let w = l.wish.lock().unwrap();
                let window = sampled.elapsed();
                if window >= Duration::from_secs(1) {
                    sampled = Instant::now();
                    let waiting = (std::mem::take(&mut blocked).as_secs_f64() / window.as_secs_f64() * 1000.0) as u32;
                    // Vale também para o número fixo: acima do que a rede leva, os quadros não chegam
                    // inteiros, o celular só pede quadros completos e a imagem congela.
                    let seen = adapt::pressure(l.loss.load(Relaxed) as u16, waiting, l.late.load(Relaxed));
                    adapt.second(seen, w.kbps);
                }
                (adapt.kbps(w.kbps), w.fec)
            };
            if want != kbps {
                kbps = want;
                if let Err(e) = enc.set_bitrate(kbps) {
                    if !enc.fall_back() {
                        return Err(e);
                    }
                    l.log.line(&format!("{e}: passando ao codificador do Windows"));
                    trouble = Some(Instant::now());
                    break;
                }
                if std::env::var_os("PRISM_TRACE").is_some() {
                    eprintln!("[stream] bitrate {kbps} kbps");
                }
            }
            let idr = l.idr.swap(false, Relaxed);
            let stamp = l.us();
            meter.flush(&l.log, &mut cap.presents, kbps);
            let began = Instant::now();
            l.at(Stage::Convert);
            match cap.convert() {
                Ok(()) => {}
                Err(Lost::Again) => {
                    l.log.line("conversão perdida: refazendo");
                    trouble = Some(Instant::now());
                    break;
                }
                Err(Lost::Fatal(e)) => return Err(format!("A conversão da imagem falhou: {e}")),
            }
            let mut data = Vec::with_capacity(kbps as usize * 1000 / 8 / fps as usize * 2 + 64);
            let converted = began.elapsed();
            l.at(Stage::Encode);
            let mut key = match enc.encode(idr, &mut data) {
                Ok(k) => k,
                Err(e) if enc.fall_back() => {
                    l.log.line(&format!("{e}: passando ao codificador do Windows"));
                    trouble = Some(Instant::now());
                    break;
                }
                Err(e) => return Err(e),
            };
            if data.is_empty() {
                continue;
            }
            meter.sent(converted, began.elapsed() - converted);
            sent = now;
            loop {
                l.queued.fetch_add(1, Relaxed);
                if tx.send(Job::Video { data, key, stamp, at: now, fec, gap }).is_err() {
                    return Ok(());
                }
                // Codificador do Windows que atrasou: manda o que sobrou em vez de ficar um quadro atrás.
                data = Vec::new();
                match enc.take(&mut data) {
                    Some(k) => key = k,
                    None => break,
                }
            }
            trouble = None;
            say("live");
            sh.on_air(l, phone);
        }
    }
    Ok(())
}

/// Cifra, protege, envia no ritmo certo e atende pedidos de reenvio.
fn deliver(l: Arc<Live>, rx: mpsc::Receiver<Job>) {
    boost(true);
    let seg = enable_segmentation(&l.sock);
    let batch = if seg { 32 } else { 1 };
    let mut past: VecDeque<Frame> = VecDeque::new();
    let mut spare: Vec<Vec<u8>> = Vec::new();
    let (mut id, mut seq) = (0u32, 0u16);
    let mut keep = Instant::now() - Duration::from_secs(1);
    let mut plain = Vec::new();
    while !l.over() {
        if keep.elapsed() > Duration::from_millis(500) {
            keep = Instant::now();
            plain.clear();
            plain.extend([wire::T_KEEP, 0]);
            plain.extend(l.keys.session.to_be_bytes());
            let _ = l.sock.send(&plain);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Job::Video { mut data, key, stamp, at, fec, gap }) => {
                id += 1;
                let m = FrameMeta { session: l.keys.session, id, key, stamp_us: stamp, fec_percent: fec };
                let mut f = Frame::build(&mut data, &m, &l.keys.media, spare.pop().unwrap_or_default());
                f.stamp(&mut seq, (at.elapsed().as_micros() / 100).min(65535) as u16);
                let start = Instant::now();
                let size = wire::PACKET * batch;
                // Primeiros 64 pacotes de uma vez; o resto a 800 Mbps, sem passar de um quarto do quadro.
                let total = f.buf.len() as f64;
                let rate = (total * 8.0 / 800e6).min(gap.as_secs_f64() / 4.0) / total;
                for (i, c) in f.buf.chunks(size).enumerate() {
                    let off = i * size;
                    if off >= wire::PACKET * 64 {
                        let due = start + Duration::from_secs_f64(rate * (off - wire::PACKET * 64) as f64);
                        // Os prazos são absolutos: um `sleep` que passa do ponto é compensado no lote seguinte.
                        std::thread::sleep(due.saturating_duration_since(Instant::now()));
                    }
                    let _ = l.sock.send(c);
                }
                l.queued.fetch_sub(1, Relaxed);
                past.push_back(f);
                while past.len() > 1 && past[0].born.elapsed() > Duration::from_millis(200) {
                    if let Some(f) = past.pop_front() {
                        if spare.len() < 4 {
                            spare.push(f.buf);
                        }
                    }
                }
            }
            Ok(Job::Resend(v)) => {
                for (frame, shard) in v {
                    let Some(f) = past.iter_mut().rev().find(|f| f.id == frame) else { continue };
                    let all = 0..f.count() as u16;
                    for i in if shard == wire::WHOLE { all } else { shard..shard + 1 } {
                        if let Some(p) = f.packet(i, &mut seq) {
                            let _ = l.sock.send(p);
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Recebe comandos e retorno do celular.
fn listen(l: Arc<Live>, tx: mpsc::Sender<Job>, close: &AtomicBool, wake: &Waker) {
    boost(false);
    let me = l.clone();
    // O driver avisa mesmo sem mudança.
    let felt = Mutex::new([(0u8, 0u8); 4]);
    let mut inj = Injector::new(Arc::new(move |pad, low, high| {
        let old = std::mem::replace(&mut felt.lock().unwrap()[pad as usize], (low, high));
        if old == (low, high) {
            return;
        }
        me.out.send(json!({"t": "rumble", "pad": pad, "low": low, "high": high}));
    }));
    let mut gate = wire::EventGate::default();
    let mut buf = [0u8; 2048];
    let mut pkt = Vec::new();
    let mut echo = 0u32;
    let mut held = false;
    let mut unread = false;
    let mut last_fb = 0u32;
    let mut cut = false;
    let mut stalled = None::<u64>;
    // Quanto o vídeo está parado com este processo andando, e quando isso foi somado pela última vez.
    let (mut frozen, mut tick) = (0u64, l.ms());
    while !l.over() {
        // Um salto grande é o PC inteiro engasgado (sem memória), e não o vídeo: conta só um passo.
        let now = l.ms();
        let step = (now - tick).min(250);
        tick = now;
        // Saiu do app e não voltou: encerra e fecha o jogo que ele abriu. Vale aqui porque o Android
        // congela o app em segundo plano, e o relógio de lá pode nunca tocar.
        let left = l.left.load(Relaxed);
        if left > 0 && now.saturating_sub(left) > AWAY.as_millis() as u64 {
            l.log.line("celular fora do app: transmissão encerrada");
            close.store(true, Relaxed);
            l.out.send(json!({"t": "bye"}));
            l.stop.store(true, Relaxed);
            l.out.close();
            wake();
            break;
        }
        match l.watch.stuck(l.ms()) {
            Some((what, since)) if stalled != Some(since) => {
                stalled = Some(since);
                frozen = (l.ms() - since).min(2_000);
                l.log.line(&format!("vídeo parado há {} ms: {what}; {}", l.ms() - since, memory()));
            }
            None if stalled.take().is_some() => l.log.line("vídeo voltou a andar"),
            Some(_) => frozen += step,
            None => {}
        }
        // Chamada que não volta não dá para interromper: encerra e diz por quê, em vez de deixar a imagem
        // parada com os comandos passando.
        if stalled.is_some() && frozen > GIVE_UP_MS {
            l.log.line("vídeo travado: transmissão encerrada");
            l.out.send(json!({"t": "state", "s": "ended", "why": "O vídeo travou no PC e a transmissão foi encerrada."}));
            l.stop.store(true, Relaxed);
            l.out.close();
        }
        // O Wi-Fi que caiu deixa o TCP aberto e mudo: sem notícia do celular, derruba para discar de novo.
        let heard = l.heard.load(Relaxed);
        let quiet = (l.born.elapsed().as_millis() as u64).saturating_sub(heard);
        if heard > 0 && quiet > 6_000 && !cut && !l.paused.load(Relaxed) {
            cut = true;
            l.out.close();
        } else if quiet < 1_000 {
            cut = false;
        }
        let n = match l.sock.recv(&mut buf) {
            Ok(n) => n,
            Err(_) => {
                let quiet = l.born.elapsed().as_millis() as u64 - l.heard.load(Relaxed);
                if quiet > 5_000 && held {
                    held = false;
                    inj.release();
                }
                if quiet > AWAY.as_millis() as u64 {
                    l.stop.store(true, Relaxed);
                    l.out.close();
                }
                continue;
            }
        };
        let kind = buf[0];
        // Contadores de comandos e de retorno dividem a chave: cada tipo tem o seu espaço.
        let space = (kind as u64) << 40;
        let Some((n, body)) = (n > 10).then(|| wire::open(&mut buf[..n], l.keys.session, space, &l.keys.input)).flatten()
        else {
            continue;
        };
        l.heard.store(l.born.elapsed().as_millis() as u64, Relaxed);
        l.down.store(false, Relaxed);
        match kind {
            wire::T_INPUT => {
                if let Some((first, ev)) = wire::read_events(body) {
                    let ev = gate.accept(first, ev);
                    if !ev.is_empty() {
                        if !held {
                            l.log.line("comandos do celular chegando");
                        }
                        held = true;
                        inj.screen = *l.screen.lock().unwrap();
                        let t = Instant::now();
                        inj.apply(ev);
                        if t.elapsed() > Duration::from_millis(250) {
                            l.log.line(&format!("comando segurou os seguintes por {} ms", t.elapsed().as_millis()));
                        }
                    }
                } else if !unread {
                    // O celular reenvia o mesmo pacote para sempre: nada depois dele chega.
                    unread = true;
                    l.log.line(&format!("comando desconhecido depois do {}: comandos parados", gate.last));
                }
            }
            wire::T_FEEDBACK if n > last_fb => {
                last_fb = n;
                if let Some(f) = wire::read_feedback(body) {
                    echo = f.clock_us;
                    l.loss.store(f.loss as u32, Relaxed);
                    if f.key {
                        if !l.idr.load(Relaxed) {
                            l.log.line("celular pediu quadro completo");
                        }
                        l.idr.store(true, Relaxed);
                    }
                    if !f.missing.is_empty() {
                        let _ = tx.send(Job::Resend(f.missing));
                    }
                }
            }
            _ => continue,
        }
        let mut b = gate.last.to_be_bytes().to_vec();
        b.extend(echo.to_be_bytes());
        b.extend(l.us().to_be_bytes());
        let c = l.clock.fetch_add(1, Relaxed);
        wire::seal(wire::T_CLOCK, l.keys.session, c, wire::NONCE_CLOCK, &l.keys.media, &b, &mut pkt);
        let _ = l.sock.send(&pkt);
    }
}

/// Memória livre: sem ela a placa e o codificador param sem dar erro.
fn memory() -> String {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => format!("livre: {} MB de RAM, {} MB para alocar", m.ullAvailPhys >> 20, m.ullAvailPageFile >> 20),
        Err(e) => format!("memória ilegível: {}", e.message()),
    }
}

fn sound(l: Arc<Live>) {
    boost(false);
    let mut seq = 0u32;
    let (mut pkt, mut prev) = (Vec::new(), Vec::new());
    while !l.over() {
        if !l.wish.lock().unwrap().audio {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let on = || {
            let w = l.wish.lock().unwrap();
            l.over() || !w.audio
        };
        let mute = || l.wish.lock().unwrap().mute && !l.paused.load(Relaxed) && !l.down.load(Relaxed);
        audio::run(on, mute, |pcm| {
            if l.paused.load(Relaxed) || l.down.load(Relaxed) {
                return;
            }
            seq += 1;
            let mut b = l.us().to_be_bytes().to_vec();
            b.extend_from_slice(pcm);
            wire::seal(wire::T_AUDIO, l.keys.session, seq, 0, &l.keys.media, &b, &mut pkt);
            let _ = l.sock.send(&pkt);
            // Segunda via do anterior: cobre um pacote perdido sem esperar reenvio.
            if !prev.is_empty() {
                let _ = l.sock.send(&prev);
            }
            std::mem::swap(&mut pkt, &mut prev);
        });
    }
}
