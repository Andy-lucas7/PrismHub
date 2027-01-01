//! Menu rápido de Wi-Fi e de Bluetooth: lista de redes ou de aparelhos, conectar, desconectar,
//! parear e esquecer, tudo pelo controle. É um só, desenhado por cima do hub ou da sobreposição.

use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::net::{Net, Pin};
use super::paint::*;
use crate::system::radios::RadioWhich;

/// Ids de clique (não colidem com os das telas, que param bem antes).
const HOT: u32 = 900_000;
const HOT_SCRIM: u32 = HOT;
const HOT_PANEL: u32 = HOT + 1;
const HOT_CLOSE: u32 = HOT + 2;
const HOT_SWITCH: u32 = HOT + 3;
const HOT_REFRESH: u32 = HOT + 4;
const HOT_LOCATION: u32 = HOT + 5;
const HOT_EYE: u32 = HOT + 6;
const HOT_JOIN: u32 = HOT + 7;
const HOT_CANCEL: u32 = HOT + 8;
const HOT_FIELD: u32 = HOT + 9;
const HOT_ROW: u32 = HOT + 100;
const HOT_FORGET: u32 = HOT + 500;

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Switch,
    Refresh,
    Close,
    Row(usize),
    /// Pedir a localização: só existe enquanto ela falta.
    Location,
}

pub struct NetMenu {
    /// Redes ou aparelhos; ao fechar, o desenho continua com ele enquanto some.
    pub net: Net,
    appear: Spring,
    focus: Focus,
    first_row: usize,
    visible_rows: usize,
    /// Linha cuja lixeira está sob o mouse.
    bin: Option<usize>,
    pub pad: bool,
    /// Aberto na Home PC: vidro claro sobre a página bem desfocada, com esta dose de branco. Fica
    /// até o próximo abrir, para o menu sumir com a mesma cara.
    milk: Option<f32>,
}

impl Default for NetMenu {
    fn default() -> Self {
        Self { net: Net::default(), appear: Spring::expand(0.0), focus: Focus::Switch, first_row: 0, visible_rows: 6, bin: None, pad: false, milk: None }
    }
}

impl NetMenu {
    pub fn open(&mut self, which: RadioWhich, milk: Option<f32>) {
        *self = Self { pad: self.pad, milk, ..Self::default() };
        self.net.open(which);
        self.appear.set_target(1.0);
    }

    pub fn close(&mut self) {
        self.net.close();
        self.appear.set_target(0.0);
    }

    pub fn is_open(&self) -> bool {
        self.net.is_open()
    }

    /// Aberto ou ainda sumindo (precisa desenhar).
    pub fn visible(&self) -> bool {
        self.is_open() || self.appear.value > 0.02
    }

    pub fn focus_key(&self) -> u64 {
        let f = match self.focus {
            Focus::Switch => 1,
            Focus::Refresh => 2,
            Focus::Location => 3,
            Focus::Close => 4,
            Focus::Row(i) => 10 + i,
        };
        (f + self.net.pass.as_ref().map_or(0, |p| 1000 * (p.focus + 1)) + self.net.pin.as_ref().map_or(0, |p| 10_000 * (p.focus + 1))) as u64
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        let moving = self.appear.step(dt);
        let keep = self.focused_name();
        let changed = self.net.tick();
        if changed {
            self.keep_focus(keep);
        }
        moving || changed
    }

    fn focused_name(&self) -> Option<String> {
        match self.focus {
            Focus::Row(i) => self.net.items.get(i).map(|x| x.name().to_string()),
            _ => None,
        }
    }

