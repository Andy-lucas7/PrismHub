//! Ícones grandes dos apps, com a cor de cada um. O Windows entrega até 256 px; aqui sai a folga
//! transparente em volta e o resultado fica no disco, pronto para a próxima vez.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use image::imageops::FilterType;
use image::RgbaImage;

/// Lado do ícone guardado: o bastante para o foco numa tela 4K.
const SIDE: u32 = 208;

#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub path: PathBuf,
    /// Cor que mais aparece nele.
    pub color: [f32; 3],
    /// Já é um quadrado cheio: cobre o botão inteiro.
    pub full: bool,
}

pub struct Icons {
    ready: HashMap<u64, Option<Icon>>,
    asked: HashSet<u64>,
    tx: mpsc::Sender<String>,
    rx: mpsc::Receiver<(u64, Option<Icon>)>,
}

fn key(id: &str) -> u64 {
    // FNV-1a: estável entre versões, ao contrário do hash padrão.
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// O nome do arquivo já conta a cor e o formato: `{chave}-{rrggbb}[-f].png`.
fn parse(path: &Path) -> Option<(u64, Icon)> {
    let mut parts = path.file_stem()?.to_str()?.split('-');
    let k = u64::from_str_radix(parts.next()?, 16).ok()?;
    let c = u32::from_str_radix(parts.next()?, 16).ok()?;
    let color = [16, 8, 0].map(|s| ((c >> s) & 0xFF) as f32 / 255.0);
    Some((k, Icon { path: path.to_path_buf(), color, full: parts.next() == Some("f") }))
}

fn name(k: u64, color: [u8; 3], full: bool) -> String {
    format!("{k:016x}-{:02x}{:02x}{:02x}{}.png", color[0], color[1], color[2], if full { "-f" } else { "" })
}

impl Icons {
    pub fn start() -> Self {
        // A pasta muda quando o recorte muda: o que já estava no disco saiu com o fio em volta.
        let base = prism_library::Library::default_dir();
        let _ = std::fs::remove_dir_all(base.join("pcicons"));
        let dir = base.join("pcicons2");
        let ready = std::fs::read_dir(&dir)
            .map(|d| d.flatten().filter_map(|e| parse(&e.path())).map(|(k, i)| (k, Some(i))).collect())
            .unwrap_or_default();
        let (tx, inbox) = mpsc::channel::<String>();
        let (out, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-pcicons".into()).spawn(move || {
            crate::ui::dialogs::com_init();
            let _ = std::fs::create_dir_all(&dir);
            while let Ok(id) = inbox.recv() {
                let k = key(&id);
                if out.send((k, make(&dir, k, &id))).is_err() {
                    return;
                }
            }
        });
        Self { ready, asked: HashSet::new(), tx, rx }
    }

    /// O ícone do app; na primeira vez pede e devolve `None` até ficar pronto.
    pub fn get(&mut self, id: &str) -> Option<&Icon> {
        let k = key(id);
        if !self.ready.contains_key(&k) && self.asked.insert(k) {
            let _ = self.tx.send(id.to_string());
        }
        self.ready.get(&k)?.as_ref()
    }

    /// `true` = chegou algum.
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        for (k, i) in self.rx.try_iter() {
            any |= i.is_some();
            self.ready.insert(k, i);
        }
        any
    }
}

/// O nome do Shell de um app: o caminho, ou o id dentro da pasta de apps.
pub fn shell_name(id: &str) -> String {
    let path = id.starts_with("\\\\") || id.as_bytes().get(1) == Some(&b':');
    if path { id.to_string() } else { format!("shell:AppsFolder\\{id}") }
}

fn make(dir: &Path, k: u64, id: &str) -> Option<Icon> {
    let (w, h, px) = crate::overlay::apps::icon_pixels(&shell_name(id), 256)?;
    let (img, color, full) = polish(RgbaImage::from_raw(w, h, px)?)?;
    let path = dir.join(name(k, color, full));
    img.save(&path).ok()?;
    parse(&path).map(|p| p.1)
}

/// Retângulo do que aparece, ignorando `skip` pixels em volta da imagem.
fn bounds(img: &RgbaImage, skip: u32) -> Option<(u32, u32, u32, u32)> {
    bounds_in(img, (skip, skip, img.width().checked_sub(skip + 1)?, img.height().checked_sub(skip + 1)?))
}

