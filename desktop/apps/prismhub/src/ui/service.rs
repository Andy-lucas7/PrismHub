//! Uma thread dona da biblioteca. A UI manda comandos e recebe respostas sem travar o quadro:
//! varredura, menu de adicionar, escolher dentro de uma fonte, adicionar e buscar.
//!
//! Um dono só evita duas cópias do snapshot gravando por cima uma da outra (o scan inicial e uma
//! adição manual feita durante ele).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use prism_library::{AddMenu, ArtMatch, BrowseTarget, Candidate, Game, Library};

pub type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone)]
pub enum Cmd {
    /// Atualização incremental (no início e depois de adicionar pastas).
    Refresh,
    Menu,
    Browse(BrowseTarget),
    Add(Vec<Candidate>),
    AddExe(PathBuf),
    AddRom(PathBuf),
    AddRomFolder(PathBuf),
    AddGameFolder(PathBuf),
    AddUri { title: String, uri: String },
    LocateEmulator { id: String, exe: PathBuf },
    /// Busca; só a mais nova de uma rajada é respondida.
    Search { seq: u64, query: String },
    /// Ícones dos exe e arte online para os jogos sem arte (roda depois de cada varredura).
    FetchArt,
    /// Busca de capa "qual jogo é este?"; só a mais nova de uma rajada é respondida.
    ArtSearch { seq: u64, query: String },
    ApplyArt { id: String, choice: ArtMatch },
    ResetArt(String),
    /// Capa escolhida do disco.
    SetArtFile { id: String, kind: prism_library::ArtKind, file: PathBuf },
    ClearArt { id: String, kind: prism_library::ArtKind },
    SetLocation { id: String, file: PathBuf },
    /// Chave do SteamGridDB (`None` = remover). Validada antes de salvar.
    SetSgdbKey(Option<String>),
    /// Liga ou desliga a busca de arte na internet.
    SetOnlineArt(bool),
    Rename { id: String, title: String },
    Hide(String),
    /// Estado de cada fonte (tela de primeira abertura).
    Sources,
}

#[derive(Debug, Clone)]
pub enum Reply {
    /// Lista nova de jogos (`scanning` = ainda varrendo).
    Games { games: Vec<Game>, scanning: bool },
    Menu(AddMenu),
    Browse(BrowseTarget, Vec<Candidate>),
    /// Mensagem curta para o usuário ("3 jogos adicionados").
    Done(String),
    Search { seq: u64, hits: Vec<(Game, u32)> },
    /// Jogos com a arte sendo baixada agora (vazio = nada em andamento).
    Fetching(Vec<String>),
    /// Resultados da busca de capa com a miniatura já no disco.
    ArtResults { seq: u64, items: Vec<(ArtMatch, Option<PathBuf>)> },
    /// Resposta da chave do SteamGridDB (`ok = false`: recusada ou sem rede).
    SgdbKey { ok: bool, set: bool },
    /// (chave da fonte, jogos, ms) de cada fonte do último scan.
    Sources(Vec<(String, usize, f64)>),
    /// Configuração atual (chave do SteamGridDB e arte online).
    Config(prism_library::Config),
}

pub struct LibraryService {
    tx: Sender<Cmd>,
    rx: Receiver<Reply>,
}

/// Resultados da busca mandados à UI (o resto não aparece na tela).
const SEARCH_LIMIT: usize = 60;

/// Jogos com a arte baixada de cada vez, para menu e busca não esperarem a rede.
const ART_BATCH: usize = 4;

