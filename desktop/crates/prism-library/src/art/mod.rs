//! Arte dos jogos além do que está no disco: ícone do exe em 256 px (reserva imediata, sem rede)
//! e capa, fundo e logo online, nesta ordem: Steam (busca pública da loja + CDN, sem conta),
//! SteamGridDB (só com a chave do usuário) e Wikipedia.
//!
//! Tudo é baixado uma vez para `<dados>\art` e guardado no snapshot (`ArtEntry`). A escolha do
//! usuário (`user = true`) nunca é trocada pela busca automática.

pub mod http;
pub mod icon;
pub mod ocr;
pub mod online;

pub use online::ArtMatch;

use crate::model::{Art, Game, GameId};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Depois de uma busca online que não achou nada, a automática espera isto para tentar de novo.
pub const MISS_RETRY_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnlineState {
    #[default]
    Never,
    Done,
    /// Online, nada encontrado (segundos Unix).
    Miss(u64),
}

/// Arte extra de um jogo, por id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtEntry {
    pub id: GameId,
    /// Arte automática (online e ícone extraído): só preenche o que o jogo não tem.
    pub auto: Art,
    /// Escolha do usuário: passa por cima de tudo.
    pub user: Art,
    pub online: OnlineState,
}

/// Qual imagem trocar à mão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtKind {
    Cover,
    Wide,
    Hero,
    Logo,
    Icon,
}

pub fn fnv(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in b {
        h ^= *x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// É um arquivo de imagem que a UI decodifica (png, jpg, webp)?
pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
}

fn fill(dst: &mut Option<PathBuf>, src: &Option<PathBuf>) {
    if dst.as_ref().is_none_or(|p| !is_image(p) || !p.is_file()) {
        if let Some(s) = src.as_ref().filter(|p| p.is_file()) {
            *dst = Some(s.clone());
        }
    }
}

fn force(dst: &mut Option<PathBuf>, src: &Option<PathBuf>) {
    if let Some(s) = src.as_ref().filter(|p| p.is_file()) {
        *dst = Some(s.clone());
    }
}

/// Aplica a arte extra sobre a do jogo.
pub fn apply(g: &mut Game, e: &ArtEntry) {
    let a = &mut g.art;
    // A arte online automática só existe quando a local faltava ou era fraca (ver `Need::of`),
    // então ela substitui a local; o ícone do exe continua só como reserva.
    for (d, s) in [(&mut a.cover, &e.auto.cover), (&mut a.wide, &e.auto.wide), (&mut a.hero, &e.auto.hero), (&mut a.logo, &e.auto.logo)] {
        force(d, s);
    }
    fill(&mut a.icon, &e.auto.icon);
    for (d, s) in [(&mut a.cover, &e.user.cover), (&mut a.wide, &e.user.wide), (&mut a.hero, &e.user.hero), (&mut a.logo, &e.user.logo), (&mut a.icon, &e.user.icon)] {
        force(d, s);
    }
}

/// O que falta num jogo.
#[derive(Debug, Clone, Copy, Default)]
pub struct Need {
    pub cover: bool,
    pub hero: bool,
    pub logo: bool,
}

impl Need {
    pub fn of(a: &Art) -> Need {
        let has = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| is_image(p) && p.is_file());
        // Arte local fraca (tela de abertura do pacote Xbox, miniatura) conta como faltando:
        // procura a versão online, e a local fica só de reserva.
        let size = |p: &Option<PathBuf>| p.as_ref().filter(|p| is_image(p)).and_then(|p| image::image_dimensions(p).ok());
        let good_cover = |p: &Option<PathBuf>| has(p) && size(p).is_none_or(|(w, h)| w >= 300 && h * 10 >= w * 11);
        let good_wide = |p: &Option<PathBuf>| has(p) && size(p).is_none_or(|(w, h)| w >= 1000 && w * 10 >= h * 14);
        Need { cover: !good_cover(&a.cover) || a.cover.as_deref().is_some_and(cover_is_legacy), hero: !good_wide(&a.hero) && !good_wide(&a.wide), logo: !has(&a.logo) }
    }
    /// Como `of`, e a tela de abertura do pacote Xbox (logo pequeno no meio do preto) nunca
    /// vale como fundo: jogos Xbox sempre procuram o fundo online.
    pub fn of_game(g: &Game) -> Need {
        let mut n = Need::of(&g.art);
        if g.source.key() == "xbox" {
            n.hero = true;
        }
        n
    }
    pub fn any(self) -> bool {
        self.cover || self.hero || self.logo
    }
}

