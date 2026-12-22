//! Ícones de status compartilhados (modo portátil, modo tela, sobreposição): rede de verdade
//! (cabo, Wi-Fi com intensidade, dados móveis, sem rede, sem internet), bateria só quando o
//! aparelho tem uma (com carregando) e o relógio. Também a marca do PrismHub (o gato).

use prism_engine::compositor::{QuadInstance, TextureId};

use super::handheld::paint::{basis, Font, Painter, Rect, BODY, DISPLAY, IDENTITY};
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
            let q = QuadInstance::new([c[0] + dx * u, c[1] + dy * u], [1.0 * u, 3.0 * u], basis(1.0, 1.0, 0.45), 1.0).radius(0.6 * u).color(dark);
            p.quad(z, TextureId::WHITE, q);
        }
    }
}

/// Primitivas que o ícone de rede precisa; o modo portátil (pixels) e o modo tela (unidades do
/// desenho) implementam, assim o ícone é um só.
pub trait StatusPaint {
    fn s_rect(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4]);
    fn s_stroke(&mut self, z: u32, r: Rect, radius: f32, width: f32, color: [f32; 4]);
    /// Retângulo girado em torno do centro (`angle` em rad).
    fn s_rect_rot(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4], angle: f32);
    /// Barra inclinada (o risco do "sem rede").
    fn s_slash(&mut self, z: u32, center: [f32; 2], w: f32, h: f32, radius: f32, color: [f32; 4]);
    /// Arco de Wi-Fi: contorno de círculo de raio `rad` em `base`, recortado ao retângulo dado.
    fn s_arc(&mut self, z: u32, base: [f32; 2], rad: f32, width: f32, color: [f32; 4], clip_c: [f32; 2], clip_half: [f32; 2]);
}

impl StatusPaint for Painter<'_> {
    fn s_rect(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4]) {
        self.rect(z, r, radius, color);
    }
    fn s_stroke(&mut self, z: u32, r: Rect, radius: f32, width: f32, color: [f32; 4]) {
        self.stroke(z, r, radius, width, color);
    }
    fn s_rect_rot(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4], angle: f32) {
        self.rect_rot(z, r, radius, color, angle);
    }
    fn s_slash(&mut self, z: u32, c: [f32; 2], w: f32, h: f32, radius: f32, color: [f32; 4]) {
        let q = QuadInstance::new(c, [w, h], basis(1.0, 1.0, -0.8), 1.0).radius(radius).color(color);
        self.quad(z, TextureId::WHITE, q);
    }
    fn s_arc(&mut self, z: u32, base: [f32; 2], rad: f32, width: f32, color: [f32; 4], clip_c: [f32; 2], clip_half: [f32; 2]) {
        let q = QuadInstance::new(base, [rad, rad], IDENTITY, 1.0).radius(rad).color([0.0; 4]).border(width, color).clip(clip_c, clip_half, 0.0);
        self.quad(z, TextureId::WHITE, q);
    }
}

impl StatusPaint for crate::screens::tv::paint::Painter<'_> {
    fn s_rect(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4]) {
        self.rect(z, crate::screens::tv::paint::R::new(r.x, r.y, r.w, r.h), radius, color);
    }
    fn s_stroke(&mut self, z: u32, r: Rect, radius: f32, width: f32, color: [f32; 4]) {
        self.stroke(z, crate::screens::tv::paint::R::new(r.x, r.y, r.w, r.h), radius, width, color);
    }
    fn s_rect_rot(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4], angle: f32) {
        let k = self.k;
        let c = r.center();
        let q = QuadInstance::new([c[0] * k, c[1] * k], [r.w * 0.5 * k, r.h * 0.5 * k], basis(1.0, 1.0, angle), 1.0).radius(radius * k).color(color);
        self.push(z, TextureId::WHITE, q);
    }
    fn s_slash(&mut self, z: u32, c: [f32; 2], w: f32, h: f32, radius: f32, color: [f32; 4]) {
        let k = self.k;
        let q = QuadInstance::new([c[0] * k, c[1] * k], [w * k, h * k], basis(1.0, 1.0, -0.8), 1.0).radius(radius * k).color(color);
        self.push(z, TextureId::WHITE, q);
    }
    fn s_arc(&mut self, z: u32, base: [f32; 2], rad: f32, width: f32, color: [f32; 4], clip_c: [f32; 2], clip_half: [f32; 2]) {
        let k = self.k;
        let q = QuadInstance::new([base[0] * k, base[1] * k], [rad * k, rad * k], IDENTITY, 1.0)
            .radius(rad * k)
            .color([0.0; 4])
            .border(width * k, color)
            .clip([clip_c[0] * k, clip_c[1] * k], [clip_half[0] * k, clip_half[1] * k], 0.0);
        self.push(z, TextureId::WHITE, q);
    }
}

