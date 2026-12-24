//! Ícones de status compartilhados (modo portátil, modo tela, sobreposição): rede de verdade
//! (cabo, Wi-Fi com intensidade, dados móveis, sem rede, sem internet), bateria só quando o
//! aparelho tem uma (com carregando) e o relógio. Também a marca do PrismHub (o gato).

use nivra::compositor::TextureId;

use super::handheld::paint::{basis, Font, Painter, Rect, BODY, DISPLAY};
use crate::system::{Connection, DeviceStatus};

/// Hora local "21:32".
pub fn clock_text() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// Desenha os ícones da direita para a esquerda, terminando em `right` (px) e centrados em `cy`.
/// `u` = escala (1.0 = tamanho do canvas). Devolve a largura usada.
pub fn draw_status(p: &mut Painter<'_>, z: u32, status: &DeviceStatus, right: f32, cy: f32, u: f32, color: [f32; 4]) -> f32 {
    let gap = 16.0 * u;
    let mut x = right;

    // Relógio.
    let font = Font::new(DISPLAY, 19.5 * u, 600);
    let clock = clock_text();
    let l = p.measure("st.clock", &clock, font, 0.0);
    x -= l.width;
    p.text(z, "st.clock", &clock, font, [x, cy - l.height * 0.5], color);

    // Bateria, só se existir.
    if let Some(b) = status.battery {
        x -= gap;
        let pct = format!("{}%", b.percent);
        let font = Font::new(BODY, 15.0 * u, 500);
        let l = p.measure("st.batt", &pct, font, 0.0);
        x -= l.width;
        p.text(z, "st.batt", &pct, font, [x, cy - l.height * 0.5], color);
        x -= 6.0 * u + 28.0 * u;
        battery_icon(p, z, Rect::new(x, cy - 7.0 * u, 28.0 * u, 14.0 * u), b.percent, b.charging || b.plugged, u, color);
    }

    // Rede.
    x -= gap + 26.0 * u;
    network_icon(p, z, Rect::new(x, cy - 9.5 * u, 26.0 * u, 19.0 * u), status, u * 1.18, color);
    right - x
}

pub fn battery_icon(p: &mut Painter<'_>, z: u32, r: Rect, percent: u8, charging: bool, u: f32, color: [f32; 4]) {
    let body = Rect::new(r.x + u, r.y + u, 23.0 * u, 12.0 * u);
    p.stroke(z, body, 3.0 * u, 1.5 * u, color);
    p.rect(z, Rect::new(body.right() + 1.0 * u, r.y + 4.5 * u, 2.0 * u, 5.0 * u), u, color);
    let low = percent <= 15 && !charging;
    let fill = if charging {
        [0.45, 0.95, 0.85, color[3]]
    } else if low {
        [1.0, 0.35, 0.32, color[3]]
    } else {
        color
    };
    let inner = body.inset(2.0 * u);
    let w = inner.w * (percent.min(100) as f32 / 100.0).max(0.08);
    p.rect(z, Rect::new(inner.x, inner.y, w, inner.h), 1.5 * u, fill);
    if charging {
        // Raio: dois traços inclinados (o compositor não tem polígonos).
        let c = body.center();
        let dark = [0.0, 0.0, 0.0, 0.85 * color[3]];
        for (dx, dy) in [(-1.2f32, -1.6f32), (1.2, 1.6)] {
            p.rect_rot(z, Rect::new(c[0] + (dx - 1.0) * u, c[1] + (dy - 3.0) * u, 2.0 * u, 6.0 * u), 0.6 * u, dark, 0.45);
        }
    }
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

/// Wi-Fi em três arcos de pontas redondas; `level` (1 a 3) é quantos acendem.
fn wifi_fan(p: &mut nivra::Painter<'_>, z: u32, r: Rect, level: usize, color: [f32; 4]) {
    static FILES: std::sync::OnceLock<[std::path::PathBuf; 3]> = std::sync::OnceLock::new();
    let files = FILES.get_or_init(|| {
        [
            icon_file("arc1.png", include_bytes!("../../assets/icons/arc1.png")),
            icon_file("arc2.png", include_bytes!("../../assets/icons/arc2.png")),
            icon_file("arc3.png", include_bytes!("../../assets/icons/arc3.png")),
        ]
    });
    p.image_contain(z, &files[level - 1], r, [0.5, 0.5], color);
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
