//! Tutorial guiado pelo gato (F1 ou na primeira vez). Cada passo destaca uma coisa de verdade da
//! tela e avança quando a pessoa faz a ação (ou pede o próximo). Aqui fica só a lógica: passos,
//! textos, o que cada botão faz e quando o passo foi cumprido. O app diz onde cada coisa está.

use crate::pose::Cat;

/// Tempo (s) entre a ação feita e o próximo passo: dá para ver o resultado.
pub const SETTLE: f32 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Boas-vindas, sem destaque.
    Welcome,
    /// O jogo em foco.
    Games,
    /// As abas de plataforma.
    Tabs,
    /// O botão de estilo.
    Style,
    /// ★ e ⋯ (no Destaque, junto do Jogar).
    Favorite,
    /// O gato do topo, que abre o painel PrismHub.
    Menu,
    /// "Adicionar jogos", dentro do painel.
    Add,
}

/// Com o que a pessoa está mexendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Keyboard,
    Gamepad,
    Pointer,
}

/// Botões que o tutorial entende (o app traduz os dele).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Confirm,
    Back,
    Skip,
    Left,
    Right,
    Up,
    Down,
    TabPrev,
    TabNext,
    PagePrev,
    PageNext,
    Favorite,
    Home,
    Other,
}

/// O que o app faz com o botão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    /// O tutorial usou.
    Used,
    /// Segue para o hub (é a ação que o passo ensina).
    Pass,
    /// O app troca o estilo da biblioteca.
    CycleStyle,
}

/// O que o tutorial observa do hub para saber se a ação foi feita.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// Jogo em foco (qualquer identidade estável).
    pub focus: u64,
    pub tab: u64,
    pub style: u64,
    /// Resumo dos favoritos.
    pub favorites: u64,
    pub menu_open: bool,
}

/// O que existe na tela agora: passo sem o que mostrar fica de fora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Available {
    pub games: bool,
    pub tabs: bool,
}

/// Nomes dos botões no aparelho em uso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyphs {
    pub confirm: &'static str,
    pub back: &'static str,
    pub tab_prev: &'static str,
    pub tab_next: &'static str,
    pub favorite: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tutorial {
    steps: Vec<Step>,
    i: usize,
    done: bool,
    base: Option<World>,
    /// Ação feita: segundos até avançar.
    settle: Option<f32>,
}

impl Tutorial {
    pub fn new(have: Available) -> Self {
        let mut steps = vec![Step::Welcome];
        if have.games {
            steps.push(Step::Games);
        }
        if have.tabs {
            steps.push(Step::Tabs);
        }
        steps.push(Step::Style);
        if have.games {
            steps.push(Step::Favorite);
        }
        steps.extend([Step::Menu, Step::Add]);
        Self { steps, i: 0, done: false, base: None, settle: None }
    }

    pub fn step(&self) -> Step {
        self.steps[self.i]
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// A ação do passo já foi feita e ele vai avançar.
    pub fn completed(&self) -> bool {
        self.settle.is_some()
    }

    /// Passo atual (1..=total) depois das boas-vindas; 0 nas boas-vindas.
    pub fn progress(&self) -> (usize, usize) {
        (self.i, self.steps.len() - 1)
    }

    pub fn title(&self) -> &'static str {
        match self.step() {
            Step::Welcome => "Oi! Eu sou o gato do PrismHub",
            Step::Games => "Escolha um jogo",
            Step::Tabs => "Plataformas",
            Step::Style => "Estilo da biblioteca",
            Step::Favorite => "Favoritos e opções",
            Step::Menu => "Painel PrismHub",
            Step::Add => "Adicionar jogos",
        }
    }

    pub fn text(&self, d: Device, g: Glyphs) -> String {
        use Device::{Gamepad, Keyboard, Pointer};
        match self.step() {
            Step::Welcome => "Em um minuto eu mostro o básico, mexendo no app de verdade. Dá pra pular quando quiser.".into(),
            Step::Games => match d {
                Pointer => "Clique em outra capa ou gire a roda. Depois, um clique na capa em destaque abre o jogo.".into(),
                Gamepad => format!("Mova com o analógico ou o direcional. Depois, {} abre o jogo em destaque.", g.confirm),
                Keyboard => format!("Mova com as setas. Depois, {} abre o jogo em destaque.", g.confirm),
            },
            Step::Tabs => match d {
                Pointer => "Clique em outra aba. A primeira junta tudo num lugar só.".into(),
                _ => format!("{} e {} trocam de aba. A primeira junta tudo num lugar só.", g.tab_prev, g.tab_next),
            },
            Step::Style => {
                let how = match d {
                    Pointer => "Clique neste botão".into(),
                    _ => format!("Aperte {}", g.confirm),
                };
                format!("{how} para ver outro visual. Depois eu volto ao seu; a troca fica sempre aqui.")
            }
            Step::Favorite => match d {
                Pointer => "Clique na estrela para favoritar. O botão de três pontos abre os detalhes.".into(),
                _ => format!("Aperte {} para favoritar. O botão de três pontos abre os detalhes.", g.favorite),
            },
            Step::Menu => {
                let how = match d {
                    Pointer => "Clique no gato".into(),
                    _ => format!("Aperte {}", g.confirm),
                };
                format!("{how} para abrir o painel: rede, som, brilho, configurações e energia.")
            }
            Step::Add => {
                let again = if d == Gamepad { "" } else { " F1 mostra este tutorial de novo." };
                format!("Por aqui entram jogos fora das lojas, pastas e emuladores.{again}")
            }
        }
    }

