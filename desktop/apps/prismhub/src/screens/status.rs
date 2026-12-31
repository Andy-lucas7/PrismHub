//! Ícones de status compartilhados (modo portátil, modo tela, sobreposição): rede de verdade
//! (cabo, Wi-Fi com intensidade, dados móveis, sem rede, sem internet), bateria só quando o
//! aparelho tem uma (com carregando) e o relógio. Também a marca do PrismHub (o gato).

use nivra::compositor::TextureId;

use super::handheld::paint::{basis, Font, Painter, Rect, DISPLAY};
use crate::system::{Connection, DeviceStatus};

/// Hora local "21:32".
pub fn clock_text() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// Desenha os ícones da direita para a esquerda, terminando em `right` (px) e centrados em `cy`.
/// `u` = escala (1.0 = tamanho do canvas). Devolve a largura usada.
pub fn draw_status(p: &mut Painter<'_>, z: u32, status: &DeviceStatus, right: f32, cy: f32, u: f32, color: [f32; 4], still: bool) -> f32 {
    let gap = 16.0 * u;
    let mut x = right;

    // Relógio.
    let font = Font::new(DISPLAY, 19.5 * u, 600);
    let clock = clock_text();
    let l = p.measure("st.clock", &clock, font, 0.0);
    x -= l.width;
    p.text(z, "st.clock", &clock, font, [x, cy - l.height * 0.5], color);

    // Bateria, só se existir: a mesma pílula do Android (o número vai dentro).
    if let Some(b) = status.battery {
        // Medidas do Android (40×20 dp ao lado de um relógio de 17 sp) na escala do nosso relógio.
        let k = u * 19.5 / 17.0;
        x -= 10.0 * k + 40.0 * k;
        super::battery::pill(p, z, Rect::new(x, cy - 10.0 * k, 40.0 * k, 20.0 * k), b.percent, b.charging || b.plugged, still || b.saver, k, color[3]);
    }

    // Rede.
    x -= gap + 26.0 * u;
    network_icon(p, z, Rect::new(x, cy - 9.5 * u, 26.0 * u, 19.0 * u), status, u * 1.18, color);
    right - x
}

/// Ícone de rede, nas unidades do pincel (px no portátil, desenho no modo tela).
pub fn network_icon(p: &mut nivra::Painter<'_>, z: u32, r: Rect, status: &DeviceStatus, u: f32, color: [f32; 4]) {
    let dim = [color[0], color[1], color[2], color[3] * 0.3];
    let net = &status.network;
    let c = r.center();
    // Caixa do leque: larga o bastante para o raio ser a altura toda.
    let fan = Rect::new(c[0] - 12.5 * u, r.y, 25.0 * u, 16.0 * u);
    match net.connection {
        Connection::Wifi { signal } => {
            let level = if signal >= 70 { 3 } else if signal >= 35 { 2 } else { 1 };
            if level < 3 {
                wifi_fan(p, z, fan, 3, dim);
            }
            wifi_fan(p, z + 1, fan, level, color);
        }
        Connection::None => {
            wifi_fan(p, z, fan, 3, dim);
            p.rect_rot(z + 1, Rect::new(c[0] - 1.3 * u, c[1] - 11.0 * u, 2.6 * u, 20.0 * u), 1.3 * u, color, -0.8);
        }
        Connection::Ethernet => {
            // Plugue cheio: corpo, os três contatos vazados em escuro e o cabo.
            p.rect(z, Rect::new(c[0] - 8.0 * u, r.y + 1.0 * u, 16.0 * u, 12.0 * u), 3.0 * u, color);
            for i in 0..3 {
                p.rect(z + 1, Rect::new(c[0] - 4.6 * u + i as f32 * 3.8 * u, r.y + 3.5 * u, 1.6 * u, 3.5 * u), 0.5 * u, [0.0, 0.0, 0.0, 0.55 * color[3]]);
            }
            p.rect(z, Rect::new(c[0] - 1.5 * u, r.y + 12.0 * u, 3.0 * u, 5.0 * u), 1.0 * u, color);
        }
        Connection::Mobile => {
            for i in 0..4 {
                let h = (4.0 + i as f32 * 3.5) * u;
                p.rect(z, Rect::new(r.x + 2.0 * u + i as f32 * 5.0 * u, r.bottom() - h, 3.2 * u, h), 1.0 * u, color);
            }
        }
    }
    if net.connection != Connection::None && !net.internet {
        // Sem internet: um ponto de alerta âmbar no canto.
        let b = Rect::new(r.right() - 5.0 * u, r.bottom() - 6.0 * u, 8.0 * u, 8.0 * u);
        p.rect(z + 1, b, 4.0 * u, [1.0, 0.72, 0.25, color[3]]);
    }
}

