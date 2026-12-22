//! Imagens: decodificação em thread com limites, redução à saída e upload com mips.
//! Copiado de `scene2d/images.rs` do PrismView, solto da cena: quem desenha pede a textura com
//! `ImageCache::get` a cada frame e recebe `None` enquanto a decodificação não terminou.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

use super::bake::Baker;
use super::compositor::{Compositor2D, TextureId};

#[derive(Clone, Copy)]
pub struct ImageEntry {
    pub id: TextureId,
    pub w: u32,
    pub h: u32,
}

/// Teto de memória da decodificação de uma imagem (bytes).
const IMAGE_MAX_ALLOC_BYTES: u64 = 512 * 1024 * 1024;
/// Lado máximo aceito na decodificação (px); maiores são recusados.
const IMAGE_MAX_SIDE: u32 = 16384;

/// Fator (≤ 1) para a imagem ainda cobrir a saída inteira (`viewport`) sem ultrapassar `max`.
/// Maior que isso só gastaria VRAM: na tela ela nunca aparece maior que a saída.
fn image_target_scale(size: (u32, u32), viewport: (u32, u32), max: u32) -> f32 {
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let cover = (viewport.0.max(1) as f32 / w).max(viewport.1.max(1) as f32 / h);
    let device = max.max(1) as f32 / w.max(h);
    cover.min(device).min(1.0)
}

/// Acorda o loop quando uma imagem termina de decodificar (registrado 1× pelo host).
pub type ImageWaker = Arc<dyn Fn() + Send + Sync>;

static IMAGE_WAKER: OnceLock<ImageWaker> = OnceLock::new();

/// Registra quem acorda o loop após decodificações em segundo plano (chamar uma vez no início).
pub fn wake() {
    if let Some(w) = IMAGE_WAKER.get() {
        w();
    }
}

/// Registra o acordador (uma vez, na criação do app).
pub fn set_image_waker(waker: ImageWaker) {
    if IMAGE_WAKER.set(waker).is_err() {
        eprintln!("[images] image waker já registrado");
    }
}

/// Pixels RGBA8 pré-multiplicados prontos para upload.
struct DecodedImage {
    pub w: u32,
    pub h: u32,
    rgba: Vec<u8>,
}

/// Imagens: decodificadas em threads (nunca no loop de render) e enviadas à GPU no primeiro
/// `get` depois de prontas. Enquanto decodifica, `get` devolve `None`.
#[derive(Default)]
pub struct ImageCache {
    loaded: HashMap<String, ImageEntry>,
    failed: HashSet<String>,
    pending: HashMap<String, mpsc::Receiver<Option<DecodedImage>>>,
    /// Alguma decodificação terminou desde o último `take_completed`.
    completed: Arc<AtomicBool>,
    /// Contador de pedidos e o último pedido de cada imagem (para soltar as mais antigas).
    tick: u64,
    last_use: HashMap<String, u64>,
    /// Bytes de textura vivos (RGBA + mips ≈ 4/3).
    bytes: u64,
    /// Envios à GPU feitos no quadro atual (o limite evita um quadro longo ao abrir a biblioteca).
    uploads: u32,
    upload_ms: f32,
    /// Sobrou imagem pronta esperando a vez de subir: pede outro quadro.
    backlog: bool,
    baker: Option<Baker>,
}

/// Prefixo dos "caminhos" que não são arquivo: a imagem é desenhada na GPU no primeiro pedido.
const BAKED: &str = "prism-bake:";

/// Sombra borrada da arte `src` (cartão 520×394 da Espiral), pronta para desenhar por cima dela.
pub fn fade_path(src: &Path) -> PathBuf {
    PathBuf::from(format!("{BAKED}fade|{}", src.display()))
}

/// Arte de um console sem capa: duas cores (0xRRGGBB), tamanho e o arquivo do logo.
pub fn console_path(colors: (u32, u32), size: (u32, u32), logo: Option<&Path>) -> PathBuf {
    let logo = logo.map(|l| l.display().to_string()).unwrap_or_default();
    PathBuf::from(format!("{BAKED}console|{}|{}|{}|{}|{logo}", colors.0, colors.1, size.0, size.1))
}

/// Envios à GPU por quadro e tempo máximo gasto neles: o resto fica para o quadro seguinte.
const UPLOADS_PER_FRAME: u32 = 3;
const UPLOAD_MS_PER_FRAME: f32 = 4.0;

type Job = (PathBuf, u32, (u32, u32), mpsc::Sender<Option<DecodedImage>>, Arc<AtomicBool>);

/// Fila de decodificação com poucas threads fixas. Antes cada imagem abria uma thread: uma
/// biblioteca grande lançava dezenas de decodificações juntas, disputava a CPU com o loop de
/// render e esgotava a RAM. O último pedido sai primeiro (é o que está na tela agora).
struct Pool {
    queue: std::sync::Mutex<Vec<Job>>,
    ready: std::sync::Condvar,
}

