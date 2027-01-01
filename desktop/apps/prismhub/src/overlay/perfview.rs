//! O painel de desempenho: o HUD sobre o jogo (FPS, básico e completo), a aba Desempenho e o resumo
//! do Início. Todos saem das mesmas leituras; o que o PC não informa não aparece no HUD e fica "—"
//! na aba.

use super::*;
use telemetry::Stats;

/// Uma linha de leitura: rótulo e valor (`None` = o PC não informa).
type Line = (&'static str, Option<String>);

fn degrees(t: Option<f32>) -> Option<String> {
    t.map(|t| format!("{t:.0} °C"))
}

fn watts(w: Option<f32>) -> Option<String> {
    w.map(|w| format!("{w:.0} W"))
}

fn ghz(mhz: Option<f32>) -> Option<String> {
    mhz.map(|m| format!("{:.2} GHz", m / 1000.0))
}

fn mhz(m: Option<f32>) -> Option<String> {
    m.map(|m| format!("{m:.0} MHz"))
}

fn cpu_lines(st: &Stats) -> Vec<Line> {
    let mut out = vec![("Uso", Some(format!("{:.0}%", st.cpu))), ("Relógio", ghz(st.cpu_mhz))];
    // Sem o sensor da CPU, a zona da placa entra com o nome dela.
    out.push(match (st.cpu_temp, st.board_temp) {
        (None, Some(t)) => ("Temp. da placa", degrees(Some(t))),
        (t, _) => ("Temperatura", degrees(t)),
    });
    out.push(("Consumo", watts(st.cpu_watts)));
    out
}

fn gpu_lines(st: &Stats) -> Vec<Line> {
    let temp = st.gpu_temp.map(|t| match st.gpu_hotspot {
        Some(h) => format!("{t:.0} °C · pico {h:.0} °C"),
        None => format!("{t:.0} °C"),
    });
    let fan = st.fan_rpm.map(|r| format!("{r} rpm")).or_else(|| st.fan_percent.map(|p| format!("{p}%")));
    let vram = st.vram_used.map(|u| match st.vram_total {
        Some(t) => format!("{u:.1} / {t:.1} GB"),
        None => format!("{u:.1} GB"),
    });
    vec![
        ("Uso", st.gpu.map(|g| format!("{g:.0}%"))),
        ("Temperatura", temp),
        ("Consumo", watts(st.gpu_watts)),
        ("Relógio", mhz(st.gpu_mhz)),
        ("Memória", mhz(st.gpu_mem_mhz)),
        ("VRAM", vram),
        ("RAM da GPU", st.vram_shared.map(|v| format!("{v:.1} GB"))),
        ("Ventoinha", fan),
    ]
}

fn system_lines(st: &Stats) -> Vec<Line> {
    let mut out = vec![("RAM", Some(format!("{:.1} / {:.0} GB", st.ram_used, st.ram_total)))];
    if let Some(b) = st.battery {
        let how = if b.charging {
            " · carregando"
        } else if b.plugged {
            " · na tomada"
        } else {
            ""
        };
        out.push(("Bateria", Some(format!("{}%{how}", b.percent))));
        if !b.plugged {
            out.push(("Gasto do aparelho", watts(st.system_watts)));
            out.push(("Restante", st.battery_secs.map(|s| fmt_dur(Duration::from_secs(s.into())))));
        }
    }
    out.push(("Hora", Some(clock())));
    out
}

/// O HUD básico, numa linha só.
fn basic_parts(st: &Stats) -> Vec<String> {
    let mut cpu = format!("CPU {:.0}%", st.cpu);
    match (st.cpu_temp, st.board_temp) {
        (Some(t), _) => cpu += &format!(" {t:.0}°"),
        (None, Some(t)) => cpu += &format!(" · placa {t:.0}°"),
        _ => {}
    }
    let mut out = vec![cpu];
    if let Some(g) = st.gpu {
        let temp = st.gpu_temp.map_or(String::new(), |t| format!(" {t:.0}°"));
        out.push(format!("GPU {g:.0}%{temp}"));
    }
    out.push(format!("RAM {:.1} GB", st.ram_used));
    if let Some(b) = st.battery {
        out.push(format!("BAT {}%", b.percent));
    }
    out
}

/// Barras dos frametimes (altura cheia = 2× a média, no mínimo 33 ms).
fn graph(p: &mut Painter, z: u32, r: Rect, f: &fps::FrameStats) {
    let top = (f.frame_ms * 2.0).max(33.3);
    let bw = r.w / fps::GRAPH as f32;
    let first = fps::GRAPH - f.len;
    for (i, ms) in f.graph[..f.len].iter().enumerate() {
        let h = (ms / top).min(1.0) * r.h;
        p.rect(z, Rect::new(r.x + (first + i) as f32 * bw, r.bottom() - h, (bw - 1.0).max(1.0), h), 0.0, gray(1.0, 0.55));
    }
}

/// Uma barra por núcleo lógico.
fn cores(p: &mut Painter, z: u32, r: Rect, st: &Stats) {
    if st.ncores == 0 {
        return;
    }
    let bw = r.w / st.ncores as f32;
    let gap = (bw * 0.25).min(3.0);
    for (i, use_) in st.cores[..st.ncores].iter().enumerate() {
        let x = r.x + i as f32 * bw;
        p.rect(z, Rect::new(x, r.y, bw - gap, r.h), 0.0, gray(1.0, 0.12));
        let h = f32::from(*use_) / 100.0 * r.h;
        p.rect(z, Rect::new(x, r.bottom() - h, bw - gap, h), 0.0, gray(1.0, 0.8));
    }
}

const FULL_W: f32 = 320.0;
const FULL_H: f32 = 640.0;

impl Overlay {
    /// Por que não há FPS, em poucas palavras.
    fn no_fps(&self) -> &'static str {
        if fps::denied() {
            "sem permissão"
        } else if fps::failed() {
            "indisponível"
        } else {
            "—"
        }
    }

    /// Números do cartão do Início.
    pub(super) fn draw_home_stats(&self, p: &mut Painter, s: f32, card: Rect) {
        let st = self.stats;
        let degrees = |name: &str, t: Option<f32>| t.map_or(name.to_string(), |t| format!("{name} · {t:.0}°"));
        let mut cells = vec![
            ("FPS".to_string(), self.frames.map_or("—".into(), |f| format!("{:.0}", f.fps))),
            (degrees("CPU", st.cpu_temp), format!("{:.0}%", st.cpu)),
            (degrees("GPU", st.gpu_temp), st.gpu.map_or("—".into(), |g| format!("{g:.0}%"))),
            ("RAM".to_string(), format!("{:.1} GB", st.ram_used)),
        ];
        if let Some(b) = st.battery {
            cells.push(("Bateria".to_string(), format!("{}%", b.percent)));
        }
        let cw = (card.w - 40.0 * s) / cells.len() as f32;
        for (i, (l, v)) in cells.iter().enumerate() {
            let x = card.x + 20.0 * s + i as f32 * cw;
            p.text(21, &format!("ov.st.{i}.l"), l, Txt::new(13.0 * s, 600, TEXT2), x, card.y + 22.0 * s);
            p.text(21, &format!("ov.st.{i}.v"), v, Txt::new(20.0 * s, 700, TEXT), x, card.y + 46.0 * s);
        }
    }

    pub(super) fn draw_perf(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h", "Desempenho", m);
        let id = self.game.as_ref().map(|g| g.id.clone());
        let row = |p: &mut Painter, this: &Self, ctls: &mut Vec<Ctl>, cap: &str, slot: &str, y: f32, items: &[(Ctl, &str)], cur: Ctl, note: &str| -> f32 {
            let card = Rect::new(m.x, y, m.w, if note.is_empty() { 132.0 } else { 160.0 } * s);
            let iy = Self::card(p, s, &format!("{slot}.cap"), cap, card);
            let bw = (card.w - 40.0 * s - 10.0 * s * (items.len() as f32 - 1.0)) / items.len() as f32;
            for (i, (c, l)) in items.iter().enumerate() {
                let r = Rect::new(card.x + 20.0 * s + i as f32 * (bw + 10.0 * s), iy, bw, 52.0 * s);
                p.choice(22, &format!("{slot}.{i}"), l, None, r, *c == cur, this.on(*c), 16.0 * s);
                this.reg(p, ctls, *c);
            }
            if let Some((t, a)) = crate::ui::fx::linger(("ov.note", slot), (!note.is_empty()).then_some(note)) {
                p.text(21, &format!("{slot}.n"), &t, Txt::new(13.0 * s, 500, crate::ui::fx::fade(TEXT3, a)), card.x + 20.0 * s, iy + 66.0 * s);
            }
            card.bottom() + 16.0 * s
        };
        let hud = self.settings.hud_for(id.as_deref());
        y = row(p, self, ctls, "HUD durante o jogo", "ov.hud", y, &[(Ctl::HudMode(Hud::Off), "Desligado"), (Ctl::HudMode(Hud::Fps), "FPS"), (Ctl::HudMode(Hud::Basic), "Básico"), (Ctl::HudMode(Hud::Full), "Completo")], Ctl::HudMode(hud), "Básico: FPS, CPU, GPU, RAM e bateria. Completo: tudo o que o PC informa, com gráficos.");
        let pw = self.settings.power_for(id.as_deref());
        y = row(p, self, ctls, "Energia", "ov.pw", y, &[(Ctl::PowerMode(Power::Quiet), "Silencioso"), (Ctl::PowerMode(Power::Balanced), "Equilibrado"), (Ctl::PowerMode(Power::Turbo), "Turbo")], Ctl::PowerMode(pw), "No PC de mesa o perfil troca o plano de energia do Windows.");
        if self.game.is_some() {
            let card = Rect::new(m.x, y, m.w, 88.0 * s);
            p.glass(20, card, 24.0 * s);
            p.text(21, "ov.pg.t", "Salvar só para este jogo", Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, card.y + 18.0 * s);
            p.text(21, "ov.pg.d", "HUD e energia voltam a estes valores quando ele abrir", Txt::new(13.0 * s, 500, TEXT2), card.x + 20.0 * s, card.y + 48.0 * s);
            p.switch(21, card.right() - 84.0 * s, card.y + 28.0 * s, self.per_game_on(), self.on(Ctl::PerGame));
            self.reg(p, ctls, Ctl::PerGame);
            y = card.bottom() + 16.0 * s;
        }
        self.draw_live(p, s, Rect::new(m.x, y, m.w, 340.0 * s), ctls);
    }

    /// Números ao vivo: FPS em cima, CPU, GPU e sistema em três colunas.
    fn draw_live(&mut self, p: &mut Painter, s: f32, card: Rect, ctls: &mut Vec<Ctl>) {
        let iy = Self::card(p, s, "ov.live.cap", "Agora", card);
        let left = card.x + 20.0 * s;
        let inner = card.w - 40.0 * s;
        match self.frames {
            Some(f) => {
                let t = format!("{:.0} FPS · {:.1} ms · 1% baixo {:.0}", f.fps, f.frame_ms, f.low);
                p.text(21, "ov.live.fps", &t, Txt::new(22.0 * s, 700, TEXT), left, iy);
                graph(p, 21, Rect::new(left + inner * 0.62, iy, inner * 0.38, 30.0 * s), &f);
            }
            None => {
                let t = if self.granted {
                    "FPS: saia da conta do Windows e entre de novo".to_string()
                } else if fps::denied() {
                    "FPS bloqueado pelo Windows para este usuário".to_string()
                } else {
                    format!("FPS {}", self.no_fps())
                };
                p.text(21, "ov.live.fps", &t, Txt::new(18.0 * s, 600, TEXT2), left, iy + 3.0 * s);
                if fps::denied() && !self.granted {
                    let r = Rect::new(card.right() - 220.0 * s, iy - 6.0 * s, 200.0 * s, 40.0 * s);
                    let label = if self.grant.is_some() { "Aguardando…" } else { "Liberar FPS" };
                    p.pill(22, "ov.live.grant", label, None, r, false, self.on(Ctl::GrantFps), 14.0 * s);
                    self.reg(p, ctls, Ctl::GrantFps);
                }
            }
        }
        let st = self.stats;
        let cw = inner / 3.0;
        let top = iy + 42.0 * s;
        let columns = [("CPU", cpu_lines(&st)), ("GPU", gpu_lines(&st)), ("Sistema", system_lines(&st))];
        for (c, (title, lines)) in columns.iter().enumerate() {
            let x = left + c as f32 * cw;
            p.text(21, &format!("ov.live.{c}.t"), title, Txt::new(15.0 * s, 700, TEXT), x, top);
            for (i, (l, v)) in lines.iter().enumerate() {
                let y = top + (24.0 + i as f32 * 22.0) * s;
                let value = v.as_deref().unwrap_or("—");
                let st_v = Txt::new(13.0 * s, 600, TEXT);
                let (vw, _) = p.measure(&format!("ov.live.{c}.{i}.v"), value, st_v);
                p.text(21, &format!("ov.live.{c}.{i}.l"), l, Txt::new(13.0 * s, 500, TEXT2), x, y);
                p.text(21, &format!("ov.live.{c}.{i}.v"), value, st_v, x + cw - 18.0 * s - vw, y);
            }
        }
        // Núcleos embaixo da coluna da CPU.
        cores(p, 21, Rect::new(left, top + 122.0 * s, cw - 18.0 * s, 40.0 * s), &st);
        let note = "— o PC não informa (a temperatura da CPU, em muitos modelos, só sai com driver de kernel)";
        p.text(21, "ov.live.note", note, Txt::new(12.0 * s, 500, TEXT3), left, card.bottom() - 24.0 * s);
    }

    /// Caixa do HUD. `right`/`top` = canto superior direito da caixa.
    pub fn draw_hud_box(&mut self, p: &mut Painter, s: f32, right: f32, top: f32) {
        match self.hud() {
            Hud::Off => {}
            Hud::Full => self.draw_hud_full(p, s, right, top),
            mode => {
                let fps = match self.frames {
                    Some(f) => format!("{:.0} FPS", f.fps),
                    None => format!("FPS {}", self.no_fps()),
                };
                let mut parts = vec![fps];
                if mode == Hud::Basic {
                    parts.extend(basic_parts(&self.stats));
                }
                let t = parts.join("   ");
                let st = Txt::new(15.0 * s, 600, TEXT);
                let (tw, th) = p.measure("ov.hud", &t, st);
                let r = Rect::new(right - tw - 32.0 * s, top, tw + 32.0 * s, th + 18.0 * s);
                p.rect(80, r, 12.0 * s, gray(0.0, 0.55));
                p.text(81, "ov.hud", &t, st, r.x + 16.0 * s, r.y + 9.0 * s);
            }
        }
    }

    fn draw_hud_full(&mut self, p: &mut Painter, s: f32, right: f32, top: f32) {
        let st = self.stats;
        let sections: Vec<(&str, Vec<(&str, String)>)> = [("CPU", cpu_lines(&st)), ("GPU", gpu_lines(&st)), ("Sistema", system_lines(&st))]
            .into_iter()
            .map(|(t, lines)| (t, lines.into_iter().filter_map(|(l, v)| Some((l, v?))).collect()))
            .collect();
        let line = 19.0 * s;
        let rows: usize = sections.iter().map(|s| s.1.len()).sum();
        let core_h = if st.ncores > 0 { 30.0 * s } else { 0.0 };
        let graph_h = if self.frames.is_some() { 44.0 * s } else { 0.0 };
        let h = 58.0 * s + graph_h + core_h + rows as f32 * line + sections.len() as f32 * 28.0 * s;
        let r = Rect::new(right - FULL_W * s, top, FULL_W * s, h);
        p.rect(80, r, 14.0 * s, gray(0.0, 0.62));
        let (x, w) = (r.x + 16.0 * s, r.w - 32.0 * s);
        let mut y = r.y + 10.0 * s;

        let (big, small) = match self.frames {
            Some(f) => (format!("{:.0} FPS", f.fps), format!("{:.1} ms · 1% baixo {:.0}", f.frame_ms, f.low)),
            None => ("FPS —".to_string(), if fps::denied() || fps::failed() { self.no_fps().to_string() } else { String::new() }),
        };
        p.text(81, "ov.hf.fps", &big, Txt::new(28.0 * s, 700, TEXT), x, y);
        let st_s = Txt::new(12.0 * s, 500, TEXT2);
        let (sw, _) = p.measure("ov.hf.ms", &small, st_s);
        p.text(81, "ov.hf.ms", &small, st_s, x + w - sw, y + 14.0 * s);
        y += 42.0 * s;
        if let Some(f) = self.frames {
            graph(p, 81, Rect::new(x, y, w, 34.0 * s), &f);
            y += graph_h;
        }
        for (i, (title, lines)) in sections.iter().enumerate() {
            y += 8.0 * s;
            p.text(81, &format!("ov.hf.{i}"), title, Txt::new(13.0 * s, 700, TEXT), x, y);
            y += 20.0 * s;
            for (j, (l, v)) in lines.iter().enumerate() {
                let st_v = Txt::new(13.0 * s, 600, TEXT);
                let (vw, _) = p.measure(&format!("ov.hf.{i}.{j}.v"), v, st_v);
                p.text(81, &format!("ov.hf.{i}.{j}.l"), l, Txt::new(13.0 * s, 500, TEXT2), x, y);
                p.text(81, &format!("ov.hf.{i}.{j}.v"), v, st_v, x + w - vw, y);
                y += line;
            }
            if i == 0 && st.ncores > 0 {
                cores(p, 81, Rect::new(x, y + 2.0 * s, w, 22.0 * s), &st);
                y += core_h;
            }
        }
    }

    /// Tamanho da janelinha do HUD (sobreposição fechada). Folgado: só a caixa é desenhada.
    pub fn hud_size(&self, s: f32) -> (i32, i32) {
        let (w, h) = match self.hud() {
            Hud::Full => (FULL_W, FULL_H),
            Hud::Fps => (220.0, 40.0),
            _ => (720.0, 40.0),
        };
        ((w * s) as i32, (h * s) as i32)
    }
}