/// Grava um ícone embutido no disco uma vez (o motor carrega imagens por caminho).
pub fn icon_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join("PrismHub").join("icons");
    let path = dir.join(name);
    if std::fs::metadata(&path).map_or(true, |m| m.len() != bytes.len() as u64) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&path, bytes);
    }
    path
}

/// Os arcos do Wi-Fi no disco. A abertura do app chama fora da thread da janela.
pub fn wifi_files() -> &'static [std::path::PathBuf; 3] {
    static FILES: std::sync::OnceLock<[std::path::PathBuf; 3]> = std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        [
            icon_file("arc1.png", include_bytes!("../../assets/icons/arc1.png")),
            icon_file("arc2.png", include_bytes!("../../assets/icons/arc2.png")),
            icon_file("arc3.png", include_bytes!("../../assets/icons/arc3.png")),
        ]
    })
}

/// Wi-Fi em três arcos de pontas redondas; `level` (1 a 3) é quantos acendem.
fn wifi_fan(p: &mut nivra::Painter<'_>, z: u32, r: Rect, level: usize, color: [f32; 4]) {
    p.image_contain(z, &wifi_files()[level - 1], r, [0.5, 0.5], color);
}

/// Marca do PrismHub: a cabeça do gato (corpo arredondado, orelha translúcida e dois olhos).
pub fn cat_mark(p: &mut Painter<'_>, z: u32, center: [f32; 2], size: f32, color: [f32; 4]) {
    // O gato de verdade (a mesma silhueta do app Android), nítido, sem brilho nem halo.
    if let Some(a) = crate::screens::tv::MARK.get() {
        let pose = crate::ui::mark::pose(color[3]);
        crate::ui::mark::set_rect(center[0], center[1], size * 0.6);
        let place = prism_cat::CatPlacement::centered(center, size);
        a.draw(p.canvas_at(z), z, place, &pose);
        return;
    }
    let s = size / 100.0;
    let body = Rect::new(center[0] - 50.0 * s, center[1] - 28.0 * s, 100.0 * s, 66.0 * s);
    p.rect(z, body, 30.0 * s, color);
    // Orelha esquerda (sólida) e direita (translúcida), quadrados girados.
    let ear = |dx: f32, a: f32, p: &mut Painter<'_>| {
        let q = nivra::compositor::QuadInstance::new([center[0] + dx * s, center[1] - 30.0 * s], [16.0 * s, 16.0 * s], basis(1.0, 1.4, 0.785), 1.0)
            .radius(4.0 * s)
            .color([color[0], color[1], color[2], color[3] * a]);
        p.push(z, TextureId::WHITE, q);
    };
    ear(-32.0, 1.0, p);
    ear(32.0, 0.45, p);
    let eye = [0.04, 0.04, 0.05, color[3]];
    for dx in [-16.6f32, 17.0] {
        p.rect(z + 1, Rect::new(center[0] + dx * s - 6.7 * s, center[1] + 3.5 * s, 13.4 * s, 19.3 * s), 6.7 * s, eye);
    }
}
