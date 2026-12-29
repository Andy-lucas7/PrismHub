//! Pareamento pelo código (SPAKE2, RFC 9382, P-256/SHA-256/HMAC) e cifra da sessão (AES-128-GCM).

use aes_gcm::aead::{AeadInOut, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce, Tag};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use p256::elliptic_curve::group::Group;
use p256::elliptic_curve::ops::Reduce;
use p256::elliptic_curve::sec1::{FromSec1Point, ToSec1Point};
use p256::elliptic_curve::PrimeField;
use p256::{AffinePoint, FieldBytes, ProjectivePoint, Scalar, Sec1Point};
use sha2::{Digest, Sha256};

/// Sem 0/O, 1/I/L: confundem na leitura.
pub const CODE_ALPHABET: &[u8; 31] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
pub const CODE_LEN: usize = 6;
pub const TAG: usize = 16;

const M: [u8; 33] = hex33(b"02886e2f97ace46e55ba9dd7242579f2993b64e16ef3dcab95afd497333d8fa12f");
const N: [u8; 33] = hex33(b"03d8bbd6c639c62937b04d997f38c3770719c629d7014d49a24b4f98baa1292b49");

const fn hex33(s: &[u8; 66]) -> [u8; 33] {
    const fn v(c: u8) -> u8 {
        if c <= b'9' { c - b'0' } else { c - b'a' + 10 }
    }
    let mut out = [0u8; 33];
    let mut i = 0;
    while i < 33 {
        out[i] = v(s[i * 2]) << 4 | v(s[i * 2 + 1]);
        i += 1;
    }
    out
}

pub fn random<const L: usize>() -> [u8; L] {
    let mut b = [0u8; L];
    getrandom::fill(&mut b).expect("sem fonte de números aleatórios");
    b
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Um caractere digitado vira o símbolo do código, ou nada se ele não existe no alfabeto.
pub fn code_char(c: char) -> Option<char> {
    let c = c.to_ascii_uppercase();
    (c.is_ascii() && CODE_ALPHABET.contains(&(c as u8))).then_some(c)
}

/// 48 bytes como inteiro big-endian, módulo a ordem da curva.
fn scalar48(b: &[u8; 48]) -> Scalar {
    let part = |s: &[u8]| {
        let mut f = FieldBytes::default();
        f[8..].copy_from_slice(s);
        <Scalar as Reduce<FieldBytes>>::reduce(&f)
    };
    let mut two192 = FieldBytes::default();
    two192[7] = 1;
    part(&b[..24]) * Scalar::from_repr(two192).unwrap() + part(&b[24..])
}

/// O segredo do código, amarrado ao salt e às duas pontas.
pub fn code_secret(code: &str, salt: &[u8], pc: &str, phone: &str) -> Scalar {
    let mut okm = [0u8; 48];
    let mut info = b"prismhub-stream-v1 w".to_vec();
    info.extend_from_slice(pc.as_bytes());
    info.extend_from_slice(phone.as_bytes());
    Hkdf::<Sha256>::new(Some(salt), code.as_bytes()).expand(&info, &mut okm).unwrap();
    scalar48(&okm)
}

fn decode(p: &[u8]) -> Option<ProjectivePoint> {
    let enc = Sec1Point::from_bytes(p).ok()?;
    let a: Option<AffinePoint> = AffinePoint::from_sec1_point(&enc).into();
    let p = ProjectivePoint::from(a?);
    (!bool::from(p.is_identity())).then_some(p)
}

fn encode(p: &ProjectivePoint) -> [u8; 65] {
    p.to_affine().to_sec1_point(false).as_bytes().try_into().expect("ponto no infinito")
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Pc,
    Phone,
}

/// Uma ponta do SPAKE2. O PC é "A" e o celular é "B".
pub struct Spake {
    side: Side,
    w: Scalar,
    x: Scalar,
    pub share: [u8; 65],
}

pub struct Confirm {
    /// O que esta ponta manda.
    pub mine: [u8; 32],
    /// O que a outra precisa mandar.
    pub theirs: [u8; 32],
    pub ke: [u8; 16],
}

impl Spake {
    pub fn new(side: Side, w: Scalar) -> Self {
        Self::with(side, w, scalar48(&random()))
    }

    fn with(side: Side, w: Scalar, x: Scalar) -> Self {
        let mask = decode(if side == Side::Pc { &M } else { &N }).unwrap();
        let share = encode(&(mask * w + ProjectivePoint::GENERATOR * x));
        Self { side, w, x, share }
    }

    pub fn finish(&self, peer: &[u8], id_pc: &str, id_phone: &str) -> Option<Confirm> {
        let mask = decode(if self.side == Side::Pc { &N } else { &M }).unwrap();
        let k = (decode(peer)? - mask * self.w) * self.x;
        if bool::from(k.is_identity()) {
            return None;
        }
        let peer = encode(&decode(peer)?);
        let (pa, pb) = if self.side == Side::Pc { (&self.share, &peer) } else { (&peer, &self.share) };
        let mut tt = Vec::with_capacity(400);
        for part in [id_pc.as_bytes(), id_phone.as_bytes(), pa, pb, &encode(&k), &self.w.to_repr()[..]] {
            tt.extend_from_slice(&(part.len() as u64).to_le_bytes());
            tt.extend_from_slice(part);
        }
        let h = Sha256::digest(&tt);
        let mut kc = [0u8; 32];
        Hkdf::<Sha256>::new(None, &h[16..]).expand(b"ConfirmationKeys", &mut kc).unwrap();
        let mac = |k: &[u8]| -> [u8; 32] {
            let mut m = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(k).unwrap();
            m.update(&tt);
            m.finalize().into_bytes().into()
        };
        let (a, b) = (mac(&kc[..16]), mac(&kc[16..]));
        let (mine, theirs) = if self.side == Side::Pc { (a, b) } else { (b, a) };
        Some(Confirm { mine, theirs, ke: h[..16].try_into().unwrap() })
    }
}

/// Chave de longa duração que as duas pontas guardam depois do código (seção 4.1).
pub fn link_key(ke: &[u8; 16]) -> [u8; 32] {
    let mut k = [0u8; 32];
    Hkdf::<Sha256>::new(None, ke).expand(b"prismhub-stream-v1 link", &mut k).unwrap();
    k
}

/// Prova de que esta ponta (`"pc"` ou `"phone"`) tem a chave, amarrada aos dois sorteios.
pub fn link_proof(key: &[u8; 32], who: &str, na: &[u8], nb: &[u8], pc: &str, phone: &str) -> [u8; 32] {
    let mut m = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).unwrap();
    for part in [b"prismhub-stream-v1 " as &[u8], who.as_bytes(), na, nb, pc.as_bytes(), phone.as_bytes()] {
        m.update(part);
    }
    m.finalize().into_bytes().into()
}

