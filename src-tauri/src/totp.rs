//! One-time codes: plain keys, otpauth:// links and steam:// keys.
use hmac::{Hmac, Mac};

pub struct Code {
    pub code: String,
    pub left: u64,
}

fn base32(s: &str) -> Option<Vec<u8>> {
    let (mut bits, mut val, mut out) = (0u32, 0u32, vec![]);
    for c in s.bytes().filter(|c| !b" -=\t".contains(c)) {
        let v = match c.to_ascii_uppercase() {
            c @ b'A'..=b'Z' => c - b'A',
            c @ b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        val = (val << 5) | v as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((val >> bits) as u8);
            val &= (1 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn at(key: &str, now: u64) -> Option<Code> {
    let key = key.trim();
    let (mut secret, mut digits, mut period, mut algo, mut steam) = (key.to_string(), 6u32, 30u64, "SHA1".to_string(), false);
    if let Some(s) = key.strip_prefix("steam://") {
        (secret, steam) = (s.to_string(), true);
    } else if key.to_lowercase().starts_with("otpauth://") {
        secret.clear();
        for (k, v) in key.split_once('?')?.1.split('&').filter_map(|p| p.split_once('=')) {
            match k.to_lowercase().as_str() {
                "secret" => secret = v.replace("%3D", "").replace("%20", ""),
                "digits" => digits = v.parse().ok().filter(|d| (1..=10).contains(d))?,
                "period" => period = v.parse().ok().filter(|p| *p > 0)?,
                "algorithm" => algo = v.to_uppercase().replace('-', ""),
                _ => {}
            }
        }
    }
    let (k, msg) = (base32(&secret)?, (now / period).to_be_bytes());
    macro_rules! mac {
        ($h:ty) => {{
            let mut m = <Hmac<$h>>::new_from_slice(&k).ok()?;
            m.update(&msg);
            m.finalize().into_bytes().to_vec()
        }};
    }
    let h = match algo.as_str() {
        "SHA1" => mac!(sha1::Sha1),
        "SHA256" => mac!(sha2::Sha256),
        "SHA512" => mac!(sha2::Sha512),
        _ => return None,
    };
    let o = (h[h.len() - 1] & 15) as usize;
    let mut n = u32::from_be_bytes([h[o] & 127, h[o + 1], h[o + 2], h[o + 3]]) as u64;
    let code = if steam {
        const A: &[u8] = b"23456789BCDFGHJKMNPQRTVWXY";
        (0..5).map(|_| { let c = A[(n % 26) as usize] as char; n /= 26; c }).collect()
    } else {
        format!("{:0w$}", n % 10u64.pow(digits), w = digits as usize)
    };
    Some(Code { code, left: period - now % period })
}

#[cfg(test)]
mod tests {
    use super::at;
    const K1: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    #[test]
    fn rfc6238_vectors() {
        let u = |alg: &str, s: &str| format!("otpauth://totp/x?secret={s}&digits=8&algorithm={alg}");
        assert_eq!(at(&u("SHA1", K1), 59).unwrap().code, "94287082");
        assert_eq!(at(&u("SHA256", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA"), 59).unwrap().code, "46119246");
        assert_eq!(at(K1, 1111111109).unwrap().code, "081804");
        assert_eq!(at(K1, 59).unwrap().left, 1);
        assert_eq!(at(&format!("steam://{K1}"), 59).unwrap().code.len(), 5);
        assert!(at("not a key!", 59).is_none());
        assert!(at("", 59).is_none());
    }
}