fn bounds_in(img: &RgbaImage, (l, t, r, b): (u32, u32, u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in t..=b {
        for x in l..=r {
            if img.get_pixel(x, y)[3] > 12 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    (x0 <= x1).then_some((x0, y0, x1, y1))
}

/// Programa sem ícone grande: o Windows entrega o pequeno no meio, cercado por um fio quadrado.
/// Devolve o retângulo do ícone de dentro quando é esse o caso.
fn inside_frame(img: &RgbaImage, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Option<(u32, u32, u32, u32)> {
    /// Espessura máxima do fio e vão vazio mínimo entre ele e o ícone.
    // O fio do Windows tem 5 px num quadro de 256, com os cantos arredondados.
    const LINE: u32 = 6;
    const GAP: u32 = 8;
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    if w < img.width() / 2 || w.abs_diff(h) > LINE || w <= 2 * (LINE + GAP) || h <= 2 * (LINE + GAP) {
        return None;
    }
    // Os quatro lados precisam ser um traço contínuo; os cantos podem ser arredondados.
    let seen = |x: u32, y: u32| img.get_pixel(x, y)[3] > 12;
    let (cx, cy) = (x0 + w / 8..=x1 - w / 8, y0 + h / 8..=y1 - h / 8);
    let sides = cx.clone().all(|x| seen(x, y0) && seen(x, y1)) && cy.clone().all(|y| seen(x0, y) && seen(x1, y));
    if !sides {
        return None;
    }
    let empty = |k: u32| cx.clone().all(|x| !seen(x, y0 + k) && !seen(x, y1 - k)) && cy.clone().all(|y| !seen(x0 + k, y) && !seen(x1 - k, y));
    let thick = (1..=LINE).find(|&k| empty(k))?;
    if !(thick..thick + GAP).all(empty) {
        return None;
    }
    // Para dentro do fio e dos cantos dele.
    let k = (thick + GAP).max(w / 8);
    bounds_in(img, (x0 + k, y0 + k, x1 - k, y1 - k))
}

/// Corta a folga, reduz, e diz a cor e se o desenho é um quadrado cheio.
fn polish(img: RgbaImage) -> Option<(RgbaImage, [u8; 3], bool)> {
    let (mut x0, mut y0, mut x1, mut y1) = bounds(&img, 0)?;
    if let Some(inner) = inside_frame(&img, (x0, y0, x1, y1)) {
        (x0, y0, x1, y1) = inner;
    }
    // Quadrado em volta do desenho, para não esticar os que são largos ou altos.
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let side = w.max(h);
    let mut sq = RgbaImage::new(side, side);
    image::imageops::overlay(&mut sq, &*image::imageops::crop_imm(&img, x0, y0, w, h), i64::from((side - w) / 2), i64::from((side - h) / 2));
    let solid = sq.pixels().filter(|p| p[3] > 240).count() as f32 / (side * side) as f32;
    let full = w.abs_diff(h) * 20 < side && solid > 0.93;
    // Média pesada pela saturação: o branco e o cinza do desenho não apagam a cor dele.
    let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
    for p in sq.pixels() {
        let c = [p[0], p[1], p[2]].map(f32::from);
        let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let weight = f32::from(p[3]) / 255.0 * (0.04 + (hi - lo) / 255.0);
        for i in 0..3 {
            sum[i] += c[i] * weight;
        }
        total += weight;
    }
    let color = sum.map(|c| (c / total.max(1e-3)).round().clamp(0.0, 255.0) as u8);
    let sq = if side == SIDE { sq } else { image::imageops::resize(&premultiply(sq), SIDE, SIDE, if side > SIDE { FilterType::Triangle } else { FilterType::CatmullRom }) };
    Some((if side == SIDE { sq } else { unmultiply(sq) }, color, full))
}

/// Reduzir com alfa solto escurece ou suja a borda: a conta é feita com ele multiplicado.
fn premultiply(mut i: RgbaImage) -> RgbaImage {
    for p in i.pixels_mut() {
        let a = u32::from(p[3]);
        for c in 0..3 {
            p[c] = (u32::from(p[c]) * a / 255) as u8;
        }
    }
    i
}

fn unmultiply(mut i: RgbaImage) -> RgbaImage {
    for p in i.pixels_mut() {
        let a = u32::from(p[3]).max(1);
        for c in 0..3 {
            p[c] = (u32::from(p[c]) * 255 / a).min(255) as u8;
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corta_a_folga_e_acha_a_cor() {
        let mut i = RgbaImage::new(256, 256);
        for y in 100..140 {
            for x in 90..150 {
                i.put_pixel(x, y, image::Rgba([220, 30, 40, 255]));
            }
        }
        let (out, c, full) = polish(i).unwrap();
        assert_eq!(out.dimensions(), (SIDE, SIDE));
        assert_eq!(c, [220, 30, 40]);
        assert!(!full);
        // O desenho, que era 60×40 no meio, agora vai de ponta a ponta na largura.
        assert!(out.get_pixel(2, SIDE / 2)[3] > 200 && out.get_pixel(SIDE / 2, 4)[3] == 0);
    }

    #[test]
    fn tira_o_fio_em_volta_do_icone_pequeno() {
        let mut i = RgbaImage::new(256, 256);
        // O fio medido num Windows real: 5 px, de fora para dentro, com os cantos transparentes.
        let ring = [(0, 38), (0, 38), (255, 77), (255, 51), (255, 26)];
        for (d, (v, a)) in ring.into_iter().enumerate() {
            let (lo, hi) = (d as u32, 255 - d as u32);
            for k in 12..244 {
                for (x, y) in [(k, lo), (k, hi), (lo, k), (hi, k)] {
                    i.put_pixel(x, y, image::Rgba([v, v, v, a]));
                }
            }
        }
        for y in 104..152 {
            for x in 104..152 {
                i.put_pixel(x, y, image::Rgba([220, 30, 40, 255]));
            }
        }
        let (out, c, full) = polish(i).unwrap();
        assert!(full);
        assert_eq!(c, [220, 30, 40]);
        assert!(out.get_pixel(3, 3)[0] > 200);
    }

    #[test]
    fn quadrado_cheio_cobre_o_botao() {
        let i = RgbaImage::from_pixel(128, 128, image::Rgba([10, 90, 200, 255]));
        assert!(polish(i).unwrap().2);
        assert!(polish(RgbaImage::new(64, 64)).is_none());
    }

    #[test]
    fn nome_do_arquivo_vai_e_volta() {
        let (k, i) = parse(Path::new(&name(key("Steam"), [1, 255, 16], true))).unwrap();
        assert_eq!(k, key("Steam"));
        assert!(i.full && i.color[1] == 1.0);
        assert!(parse(Path::new("solto.png")).is_none());
    }

    #[test]
    fn caminho_abre_direto_e_id_pela_pasta_de_apps() {
        assert_eq!(shell_name("C:\\a\\b.lnk"), "C:\\a\\b.lnk");
        assert_eq!(shell_name("Valve.Steam!App"), "shell:AppsFolder\\Valve.Steam!App");
    }
}
