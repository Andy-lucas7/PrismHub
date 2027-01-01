//! Imagens que o PrismHub desenha uma vez na GPU e usa como arquivo: a sombra borrada da Espiral e a
//! arte dos consoles sem capa.

use std::path::{Path, PathBuf};

use nivra::bake::{baked_path, BakeRun, Effect, Params, Recipe, RecipeSource, SourceImage};
use nivra::geom::cover_uv;
use nivra::images::{ImageCache, Need};

const SHADERS: &str = include_str!("baked.wgsl");

pub fn register(images: &mut ImageCache) {
    images.register_recipe("fade", Box::new(Fade(None)));
    images.register_recipe("blur", Box::new(Blur));
    images.register_recipe("console", Box::new(Console(None)));
    images.register_recipe("back", Box::new(Card(None)));
    images.register_recipe("ring", Box::new(Ring(None)));
    images.register_recipe("gloss", Box::new(Gloss(None)));
}

/// Fundo do verso de uma carta: o tom escuro da cor `main`.
pub fn card_back_path(main: [f32; 3], size: (u32, u32)) -> PathBuf {
    let hex = main.iter().fold(0u32, |v, &x| (v << 8) | (x.clamp(0.0, 1.0) * 255.0).round() as u32);
    baked_path("back", &format!("{}|{}|{hex}", size.0, size.1))
}

/// Máscara da borda do verso, com o raio dos cantos em px da saída.
pub fn card_ring_path(size: (u32, u32), radius: u32) -> PathBuf {
    baked_path("ring", &format!("{}|{}|{radius}", size.0, size.1))
}

/// A silhueta de uma logo inclinada, para o reflexo passar em diagonal por cima dela.
pub fn gloss_path(logo: &Path) -> PathBuf {
    baked_path("gloss", &logo.display().to_string())
}

/// Sombra borrada de uma capa da Espiral.
pub fn fade_path(art: &Path) -> PathBuf {
    baked_path("fade", &art.display().to_string())
}

/// Arte desfocada (contracapa e lados da caixa da Estante).
pub fn blur_path(art: &Path) -> PathBuf {
    baked_path("blur", &art.display().to_string())
}

/// Arte de um console sem capa: duas cores (0xRRGGBB), tamanho e o arquivo do logo.
pub fn console_path(colors: (u32, u32), size: (u32, u32), logo: Option<&Path>) -> PathBuf {
    let logo = logo.map(|p| p.display().to_string()).unwrap_or_default();
    baked_path("console", &format!("{}|{}|{}|{}|{logo}", colors.0, colors.1, size.0, size.1))
}

struct Card(Option<Effect>);

impl Recipe for Card {
    fn warm(&mut self, run: &BakeRun<'_>) {
        let t = std::time::Instant::now();
        self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_back"));
        if std::env::var_os("PRISM_PROF").is_some() {
            eprintln!("[prof] shader fs_back: {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
        }
    }

    fn source(&self, _args: &str) -> Option<RecipeSource> {
        None
    }

    fn draw(&mut self, run: &mut BakeRun<'_>, args: &str, _source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))> {
        let mut n = args.split('|').map(|v| v.parse::<u32>().unwrap_or(0));
        let size = (n.next()?.clamp(1, 1024), n.next()?.clamp(1, 1024));
        let h = n.next()?;
        let main = [((h >> 16) & 0xff) as f32 / 255.0, ((h >> 8) & 0xff) as f32 / 255.0, (h & 0xff) as f32 / 255.0, 1.0];
        let p = Params { a: main, c: [size.0 as f32, size.1 as f32, 0.0, 0.0], ..Params::default() };
        let blank = run.blank();
        let fx = self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_back"));
        Some((run.apply(fx, &blank, &blank, p, size), size))
    }
}

struct Ring(Option<Effect>);

impl Recipe for Ring {
    fn warm(&mut self, run: &BakeRun<'_>) {
        let t = std::time::Instant::now();
        self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_ring"));
        if std::env::var_os("PRISM_PROF").is_some() {
            eprintln!("[prof] shader fs_ring: {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
        }
    }

    fn source(&self, _args: &str) -> Option<RecipeSource> {
        None
    }

    fn draw(&mut self, run: &mut BakeRun<'_>, args: &str, _source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))> {
        let mut n = args.split('|').map(|v| v.parse::<u32>().unwrap_or(0));
        let size = (n.next()?.clamp(1, 1024), n.next()?.clamp(1, 1024));
        let radius = n.next()? as f32;
        let p = Params { c: [size.0 as f32, size.1 as f32, radius, 0.0], ..Params::default() };
        let blank = run.blank();
        let fx = self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_ring"));
        Some((run.apply(fx, &blank, &blank, p, size), size))
    }
}

struct Gloss(Option<Effect>);

impl Recipe for Gloss {
    fn warm(&mut self, run: &BakeRun<'_>) {
        let t = std::time::Instant::now();
        self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_shear"));
        if std::env::var_os("PRISM_PROF").is_some() {
            eprintln!("[prof] shader fs_shear: {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
        }
    }

    fn source(&self, args: &str) -> Option<RecipeSource> {
        Some(RecipeSource { path: PathBuf::from(args), need: Need::Contain(512.0, 256.0), required: true })
    }

    fn draw(&mut self, run: &mut BakeRun<'_>, _args: &str, source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))> {
        let src = source?;
        let (w, h) = (src.width.max(1) as f32, src.height.max(1) as f32);
        let fit = (512.0 / w).min(256.0 / h).min(1.0);
        let figure = [(w * fit).round().max(1.0), (h * fit).round().max(1.0)];
        // Folga transparente em volta: fora da figura o amostrador repete a beirada, também nos mips.
        let size = ((figure[0] + prism_cat::GLOSS_SLANT * figure[1]).ceil() as u32 + 16, figure[1] as u32 + 16);
        let p = Params { c: [size.0 as f32, size.1 as f32, figure[0], figure[1]], d: [prism_cat::GLOSS_SLANT, 0.0, 0.0, 0.0], ..Params::default() };
        let fx = self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_shear"));
        Some((run.apply(fx, &src.view, &src.view, p, size), size))
    }
}

struct Fade(Option<Effect>);

impl Recipe for Fade {
    fn warm(&mut self, run: &BakeRun<'_>) {
        self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_fade"));
    }

