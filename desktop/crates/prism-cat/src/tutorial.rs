//! Tutorial de 4 passos guiado pelo gato (tela Ajuda do canvas). Só o estado e os textos: o app
//! desenha o cartão e o destaque, e diz ao gato para onde olhar.

use crate::pose::Cat;

/// Textos de cada passo (0 = boas-vindas, 1..=4 = passos).
pub const STEPS: [&str; 5] = [
    "Oi! Eu te mostro o básico em 4 passos. Dá pra pular quando quiser.",
    "Use as setas ou o analógico para escolher um jogo. O fundo muda junto.",
    "L1 e R1 trocam a plataforma. A primeira aba junta tudo num lugar só.",
    "A (ou Enter) joga direto. O ⋯ abre o card com saves, conquistas e loja.",
    "Me toque ou aperte o botão central do controle para abrir o menu rápido.",
];

/// O que o tutorial está destacando em cada passo (o app sabe onde fica cada coisa na tela).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TutorialTarget {
    /// Boas-vindas: sem destaque, o gato olha para frente.
    None,
    /// A fileira de jogos.
    GameRow,
    /// As abas de plataforma.
    PlatformTabs,
    /// Os botões Jogar e ⋯.
    PlayButtons,
    /// O próprio gato / menu rápido.
    QuickMenu,
}

const TARGETS: [TutorialTarget; 5] = [
    TutorialTarget::None,
    TutorialTarget::GameRow,
    TutorialTarget::PlatformTabs,
    TutorialTarget::PlayButtons,
    TutorialTarget::QuickMenu,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tutorial {
    step: usize,
    done: bool,
}

impl Tutorial {
    pub const LAST: usize = STEPS.len() - 1;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn step(&self) -> usize {
        self.step
    }
    pub fn is_done(&self) -> bool {
        self.done
    }
    pub fn text(&self) -> &'static str {
        STEPS[self.step]
    }
    pub fn target(&self) -> TutorialTarget {
        TARGETS[self.step]
    }
    /// Legenda acima do texto ("Tutorial" ou "Passo 2 de 4").
    pub fn counter(&self) -> String {
        if self.step == 0 {
            "Tutorial".to_owned()
        } else {
            format!("Passo {} de {}", self.step, Self::LAST)
        }
    }
    /// Rótulos dos botões (voltar/pular, próximo/começar/concluir).
    pub fn back_label(&self) -> &'static str {
        if self.step == 0 {
            "Pular"
        } else {
            "Voltar"
        }
    }
    pub fn next_label(&self) -> &'static str {
        match self.step {
            0 => "Começar",
            s if s == Self::LAST => "Concluir",
            _ => "Próximo",
        }
    }

    /// A (ou Enter): avança; no último passo, conclui. O gato pula a cada troca.
    pub fn next(&mut self, cat: &mut Cat) {
        if self.step == Self::LAST {
            self.done = true;
        } else {
            self.step += 1;
        }
        cat.poke();
    }

    /// B (ou Esc): volta; no primeiro, pula o tutorial.
    pub fn back(&mut self, cat: &mut Cat) {
        if self.step == 0 {
            self.done = true;
        } else {
            self.step -= 1;
            cat.poke();
        }
    }

    /// Faz o gato olhar para o destaque. `target_units` = centro do destaque em unidades do
    /// desenho do gato (`CatPlacement::to_units`), ou `None` para olhar para frente.
    pub fn aim(&self, cat: &mut Cat, target_units: Option<[f32; 2]>) {
        match (self.step, target_units) {
            (0, _) | (_, None) => cat.look_forward(),
            (_, Some(p)) => {
                let eyes = crate::shape::ORIGIN_EYES;
                cat.look_toward(p[0] - eyes[0], p[1] - eyes[1]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::CatMode;

    #[test]
    fn walks_through_four_steps() {
        let mut cat = Cat::new(CatMode::Guide);
        let mut tut = Tutorial::new();
        assert_eq!(
            (tut.counter(), tut.next_label(), tut.back_label()),
            ("Tutorial".into(), "Começar", "Pular")
        );
        for _ in 0..4 {
            tut.next(&mut cat);
        }
        assert_eq!(tut.counter(), "Passo 4 de 4");
        assert_eq!(tut.next_label(), "Concluir");
        assert_eq!(tut.target(), TutorialTarget::QuickMenu);
        tut.next(&mut cat);
        assert!(tut.is_done());
    }
}