/// Chaves novas a cada conexão sem código.
pub fn link_session(key: &[u8; 32], na: &[u8], nb: &[u8]) -> Keys {
    let mut ke = [0u8; 16];
    let salt = [na, nb].concat();
    Hkdf::<Sha256>::new(Some(&salt), key).expand(b"prismhub-stream-v1 session", &mut ke).unwrap();
    Keys::derive(&ke)
}

/// Comparação sem atalho no primeiro byte diferente.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Uma direção da sessão: chave e sal próprios, contador nunca repetido.
#[derive(Clone)]
pub struct Cipher {
    aes: Aes128Gcm,
    salt: [u8; 4],
}

impl Cipher {
    fn nonce(&self, n: u64) -> Nonce<aes_gcm::aead::consts::U12> {
        let mut v = [0u8; 12];
        v[..4].copy_from_slice(&self.salt);
        v[4..].copy_from_slice(&n.to_be_bytes());
        v.into()
    }

    /// Cifra no lugar e devolve a etiqueta.
    pub fn seal(&self, n: u64, aad: &[u8], data: &mut [u8]) -> [u8; TAG] {
        self.aes.encrypt_inout_detached(&self.nonce(n), aad, data.into()).unwrap().into()
    }

    pub fn open(&self, n: u64, aad: &[u8], data: &mut [u8], tag: &[u8]) -> bool {
        let Ok(tag) = <[u8; TAG]>::try_from(tag) else { return false };
        self.aes.decrypt_inout_detached(&self.nonce(n), aad, data.into(), &Tag::from(tag)).is_ok()
    }
}

/// As quatro direções da sessão (seção 4 da especificação).
#[derive(Clone)]
pub struct Keys {
    pub control_down: Cipher,
    pub control_up: Cipher,
    pub media: Cipher,
    pub input: Cipher,
    /// Marca os pacotes UDP desta sessão.
    pub session: u32,
}