impl LibraryService {
    pub fn start(waker: Waker) -> Self {
        let (tx, crx) = mpsc::channel::<Cmd>();
        let (rtx, rx) = mpsc::channel::<Reply>();
        let self_tx = tx.clone();
        let _ = std::thread::Builder::new().name("prismhub-library".into()).spawn(move || {
            // Trabalho longo (arte online) volta para a fila em pedaços, para menu e busca
            // nunca esperarem a rede.
            let again = move |c: Cmd| {
                let _ = self_tx.send(c);
            };
            let mut lib = Library::open(&Library::default_dir());
            let send = |r: Reply| {
                let _ = rtx.send(r);
                waker();
            };
            while let Ok(first) = crx.recv() {
                // Junta a rajada: buscas antigas são descartadas, o resto roda em ordem.
                let mut batch = vec![first];
                batch.extend(crx.try_iter());
                let last_search = batch.iter().rposition(|c| matches!(c, Cmd::Search { .. }));
                let last_art = batch.iter().rposition(|c| matches!(c, Cmd::ArtSearch { .. }));
                let last_fetch = batch.iter().rposition(|c| matches!(c, Cmd::FetchArt));
                for (i, cmd) in batch.into_iter().enumerate() {
                    if matches!(cmd, Cmd::Search { .. }) && Some(i) != last_search {
                        continue;
                    }
                    if matches!(cmd, Cmd::ArtSearch { .. }) && Some(i) != last_art {
                        continue;
                    }
                    if matches!(cmd, Cmd::FetchArt) && Some(i) != last_fetch {
                        continue;
                    }
                    run(&mut lib, cmd, &send, &again);
                }
            }
        });
        Self { tx, rx }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn try_recv(&self) -> Option<Reply> {
        self.rx.try_recv().ok()
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn run(lib: &mut Library, cmd: Cmd, send: &impl Fn(Reply), again: &impl Fn(Cmd)) {
    let games = |lib: &Library| Reply::Games { games: lib.games().to_vec(), scanning: false };
    match cmd {
        Cmd::Refresh => {
            send(Reply::Config(lib.config().clone()));
            let report = lib.refresh();
            eprintln!("[prismhub] biblioteca: {report:?}");
            send(games(lib));
            send(Reply::Sources(lib.source_stats()));
            again(Cmd::FetchArt);
        }
        Cmd::FetchArt => {
            // Ícones primeiro (disco, sem rede): todo jogo de PC ganha imagem na hora.
            if lib.fetch_icons() > 0 {
                send(games(lib));
            }
            // Capas já baixadas: o marcador de logo impresso é conferido pela imagem (OCR).
            if lib.verify_covers() > 0 {
                send(games(lib));
            }
            // Arte online em lotes pequenos; o resto volta para a fila depois dos outros pedidos.
            let next = lib.art_missing();
            let pending = next.len();
            if pending > 0 && lib.config().online_art {
                send(Reply::Fetching(next.into_iter().take(ART_BATCH).collect()));
                let got = lib.fetch_online_art(ART_BATCH);
                if got > 0 {
                    send(games(lib));
                }
                if lib.art_missing().len() < pending {
                    again(Cmd::FetchArt);
                } else {
                    send(Reply::Fetching(Vec::new()));
                }
            }
        }
        Cmd::ArtSearch { seq, query } => {
            let l: &Library = lib;
            let items = l.art_search(&query);
            let thumbs: Vec<(ArtMatch, Option<PathBuf>)> = std::thread::scope(|sc| {
                let hs: Vec<_> = items.iter().map(|m| sc.spawn(move || l.art_thumb(m))).collect();
                items.iter().cloned().zip(hs.into_iter().map(|h| h.join().ok().flatten())).collect()
            });
            send(Reply::ArtResults { seq, items: thumbs });
        }
        Cmd::ApplyArt { id, choice } => {
            let ok = lib.apply_art(&id, &choice);
            send(games(lib));
            send(Reply::Done(if ok { format!("Arte de {} aplicada", choice.name) } else { "Não deu para baixar a arte agora".into() }));
        }
        Cmd::ClearArt { id, kind } => {
            lib.clear_art(&id, kind);
            send(games(lib));
        }
        Cmd::SetLocation { id, file } => {
            lib.set_location(&id, &file);
            send(games(lib));
            send(Reply::Done("Local trocado".into()));
        }
        Cmd::SetArtFile { id, kind, file } => {
            let ok = lib.set_art_file(&id, kind, &file);
            send(games(lib));
            send(Reply::Done(if ok { "Imagem trocada".into() } else { "Não deu para copiar a imagem".into() }));
        }
        Cmd::ResetArt(id) => {
            lib.reset_art(&id);
            again(Cmd::FetchArt);
            send(Reply::Done("Arte automática de volta".into()));
        }
        Cmd::SetSgdbKey(key) => {
            let set = key.is_some();
            let ok = key.as_deref().is_none_or(prism_library::art::online::sgdb_key_ok);
            if ok {
                lib.set_steamgriddb_key(key);
                send(Reply::Config(lib.config().clone()));
            }
            send(Reply::SgdbKey { ok, set });
            if ok && set {
                again(Cmd::FetchArt);
            }
        }
        Cmd::SetOnlineArt(on) => {
            let mut c = lib.config().clone();
            c.online_art = on;
            lib.set_config(c);
            let _ = lib.save();
            send(Reply::Config(lib.config().clone()));
            if on {
                again(Cmd::FetchArt);
            }
        }
        Cmd::Rename { id, title } => {
            lib.rename(&id, &title);
            send(games(lib));
            send(Reply::Done(format!("Agora é {title}")));
        }
        Cmd::Hide(id) => {
            let name = lib.game(&id).map(|g| g.title.clone()).unwrap_or_default();
            lib.hide(&id);
            send(games(lib));
            send(Reply::Done(format!("{name} saiu da biblioteca")));
        }
        Cmd::Sources => send(Reply::Sources(lib.source_stats())),
        Cmd::Menu => send(Reply::Menu(lib.add_menu())),
        Cmd::Browse(t) => {
            let items = lib.browse(&t);
            send(Reply::Browse(t, items));
        }
        Cmd::Add(picked) => {
            let n = picked.len();
            lib.add(&picked);
            send(games(lib));
            send(Reply::Done(format!("{} na biblioteca", plural(n, "jogo adicionado", "jogos adicionados"))));
            send(Reply::Menu(lib.add_menu()));
        }
        Cmd::AddExe(exe) => {
            let g = lib.add_exe(&exe, None);
            send(games(lib));
            send(Reply::Done(format!("{} adicionado", g.title)));
            send(Reply::Menu(lib.add_menu()));
        }
        Cmd::AddRom(rom) => {
            let msg = match lib.add_rom(&rom, None) {
                Some(g) => format!("{} adicionado ({})", g.title, g.platform.label()),
                None => "Nenhum emulador instalado abre esse arquivo".to_string(),
            };
            send(games(lib));
            send(Reply::Done(msg));
        }
        Cmd::AddRomFolder(dir) => {
            lib.add_rom_folder(&dir, None, None);
            let before = lib.games().len();
            let _ = lib.refresh();
            let n = lib.games().len().saturating_sub(before);
            send(games(lib));
            send(Reply::Done(format!("Pasta de ROMs registrada · {}", plural(n, "jogo novo", "jogos novos"))));
            send(Reply::Menu(lib.add_menu()));
        }
        Cmd::AddGameFolder(dir) => {
            lib.add_game_folder(&dir);
            let _ = lib.refresh();
            send(games(lib));
            send(Reply::Done("Pasta vigiada: jogos novos nela aparecem sozinhos".into()));
            send(Reply::Menu(lib.add_menu()));
        }
        Cmd::AddUri { title, uri } => {
            let g = lib.add_uri(&title, &uri);
            send(games(lib));
            send(Reply::Done(format!("{} adicionado", g.title)));
        }
        Cmd::LocateEmulator { id, exe } => {
            lib.set_emulator_exe(&id, &exe);
            let _ = lib.refresh();
            send(games(lib));
            send(Reply::Done("Emulador encontrado".into()));
            send(Reply::Menu(lib.add_menu()));
        }
        Cmd::Search { seq, query } => {
            let hits = lib.search(&query).into_iter().take(SEARCH_LIMIT).map(|(g, s)| (g.clone(), s)).collect();
            send(Reply::Search { seq, hits });
        }
    }
}