    fn source(&self, args: &str) -> Option<RecipeSource> {
        Some(RecipeSource { path: PathBuf::from(args), need: Need::Cover(320.0, 242.0), required: true })
    }

    fn draw(&mut self, run: &mut BakeRun<'_>, _args: &str, source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))> {
        let src = source?;
        let uv = cover_uv((src.width as f32, src.height as f32), (520.0, 394.0), (0.5, 0.5));
        // O dobro da resolução do Android (sigmas 11 e 26 a 160 px de largura).
        let (full, half) = ((320, 242), (160, 121));
        let art = run.copy(&src.view, uv, 1.0, full);
        let mid = run.blur(&art, 22.0, full);
        let small = run.copy(&art, [0.0, 0.0, 1.0, 1.0], 1.0, half);
        let heavy = run.blur(&small, 26.0, half);
        let fx = self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_fade"));
        Some((run.apply(fx, &mid, &heavy, Params::default(), full), full))
    }
}

struct Blur;

impl Recipe for Blur {
    fn source(&self, args: &str) -> Option<RecipeSource> {
        Some(RecipeSource { path: PathBuf::from(args), need: Need::Cover(192.0, 64.0), required: true })
    }

    fn draw(&mut self, run: &mut BakeRun<'_>, _args: &str, source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))> {
        let src = source?;
        // Pequena: o desfoque fica barato e a ampliação linear não mostra pixel.
        let size = (192, (192 * src.height / src.width.max(1)).clamp(64, 384));
        let small = run.copy(&src.view, [0.0, 0.0, 1.0, 1.0], 0.85, size);
        Some((run.blur(&small, 7.0, size), size))
    }
}

struct Console(Option<Effect>);

impl Recipe for Console {
    fn warm(&mut self, run: &BakeRun<'_>) {
        self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_console"));
    }

    fn source(&self, args: &str) -> Option<RecipeSource> {
        // Logo que não abre: a arte sai sem ele.
        let logo = args.splitn(5, '|').nth(4).filter(|p| !p.is_empty())?;
        Some(RecipeSource { path: PathBuf::from(logo), need: Need::Full, required: false })
    }

    fn draw(&mut self, run: &mut BakeRun<'_>, args: &str, source: Option<&SourceImage>) -> Option<(wgpu::TextureView, (u32, u32))> {
        let mut n = args.split('|').map(|v| v.parse::<u32>().unwrap_or(0));
        let (c1, c2) = (n.next()?, n.next()?);
        let size = (n.next()?.max(1), n.next()?.max(1));
        let rgb = |h: u32| [((h >> 16) & 0xff) as f32 / 255.0, ((h >> 8) & 0xff) as f32 / 255.0, (h & 0xff) as f32 / 255.0, 1.0];
        let (w, h) = (size.0 as f32, size.1 as f32);
        let mut p = Params { a: rgb(c1), b: rgb(c2), c: [w, h, 0.0, 0.0], d: [0.0; 4] };
        if let Some(logo) = source {
            let (lw, lh) = (logo.width.max(1) as f32, logo.height.max(1) as f32);
            let s = (w * 0.36 / lw).min(h * 0.09 / lh);
            let (tw, th) = (lw * s, lh * s);
            let pad = w.min(h) * 0.06;
            (p.c[2], p.c[3], p.d[0], p.d[1]) = (w - tw - pad, pad, tw, th);
        }
        // Sem logo, qualquer textura serve: o shader ignora (d.x = 0).
        let blank = run.blank();
        let tex = source.map_or(&blank, |s| &s.view);
        let fx = self.0.get_or_insert_with(|| run.effect(SHADERS, "fs_console"));
        Some((run.apply(fx, tex, tex, p, size), size))
    }
}