pub fn network_icon<P: StatusPaint>(p: &mut P, z: u32, r: Rect, status: &DeviceStatus, u: f32, color: [f32; 4]) {
    let dim = [color[0], color[1], color[2], color[3] * 0.3];
    let net = &status.network;
    match net.connection {
        Connection::Wifi { signal } => {
            let lit = if signal >= 70 { 3 } else if signal >= 35 { 2 } else { 1 };
            wifi_fan(p, z, r, u, |i| if i < lit { color } else { dim });
        }
        Connection::None => {
            wifi_fan(p, z, r, u, |_| dim);
            p.s_slash(z, r.center(), 1.1 * u, 10.0 * u, u, color);
        }
        Connection::Ethernet => {
            // Plugue: corpo, três contatos e o cabo, com um Wi-Fi pequeno no canto inferior esquerdo.
            let c = r.center();
            p.s_stroke(z, Rect::new(c[0] - 7.0 * u, r.y + 1.0 * u, 14.0 * u, 10.0 * u), 2.0 * u, 1.6 * u, color);
            for i in 0..3 {
                p.s_rect(z, Rect::new(c[0] - 4.5 * u + i as f32 * 3.6 * u, r.y + 3.5 * u, 1.6 * u, 3.0 * u), 0.5 * u, color);
            }
            p.s_rect(z, Rect::new(c[0] - 0.9 * u, r.y + 11.0 * u, 1.8 * u, 3.0 * u), 0.6 * u, color);
            let small = Rect::new(r.x - 4.0 * u, r.bottom() - 9.0 * u, 12.0 * u, 9.0 * u);
            wifi_fan(p, z + 1, small, u * 0.5, |_| color);
        }
        Connection::Mobile => {
            for i in 0..4 {
                let h = (4.0 + i as f32 * 3.5) * u;
                p.s_rect(z, Rect::new(r.x + 2.0 * u + i as f32 * 5.0 * u, r.bottom() - h, 3.2 * u, h), 1.0 * u, color);
            }
        }
    }
    if net.connection != Connection::None && !net.internet {
        // Sem internet: um ponto de alerta âmbar no canto.
        let b = Rect::new(r.right() - 5.0 * u, r.bottom() - 6.0 * u, 8.0 * u, 8.0 * u);
        p.s_rect(z + 1, b, 4.0 * u, [1.0, 0.72, 0.25, color[3]]);
    }
}

/// Leque do Wi-Fi: três arcos (contorno de círculo recortado) e o ponto.
fn wifi_fan<P: StatusPaint>(p: &mut P, z: u32, r: Rect, u: f32, color_of: impl Fn(usize) -> [f32; 4]) {
    let base = [r.x + r.w * 0.5, r.bottom() - 1.0 * u];
    p.s_rect(z, Rect::new(base[0] - 1.6 * u, base[1] - 3.2 * u, 3.2 * u, 3.2 * u), 1.6 * u, color_of(0));
    for i in 0..3 {
        let rad = (6.0 + i as f32 * 4.6) * u;
        p.s_arc(z, base, rad, 1.9 * u, color_of(i), [base[0], base[1] - rad * 0.5], [rad * 0.74, rad * 0.5]);
    }
}

/// Marca do PrismHub: a cabeça do gato (corpo arredondado, orelha translúcida e dois olhos).
pub fn cat_mark(p: &mut Painter<'_>, z: u32, center: [f32; 2], size: f32, color: [f32; 4]) {
    // O gato de verdade (a mesma silhueta do app Android), nítido, sem brilho nem halo.
    if let Some(a) = crate::screens::tv::MARK.get() {
        let pose = crate::ui::mark::pose(color[3]);
        crate::ui::mark::set_rect(center[0], center[1], size * 0.6);
        let place = prism_cat::CatPlacement::centered(center, size);
        if z >= super::handheld::paint::FRONT_Z {
            a.draw(p.front, z, place, &pose);
        } else {
            a.draw(p.canvas, z, place, &pose);
        }
        return;
    }
    let s = size / 100.0;
    let body = Rect::new(center[0] - 50.0 * s, center[1] - 28.0 * s, 100.0 * s, 66.0 * s);
    p.rect(z, body, 30.0 * s, color);
    // Orelha esquerda (sólida) e direita (translúcida), quadrados girados.
    let ear = |dx: f32, a: f32, p: &mut Painter<'_>| {
        let q = QuadInstance::new([center[0] + dx * s, center[1] - 30.0 * s], [16.0 * s, 16.0 * s], basis(1.0, 1.4, 0.785), 1.0)
            .radius(4.0 * s)
            .color([color[0], color[1], color[2], color[3] * a]);
        p.quad(z, TextureId::WHITE, q);
    };
    ear(-32.0, 1.0, p);
    ear(32.0, 0.45, p);
    let eye = [0.04, 0.04, 0.05, color[3]];
    for dx in [-16.6f32, 17.0] {
        p.rect(z + 1, Rect::new(center[0] + dx * s - 6.7 * s, center[1] + 3.5 * s, 13.4 * s, 19.3 * s), 6.7 * s, eye);
    }
}
