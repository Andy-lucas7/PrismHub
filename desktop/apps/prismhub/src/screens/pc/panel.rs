//! Saída de som, microfone e energia do painel rápido. Ler e trocar passam por COM e pelo registro
//! de energia do Windows: tudo numa thread, só ao abrir o painel ou ao apertar um deles.

use std::sync::mpsc;

use windows::core::GUID;

use crate::system::audio::{self, Endpoints};
use crate::system::power::{self, Plan, PowerMode};

/// Como este PC troca de energia: o seletor de três níveis (notebook) ou os planos (PC de mesa).
#[derive(Clone, Debug)]
pub enum Energy {
    Mode(PowerMode),
    Plan { list: Vec<Plan>, at: usize },
}

impl Energy {
    fn read() -> Option<Self> {
        let list = power::plans();
        if power::battery().is_none() && list.len() > 1 {
            let now = power::active_plan();
            let at = list.iter().position(|p| Some(p.id) == now).unwrap_or(0);
            return Some(Self::Plan { list, at });
        }
        power::current_mode().map(Self::Mode)
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Mode(m) => m.label(),
            Self::Plan { list, at } => list.get(*at).map_or("", |p| &p.name),
        }
    }

    /// O seguinte, e a troca que leva a ele.
    pub fn next(&self) -> (Self, Change) {
        match self {
            Self::Mode(m) => (Self::Mode(m.next()), Change::Mode(m.next())),
            Self::Plan { list, at } => {
                let at = (at + 1) % list.len();
                (Self::Plan { list: list.clone(), at }, Change::Plan(list[at].id))
            }
        }
    }
}

pub enum Change {
    Output(String),
    Mode(PowerMode),
    Plan(GUID),
}

pub struct State {
    pub outputs: Endpoints,
    /// `None` = não há microfone.
    pub muted: Option<bool>,
    pub energy: Option<Energy>,
    /// O Windows aceitou a troca pedida.
    pub ok: bool,
}

/// Faz `change`, se houver, e lê como tudo ficou.
pub fn run(change: Option<Change>) -> mpsc::Receiver<State> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-painel".into()).spawn(move || {
        crate::ui::dialogs::com_init();
        let ok = match change {
            None => true,
            Some(Change::Output(id)) => audio::set_default(&id),
            Some(Change::Mode(m)) => power::set_mode(m),
            Some(Change::Plan(id)) => power::set_plan(&id),
        };
        let _ = tx.send(State { outputs: audio::outputs(), muted: crate::overlay::sys::mic_muted(), energy: Energy::read(), ok });
    });
    rx
}

/// O nome do aparelho sem o do driver: "Fones (Realtek Audio)" vira "Fones".
pub fn short(name: &str) -> &str {
    match name.split_once(" (") {
        Some((a, _)) if !a.trim().is_empty() => a.trim(),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_curto_do_aparelho() {
        assert_eq!(short("Alto-falantes (Realtek(R) Audio)"), "Alto-falantes");
        assert_eq!(short("LG TV"), "LG TV");
        assert_eq!(short(" (USB)"), " (USB)");
    }

    #[test]
    fn energia_da_a_volta() {
        let plan = |n: &str, id| Plan { id: GUID::from_u128(id), name: n.into() };
        let e = Energy::Plan { list: vec![plan("Equilibrado", 1), plan("Alto desempenho", 2)], at: 1 };
        assert_eq!(e.label(), "Alto desempenho");
        let (next, change) = e.next();
        assert_eq!(next.label(), "Equilibrado");
        assert!(matches!(change, Change::Plan(id) if id == GUID::from_u128(1)));
    }
}