// ---------- download ----------

struct Img {
    bytes: Vec<u8>,
    w: u32,
    h: u32,
    ext: &'static str,
}

fn fetch_img(url: &str) -> Option<Img> {
    let bytes = http::get(url, None)?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok()?;
    let ext = match reader.format()? {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::WebP => "webp",
        _ => return None,
    };
    let (w, h) = reader.into_dimensions().ok()?;
    Some(Img { bytes, w, h, ext })
}

fn save(img: &Img, dir: &Path, stem: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let out = dir.join(format!("{stem}.{}", img.ext));
    let tmp = out.with_extension("tmp");
    std::fs::write(&tmp, &img.bytes).ok()?;
    std::fs::rename(&tmp, &out).ok()?;
    Some(out)
}

/// Logo com transparência de verdade (cantos ou ~2,5% da área transparentes).
fn transparent_logo(img: &Img) -> Option<image::RgbaImage> {
    if img.w < 64 || img.h < 24 || img.ext == "jpg" {
        return None;
    }
    let rgba = image::load_from_memory(&img.bytes).ok()?.to_rgba8();
    let (w, h) = rgba.dimensions();
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].iter().filter(|(x, y)| rgba.get_pixel(*x, *y)[3] < 40).count();
    let step = ((w * h) / 1600).max(1) as usize;
    let (mut n, mut t) = (0usize, 0usize);
    for p in rgba.pixels().step_by(step) {
        n += 1;
        if p[3] < 35 {
            t += 1;
        }
    }
    (corners >= 2 || t * 40 >= n).then_some(rgba)
}

/// Logos escuros e sem cor (preto sobre transparente) ficam brancos, para aparecerem no fundo escuro.
fn invert_if_dark_mono(mut img: image::RgbaImage) -> (image::RgbaImage, bool) {
    let (mut n, mut lum, mut sat) = (0f64, 0f64, 0f64);
    for p in img.pixels() {
        if p[3] < 80 {
            continue;
        }
        let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        sat += if mx == 0.0 { 0.0 } else { (mx - mn) / mx };
        lum += 0.299 * r + 0.587 * g + 0.114 * b;
        n += 1.0;
    }
    if n == 0.0 || lum / n >= 75.0 || sat / n >= 0.25 {
        return (img, false);
    }
    for p in img.pixels_mut() {
        if p[3] > 0 {
            p[0] = 255 - p[0];
            p[1] = 255 - p[1];
            p[2] = 255 - p[2];
        }
    }
    (img, true)
}

fn save_logo(url: &str, dir: &Path, stem: &str, invert: bool) -> Option<PathBuf> {
    let img = fetch_img(url)?;
    let rgba = transparent_logo(&img)?;
    if !invert {
        return save(&img, dir, stem);
    }
    let (rgba, changed) = invert_if_dark_mono(rgba);
    if !changed {
        return save(&img, dir, stem);
    }
    std::fs::create_dir_all(dir).ok()?;
    let out = dir.join(format!("{stem}.png"));
    rgba.save_with_format(&out, image::ImageFormat::Png).ok()?;
    Some(out)
}

fn first_saved(urls: &[String], dir: &Path, stem: &str, ok: impl Fn(&Img) -> bool) -> Option<PathBuf> {
    urls.iter().find_map(|u| fetch_img(u).filter(|i| ok(i)).and_then(|i| save(&i, dir, stem)))
}

/// A capa salva é limpa (sem logo impresso)? Como o marcador `gridHasLogo` do Android, ao contrário:
/// um arquivo `.clean` ao lado da capa diz que o logo do jogo deve ser posto por cima.
/// O disco só é consultado uma vez por capa (os cards perguntam a cada quadro); quem regrava o
/// marcador ([`write_mark`]) atualiza a resposta.
pub fn cover_is_clean(cover: &Path) -> bool {
    let mut g = CLEAN.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(Default::default);
    if let Some(v) = map.get(cover) {
        return *v;
    }
    let v = cover.with_extension("clean").exists();
    map.insert(cover.to_path_buf(), v);
    v
}