    /// A lista muda sozinha: o foco segue o mesmo item, não a mesma posição.
    fn keep_focus(&mut self, name: Option<String>) {
        if let Focus::Row(i) = self.focus {
            let at = name.and_then(|n| self.net.items.iter().position(|x| x.name() == n));
            self.focus = match at {
                Some(j) => Focus::Row(j),
                None if self.net.items.is_empty() => Focus::Switch,
                None => Focus::Row(i.min(self.net.items.len() - 1)),
            };
        } else if self.focus == Focus::Switch && self.pad && !self.net.items.is_empty() {
            self.focus = Focus::Row(0);
        }
    }

    /// O mouse saiu de qualquer área clicável.
    pub fn unhover(&mut self) {
        self.bin = None;
    }

    pub fn nav(&mut self, a: NavAction) {
        self.bin = None;
        if self.net.nav_dialog(a) {
            return;
        }
        let n = self.net.items.len();
        let ask = self.net.needs_location;
        if self.focus == Focus::Location && !ask {
            self.focus = Focus::Switch;
        }
        match a {
            NavAction::Back | NavAction::Home => self.close(),
            NavAction::Move(Direction::Up) => {
                self.focus = match self.focus {
                    Focus::Row(0) => Focus::Switch,
                    Focus::Row(i) => Focus::Row(i - 1),
                    Focus::Location if n > 0 => Focus::Row(n - 1),
                    Focus::Location => Focus::Switch,
                    f => f,
                }
            }
            NavAction::Move(Direction::Down) => {
                self.focus = match self.focus {
                    Focus::Switch | Focus::Refresh | Focus::Close if n > 0 => Focus::Row(0),
                    Focus::Switch | Focus::Refresh | Focus::Close if ask => Focus::Location,
                    Focus::Row(i) if i + 1 < n => Focus::Row(i + 1),
                    Focus::Row(_) if ask => Focus::Location,
                    f => f,
                }
            }
            NavAction::Move(Direction::Right) if self.focus == Focus::Switch => self.focus = Focus::Refresh,
            NavAction::Move(Direction::Right) if self.focus == Focus::Refresh => self.focus = Focus::Close,
            NavAction::Move(Direction::Left) if self.focus == Focus::Close => self.focus = Focus::Refresh,
            NavAction::Move(Direction::Left) if self.focus == Focus::Refresh => self.focus = Focus::Switch,
            NavAction::PagePrev => self.scroll(-(self.visible_rows as isize)),
            NavAction::PageNext => self.scroll(self.visible_rows as isize),
            NavAction::Favorite => self.net.reload(true),
            NavAction::Options => {
                if let Focus::Row(i) = self.focus {
                    self.net.forget(i);
                }
            }
            NavAction::Confirm => match self.focus {
                Focus::Switch => self.net.toggle_radio(),
                Focus::Refresh => self.net.reload(true),
                Focus::Close => self.close(),
                Focus::Row(i) => self.net.primary(i),
                Focus::Location => self.net.ask_location(),
            },
            _ => {}
        }
    }

    fn scroll(&mut self, rows: isize) {
        let n = self.net.items.len();
        if n == 0 {
            return;
        }
        let at = match self.focus {
            Focus::Row(i) => i as isize,
            _ => self.first_row as isize,
        };
        self.focus = Focus::Row((at + rows).clamp(0, n as isize - 1) as usize);
    }

    /// Roda do mouse (`rows` positivo = descer).
    pub fn wheel(&mut self, rows: isize) {
        if self.net.pass.is_none() && self.net.pin.is_none() {
            self.scroll(rows);
        }
    }

