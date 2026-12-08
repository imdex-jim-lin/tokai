//! Read claims from a JWT without verifying it. Only used on tokens the local
//! CLI already trusts, to learn expiry, user id, and plan.

use serde_json::Value;

pub(super) fn claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = b64url_decode(payload)?;
    serde_json::from_slice(&bytes).ok()
}

/// `exp` in unix milliseconds.
pub(super) fn exp_ms(token: &str) -> Option<u64> {
    let exp = claims(token)?.get("exp")?.as_u64()?;
    Some(exp.saturating_mul(1000))
}

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for &c in input.as_bytes() {
        if c == b'=' {
            break;
        }
        let v = val(c)?;
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_exp_from_an_unsigned_token() {
        // {"alg":"none"} . {"exp":2000000000,"sub":"auth0|user_1"} . (no signature)
        let token = "eyJhbGciOiJub25lIn0.eyJleHAiOjIwMDAwMDAwMDAsInN1YiI6ImF1dGgwfHVzZXJfMSJ9.";
        assert_eq!(exp_ms(token), Some(2_000_000_000_000));
        assert_eq!(claims(token).unwrap()["sub"], "auth0|user_1");
        assert!(claims("not-a-jwt").is_none());
    }
}