static CLEAN: std::sync::Mutex<Option<std::collections::HashMap<PathBuf, bool>>> = std::sync::Mutex::new(None);

/// Grava ao lado da capa se o logo do jogo está impresso nela (`.printed`) ou não (`.clean`).
/// `clean` é o palpite da origem. Se o OCR lê o nome do jogo impresso na imagem, isso é prova e vale
/// `.printed` (conteúdo "3" = confirmado pela imagem). Sem prova, o palpite da origem fica.
fn mark_cover(cover: &Option<PathBuf>, clean: bool, title: &str) {
    if let Some(c) = cover {
        write_mark(c, clean, title);
    }
}

fn write_mark(c: &Path, guess_clean: bool, title: &str) {
    let (clean, verified) = match ocr::title_printed(c, title) {
        Some(true) => (false, true),
        Some(false) => (guess_clean, true),
        None => (guess_clean, false),
    };
    let m = c.with_extension("clean");
    let other = c.with_extension("printed");
    let (keep, drop) = if clean { (m, other) } else { (other, m) };
    let _ = std::fs::remove_file(drop);
    let saved = std::fs::write(keep, if verified { "4" } else { "1" }).is_ok();
    CLEAN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(c.to_path_buf(), clean && saved);
}

/// Marcador que ainda não foi conferido pela imagem (ou ausente): precisa ser relido.
pub fn cover_needs_check(cover: &Path) -> bool {
    let read = |e: &str| std::fs::read_to_string(cover.with_extension(e)).ok();
    read("clean").or_else(|| read("printed")).is_none_or(|v| v.trim() != "4")
}

/// Relê a capa já baixada e regrava o marcador pela imagem (sem baixar de novo).
pub fn verify_cover(cover: &Path, title: &str) {
    let guess = cover.with_extension("clean").exists();
    write_mark(cover, guess, title);
}

/// Escolha do usuário "Logo sobre a capa" (como o `gridLogoOverlay` do Android): `Some(true)` põe a
/// logo, `Some(false)` não põe, `None` deixa o automático (marcador da capa). Um arquivo por jogo.
pub fn logo_override(id: &str) -> Option<bool> {
    let mut g = LOGO_OVER.lock().ok()?;
    let map = g.get_or_insert_with(Default::default);
    if let Some(v) = map.get(id) {
        return *v;
    }
    let base = override_base(id);
    let v = if base.with_extension("on").exists() {
        Some(true)
    } else if base.with_extension("off").exists() {
        Some(false)
    } else {
        None
    };
    map.insert(id.to_string(), v);
    v
}

static LOGO_OVER: std::sync::Mutex<Option<std::collections::HashMap<String, Option<bool>>>> = std::sync::Mutex::new(None);

fn override_base(id: &str) -> PathBuf {
    crate::Library::default_dir().join("art").join(format!("logo_over_{:016x}", fnv(id.as_bytes())))
}

pub fn set_logo_override(id: &str, v: Option<bool>) {
    let base = override_base(id);
    let _ = std::fs::create_dir_all(base.parent().unwrap_or(Path::new(".")));
    let _ = std::fs::remove_file(base.with_extension("on"));
    let _ = std::fs::remove_file(base.with_extension("off"));
    if let Some(on) = v {
        let _ = std::fs::write(base.with_extension(if on { "on" } else { "off" }), "1");
    }
    if let Ok(mut g) = LOGO_OVER.lock() {
        g.get_or_insert_with(Default::default).insert(id.to_string(), v);
    }
}

/// A capa tem o logo impresso (marcada `.printed`)? Sem marca, não se sabe.
pub fn cover_is_printed(cover: &Path) -> bool {
    cover.with_extension("printed").exists()
}

/// Capa automática de uma versão antiga, sem marcador (não se sabe se o logo está impresso):
/// a busca automática baixa de novo, agora marcando.
fn cover_is_legacy(cover: &Path) -> bool {
    let auto = cover.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with("cover_"));
    auto && !cover.with_extension("clean").exists() && !cover.with_extension("printed").exists()
}

