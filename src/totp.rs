// Codes de validation en deux étapes (2FA, « TOTP », RFC 6238) : ceux de Google Authenticator,
// Microsoft Authenticator, Authy… Le secret est gardé avec le mot de passe (chiffré par Windows).

use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

/// Réglages d'un code : secret décodé, nombre de chiffres, durée de validité, algorithme.
#[derive(Debug, PartialEq)]
pub struct Params {
    pub secret: Vec<u8>,
    pub digits: u32,
    pub period: u64,
    pub algo: Algo,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Algo {
    Sha1,
    Sha256,
    Sha512,
}

/// Décodage base32 (RFC 4648), espaces, tirets et « = » ignorés, minuscules acceptées.
pub fn base32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u64, 0u32);
    for c in s.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '=') {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u64 - 'A' as u64,
            c @ '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn decode_query(v: &str) -> String {
    let mut out = Vec::new();
    let b = v.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Lit un secret : clé base32 seule, ou adresse « otpauth://totp/…?secret=…&digits=…&period=… »
/// (celle des QR codes de configuration).
pub fn parse(input: &str) -> Option<Params> {
    let input = input.trim();
    if let Some(rest) = input.strip_prefix("otpauth://") {
        if !rest.to_ascii_lowercase().starts_with("totp/") {
            return None;
        }
        let query = rest.split_once('?')?.1;
        let mut p = Params { secret: Vec::new(), digits: 6, period: 30, algo: Algo::Sha1 };
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = decode_query(v);
            match k.to_ascii_lowercase().as_str() {
                "secret" => p.secret = base32(&v)?,
                "digits" => p.digits = v.parse().ok().filter(|d| (6..=8).contains(d))?,
                "period" => p.period = v.parse().ok().filter(|d| (10..=300).contains(d))?,
                "algorithm" => {
                    p.algo = match v.to_ascii_uppercase().as_str() {
                        "SHA1" => Algo::Sha1,
                        "SHA256" => Algo::Sha256,
                        "SHA512" => Algo::Sha512,
                        _ => return None,
                    }
                }
                _ => {}
            }
        }
        return (!p.secret.is_empty()).then_some(p);
    }
    Some(Params { secret: base32(input)?, digits: 6, period: 30, algo: Algo::Sha1 })
}

fn hmac<D: Digest>(key: &[u8], msg: &[u8], block: usize) -> Vec<u8> {
    let mut k = if key.len() > block { D::digest(key).to_vec() } else { key.to_vec() };
    k.resize(block, 0);
    let mut inner = D::new();
    inner.update(k.iter().map(|b| b ^ 0x36).collect::<Vec<_>>());
    inner.update(msg);
    let ih = inner.finalize();
    let mut outer = D::new();
    outer.update(k.iter().map(|b| b ^ 0x5c).collect::<Vec<_>>());
    outer.update(ih);
    outer.finalize().to_vec()
}

/// Code valable au moment `time` (secondes Unix).
pub fn code_at(p: &Params, time: u64) -> String {
    let counter = (time / p.period).to_be_bytes();
    let mac = match p.algo {
        Algo::Sha1 => hmac::<Sha1>(&p.secret, &counter, 64),
        Algo::Sha256 => hmac::<Sha256>(&p.secret, &counter, 64),
        Algo::Sha512 => hmac::<Sha512>(&p.secret, &counter, 128),
    };
    let off = (mac[mac.len() - 1] & 0x0f) as usize;
    let bin = u32::from_be_bytes([mac[off] & 0x7f, mac[off + 1], mac[off + 2], mac[off + 3]]);
    let n = bin % 10u32.pow(p.digits);
    format!("{:0width$}", n, width = p.digits as usize)
}

/// Code actuel et secondes avant le suivant (None si le secret est invalide).
pub fn now(input: &str) -> Option<(String, u64)> {
    let p = parse(input)?;
    let t = crate::store::now();
    Some((code_at(&p, t), p.period - t % p.period))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_encodee() {
        assert!(parse("otpauth://totp/Site?secret=JBSWY3DPEHPK3PXP%3D%3D").is_some());
        // Un « % » suivi d'un caractère accentué ne doit pas faire planter.
        assert!(parse("otpauth://totp/Site?secret=JBSWY3DP%é").is_none());
        assert!(parse("otpauth://totp/Site?secret=%é").is_none());
    }

    /// Valeurs de test de la RFC 6238 (annexe B).
    #[test]
    fn rfc6238() {
        let sha1 = Params { secret: b"12345678901234567890".to_vec(), digits: 8, period: 30, algo: Algo::Sha1 };
        let sha256 = Params { secret: b"12345678901234567890123456789012".to_vec(), digits: 8, period: 30, algo: Algo::Sha256 };
        let sha512 = Params {
            secret: b"1234567890123456789012345678901234567890123456789012345678901234".to_vec(),
            digits: 8,
            period: 30,
            algo: Algo::Sha512,
        };
        for (t, a, b, c) in [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1234567890, "89005924", "91819424", "93441116"),
            (20000000000, "65353130", "77737706", "47863826"),
        ] {
            assert_eq!(code_at(&sha1, t), a);
            assert_eq!(code_at(&sha256, t), b);
            assert_eq!(code_at(&sha512, t), c);
        }
    }

    #[test]
    fn secrets() {
        // « 12345678901234567890 » en base32.
        assert_eq!(base32("GEZD GNBV GY3T QOJQ GEZD GNBV GY3T QOJQ").unwrap(), b"12345678901234567890");
        assert_eq!(base32("gezdgnbvgy3tqojq").unwrap(), b"1234567890");
        assert!(base32("pas valide !").is_none());
        let p = parse("otpauth://totp/Ex:moi@ex.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Ex&digits=8").unwrap();
        assert_eq!(p.digits, 8);
        assert_eq!(code_at(&p, 59), "94287082");
        assert!(parse("otpauth://hotp/x?secret=GEZD").is_none());
        assert_eq!(parse("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").map(|p| code_at(&p, 59)).as_deref(), Some("287082"));
    }
}