    /// Clique ou passar do mouse (`act = false`). `false` = o id não é daqui.
    pub fn click(&mut self, id: u32, act: bool) -> bool {
        if id < HOT {
            return false;
        }
        if self.net.pin.is_some() {
            match id {
                HOT_JOIN if act => self.net.answer(true),
                HOT_CANCEL | HOT_CLOSE if act => self.net.answer(false),
                _ => {}
            }
            return true;
        }
        self.bin = (id >= HOT_FORGET && !act).then(|| (id - HOT_FORGET) as usize);
        if id == HOT_CLOSE {
            self.focus = Focus::Close;
        }
        if id >= HOT_FORGET {
            let i = (id - HOT_FORGET) as usize;
            self.focus = Focus::Row(i);
            if act {
                self.net.forget(i);
            }
        } else if id >= HOT_ROW {
            let i = (id - HOT_ROW) as usize;
            self.focus = Focus::Row(i);
            if act {
                self.net.primary(i);
            }
        } else if let Some(p) = &mut self.net.pass {
            match id {
                HOT_FIELD => p.focus = 0,
                HOT_EYE if act => p.show = !p.show,
                HOT_JOIN if act => self.net.join(),
                HOT_CANCEL | HOT_SCRIM | HOT_CLOSE if act => self.net.cancel_password(),
                _ => {}
            }
        } else {
            match id {
                HOT_SWITCH => self.focus = Focus::Switch,
                HOT_REFRESH => self.focus = Focus::Refresh,
                HOT_LOCATION => self.focus = Focus::Location,
                HOT_CLOSE => self.focus = Focus::Close,
                _ => {}
            }
            if act {
                match id {
                    HOT_SWITCH => self.net.toggle_radio(),
                    HOT_REFRESH => self.net.reload(true),
                    HOT_LOCATION => self.net.ask_location(),
                    HOT_CLOSE | HOT_SCRIM => self.close(),
                    _ => {}
                }
            }
        }
        true
    }

