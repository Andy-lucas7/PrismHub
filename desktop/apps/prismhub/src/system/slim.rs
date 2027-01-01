//! RAM do app dormindo. O que fica guardado para reabrir na hora (o device e os shaders) não precisa ocupar
//! a RAM: o Windows leva as páginas paradas e as devolve no primeiro uso. Ele só faz isso sozinho quando
//! falta memória, e uma vez só, ao dormir, não basta: o driver e os heaps ainda mexem em tudo que soltam
//! nos segundos seguintes, e cada tarefa de fundo depois deixa as páginas dela.

use std::time::{Duration, Instant};

use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

/// O driver acaba de soltar o que era das janelas até uns 5 s depois.
const SETTLE: Duration = Duration::from_secs(8);
/// Depois de esvaziar, o que o trabalho de fundo usa sempre já voltou.
const REFILL: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(30);
/// Abaixo disto acima do que ele usa sempre, não vale esvaziar de novo.
const SLACK: usize = 2 << 20;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Step {
    Trim,
    Measure,
    Watch { floor: usize },
}

/// Nasce quando o app dorme e sai quando ele acorda.
pub struct Slim {
    step: Step,
    next: Instant,
}

impl Slim {
    pub fn start() -> Self {
        empty();
        Self { step: Step::Trim, next: Instant::now() + SETTLE }
    }

    /// Chamar no relógio da janela enquanto o app dorme.
    /// `true` = esvaziou.
    pub fn tick(&mut self) -> bool {
        if Instant::now() < self.next {
            return false;
        }
        let (step, wait, trim) = after(self.step, resident());
        if trim {
            empty();
        }
        (self.step, self.next) = (step, Instant::now() + wait);
        trim
    }
}

/// O próximo passo, daqui a quanto, e se é hora de esvaziar.
fn after(step: Step, resident: usize) -> (Step, Duration, bool) {
    match step {
        Step::Trim => (Step::Measure, REFILL, true),
        Step::Measure => (Step::Watch { floor: resident }, EVERY, false),
        Step::Watch { floor } if resident > floor + SLACK => (Step::Measure, REFILL, true),
        Step::Watch { floor } => (Step::Watch { floor: floor.min(resident) }, EVERY, false),
    }
}

fn resident() -> usize {
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&m) as u32;
    // SAFETY: saída local do tamanho informado; o processo é este.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size) }.map_or(0, |()| m.WorkingSetSize)
}

fn empty() {
    #[cfg(feature = "medir-memoria")]
    if std::env::var_os("PRISM_SEM_ESVAZIAR").is_some() {
        return;
    }
    // SAFETY: os dois limites no máximo só pedem ao Windows que esvazie a RAM deste processo.
    if let Err(e) = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) } {
        eprintln!("[prismhub] memória residente: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: usize = 1 << 20;

    #[test]
    fn empties_again_only_after_growing() {
        let (s, _, trim) = after(Step::Trim, 40 * MB);
        assert!(trim && s == Step::Measure);
        let (s, _, trim) = after(s, 7 * MB);
        assert!(!trim && s == Step::Watch { floor: 7 * MB });
        let (s, _, trim) = after(s, 8 * MB);
        assert!(!trim && s == Step::Watch { floor: 7 * MB });
        assert_eq!(after(s, 12 * MB), (Step::Measure, REFILL, true));
    }
}