impl Keys {
    pub fn derive(ke: &[u8; 16]) -> Self {
        let mut okm = [0u8; 84];
        Hkdf::<Sha256>::new(None, ke).expand(b"prismhub-stream-v1 keys", &mut okm).unwrap();
        let c = |i: usize| Cipher {
            aes: Aes128Gcm::new_from_slice(&okm[i * 16..i * 16 + 16]).unwrap(),
            salt: okm[64 + i * 4..68 + i * 4].try_into().unwrap(),
        };
        Self { control_down: c(0), control_up: c(1), media: c(2), input: c(3), session: u32::from_be_bytes(okm[80..].try_into().unwrap()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(h: &str) -> Scalar {
        Scalar::from_repr(FieldBytes::try_from(&unhex(h).unwrap()[..]).unwrap()).unwrap()
    }

    /// Vetor da RFC 9382, apêndice B (SPAKE2-P256-SHA256-HKDF-SHA256-HMAC-SHA256).
    #[test]
    fn vetor_da_rfc() {
        let w = sc("2ee57912099d31560b3a44b1184b9b4866e904c49d12ac5042c97dca461b1a5f");
        let a = Spake::with(Side::Pc, w, sc("43dd0fd7215bdcb482879fca3220c6a968e66d70b1356cac18bb26c84a78d729"));
        let b = Spake::with(Side::Phone, w, sc("dcb60106f276b02606d8ef0a328c02e4b629f84f89786af5befb0bc75b6e66be"));
        let ca = a.finish(&b.share, "server", "client").unwrap();
        let cb = b.finish(&a.share, "server", "client").unwrap();
        assert_eq!(hex(&ca.ke), "0e0672dc86f8e45565d338b0540abe69");
        assert_eq!(hex(&ca.mine), "58ad4aa88e0b60d5061eb6b5dd93e80d9c4f00d127c65b3b35b1b5281fee38f0");
        assert_eq!(hex(&cb.mine), "d3e2e547f1ae04f2dbdbf0fc4b79f8ecff2dff314b5d32fe9fcef2fb26dc459b");
        assert_eq!(ca.mine, cb.theirs);
        assert_eq!(cb.mine, ca.theirs);
    }

    #[test]
    fn codigo_errado_nao_confirma() {
        let salt = [7u8; 16];
        let a = Spake::new(Side::Pc, code_secret("K7M2QX", &salt, "pc", "cel"));
        let b = Spake::new(Side::Phone, code_secret("K7M2QY", &salt, "pc", "cel"));
        assert_ne!(a.finish(&b.share, "a", "b").unwrap().mine, b.finish(&a.share, "a", "b").unwrap().theirs);
        assert!(a.finish(&[4u8; 65], "a", "b").is_none());
        assert!(a.finish(&[0u8], "a", "b").is_none());
    }

    /// Valores fixos conferidos também no teste do Kotlin.
    #[test]
    fn valores_cruzados_com_o_android() {
        let w = code_secret("K7M2QX", &[7u8; 16], "pc", "cel");
        assert_eq!(hex(&w.to_repr()), "5b1c76799a077b4c82ae12edecb59eda04c138e349d88d0bddae581352df3f68");
        let k = Keys::derive(&[9u8; 16]);
        let mut d = *b"prismhub";
        let t = k.media.seal(5, b"aad", &mut d);
        assert_eq!(hex(&d), "0037cf994f67407a");
        assert_eq!(hex(&t), "05ab2a578d65656ee00f96c4b01e0064");
        assert!(k.media.open(5, b"aad", &mut d, &t));
        assert_eq!(&d, b"prismhub");
        assert!(!k.media.open(6, b"aad", &mut d.clone(), &t));
    }

    /// Valores fixos conferidos também no teste do Kotlin.
    #[test]
    fn chave_do_emparelhamento() {
        let k = link_key(&[9u8; 16]);
        assert_eq!(hex(&k), "7375b244ddd559618b7fa7b35f92306e8ba9d8142929daaba4ff3fc7266ad13e");
        assert_eq!(hex(&link_proof(&k, "pc", &[1; 16], &[2; 16], "pc", "cel")), "f0609faefee29f5c26c808faed2c79577e8cc433bcaec7fa86b3d24feb6c4574");
        assert_eq!(link_session(&k, &[1; 16], &[2; 16]).session, 1998063547);
    }

    #[test]
    fn letras_do_codigo() {
        assert_eq!(code_char('k'), Some('K'));
        for c in ['0', 'O', '1', 'I', 'l', 'é', ' '] {
            assert_eq!(code_char(c), None);
        }
    }
}
