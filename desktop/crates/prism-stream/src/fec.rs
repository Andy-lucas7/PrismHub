//! Reed-Solomon sistemático sobre GF(256) com matriz de Cauchy. A paridade `i` do fragmento `j` tem
//! coeficiente `1 / ((255 - i) ^ j)`: qualquer combinação de até `m` perdas é recuperável.

pub const MAX_DATA: usize = 200;
pub const MAX_PARITY: usize = 50;

const fn tables() -> ([u8; 512], [u8; 256]) {
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut x: u16 = 1;
    let mut i = 0;
    while i < 255 {
        exp[i] = x as u8;
        exp[i + 255] = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11d;
        }
        i += 1;
    }
    (exp, log)
}

static T: ([u8; 512], [u8; 256]) = tables();

#[inline]
pub fn mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 { 0 } else { T.0[T.1[a as usize] as usize + T.1[b as usize] as usize] }
}

#[inline]
fn inv(a: u8) -> u8 {
    T.0[255 - T.1[a as usize] as usize]
}

pub fn coef(parity: usize, data: usize) -> u8 {
    inv((255 - parity) as u8 ^ data as u8)
}

/// `dst ^= src * c`.
pub fn mul_add(dst: &mut [u8], src: &[u8], c: u8) {
    debug_assert_eq!(dst.len(), src.len());
    if c == 0 {
        return;
    }
    let mut lo = [0u8; 16];
    let mut hi = [0u8; 16];
    for i in 0..16u8 {
        lo[i as usize] = mul(i, c);
        hi[i as usize] = mul(i << 4, c);
    }
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 conferido na linha acima.
        unsafe { return mul_add_avx2(dst, src, &lo, &hi) };
    }
    for (d, s) in dst.iter_mut().zip(src) {
        *d ^= lo[(s & 15) as usize] ^ hi[(s >> 4) as usize];
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn mul_add_avx2(dst: &mut [u8], src: &[u8], lo: &[u8; 16], hi: &[u8; 16]) {
    use std::arch::x86_64::*;
    let tl = _mm256_broadcastsi128_si256(_mm_loadu_si128(lo.as_ptr().cast()));
    let th = _mm256_broadcastsi128_si256(_mm_loadu_si128(hi.as_ptr().cast()));
    let mask = _mm256_set1_epi8(15);
    let n = dst.len().min(src.len());
    let mut i = 0;
    while i + 32 <= n {
        let s = _mm256_loadu_si256(src.as_ptr().add(i).cast());
        let d = _mm256_loadu_si256(dst.as_ptr().add(i).cast());
        let l = _mm256_shuffle_epi8(tl, _mm256_and_si256(s, mask));
        let h = _mm256_shuffle_epi8(th, _mm256_and_si256(_mm256_srli_epi16(s, 4), mask));
        _mm256_storeu_si256(dst.as_mut_ptr().add(i).cast(), _mm256_xor_si256(d, _mm256_xor_si256(l, h)));
        i += 32;
    }
    for k in i..n {
        let s = src[k];
        dst[k] ^= lo[(s & 15) as usize] ^ hi[(s >> 4) as usize];
    }
}

/// Recupera os fragmentos de dados que faltam. `shards` tem os `k` dados e depois as paridades, `None`
/// no que não chegou. Devolve falso se chegaram menos de `k`.
pub fn recover(shards: &mut [Option<Vec<u8>>], k: usize) -> bool {
    let missing: Vec<usize> = (0..k).filter(|&i| shards[i].is_none()).collect();
    if missing.is_empty() {
        return true;
    }
    let parity: Vec<usize> = (k..shards.len()).filter(|&i| shards[i].is_some()).take(missing.len()).collect();
    if parity.len() < missing.len() {
        return false;
    }
    let n = missing.len();
    // Tira da paridade o que os dados presentes contribuíram: sobra só a parte dos que faltam.
    let mut rhs: Vec<Vec<u8>> = parity
        .iter()
        .map(|&p| {
            let mut acc = shards[p].clone().unwrap();
            for (j, s) in shards[..k].iter().enumerate() {
                if let Some(s) = s {
                    mul_add(&mut acc, s, coef(p - k, j));
                }
            }
            acc
        })
        .collect();
    let mut a: Vec<Vec<u8>> =
        parity.iter().map(|&p| missing.iter().map(|&j| coef(p - k, j)).collect()).collect();
    for c in 0..n {
        let Some(piv) = (c..n).find(|&r| a[r][c] != 0) else { return false };
        a.swap(c, piv);
        rhs.swap(c, piv);
        let iv = inv(a[c][c]);
        a[c].iter_mut().for_each(|v| *v = mul(*v, iv));
        rhs[c].iter_mut().for_each(|v| *v = mul(*v, iv));
        for r in 0..n {
            let f = a[r][c];
            if r != c && f != 0 {
                let (row, rrow) = (a[c].clone(), rhs[c].clone());
                mul_add(&mut a[r], &row, f);
                mul_add(&mut rhs[r], &rrow, f);
            }
        }
    }
    for (j, v) in missing.into_iter().zip(rhs) {
        shards[j] = Some(v);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(k: usize, m: usize, len: usize) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> =
            (0..k).map(|j| (0..len).map(|i| (i * 31 + j * 17 + (i * j) % 251) as u8).collect()).collect();
        for i in 0..m {
            let mut p = vec![0u8; len];
            for (j, d) in v[..k].iter().enumerate() {
                mul_add(&mut p, d, coef(i, j));
            }
            v.push(p);
        }
        v
    }

    #[test]
    fn toda_combinacao_ate_o_limite() {
        let (k, m) = (6, 3);
        let full = block(k, m, 77);
        for mask in 0u32..1 << (k + m) {
            if mask.count_ones() as usize > m {
                continue;
            }
            let mut s: Vec<_> =
                full.iter().enumerate().map(|(i, v)| (mask >> i & 1 == 0).then(|| v.clone())).collect();
            assert!(recover(&mut s, k));
            for i in 0..k {
                assert_eq!(s[i].as_ref().unwrap(), &full[i]);
            }
        }
    }

    #[test]
    fn bloco_grande_e_perda_demais() {
        let (k, m) = (100, 25);
        let full = block(k, m, 1344);
        let mut s: Vec<_> = full.iter().enumerate().map(|(i, v)| (i % 5 != 0).then(|| v.clone())).collect();
        assert!(recover(&mut s, k));
        assert!((0..k).all(|i| s[i].as_ref().unwrap() == &full[i]));
        let mut s: Vec<_> = full.iter().enumerate().map(|(i, v)| (i > 25).then(|| v.clone())).collect();
        assert!(!recover(&mut s, k));
    }

    /// Conferido também no teste do Kotlin.
    #[test]
    fn valor_cruzado_com_o_android() {
        let b = block(5, 2, 8);
        assert_eq!(crate::crypto::hex(&b[5]), "0455261654cd9add");
        assert_eq!(crate::crypto::hex(&b[6]), "ed5cf5774be287cb");
    }

    #[test]
    #[ignore = "medição, rodar em release"]
    fn velocidade() {
        let full = block(100, 0, 1344);
        let t = std::time::Instant::now();
        let mut p = vec![0u8; 1344];
        for _ in 0..1000 {
            for (j, d) in full.iter().enumerate() {
                mul_add(&mut p, d, coef(1, j));
            }
        }
        println!("{:.2} GB/s {}", 134.4 / t.elapsed().as_secs_f64() / 1000.0, p[0]);
    }
}