fn pool() -> &'static Arc<Pool> {
    static POOL: OnceLock<Arc<Pool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let pool = Arc::new(Pool { queue: std::sync::Mutex::new(Vec::new()), ready: std::sync::Condvar::new() });
        let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 4).clamp(2, 4));
        for i in 0..workers {
            let p = Arc::clone(&pool);
            let _ = std::thread::Builder::new().name(format!("prism-image-decode-{i}")).spawn(move || loop {
                let job = {
                    let mut q = p.queue.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(j) = q.pop() {
                            break j;
                        }
                        q = p.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let (path, max_dim, viewport, tx, done) = job;
                let decoded = ImageCache::decode(&path, max_dim, viewport);
                let delivered = tx.send(decoded).is_ok();
                done.store(true, Ordering::Release);
                if delivered {
                    if let Some(wake) = IMAGE_WAKER.get() {
                        wake();
                    }
                }
            });
        }
        pool
    })
}

/// Teto de memória de imagens na GPU/RAM: acima disso as menos usadas recentemente saem.
const BUDGET_BYTES: u64 = 640 * 1024 * 1024;
/// Nada pedido nos últimos pedidos (≈ vários quadros) é solto: ainda pode estar na tela.
const KEEP_RECENT: u64 = 6000;

impl ImageCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(
        &mut self,
        path: &Path,
        viewport: (u32, u32),
        compositor: &mut Compositor2D,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<ImageEntry> {
        let key = path.to_string_lossy();
        self.tick += 1;
        if let Some(entry) = self.loaded.get(&*key) {
            let e = *entry;
            if let Some(t) = self.last_use.get_mut(&*key) {
                *t = self.tick;
            }
            return Some(e);
        }
        if self.failed.contains(&*key) {
            return None;
        }
        let key = key.into_owned();
        if let Some(spec) = key.strip_prefix(BAKED) {
            let spec = spec.to_string();
            return self.bake(key, &spec, viewport, compositor, device, queue);
        }
        let Some(rx) = self.pending.get(&key) else {
            self.spawn_decode(path, key, compositor.max_texture_dim(), viewport);
            return None;
        };
        if self.uploads >= UPLOADS_PER_FRAME || self.upload_ms >= UPLOAD_MS_PER_FRAME {
            // Já subiu o bastante neste quadro: a imagem pronta espera o próximo.
            self.backlog = true;
            return None;
        }
        let decoded = match rx.try_recv() {
            Ok(decoded) => decoded,
            Err(mpsc::TryRecvError::Empty) => return None,
            // Thread caiu (pânico no decoder): trata como falha.
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.pending.remove(&key);
        let t0 = std::time::Instant::now();
        let entry = decoded.and_then(|img| {
            compositor
                .create_texture_rgba_mipped(device, queue, img.w, img.h, &img.rgba)
                .map(|id| ImageEntry { id, w: img.w, h: img.h })
        });
        self.uploads += 1;
        self.upload_ms += t0.elapsed().as_secs_f32() * 1000.0;
        match entry {
            Some(entry) => Some(self.keep(key, entry, compositor)),
            None => {
                eprintln!("[images] imagem não carregou: {}", path.display());
                self.failed.insert(key);
                None
            }
        }
    }

    fn keep(&mut self, key: String, entry: ImageEntry, compositor: &mut Compositor2D) -> ImageEntry {
        self.bytes += entry.w as u64 * entry.h as u64 * 16 / 3;
        self.last_use.insert(key.clone(), self.tick);
        self.loaded.insert(key, entry);
        self.evict(compositor);
        entry
    }

    /// Desenha uma imagem `prism-bake:` (a fonte dela decodifica como qualquer outra).
    fn bake(&mut self, key: String, spec: &str, viewport: (u32, u32), compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<ImageEntry> {
        let (kind, args) = spec.split_once('|')?;
        let src_path = match kind {
            "fade" => Some(PathBuf::from(args)),
            _ => args.splitn(5, '|').nth(4).filter(|p| !p.is_empty()).map(PathBuf::from),
        };
        let src = match &src_path {
            Some(p) => match self.get(p, viewport, compositor, device, queue) {
                Some(e) => Some(e),
                // Logo que não abre: a arte sai sem ele.
                None if kind != "fade" && self.failed.contains(&*p.to_string_lossy()) => None,
                None => {
                    if self.failed.contains(&*p.to_string_lossy()) {
                        self.failed.insert(key);
                    }
                    return None;
                }
            },
            None => None,
        };
        if self.uploads >= UPLOADS_PER_FRAME {
            self.backlog = true;
            return None;
        }
        self.uploads += 1;
        let baker = self.baker.get_or_insert_with(|| Baker::new(device));
        let out = if kind == "fade" {
            let e = src?;
            // Recorte "cover" da arte no cartão.
            let (img, dst) = (e.w as f32 / e.h.max(1) as f32, 520.0 / 394.0);
            let (u, v) = ((dst / img).min(1.0), (img / dst).min(1.0));
            let uv = [(1.0 - u) * 0.5, (1.0 - v) * 0.5, (1.0 + u) * 0.5, (1.0 + v) * 0.5];
            baker.fade(e.id, uv, compositor, device, queue)
        } else {
            let mut n = args.split('|').map(|v| v.parse::<u32>().unwrap_or(0));
            let colors = (n.next()?, n.next()?);
            let size = (n.next()?.max(1), n.next()?.max(1));
            baker.console(colors, size, src.map(|e| (e.id, e.w, e.h)), compositor, device, queue)
        };
        let (id, w, h) = out?;
        Some(self.keep(key, ImageEntry { id, w, h }, compositor))
    }

    /// Fundo da sobreposição a partir da captura da tela (RGBA opaco), desfocado na GPU. A textura
    /// devolvida é de quem chama: solte com `Compositor2D::release_texture`.
    pub fn blurred_backdrop(&mut self, w: u32, h: u32, rgba: &[u8], compositor: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<TextureId> {
        let full = compositor.create_texture_rgba_mipped(device, queue, w, h, rgba)?;
        let out = self.baker.get_or_insert_with(|| Baker::new(device)).backdrop(full, w, h, compositor, device, queue);
        compositor.release_texture(full);
        out.map(|o| o.0)
    }

    /// Solta as imagens mais antigas enquanto passar do teto (as da tela agora ficam).
    fn evict(&mut self, compositor: &mut Compositor2D) {
        while self.bytes > BUDGET_BYTES {
            let oldest = self
                .last_use
                .iter()
                .filter(|(_, t)| self.tick.saturating_sub(**t) > KEEP_RECENT)
                .min_by_key(|(_, t)| **t)
                .map(|(k, _)| k.clone());
            let Some(k) = oldest else { break };
            self.last_use.remove(&k);
            if let Some(e) = self.loaded.remove(&k) {
                self.bytes = self.bytes.saturating_sub(e.w as u64 * e.h as u64 * 16 / 3);
                compositor.release_texture(e.id);
            }
        }
    }

    fn spawn_decode(&mut self, path: &Path, key: String, max_dim: u32, viewport: (u32, u32)) {
        let (tx, rx) = mpsc::channel();
        let pool = pool();
        pool.queue.lock().unwrap_or_else(|e| e.into_inner()).push((path.to_path_buf(), max_dim, viewport, tx, Arc::clone(&self.completed)));
        pool.ready.notify_one();
        self.pending.insert(key, rx);
    }

    /// Zera o orçamento de envios à GPU; chamar uma vez por quadro, antes de desenhar.
    pub fn begin_frame(&mut self) {
        self.uploads = 0;
        self.upload_ms = 0.0;
    }

    /// Decodifica (CPU, fora do loop), limita ao máximo do device e pré-multiplica.
    /// Decodifica com limites (sem "bomba" de descompressão), reduz ao necessário para cobrir a
    /// saída (`viewport`, px) e ao máximo do device, e pré-multiplica. Fora do loop de render.
    fn decode(path: &Path, max: u32, viewport: (u32, u32)) -> Option<DecodedImage> {
        let decoded = (|| -> image::ImageResult<image::DynamicImage> {
            let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(IMAGE_MAX_ALLOC_BYTES);
            limits.max_image_width = Some(IMAGE_MAX_SIDE);
            limits.max_image_height = Some(IMAGE_MAX_SIDE);
            reader.limits(limits);
            reader.decode()
        })();
        let mut img = match decoded {
            Ok(img) => img.into_rgba8(),
            Err(err) => {
                eprintln!("[images] imagem {}: {err}", path.display());
                return None;
            }
        };
        let (w, h) = img.dimensions();
        let k = image_target_scale((w, h), viewport, max);
        if k < 1.0 {
            let nw = ((w as f32 * k).ceil() as u32).max(1);
            let nh = ((h as f32 * k).ceil() as u32).max(1);
            img = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::CatmullRom);
        }
        let (w, h) = img.dimensions();
        for px in img.chunks_exact_mut(4) {
            let a = u32::from(px[3]);
            if a != 255 {
                for c in &mut px[..3] {
                    *c = ((u32::from(*c) * a + 127) / 255) as u8;
                }
            }
        }
        Some(DecodedImage { w, h, rgba: img.into_raw() })
    }

    /// `true` uma vez por lote de decodificações concluídas (o rebuild as envia à GPU).
    pub fn take_completed(&mut self) -> bool {
        let backlog = std::mem::take(&mut self.backlog);
        backlog || (!self.pending.is_empty() && self.completed.swap(false, Ordering::AcqRel))
    }

    pub fn release_all(&mut self, compositor: &mut Compositor2D) {
        for (_, entry) in self.loaded.drain() {
            compositor.release_texture(entry.id);
        }
        self.failed.clear();
        // Threads em curso terminam sozinhas (o envio falha com o receptor descartado).
        self.pending.clear();
    }
}

