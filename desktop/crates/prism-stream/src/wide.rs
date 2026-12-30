//! Contas do modo ultrawide (beta): largura pela proporção do celular e o arquivo de modos do monitor
//! virtual. Sem Windows aqui, para os testes rodarem em qualquer lugar.

/// Hertz que o driver anuncia para todo modo (`g_refresh_rate` do `vdd_settings.xml` de fábrica).
pub const RATES: [u32; 6] = [60, 90, 120, 144, 165, 240];

/// Largura par para `height` linhas na proporção da tela do celular (em paisagem). `None` quando a tela
/// não é mais larga que o monitor do PC: aí o ultrawide não acrescenta nada.
pub fn width(height: u32, phone: (u32, u32), pc: (u32, u32)) -> Option<u32> {
    let ((w, h), (pw, ph)) = (phone, pc);
    if h == 0 || ph == 0 || (w as u64) * (ph as u64) <= (pw as u64) * (h as u64) {
        return None;
    }
    let exact = ((height as u64 * w as u64 + h as u64 / 2) / h as u64) as u32;
    Some((exact + 1) & !1)
}

/// Modos que o monitor virtual precisa oferecer a este celular: um por altura da transmissão. O driver
/// só lê o arquivo ao iniciar, por isso todos entram antes de ele nascer.
pub fn modes(phone: (u32, u32)) -> Vec<(u32, u32)> {
    [720, 900, 1080].into_iter().filter_map(|h| Some((width(h, phone, (16, 9))?, h))).collect()
}

/// Hertz do monitor virtual: o maior da lista que o monitor do PC alcança, e nunca menos que o pedido.
pub fn rate(fps: u32, pc_hz: u32) -> u32 {
    let near = RATES.iter().copied().filter(|r| *r <= pc_hz).max().unwrap_or(RATES[0]);
    let need = RATES.iter().copied().find(|r| *r >= fps).unwrap_or(RATES[RATES.len() - 1]);
    near.max(need)
}

/// O XML com o modo `w`×`h` acrescentado. `None` se ele já está lá ou o arquivo não é o esperado.
pub fn with_mode(xml: &str, w: u32, h: u32) -> Option<String> {
    let (wt, ht) = (format!("<width>{w}</width>"), format!("<height>{h}</height>"));
    if xml.split("<resolution>").skip(1).any(|b| {
        let b = b.split("</resolution>").next().unwrap_or_default();
        b.contains(&wt) && b.contains(&ht)
    }) {
        return None;
    }
    let end = xml.find("</resolutions>")?;
    let mode = format!("    <resolution>\n            {wt}\n            {ht}\n            <refresh_rate>60</refresh_rate>\n        </resolution>\n    ");
    Some(format!("{}{mode}{}", &xml[..end], &xml[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn largura_segue_o_celular() {
        let s24 = (3120, 1440);
        for (h, w) in [(720, 1560), (900, 1950), (1080, 2340)] {
            assert_eq!(width(h, s24, (1920, 1080)), Some(w));
        }
        assert_eq!(width(1080, (1920, 1080), (1920, 1080)), None);
        assert_eq!(width(1080, s24, (3440, 1440)), None);
    }

    #[test]
    fn modos_do_celular() {
        assert_eq!(modes((3120, 1440)), [(1560, 720), (1950, 900), (2340, 1080)]);
        assert!(modes((1920, 1080)).is_empty());
    }

    #[test]
    fn hertz_do_monitor_virtual() {
        assert_eq!(rate(60, 144), 144);
        assert_eq!(rate(60, 75), 60);
        assert_eq!(rate(120, 120), 120);
        assert_eq!(rate(60, 50), 60);
    }

    #[test]
    fn modo_entra_uma_vez() {
        let xml = "<resolutions>\n<resolution><width>1920</width><height>1080</height></resolution>\n</resolutions>";
        let new = with_mode(xml, 2340, 1080).unwrap();
        assert!(new.contains("<width>2340</width>") && new.ends_with("</resolutions>"));
        assert_eq!(with_mode(&new, 2340, 1080), None);
        assert_eq!(with_mode(xml, 1920, 1080), None);
    }
}