/// Cor base da imagem (média em miniatura, mais viva e escura): a caixa da Estante usa para o fundo
/// entre a lombada e a capa. Decodifica o arquivo: chame fora da thread de desenho.
pub fn base_color(path: &Path) -> Option<[f32; 3]> {
    let small = image::open(path).ok()?.thumbnail(12, 12).to_rgba8();
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for px in small.pixels() {
        let a = f32::from(px[3]) / 255.0;
        for i in 0..3 {
            sum[i] += f32::from(px[i]) / 255.0 * a;
        }
        n += a;
    }
    if n < 1.0 {
        return None;
    }
    let avg = [sum[0] / n, sum[1] / n, sum[2] / n];
    let lum = 0.3 * avg[0] + 0.59 * avg[1] + 0.11 * avg[2];
    // Um pouco mais viva, e escura o bastante para a capa se destacar.
    let k = (0.30 / lum.max(0.05)).clamp(0.5, 1.4);
    Some([0, 1, 2].map(|i| ((lum + (avg[i] - lum) * 1.25) * k).clamp(0.0, 1.0)))
}

fn stem(kind: &str, id: &str) -> String {
    format!("{kind}_{:016x}", fnv(id.as_bytes()))
}

/// Busca automática: capa 2:3, fundo sem logo e logo transparente para o que falta.
/// Devolve a arte achada e se a rede respondeu (para marcar "nada encontrado" só quando online).
pub fn fetch_auto(g: &Game, need: Need, dir: &Path, sgdb_key: Option<&str>) -> (Art, bool) {
    let mut art = Art::default();
    let mut online = false;
    let queries = online::title_queries(&g.title);
    let key = sgdb_key.filter(|k| !k.trim().is_empty());
    let id = g.id.as_str();

    let found = online::best_match(&g.title, key);
    let appid = g
        .extra
        .iter()
        .find(|(k, _)| k == "appid")
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .or_else(|| found.as_ref().and_then(|m| m.steam_appid))
        .or_else(|| queries.iter().find_map(|q| online::steam_appid(q)));
    let steam = appid.map(|a| {
        online = true;
        online::steam_assets(a)
    });
    let sgdb = key.and_then(|k| found.as_ref().and_then(|m| m.sgdb_id).or_else(|| queries.iter().find_map(|q| online::sgdb_game_id(q, k))).map(|i| (i, k)));
    if sgdb.is_some() {
        online = true;
    }
    let portrait = |i: &Img| i.h > i.w && i.w >= 200;
    let wide = |i: &Img| i.w >= 300 && i.w > i.h;

    // Ordem: Steam (busca pública da loja + CDN) → SteamGridDB (com chave) → Wikipedia.
    if need.cover {
        let mark = mark_cover;
        // Como no Android: primeiro a capa limpa do SteamGridDB (o logo vai por cima), depois a
        // da Steam (logo impresso), depois as capas do SteamGridDB com logo.
        if let Some((sid, k)) = sgdb {
            art.cover = first_saved(&online::sgdb_assets("grids_clean", sid, k), dir, &stem("cover", id), portrait);
            mark(&art.cover, true, &g.title);
        }
        if art.cover.is_none() {
            if let Some(s) = &steam {
                art.cover = first_saved(&s.portrait, dir, &stem("cover", id), portrait);
                mark(&art.cover, false, &g.title);
            }
        }
        if art.cover.is_none() {
            if let Some((sid, k)) = sgdb {
                art.cover = first_saved(&online::sgdb_assets("grids", sid, k), dir, &stem("cover", id), portrait);
                mark(&art.cover, false, &g.title);
            }
        }
    }
    if need.hero {
        if let Some(s) = &steam {
            art.hero = first_saved(&s.hero, dir, &stem("hero", id), wide);
        }
        if art.hero.is_none() {
            if let Some((sid, k)) = sgdb {
                art.hero = first_saved(&online::sgdb_assets("heroes", sid, k), dir, &stem("hero", id), |i| i.w >= 600);
            }
        }
        if art.hero.is_none() {
            if let Some(s) = &steam {
                art.wide = first_saved(&s.hero_with_logo, dir, &stem("wide", id), wide);
            }
        }
    }
    if need.logo {
        if let Some(s) = &steam {
            art.logo = s.logo.iter().find_map(|u| save_logo(u, dir, &stem("logo", id), false));
        }
        if art.logo.is_none() {
            if let Some((sid, k)) = sgdb {
                art.logo = online::sgdb_assets("logos", sid, k).iter().find_map(|u| save_logo(u, dir, &stem("logo", id), false));
            }
        }
        if art.logo.is_none() {
            for q in &queries {
                if let Some(u) = online::wikipedia_logo(q).or_else(|| online::commons_logo(q)) {
                    online = true;
                    art.logo = save_logo(&u, dir, &stem("logo", id), true);
                    if art.logo.is_some() {
                        break;
                    }
                }
            }
        }
    }
    // Sem Steam nem SteamGridDB (jogos de console, exclusivos): imagem principal da Wikipedia.
    // Capa de caixa é vertical; arte larga vira fundo.
    let still_cover = need.cover && art.cover.is_none();
    let still_hero = need.hero && art.hero.is_none() && art.wide.is_none();
    if still_cover || still_hero {
        for q in &queries {
            let Some(u) = online::wikipedia_cover(q) else { continue };
            online = true;
            let Some(img) = fetch_img(&u) else { continue };
            if img.w < 200 {
                continue;
            }
            if img.h > img.w && still_cover {
                art.cover = save(&img, dir, &stem("cover", id));
            } else if still_hero {
                art.wide = save(&img, dir, &stem("wide", id));
            }
            break;
        }
    }
    (art, online)
}

