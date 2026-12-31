//! O que toca no PC, pelos controles de mídia do Windows (SMTC): título, artista, capa e se está
//! tocando. Tudo por evento: a thread dorme até algo mudar e só acompanha com o widget à vista.
//! Porte do sensor de mídia do PrismView.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::core::{Interface, RuntimeType};
use windows::Foundation::{AsyncOperationCompletedHandler, EventRegistrationToken, IAsyncOperation, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const TIMEOUT: Duration = Duration::from_millis(1500);
/// Logo depois de ligar o PC o serviço ainda pode não responder.
const RETRY: Duration = Duration::from_secs(5);
const MAX_COVER: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub cover: Option<PathBuf>,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Toggle,
    Next,
    Previous,
}

enum Msg {
    /// O widget entrou ou saiu da tela.
    Watch(bool),
    Tap(Tap),
    /// Outro programa passou a tocar.
    Session,
    /// Faixa ou estado mudou.
    Changed,
}

pub struct Media {
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Option<Track>>,
    pub track: Option<Track>,
    watching: bool,
}

impl Media {
    pub fn start() -> Self {
        let (tx, inbox) = mpsc::channel();
        let (out, rx) = mpsc::channel();
        let events = tx.clone();
        let _ = std::thread::Builder::new().name("prismhub-media".into()).spawn(move || run(&inbox, &events, &out));
        Self { tx, rx, track: None, watching: false }
    }

    pub fn watch(&mut self, on: bool) {
        if self.watching != on {
            self.watching = on;
            let _ = self.tx.send(Msg::Watch(on));
        }
    }

    pub fn tap(&self, t: Tap) {
        let _ = self.tx.send(Msg::Tap(t));
    }

    /// `true` = a faixa mudou.
    pub fn poll(&mut self) -> bool {
        let Some(new) = self.rx.try_iter().last() else { return false };
        let changed = new != self.track;
        self.track = new;
        changed
    }
}

/// Espera uma resposta do WinRT com prazo (o `get` do `windows` não tem).
fn wait<T: RuntimeType + 'static>(op: windows::core::Result<IAsyncOperation<T>>) -> Option<T> {
    let op = op.ok()?;
    let done = Arc::new((Mutex::new(false), Condvar::new()));
    let signal = Arc::clone(&done);
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        *signal.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        signal.1.notify_one();
        Ok(())
    }))
    .ok()?;
    let until = Instant::now() + TIMEOUT;
    let mut ready = done.0.lock().unwrap_or_else(|e| e.into_inner());
    while !*ready {
        let left = until.checked_duration_since(Instant::now())?;
        ready = done.1.wait_timeout(ready, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    drop(ready);
    op.GetResults().ok()
}

/// A sessão acompanhada e os avisos registrados nela.
struct Bound {
    session: Session,
    playback: Option<EventRegistrationToken>,
    props: Option<EventRegistrationToken>,
}

impl Bound {
    fn new(session: Session, events: &mpsc::Sender<Msg>) -> Self {
        let tx = events.clone();
        let playback = session
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Changed);
                Ok(())
            }))
            .ok();
        let tx = events.clone();
        let props = session
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Changed);
                Ok(())
            }))
            .ok();
        Self { session, playback, props }
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        if let Some(t) = self.playback.take() {
            let _ = self.session.RemovePlaybackInfoChanged(t);
        }
        if let Some(t) = self.props.take() {
            let _ = self.session.RemoveMediaPropertiesChanged(t);
        }
    }
}

fn run(inbox: &mpsc::Receiver<Msg>, events: &mpsc::Sender<Msg>, out: &mpsc::Sender<Option<Track>>) {
    // Nada do WinRT sobe antes de o widget aparecer.
    let mut watching = loop {
        match inbox.recv() {
            Ok(Msg::Watch(true)) => break true,
            Ok(_) => {}
            Err(_) => return,
        }
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let dir = std::env::temp_dir().join("prismhub-capas");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let manager = loop {
        if let Some(m) = wait(Manager::RequestAsync()) {
            break m;
        }
        std::thread::sleep(RETRY);
    };
    let tx = events.clone();
    let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tx.send(Msg::Session);
        Ok(())
    }));
    let mut covers = Covers { dir, key: String::new(), file: None, count: 0 };
    let mut bound = manager.GetCurrentSession().ok().map(|s| Bound::new(s, events));
    loop {
        if watching {
            let track = bound.as_ref().and_then(|b| read(&b.session, &mut covers));
            if out.send(track).is_err() {
                return;
            }
        }
        // Avisos em rajada (faixa, estado, capa) viram uma leitura só.
        let Ok(first) = inbox.recv() else { return };
        let mut rebind = false;
        for m in std::iter::once(first).chain(inbox.try_iter()) {
            match m {
                Msg::Watch(on) => {
                    watching = on;
                    rebind = true;
                }
                Msg::Session => rebind = true,
                Msg::Changed => {}
                Msg::Tap(t) => {
                    if let Ok(s) = manager.GetCurrentSession() {
                        let _ = wait(match t {
                            Tap::Toggle => s.TryTogglePlayPauseAsync(),
                            Tap::Next => s.TrySkipNextAsync(),
                            Tap::Previous => s.TrySkipPreviousAsync(),
                        });
                    }
                }
            }
        }
        if rebind {
            bound = if watching { manager.GetCurrentSession().ok().map(|s| Bound::new(s, events)) } else { None };
        }
    }
}

fn read(s: &Session, covers: &mut Covers) -> Option<Track> {
    let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == Status::Playing);
    let props = wait(s.TryGetMediaPropertiesAsync())?;
    let text = |r: windows::core::Result<windows::core::HSTRING>| r.map(|h| h.to_string_lossy()).unwrap_or_default();
    let (title, artist) = (text(props.Title()), text(props.Artist()));
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    let cover = covers.get(&format!("{title}\u{1f}{artist}\u{1f}{}", text(props.AlbumTitle())), props.Thumbnail().ok());
    Some(Track { title, artist, cover, playing })
}

/// A capa da faixa de agora, em disco: o motor de imagens lê por caminho.
struct Covers {
    dir: PathBuf,
    key: String,
    file: Option<PathBuf>,
    count: u32,
}

impl Covers {
    fn get(&mut self, key: &str, thumb: Option<IRandomAccessStreamReference>) -> Option<PathBuf> {
        // Sem capa ainda: a miniatura costuma chegar depois do nome.
        if self.key != key || self.file.is_none() {
            let old = self.file.take();
            self.key = key.to_string();
            self.count += 1;
            // Nome novo a cada faixa: o caminho é a chave da imagem na memória.
            let path = self.dir.join(format!("{}.img", self.count));
            self.file = thumb.and_then(|t| save(&t, &path)).map(|()| path);
            if let Some(old) = old {
                let _ = std::fs::remove_file(old);
            }
        }
        self.file.clone()
    }
}

fn save(thumb: &IRandomAccessStreamReference, path: &Path) -> Option<()> {
    let stream = wait(thumb.OpenReadAsync())?;
    let size = stream.Size().ok().filter(|s| (1..=MAX_COVER).contains(s))? as usize;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let mut bytes = Vec::with_capacity(size);
    while bytes.len() < size {
        let op = reader.LoadAsync((size - bytes.len()) as u32).ok()?.cast::<IAsyncOperation<u32>>();
        let got = wait(op)? as usize;
        if got == 0 {
            break;
        }
        let at = bytes.len();
        bytes.resize(at + got, 0);
        reader.ReadBytes(&mut bytes[at..]).ok()?;
    }
    std::fs::write(path, bytes).ok()
}
