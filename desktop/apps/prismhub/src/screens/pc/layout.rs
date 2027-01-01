//! O que a Home PC guarda: páginas, ícones, pastas, widgets e a aparência. Sem desenho nem Windows,
//! para as regras da grade poderem ser testadas.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::weather::City;

/// Tamanhos da página: nome, colunas e linhas da grade. Quanto mais casas, menor tudo fica.
pub const SCALES: [(&str, i32, i32); 4] = [("Grande", 10, 5), ("Média", 12, 6), ("Pequena", 14, 7), ("Mínima", 16, 8)];
/// Páginas que se pode ter.
pub const MAX_PAGES: usize = 9;
/// Apps numa pasta: três fileiras de quatro.
pub const FOLDER_MAX: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRef {
    /// Id na pasta de apps do Windows ou o caminho de um atalho.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Widget {
    Clock,
    Cat,
    Music,
    Calendar,
    Volume,
    LastGame,
    Pad,
    System,
    Photo,
    Weather,
    Disk,
    Net,
    Bright,
    Output,
    Played,
}

impl Widget {
    pub const ALL: [Widget; 15] = [
        Widget::Clock,
        Widget::Weather,
        Widget::Music,
        Widget::Calendar,
        Widget::Volume,
        Widget::Bright,
        Widget::LastGame,
        Widget::Cat,
        Widget::Pad,
        Widget::System,
        Widget::Disk,
        Widget::Net,
        Widget::Photo,
        Widget::Output,
        Widget::Played,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Widget::Clock => "Relógio",
            Widget::Cat => "Gato",
            Widget::Music => "Música",
            Widget::Calendar => "Calendário",
            Widget::Volume => "Volume",
            Widget::LastGame => "Último jogo",
            Widget::Pad => "Controle",
            Widget::System => "Desempenho",
            Widget::Photo => "Foto",
            Widget::Weather => "Clima",
            Widget::Disk => "Armazenamento",
            Widget::Net => "Rede",
            Widget::Bright => "Brilho",
            Widget::Output => "Saída de som",
            Widget::Played => "Tempo de jogo",
        }
    }

    /// Tamanhos em quadradinhos (largura, altura), do menor ao maior.
    pub fn sizes(self) -> &'static [(i32, i32)] {
        match self {
            Widget::Clock => &[(2, 1), (2, 2), (3, 2), (4, 2), (4, 3)],
            Widget::Cat => &[(2, 2), (3, 3), (4, 4)],
            Widget::Music => &[(2, 2), (3, 2), (4, 2)],
            Widget::Calendar | Widget::Pad => &[(2, 2)],
            Widget::Volume | Widget::Bright => &[(1, 2), (1, 3)],
            Widget::LastGame => &[(2, 2), (3, 2), (3, 3), (4, 3)],
            Widget::System | Widget::Weather | Widget::Disk | Widget::Output | Widget::Played => &[(2, 2), (3, 2), (4, 2)],
            Widget::Net => &[(2, 1), (2, 2), (3, 2)],
            Widget::Photo => &[(2, 2), (3, 2), (3, 3), (4, 3)],
        }
    }

    /// Tamanho em que ele nasce.
    pub fn start(self) -> (i32, i32) {
        match self {
            Widget::Clock | Widget::Music | Widget::System => (4, 2),
            Widget::Cat => (4, 4),
            Widget::LastGame | Widget::Photo => (3, 3),
            Widget::Calendar | Widget::Pad | Widget::Net => (2, 2),
            Widget::Weather | Widget::Disk | Widget::Output | Widget::Played => (3, 2),
            Widget::Volume | Widget::Bright => (1, 2),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    App(AppRef),
    Folder { name: String, apps: Vec<AppRef> },
    Widget(Widget),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub uid: u32,
    pub page: usize,
    pub c: i32,
    pub r: i32,
    pub w: i32,
    pub h: i32,
    pub kind: Kind,
}

impl Item {
    pub fn is_icon(&self) -> bool {
        !matches!(self.kind, Kind::Widget(_))
    }
    fn hits(&self, page: usize, c: i32, r: i32, w: i32, h: i32) -> bool {
        self.page == page && self.c < c + w && c < self.c + self.w && self.r < r + h && r < self.r + self.h
    }
    fn over(&self, o: &Item) -> bool {
        self.hits(o.page, o.c, o.r, o.w, o.h)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Turn {
    #[default]
    Slide,
    Fade,
    Depth,
    Cube,
}

impl Turn {
    pub const ALL: [(Turn, &'static str); 4] = [(Turn::Slide, "Deslizar"), (Turn::Fade, "Esmaecer"), (Turn::Depth, "Profundidade"), (Turn::Cube, "Cubo")];
}

/// O que fica atrás dos ícones dos apps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plate {
    /// Nada: só o ícone, como no Windows.
    #[default]
    Bare,
    Graphite,
    White,
    /// A cor do próprio ícone.
    Tinted,
}

impl Plate {
    pub const ALL: [(Plate, &'static str); 4] = [(Plate::Bare, "Só o ícone"), (Plate::Graphite, "Grafite"), (Plate::White, "Branco"), (Plate::Tinted, "Cor do app")];
}

/// Fontes do relógio (a família de cada uma e o peso embutido).
pub const FONTS: [&str; 4] = ["Outfit", "Inter", "Space Grotesk", "JetBrains Mono"];
/// Quanto de branco o vidro leva.
pub const GLASS: [(&str, f32); 3] = [("Cristal", 0.06), ("Fosco", 0.14), ("Claro", 0.26)];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Índice em `walls::NAMES`; `walls::PHOTO` usa a imagem de `photo` e `walls::DESKTOP`, a do Windows.
    pub wall: usize,
    pub animated: bool,
    pub photo: Option<PathBuf>,
    pub font: usize,
    pub turn: Turn,
    pub glass: usize,
    pub plate: Plate,
    /// Índice em `SCALES`.
    pub scale: usize,
}

impl Default for Look {
    fn default() -> Self {
        Self { wall: 0, animated: false, photo: None, font: 0, turn: Turn::Slide, glass: 1, plate: Plate::Bare, scale: 0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub items: Vec<Item>,
    pub look: Look,
    /// A primeira arrumação já aconteceu.
    pub seeded: bool,
    /// Imagem do widget de foto.
    pub picture: Option<PathBuf>,
    /// Arrumação de antes de uma troca de tamanho que mudou itens de lugar, e o que a troca deixou.
    /// Enquanto nada mudar, outro tamanho parte da de antes.
    kept: Option<(Vec<Item>, Vec<Item>)>,
    /// Cidade do widget de clima.
    pub city: Option<City>,
}

impl Layout {
    fn path() -> PathBuf {
        prism_library::Library::default_dir().join("home_pc.json")
    }

    pub fn load() -> Self {
        let read = std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok());
        let mut l = read.unwrap_or_default();
        l.repair();
        l
    }

    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            crate::saves::later(Self::path(), b, "Home PC");
        }
    }

    pub fn cols(&self) -> i32 {
        SCALES[self.look.scale].1
    }
    pub fn rows(&self) -> i32 {
        SCALES[self.look.scale].2
    }
    /// Quanto a página é desenhada: 1 na grade de 10 colunas.
    pub fn zoom(&self) -> f32 {
        SCALES[0].1 as f32 / self.cols() as f32
    }

    fn fits(&self, it: &Item) -> bool {
        it.page < MAX_PAGES && it.c >= 0 && it.r >= 0 && it.c + it.w <= self.cols() && it.r + it.h <= self.rows() && !self.items.iter().any(|o| o.over(it))
    }

    /// Troca o tamanho da página. Quem não cabe na grade nova vai para o primeiro lugar livre, da
    /// página dele em diante. `false` = não caberia tudo, e nada muda.
    pub fn set_scale(&mut self, scale: usize) -> bool {
        let scale = scale.min(SCALES.len() - 1);
        if scale == self.look.scale {
            return true;
        }
        let from = match &self.kept {
            Some((before, after)) if *after == self.items => before.clone(),
            _ => self.items.clone(),
        };
        let mut next = Layout { look: Look { scale, ..self.look.clone() }, ..Default::default() };
        // Primeiro fica quem já cabe onde está; só o resto procura lugar.
        let mut out = Vec::new();
        for it in &from {
            if next.fits(it) {
                next.items.push(it.clone());
            } else {
                out.push(it.clone());
            }
        }
        let moved = !out.is_empty();
        for mut it in out {
            let Some(at) = next.free(it.page, it.w, it.h) else { return false };
            (it.page, it.c, it.r) = at;
            next.items.push(it);
        }
        self.kept = moved.then(|| (from, next.items.clone()));
        self.items = next.items;
        self.look.scale = scale;
        true
    }

    /// Um arquivo mexido à mão não pode derrubar a tela: fora da grade ou um sobre o outro, o item
    /// vai para o primeiro lugar livre.
    fn repair(&mut self) {
        self.look.scale = self.look.scale.min(SCALES.len() - 1);
        let mut out = Layout { look: self.look.clone(), ..Default::default() };
        for mut it in std::mem::take(&mut self.items) {
            it.w = it.w.clamp(1, out.cols());
            it.h = it.h.clamp(1, out.rows());
            if let Kind::Widget(w) = it.kind {
                if !w.sizes().contains(&(it.w, it.h)) {
                    (it.w, it.h) = w.start();
                }
            } else {
                (it.w, it.h) = (1, 1);
            }
            if !out.fits(&it) {
                match out.free(0, it.w, it.h) {
                    Some((p, c, r)) => (it.page, it.c, it.r) = (p, c, r),
                    None => continue,
                }
            }
            if out.get(it.uid).is_some() {
                it.uid = out.next_uid();
            }
            out.items.push(it);
        }
        self.items = out.items;
        self.look.font = self.look.font.min(FONTS.len() - 1);
        if self.look.wall > super::walls::DESKTOP {
            self.look.wall = 0;
        }
        self.look.glass = self.look.glass.min(GLASS.len() - 1);
    }

    pub fn get(&self, uid: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.uid == uid)
    }
    pub fn get_mut(&mut self, uid: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.uid == uid)
    }
    fn next_uid(&self) -> u32 {
        self.items.iter().map(|i| i.uid).max().unwrap_or(0) + 1
    }

    /// Páginas com algo dentro, sem contar as vazias do fim (ao menos uma).
    pub fn pages(&self) -> usize {
        self.items.iter().map(|i| i.page + 1).max().unwrap_or(1)
    }

    pub fn has_app(&self, id: &str) -> bool {
        self.items.iter().any(|i| match &i.kind {
            Kind::App(a) => a.id == id,
            Kind::Folder { apps, .. } => apps.iter().any(|a| a.id == id),
            Kind::Widget(_) => false,
        })
    }

    /// O primeiro espaço livre `w`×`h`, a partir da página `from` e dando a volta.
    pub fn free(&self, from: usize, w: i32, h: i32) -> Option<(usize, i32, i32)> {
        let pages = (self.pages() + 1).min(MAX_PAGES);
        (0..pages).map(|k| (from + k) % pages).find_map(|p| {
            (0..=self.rows() - h).flat_map(|r| (0..=self.cols() - w).map(move |c| (c, r))).find(|&(c, r)| !self.items.iter().any(|i| i.hits(p, c, r, w, h))).map(|(c, r)| (p, c, r))
        })
    }

    /// Põe no primeiro espaço livre. `None` = não cabe em página nenhuma.
    pub fn add(&mut self, kind: Kind, page: usize) -> Option<u32> {
        let sizes: Vec<(i32, i32)> = match kind {
            Kind::Widget(w) => std::iter::once(w.start()).chain(w.sizes().iter().copied()).collect(),
            _ => vec![(1, 1)],
        };
        // Cabe na página pedida em algum tamanho? Senão, no tamanho de sempre em outra.
        let here = sizes.iter().find_map(|&(w, h)| self.free(page, w, h).filter(|f| f.0 == page).map(|f| (f, w, h)));
        let ((p, c, r), w, h) = here.or_else(|| self.free(page, sizes[0].0, sizes[0].1).map(|f| (f, sizes[0].0, sizes[0].1)))?;
        let uid = self.next_uid();
        self.items.push(Item { uid, page: p, c, r, w, h, kind });
        Some(uid)
    }

    pub fn remove(&mut self, uid: u32) {
        self.items.retain(|i| i.uid != uid);
    }

    /// Leva `uid` para (`page`, `c`, `r`) com o tamanho pedido; quem estava ali vai para o espaço
    /// livre mais perto. `false` = não cabe (nada muda).
    pub fn place(&mut self, uid: u32, page: usize, c: i32, r: i32, (w, h): (i32, i32)) -> bool {
        let Some(at) = self.items.iter().position(|i| i.uid == uid) else { return false };
        let (cols, rows) = (self.cols(), self.rows());
        if page >= MAX_PAGES || w > cols || h > rows {
            return false;
        }
        let mut next = self.items.clone();
        let it = &mut next[at];
        (it.page, it.w, it.h) = (page, w, h);
        (it.c, it.r) = (c.clamp(0, cols - w), r.clamp(0, rows - h));
        let mine = it.clone();
        let mut pushed: Vec<usize> = (0..next.len()).filter(|&k| k != at && next[k].over(&mine)).collect();
        // Os maiores escolhem primeiro.
        pushed.sort_by_key(|&k| -(next[k].w * next[k].h));
        let mut left = pushed.clone();
        for k in pushed {
            left.retain(|&x| x != k);
            let me = next[k].clone();
            let spot = (0..=rows - me.h)
                .flat_map(|y| (0..=cols - me.w).map(move |x| (x, y)))
                .filter(|&(x, y)| !next.iter().enumerate().any(|(j, o)| j != k && !left.contains(&j) && o.hits(page, x, y, me.w, me.h)))
                .min_by_key(|&(x, y)| (x - me.c).pow(2) + (y - me.r).pow(2));
            let Some((x, y)) = spot else { return false };
            (next[k].c, next[k].r) = (x, y);
        }
        self.items = next;
        true
    }

    /// O ícone que ocupa a casa, fora `but`.
    pub fn icon_at(&self, page: usize, c: i32, r: i32, but: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.uid != but && i.is_icon() && i.hits(page, c, r, 1, 1))
    }

    /// Solta o app `uid` sobre outro ícone: dois apps viram uma pasta, uma pasta recebe mais um.
    pub fn merge(&mut self, uid: u32, into: u32) -> bool {
        let Some(Kind::App(app)) = self.get(uid).map(|i| i.kind.clone()) else { return false };
        let Some(t) = self.get_mut(into) else { return false };
        match &mut t.kind {
            Kind::App(first) => t.kind = Kind::Folder { name: "Pasta".into(), apps: vec![first.clone(), app] },
            Kind::Folder { apps, .. } if apps.len() < FOLDER_MAX => apps.push(app),
            _ => return false,
        }
        self.remove(uid);
        true
    }

    /// Tira um app da pasta e o põe na página. Com um só dentro, a pasta volta a ser ícone.
    pub fn take_out(&mut self, folder: u32, at: usize) -> Option<u32> {
        let (page, _, _) = self.get(folder).and_then(|f| self.free(f.page, 1, 1))?;
        let f = self.get_mut(folder)?;
        let Kind::Folder { apps, .. } = &mut f.kind else { return None };
        if at >= apps.len() {
            return None;
        }
        let app = apps.remove(at);
        if apps.len() == 1 {
            f.kind = Kind::App(apps.remove(0));
        }
        self.add(Kind::App(app), page)
    }

    /// Primeira arrumação: os widgets e os apps mais comuns do PC.
    pub fn seed(&mut self, apps: &[AppRef]) {
        self.seeded = true;
        let mut uid = self.next_uid();
        let mut put = |items: &mut Vec<Item>, page: usize, c: i32, r: i32, w: Widget| {
            let (w_, h_) = w.start();
            items.push(Item { uid, page, c, r, w: w_, h: h_, kind: Kind::Widget(w) });
            uid += 1;
        };
        put(&mut self.items, 0, 0, 0, Widget::Clock);
        put(&mut self.items, 0, 6, 0, Widget::Music);
        put(&mut self.items, 0, 7, 2, Widget::LastGame);
        put(&mut self.items, 0, 6, 3, Widget::Volume);
        put(&mut self.items, 1, 0, 0, Widget::Cat);
        put(&mut self.items, 1, 4, 0, Widget::System);
        put(&mut self.items, 1, 8, 0, Widget::Pad);
        put(&mut self.items, 1, 8, 2, Widget::Calendar);
        // Os apps em duas fileiras embaixo, com respiro sob o relógio; o resto vai para a segunda.
        for (i, a) in (0..).zip(apps) {
            let kind = Kind::App(a.clone());
            if i < 12 {
                self.items.push(Item { uid: self.next_uid(), page: 0, c: i % 6, r: 3 + i / 6, w: 1, h: 1, kind });
            } else {
                self.add(kind, 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(n: &str) -> Kind {
        Kind::App(AppRef { id: n.into(), name: n.into() })
    }

    fn sound(l: &Layout) {
        for (n, a) in l.items.iter().enumerate() {
            assert!(a.c >= 0 && a.r >= 0 && a.c + a.w <= l.cols() && a.r + a.h <= l.rows(), "{a:?} fora da grade");
            for b in &l.items[n + 1..] {
                assert!(!a.over(b), "{a:?} sobre {b:?}");
            }
        }
    }

    fn seeded() -> Layout {
        let mut l = Layout::default();
        let apps: Vec<AppRef> = (0..14).map(|n| AppRef { id: n.to_string(), name: n.to_string() }).collect();
        l.seed(&apps);
        l
    }

    #[test]
    fn a_primeira_arrumacao_nao_sobrepoe_nada() {
        let l = seeded();
        sound(&l);
        assert_eq!(l.items.len(), 8 + 14);
        assert_eq!(l.pages(), 2);
    }

    #[test]
    fn mover_empurra_os_vizinhos_e_nunca_sobrepoe() {
        let mut l = seeded();
        let uids: Vec<u32> = l.items.iter().map(|i| i.uid).collect();
        let mut moved = 0;
        for uid in uids {
            for (c, r) in [(0, 0), (5, 2), (9, 4), (3, 3)] {
                let it = l.get(uid).unwrap().clone();
                let before = l.clone();
                if l.place(uid, it.page, c, r, (it.w, it.h)) {
                    moved += 1;
                } else {
                    assert_eq!(l, before, "recusado não pode mudar nada");
                }
                sound(&l);
            }
        }
        assert!(moved > 20);
    }

    #[test]
    fn aumentar_respeita_a_grade() {
        let mut l = Layout::default();
        let clock = l.add(Kind::Widget(Widget::Clock), 0).unwrap();
        let a = l.add(app("a"), 0).unwrap();
        assert!(l.place(clock, 0, 0, 0, (4, 3)));
        assert!(l.place(a, 0, 1, 1, (1, 1)));
        sound(&l);
        assert!(!l.place(clock, 0, 0, 0, (11, 2)));
    }

    #[test]
    fn soltar_um_icone_no_outro_faz_a_pasta_e_tirar_desfaz() {
        let mut l = Layout::default();
        let (a, b, c) = (l.add(app("a"), 0).unwrap(), l.add(app("b"), 0).unwrap(), l.add(app("c"), 0).unwrap());
        assert!(l.merge(a, b));
        assert!(l.merge(c, b));
        assert_eq!(l.items.len(), 1);
        assert!(l.has_app("a") && l.has_app("c"));
        l.take_out(b, 2).unwrap();
        l.take_out(b, 0).unwrap();
        assert_eq!(l.get(b).unwrap().kind, app("a"));
        assert_eq!(l.items.len(), 3);
        sound(&l);
    }

    #[test]
    fn widget_nao_entra_em_pasta() {
        let mut l = Layout::default();
        let w = l.add(Kind::Widget(Widget::Volume), 0).unwrap();
        let a = l.add(app("a"), 0).unwrap();
        assert!(!l.merge(w, a));
        assert!(!l.merge(a, w));
        assert_eq!(l.items.len(), 2);
    }

    #[test]
    fn arquivo_estragado_e_consertado() {
        let bad = |uid, c, r, kind| Item { uid, page: 0, c, r, w: 9, h: 9, kind };
        let mut l = Layout { items: vec![bad(1, 40, -3, app("a")), bad(1, 0, 0, app("b")), bad(2, 0, 0, Kind::Widget(Widget::Cat))], ..Default::default() };
        l.look.font = 99;
        l.repair();
        sound(&l);
        assert_eq!(l.items.len(), 3);
        assert_eq!(l.items.iter().map(|i| i.uid).collect::<std::collections::HashSet<_>>().len(), 3);
        assert!(l.look.font < FONTS.len());
    }

    #[test]
    fn pagina_menor_cabe_mais_e_voltar_devolve_a_arrumacao() {
        let mut l = seeded();
        assert!(l.set_scale(3));
        assert_eq!((l.cols(), l.rows(), l.zoom()), (16, 8, 0.625));
        let a = l.add(app("canto"), 0).unwrap();
        assert!(l.place(a, 0, 15, 7, (1, 1)));
        let small = l.items.clone();
        // Na grade grande o que ficou de fora muda de lugar, sem sumir nem sobrepor.
        assert!(l.set_scale(0));
        sound(&l);
        assert_eq!(l.items.len(), small.len());
        assert!(l.set_scale(1));
        assert!(l.set_scale(3));
        let at = l.get(a).unwrap();
        assert_eq!((at.page, at.c, at.r), (0, 15, 7));
    }

    #[test]
    fn mexer_depois_de_trocar_o_tamanho_vale_mais_que_a_arrumacao_guardada() {
        let mut l = Layout::default();
        assert!(l.set_scale(3));
        let a = l.add(app("a"), 0).unwrap();
        assert!(l.place(a, 0, 15, 7, (1, 1)));
        assert!(l.set_scale(0));
        assert!(l.place(a, 0, 2, 2, (1, 1)));
        assert!(l.set_scale(3));
        let at = l.get(a).unwrap();
        assert_eq!((at.c, at.r), (2, 2));
    }

    #[test]
    fn salvo_e_lido_igual() {
        let l = seeded();
        assert_eq!(serde_json::from_slice::<Layout>(&serde_json::to_vec(&l).unwrap()).unwrap(), l);
        // Um arquivo de antes, sem os campos novos, continua abrindo.
        assert_eq!(serde_json::from_str::<Layout>("{}").unwrap(), Layout::default());
    }

    #[test]
    fn pagina_antiga_abre_com_so_o_icone() {
        let l: Layout = serde_json::from_str(r#"{"look":{"wall":2,"glass":0},"seeded":true}"#).unwrap();
        assert_eq!((l.look.plate, l.look.wall), (Plate::Bare, 2));
    }
}