/// Arte do resultado escolhido na busca ("é este jogo"): fundo sem logo, capa, logo e ícone.
pub fn fetch_match(m: &ArtMatch, game_id: &str, dir: &Path, sgdb_key: Option<&str>) -> Art {
    let key = sgdb_key.filter(|k| !k.trim().is_empty());
    let sgdb = key.and_then(|k| m.sgdb_id.or_else(|| online::sgdb_game_id(&m.name, k)).map(|i| (i, k)));
    let steam = m.steam_appid.map(online::steam_assets);
    // Arquivos novos a cada escolha (o cache de imagens da UI é por caminho).
    let tag = format!("{game_id}#{}", now_secs());
    let mut art = Art::default();
    let sg = |kind: &str| sgdb.map(|(i, k)| online::sgdb_assets(kind, i, k)).unwrap_or_default();
    let mut hero: Vec<String> = steam.as_ref().map(|s| s.hero.clone()).unwrap_or_default();
    hero.extend(sg("heroes"));
    hero.extend(m.wiki.clone());
    art.hero = first_saved(&hero, dir, &stem("pick_hero", &tag), |i| i.w >= 300 && i.w > i.h);
    if art.hero.is_none() {
        art.wide = first_saved(&steam.as_ref().map(|s| s.hero_with_logo.clone()).unwrap_or_default(), dir, &stem("pick_wide", &tag), |i| i.w >= 300);
    }
    // Capa: cada grupo sabe se traz o logo impresso; a marca ao lado do arquivo decide se o logo vai por cima.
    let portrait = |i: &Img| i.h > i.w && i.w >= 200;
    let groups: [(Vec<String>, bool); 4] = [
        (steam.as_ref().map(|s| s.portrait.clone()).unwrap_or_default(), false),
        (m.wiki.clone().into_iter().collect(), false),
        (sg("grids_clean"), true),
        (sg("grids"), false),
    ];
    for (urls, clean) in groups {
        art.cover = first_saved(&urls, dir, &stem("pick_cover", &tag), portrait);
        if art.cover.is_some() {
            mark_cover(&art.cover, clean, &m.name);
            break;
        }
    }
    let mut logos = steam.as_ref().map(|s| s.logo.clone()).unwrap_or_default();
    logos.extend(sg("logos"));
    art.logo = logos.iter().find_map(|u| save_logo(u, dir, &stem("pick_logo", &tag), false));
    art.icon = first_saved(&sg("icons"), dir, &stem("pick_icon", &tag), |i| i.w >= 64 && i.h >= 64);
    art
}

/// Miniatura de um resultado da busca, baixada para o cache (a UI desenha do disco).
pub fn thumb(url: &str, dir: &Path) -> Option<PathBuf> {
    let d = dir.join("thumbs");
    let st = format!("t_{:016x}", fnv(url.as_bytes()));
    for ext in ["jpg", "png", "webp"] {
        let p = d.join(format!("{st}.{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    let img = fetch_img(url)?;
    save(&img, &d, &st)
}