    pub fn next_label(&self) -> &'static str {
        match self.step() {
            Step::Welcome => "Começar",
            _ if self.i + 1 == self.steps.len() => "Concluir",
            _ => "Próximo",
        }
    }

    /// `None` nas boas-vindas (lá só há "Pular" e "Começar").
    pub fn back_label(&self) -> Option<&'static str> {
        (self.i > 0).then_some("Voltar")
    }

    fn go(&mut self, i: usize, cat: &mut Cat) {
        self.i = i;
        self.base = None;
        self.settle = None;
        cat.poke();
    }

    pub fn next(&mut self, cat: &mut Cat) {
        if self.i + 1 == self.steps.len() {
            self.done = true;
        } else {
            self.go(self.i + 1, cat);
        }
    }

    /// Volta um passo; nas boas-vindas, pula o tutorial.
    pub fn back(&mut self, cat: &mut Cat) {
        if self.i == 0 {
            self.done = true;
        } else {
            self.go(self.i - 1, cat);
        }
    }

    pub fn skip(&mut self) {
        self.done = true;
    }

    /// Um botão do controle ou do teclado. `vertical` = a biblioteca também anda para cima/baixo.
    pub fn button(&mut self, b: Button, vertical: bool, cat: &mut Cat) -> Response {
        let step = self.step();
        let pass = match step {
            Step::Games => {
                matches!(b, Button::Left | Button::Right | Button::PagePrev | Button::PageNext)
                    || (vertical && matches!(b, Button::Up | Button::Down))
            }
            Step::Tabs => matches!(b, Button::TabPrev | Button::TabNext),
            Step::Favorite => b == Button::Favorite,
            Step::Menu => b == Button::Home,
            _ => false,
        };
        if pass {
            return Response::Pass;
        }
        match b {
            Button::Confirm if step == Step::Style && self.settle.is_none() => return Response::CycleStyle,
            // No passo do painel, "próximo" abre o painel (o passo seguinte está dentro dele).
            Button::Confirm | Button::Right => self.next(cat),
            Button::Back | Button::Left => self.back(cat),
            Button::Skip => self.skip(),
            _ => {}
        }
        Response::Used
    }

    /// Um quadro: compara o hub com o começo do passo e avança pouco depois da ação feita.
    pub fn observe(&mut self, now: World, dt: f32, cat: &mut Cat) {
        if let Some(left) = &mut self.settle {
            *left -= dt;
            if *left <= 0.0 {
                self.next(cat);
            }
            return;
        }
        let Some(base) = self.base else {
            self.base = Some(now);
            return;
        };
        let did = match self.step() {
            Step::Welcome | Step::Add => false,
            Step::Games => now.focus != base.focus,
            Step::Tabs => now.tab != base.tab,
            Step::Style => now.style != base.style,
            Step::Favorite => now.favorites != base.favorites,
            Step::Menu => now.menu_open,
        };
        if did {
            self.settle = Some(SETTLE);
            cat.poke();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::CatMode;

    const ALL: Available = Available { games: true, tabs: true };
    const G: Glyphs = Glyphs { confirm: "A", back: "B", tab_prev: "LB", tab_next: "RB", favorite: "Y" };

    fn at(step: Step, cat: &mut Cat) -> Tutorial {
        let mut t = Tutorial::new(ALL);
        while t.step() != step {
            t.next(cat);
        }
        t
    }

    #[test]
    fn walks_every_step_and_finishes() {
        let mut cat = Cat::new(CatMode::Guide);
        let mut t = Tutorial::new(ALL);
        assert_eq!((t.next_label(), t.back_label()), ("Começar", None));
        for _ in 0..6 {
            t.next(&mut cat);
        }
        assert_eq!((t.step(), t.progress(), t.next_label()), (Step::Add, (6, 6), "Concluir"));
        t.next(&mut cat);
        assert!(t.is_done());
    }

    #[test]
    fn empty_library_skips_steps_without_target() {
        let t = Tutorial::new(Available { games: false, tabs: false });
        assert_eq!(t.steps, [Step::Welcome, Step::Style, Step::Menu, Step::Add]);
    }

    #[test]
    fn doing_the_action_advances_after_a_moment() {
        let mut cat = Cat::new(CatMode::Guide);
        let mut t = at(Step::Tabs, &mut cat);
        assert_eq!(t.button(Button::TabNext, false, &mut cat), Response::Pass);
        t.observe(World::default(), 0.016, &mut cat);
        t.observe(World { tab: 1, ..World::default() }, 0.016, &mut cat);
        assert!(t.completed() && t.step() == Step::Tabs);
        t.observe(World { tab: 1, ..World::default() }, SETTLE, &mut cat);
        assert_eq!(t.step(), Step::Style);
    }

    #[test]
    fn only_the_taught_button_reaches_the_hub() {
        let mut cat = Cat::new(CatMode::Guide);
        let mut t = at(Step::Games, &mut cat);
        assert_eq!(t.button(Button::Right, false, &mut cat), Response::Pass);
        assert_eq!(t.button(Button::Favorite, false, &mut cat), Response::Used);
        assert_eq!(t.step(), Step::Games);
        let mut t = at(Step::Style, &mut cat);
        assert_eq!(t.button(Button::Confirm, false, &mut cat), Response::CycleStyle);
        t.button(Button::Skip, false, &mut cat);
        assert!(t.is_done());
    }

    #[test]
    fn texts_follow_the_device() {
        let mut cat = Cat::new(CatMode::Guide);
        let t = at(Step::Tabs, &mut cat);
        assert!(t.text(Device::Gamepad, G).starts_with("LB e RB"));
        assert!(t.text(Device::Pointer, G).starts_with("Clique"));
    }
}
