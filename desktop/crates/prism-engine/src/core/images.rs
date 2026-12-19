//! Imagens: decodificação em thread com limites, redução à saída e upload com mips.
//! Copiado de `scene2d/images.rs` do PrismView, solto da cena: quem desenha pede a textura com
//! `ImageCache::get` a cada frame e recebe `None` enquanto a decodificação não terminou.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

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
        let Some(rx) = self.pending.get(&key) else {
            self.spawn_decode(path, key, compositor.max_texture_dim(), viewport);
            return None;
        };
        let decoded = match rx.try_recv() {
            Ok(decoded) => decoded,
            Err(mpsc::TryRecvError::Empty) => return None,
            // Thread caiu (pânico no decoder): trata como falha.
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.pending.remove(&key);
        let entry = decoded.and_then(|img| {
            compositor
                .create_texture_rgba_mipped(device, queue, img.w, img.h, &img.rgba)
                .map(|id| ImageEntry { id, w: img.w, h: img.h })
        });
        match entry {
            Some(entry) => {
                self.bytes += entry.w as u64 * entry.h as u64 * 16 / 3;
                self.last_use.insert(key.clone(), self.tick);
                self.loaded.insert(key, entry);
                self.evict(compositor);
                Some(entry)
            }
            None => {
                eprintln!("[images] imagem não carregou: {}", path.display());
                self.failed.insert(key);
                None
            }
        }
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
        let completed = Arc::clone(&self.completed);
        let path = path.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("prism-image-decode".into())
            .spawn(move || {
                let decoded = Self::decode(&path, max_dim, viewport);
                let delivered = tx.send(decoded).is_ok();
                completed.store(true, Ordering::Release);
                if delivered {
                    if let Some(wake) = IMAGE_WAKER.get() {
                        wake();
                    }
                }
            });
        match spawned {
            Ok(_) => {
                self.pending.insert(key, rx);
            }
            Err(err) => {
                eprintln!("[images] thread de imagem: {err}");
                self.failed.insert(key);
            }
        }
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
    pub fn take_completed(&self) -> bool {
        !self.pending.is_empty() && self.completed.swap(false, Ordering::AcqRel)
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