    // ───────────────────────── Desenho ─────────────────────────

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        if !self.visible() {
            return;
        }
        p.on_glass = self.milk.is_some();
        self.draw_menu(p, z);
        p.on_glass = false;
        p.set_opacity(1.0);
    }

    /// Fundo e cartão do menu.
    fn draw_card(&self, p: &mut Painter, z: u32, s: f32, full: Rect, r: Rect, k: f32) {
        let radius = 32.0 * s;
        let Some(milk) = self.milk else {
            p.rect(z, full, 0.0, [0.0, 0.0, 0.0, 0.55]);
            return p.glass_alpha(z + 1, r, radius, 0.92);
        };
        p.frosted(z, full, 0.0, 90.0 * s, 0.24, k);
        p.shadow(z + 1, r, radius, 60.0 * s, 30.0 * s, [0.0, 0.0, 0.0, 0.34]);
        p.frosted(z + 1, r, radius, 68.0 * s, 0.16, k);
        p.gradient(z + 1, r, radius, white(milk * 0.8), white(milk * 0.4), [0.0, 1.0]);
        p.stroke(z + 1, r, radius, 1.5 * s, white(0.18));
    }

    fn draw_menu(&mut self, p: &mut Painter, z: u32) {
        let k = self.appear.value.clamp(0.0, 1.0);
        let (w, h) = (p.w(), p.h());
        let s = p.s * (h / (1080.0 * p.s)).clamp(0.6, 1.4);
        p.set_opacity(k);
        let full = Rect::new(0.0, 0.0, w, h);
        p.hot(z, full, HOT_SCRIM);
        let pw = (640.0 * s).min(w - 32.0 * s);
        let ph = (760.0 * s).min(h - 32.0 * s);
        let r = Rect::new((w - pw) * 0.5, (h - ph) * 0.5 + (1.0 - k) * 24.0 * s, pw, ph);
        // Com o teclado aberto embaixo, o cartão da senha sobe.
        let r = if self.net.pass.is_some() && self.pad { Rect::new(r.x, 24.0 * s, r.w, (h * 0.5).max(360.0 * s).min(ph)) } else { r };
        self.draw_card(p, z, s, full, r, k);
        p.hot(z + 1, r, HOT_PANEL);
        let x = r.x + 28.0 * s;
        let iw = r.w - 56.0 * s;
        let wifi = self.net.which == RadioWhich::Wifi;
        p.text(z + 2, "nm.title", if wifi { "Wi-Fi" } else { "Bluetooth" }, Txt::new(30.0 * s, 700, TEXT), x, r.y + 24.0 * s);
        let close = Rect::new(r.right() - 72.0 * s, r.y + 22.0 * s, 44.0 * s, 44.0 * s);
        self.round(p, z + 2, "nm.close", ic::CLOSE, close, self.focus == Focus::Close, s);
        p.hot(z + 3, close, HOT_CLOSE);
        if self.net.pass.is_some() {
            self.draw_password(p, z + 2, s, r);
            return;
        }
        if let Some(pin) = &self.net.pin {
            self.draw_pin(p, z + 2, s, r, pin);
            return;
        }
        // Atualizar e liga/desliga.
        let refresh = Rect::new(close.x - 56.0 * s, close.y, 44.0 * s, 44.0 * s);
        self.round(p, z + 2, "nm.refresh", '\u{E72C}', refresh, self.focus == Focus::Refresh, s);
        p.hot(z + 3, refresh, HOT_REFRESH);
        if let Some(on) = self.net.on {
            let sw = p.switch(z + 2, refresh.x - 84.0 * s, close.y + 6.0 * s, on, self.focus == Focus::Switch);
            p.hot(z + 3, sw.outset(8.0 * s), HOT_SWITCH);
        }
        let status = self.net.status();
        for part in super::fx::text("nm.status", &status) {
            let side = format!("nm.status{}", part.side);
            let c = if self.net.failed.is_some() { WARN } else { TEXT2 };
            p.text_ellipsis(z + 2, &side, &part.id, nivra::Font::new(FONT, 14.0 * s, 500), iw, [x, r.y + 76.0 * s], [c[0], c[1], c[2], c[3] * part.a]);
        }

        let top = r.y + 108.0 * s;
        let ask = self.net.needs_location;
        let bottom = r.bottom() - if ask { 108.0 } else { 52.0 } * s;
        let rh = 70.0 * s;
        let gap = 8.0 * s;
        let rows = (((bottom - top + gap) / (rh + gap)) as usize).max(1);
        self.visible_rows = rows;
        let n = self.net.items.len();
        if let Focus::Row(i) = self.focus {
            self.first_row = self.first_row.clamp((i + 1).saturating_sub(rows), i);
        }
        self.first_row = self.first_row.min(n.saturating_sub(rows));
        for (slot, i) in (self.first_row..n.min(self.first_row + rows)).enumerate() {
            let row = Rect::new(x - 8.0 * s, top + slot as f32 * (rh + gap), iw + 16.0 * s, rh);
            // Com o mouse na lixeira, quem acende é ela, não a linha.
            let on = self.focus == Focus::Row(i) && self.bin != Some(i);
            let lit = super::fx::on(("nm.row", i), on);
            p.rect(z + 2, row, 18.0 * s, white(0.06 + 0.94 * lit));
            if on {
                super::fx::mark_focus(row);
            }
            let fg = super::fx::mix(TEXT, BLACK, lit);
            let fg2 = super::fx::mix(TEXT2, gray(0.0, 0.65), lit);
            let item = &self.net.items[i];
            let (glyph, name, action) = (item.glyph(), item.name(), item.action());
            let (sub, failed) = self.net.line(item);
            // Sobre a linha acesa (branca) o âmbar precisa ser escuro.
            let warn = super::fx::mix(WARN, WARN_ON_WHITE, lit);
            p.icon(z + 3, &format!("nm.{slot}.g"), glyph, 24.0 * s, fg, row.x + 34.0 * s, row.y + rh * 0.5);
            let tw = row.w - 280.0 * s;
            p.text_ellipsis(z + 3, &format!("nm.{slot}.n"), name, nivra::Font::new(FONT, 17.0 * s, 600), tw, [row.x + 64.0 * s, row.y + 13.0 * s], fg);
            let full = row.w - 88.0 * s;
            for part in super::fx::text(("nm.sub", name), &sub) {
                let c = if failed { warn } else { fg2 };
                let side = format!("nm.{slot}.s{}", part.side);
                // O motivo da falha ocupa a linha inteira, por baixo da ação.
                let w = if failed { full } else { tw };
                p.text_ellipsis(z + 3, &side, &part.id, nivra::Font::new(FONT, 13.0 * s, 500), w, [row.x + 64.0 * s, row.y + 39.0 * s], [c[0], c[1], c[2], c[3] * part.a]);
            }
            p.hot(z + 3, row, HOT_ROW + i as u32);
            let forget = item.known();
            let right = row.right() - if forget { 58.0 * s } else { 16.0 * s };
            let action_y = if failed { row.y + 24.0 * s } else { row.y + rh * 0.5 };
            p.mid(z + 3, &format!("nm.{slot}.a"), action, Txt::new(14.0 * s, 700, fg).align(Align::End), right, action_y);
            if forget {
                let b = Rect::new(row.right() - 48.0 * s, row.y + rh * 0.5 - 18.0 * s, 36.0 * s, 36.0 * s);
                // Só o ícone; vira botão branco, sem borda, sob o mouse.
                let h = super::fx::on(("nm.bin", i), self.bin == Some(i));
                if h > 0.0 {
                    p.rect(z + 4, b, 18.0 * s, white(h));
                }
                p.icon(z + 5, &format!("nm.{slot}.x"), '\u{E74D}', 16.0 * s, super::fx::mix(fg, BLACK, h), b.x + b.w * 0.5, b.y + b.h * 0.5);
                p.hot(z + 5, b, HOT_FORGET + i as u32);
            }
        }
        if n > rows {
            let track = Rect::new(r.right() - 12.0 * s, top, 4.0 * s, bottom - top);
            p.rect(z + 2, track, 2.0 * s, white(0.1));
            let th = track.h * rows as f32 / n as f32;
            let ty = track.y + (track.h - th) * self.first_row as f32 / (n - rows) as f32;
            p.rect(z + 3, Rect::new(track.x, ty, track.w, th), 2.0 * s, white(0.5));
        }
        if ask {
            let b = Rect::new(x, r.bottom() - 92.0 * s, iw, 48.0 * s);
            p.pill(z + 2, "nm.location", "Permitir a localização", Some(ic::SETTINGS), b, false, self.focus == Focus::Location, 15.0 * s);
            p.hot(z + 3, b, HOT_LOCATION);
        }
        let hint = if self.pad {
            use prism_ui::input::hint;
            format!("{} conectar    {} esquecer    {} procurar    {} fechar", hint(NavAction::Confirm), hint(NavAction::Options), hint(NavAction::Favorite), hint(NavAction::Back))
        } else {
            "Clique para conectar · Esc fecha".into()
        };
        p.text(z + 2, "nm.hint", &hint, Txt::new(12.0 * s, 600, TEXT3).align(Align::Center), r.x + r.w * 0.5, r.bottom() - 30.0 * s);
    }

    fn round(&self, p: &mut Painter, z: u32, slot: &str, glyph: char, r: Rect, focus: bool, s: f32) {
        let t = super::fx::on(("nm.round", r.x as i32), focus);
        p.rect(z, r, r.h * 0.5, white(0.1 + 0.9 * t));
        if focus {
            super::fx::mark_focus(r);
        }
        p.icon(z + 1, slot, glyph, 18.0 * s, super::fx::mix(TEXT, BLACK, t), r.x + r.w * 0.5, r.y + r.h * 0.5);
    }

    fn draw_pin(&self, p: &mut Painter, z: u32, s: f32, r: Rect, pin: &Pin) {
        let x = r.x + 28.0 * s;
        let iw = r.w - 56.0 * s;
        let mid = r.x + r.w * 0.5;
        p.text(z, "nm.pin.t", "O aparelho mostra este número?", Txt::new(18.0 * s, 600, TEXT).align(Align::Center), mid, r.y + 150.0 * s);
        p.text(z, "nm.pin.n", &pin.number, Txt::new(56.0 * s, 700, TEXT).align(Align::Center), mid, r.y + 200.0 * s);
        let bw = (iw - 12.0 * s) / 2.0;
        let same = Rect::new(x, r.y + 320.0 * s, bw, 56.0 * s);
        p.pill(z, "nm.pin.ok", "É o mesmo", Some(ic::ACCEPT), same, false, pin.focus == 0, 17.0 * s);
        p.hot(z + 3, same, HOT_JOIN);
        let cancel = Rect::new(same.right() + 12.0 * s, same.y, bw, 56.0 * s);
        p.pill(z, "nm.pin.no", "Cancelar", None, cancel, false, pin.focus == 1, 17.0 * s);
        p.hot(z + 3, cancel, HOT_CANCEL);
    }

    fn draw_password(&self, p: &mut Painter, z: u32, s: f32, r: Rect) {
        let Some(pw) = &self.net.pass else { return };
        let x = r.x + 28.0 * s;
        let iw = r.w - 56.0 * s;
        p.text_ellipsis(z, "nm.pw.t", &format!("Senha de {}", pw.net.ssid), nivra::Font::new(FONT, 18.0 * s, 600), iw, [x, r.y + 92.0 * s], TEXT);
        let field = Rect::new(x, r.y + 132.0 * s, iw, 60.0 * s);
        p.panel(z, field, 16.0 * s, white(0.06), 1.0 * s, white(if pw.focus == 0 { 0.6 } else { 0.14 }));
        p.hot(z + 1, field, HOT_FIELD);
        let shown = if pw.show { pw.text.clone() } else { "•".repeat(pw.text.chars().count()) };
        let (shown, color) = if shown.is_empty() { ("Digite a senha".to_string(), TEXT3) } else { (format!("{shown}|"), TEXT) };
        let vh = p.measure("nm.pw.v", &shown, Txt::new(20.0 * s, 500, color)).1;
        p.text_ellipsis(z + 1, "nm.pw.v", &shown, nivra::Font::new(FONT, 20.0 * s, 500), iw - 80.0 * s, [field.x + 18.0 * s, field.y + (field.h - vh) * 0.5], color);
        let eye = Rect::new(field.right() - 52.0 * s, field.y + 10.0 * s, 40.0 * s, 40.0 * s);
        self.round(p, z + 1, "nm.pw.eye", if pw.show { '\u{ED1A}' } else { '\u{E7B3}' }, eye, false, s);
        p.hot(z + 3, eye, HOT_EYE);
        if !self.net.message.is_empty() {
            p.text(z, "nm.pw.m", &self.net.message, Txt::new(14.0 * s, 500, TEXT2), x, field.bottom() + 10.0 * s);
        }
        let bw = (iw - 12.0 * s) / 2.0;
        let join = Rect::new(x, field.bottom() + 40.0 * s, bw, 56.0 * s);
        p.pill(z, "nm.pw.join", "Conectar", Some(ic::ACCEPT), join, false, pw.focus == 1, 17.0 * s);
        p.hot(z + 3, join, HOT_JOIN);
        let cancel = Rect::new(join.right() + 12.0 * s, join.y, bw, 56.0 * s);
        p.pill(z, "nm.pw.cancel", "Cancelar", None, cancel, false, pw.focus == 2, 17.0 * s);
        p.hot(z + 3, cancel, HOT_CANCEL);
        if self.pad {
            use prism_ui::input::hint;
            let t = format!("{} mostrar a senha    {} voltar", hint(NavAction::Favorite), hint(NavAction::Back));
            p.text(z, "nm.pw.hint", &t, Txt::new(12.0 * s, 600, TEXT3), x, join.bottom() + 14.0 * s);
        }
    }
}
