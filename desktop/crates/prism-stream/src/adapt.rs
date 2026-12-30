//! Bitrate que acompanha a rede: cai quando ela não dá conta (pacotes perdidos, envio represado no PC ou
//! quadros chegando atrasados) e volta aos poucos quando melhora. O bitrate pedido pelo celular, escolhido pelo app ou fixado pela pessoa, é o teto.

/// Perda, em décimos de %, que corta forte, que corta de leve e abaixo da qual a rede está limpa.
const BAD: u16 = 50;
const MILD: u16 = 20;
const CLEAN: u16 = 10;
/// Abaixo disso a imagem deixa de ser útil.
const FLOOR_KBPS: u32 = 3_000;
/// Segundos limpos antes de subir, e o máximo depois de subidas que não se sustentaram.
const CALM: u32 = 3;
const CALM_MAX: u32 = 24;

/// Milissegundos de cada segundo que o PC passou esperando o envio do quadro anterior.
const BLOCKED_BAD: u32 = 250;
const BLOCKED_MILD: u32 = 100;
/// Atraso de rede visto pelo celular, em ms. Numa rede local com folga fica em poucos milissegundos.
const LATE_BAD: u32 = 150;
const LATE_MILD: u32 = 60;
const LATE_HOLD: u32 = 40;

/// Junta os três sinais na escala da perda (décimos de %). Sinal fraco de Wi-Fi quase não perde pacote,
/// porque o rádio insiste até entregar: o que aparece é fila, no PC ou no caminho.
pub fn pressure(loss: u16, blocked_ms: u32, late_ms: u32) -> u16 {
    let queue = if blocked_ms >= BLOCKED_BAD || late_ms >= LATE_BAD {
        BAD
    } else if blocked_ms >= BLOCKED_MILD || late_ms >= LATE_MILD {
        MILD
    } else if late_ms >= LATE_HOLD {
        CLEAN
    } else {
        0
    };
    loss.max(queue)
}

pub struct Adapt {
    /// Fração do teto em uso, em milésimos.
    share: u32,
    calm: u32,
    need: u32,
    /// Segundos desde a última subida: perda logo depois dela significa que subiu demais.
    since_raise: u32,
    /// O relatório seguinte a um corte ainda mede o bitrate antigo.
    skip: bool,
}

impl Default for Adapt {
    fn default() -> Self {
        Self { share: 1000, calm: 0, need: CALM, since_raise: u32::MAX, skip: false }
    }
}

impl Adapt {
    /// Uma amostra por segundo da perda informada pelo celular.
    pub fn second(&mut self, loss: u16, ceiling: u32) {
        self.since_raise = self.since_raise.saturating_add(1);
        if std::mem::take(&mut self.skip) {
            return;
        }
        if loss >= MILD {
            self.need = if self.since_raise <= 3 { (self.need * 2).min(CALM_MAX) } else { CALM };
            let cut = if loss >= BAD { 700 } else { 850 };
            let floor = (FLOOR_KBPS as u64 * 1000 / ceiling.max(1) as u64).clamp(100, 1000) as u32;
            self.share = (self.share * cut / 1000).max(floor);
            self.calm = 0;
            self.skip = true;
        } else if loss < CLEAN {
            self.calm += 1;
            if self.calm >= self.need && self.share < 1000 {
                self.share = (self.share + 100).min(1000);
                self.since_raise = 0;
            }
        } else {
            self.calm = 0;
        }
    }

    /// O bitrate a usar agora, nunca acima do que o celular pediu.
    pub fn kbps(&self, ceiling: u32) -> u32 {
        ((ceiling as u64 * self.share as u64 / 1000) as u32).max(FLOOR_KBPS.min(ceiling))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cai_com_perda_e_volta_quando_limpa() {
        let mut a = Adapt::default();
        a.second(120, 60_000);
        assert_eq!(a.kbps(60_000), 42_000);
        // A amostra seguinte ainda é do bitrate antigo.
        a.second(120, 60_000);
        assert_eq!(a.kbps(60_000), 42_000);
        for _ in 0..2 {
            a.second(0, 60_000);
        }
        assert_eq!(a.kbps(60_000), 42_000);
        for _ in 0..6 {
            a.second(0, 60_000);
        }
        assert_eq!(a.kbps(60_000), 60_000);
    }

    #[test]
    fn fila_sem_perda_tambem_corta() {
        assert_eq!(pressure(0, 0, 8), 0);
        assert_eq!(pressure(0, 0, 45), CLEAN);
        assert_eq!(pressure(0, 120, 0), MILD);
        assert_eq!(pressure(0, 0, 200), BAD);
        assert_eq!(pressure(80, 0, 0), 80);
        let mut a = Adapt::default();
        a.second(pressure(0, 600, 0), 60_000);
        assert_eq!(a.kbps(60_000), 42_000);
    }

    #[test]
    fn tem_piso_e_espera_mais_depois_de_subir_demais() {
        let mut a = Adapt::default();
        for _ in 0..40 {
            a.second(300, 60_000);
        }
        assert_eq!(a.kbps(60_000), 6_000);
        assert_eq!(a.kbps(2_000), 2_000);
        for _ in 0..4 {
            a.second(0, 60_000);
        }
        let raised = a.kbps(60_000);
        assert!(raised > 6_000);
        a.second(80, 60_000);
        assert!(a.kbps(60_000) < raised);
        // Agora são 6 segundos limpos (mais o ignorado) antes de tentar de novo.
        let low = a.kbps(60_000);
        for _ in 0..6 {
            a.second(0, 60_000);
        }
        assert_eq!(a.kbps(60_000), low);
        a.second(0, 60_000);
        assert!(a.kbps(60_000) > low);
    }
}
