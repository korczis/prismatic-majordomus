//! The origin's half of the public edge (ADR 0257, I5177): the signed context an edge mints
//! for one request (`context`), and the verification and decision this origin makes on it
//! (`origin`).
//!
//! The origin is configured by `MAJORDOMUS_EDGE_TRUST`, a file naming the edges it trusts by
//! public key, the audience it answers to, the capabilities each principal is granted and
//! the journal it writes. A request that carries an edge context is admitted only when the
//! signature, the audience, the validity, the request binding and the replay check hold and
//! every target the request reaches is granted to its principal. The admitted request is then
//! the principal's — a caller on another host carrying its grant
//! (`crate::capability::Caller::Granted`) — and every capability it reaches through any
//! route, tool, resource, `executions.start`, page or nested call is decided by
//! `crate::capability::Context::admits` against that grant. It is never this machine's.
//!
//! v1 serves one principal in production, the owner (ADR 0257, review 1): the principal list
//! is what lets the tests prove a limited caller's refusal, not a general permission model.
//! The edge process that authenticates and mints (`serve --edge`) lands with its exposure
//! lifecycle in its own change (#3653).

pub(crate) mod context;
pub(crate) mod origin;

/// The header the edge's signed context travels in.
pub(crate) const CONTEXT_HEADER: &str = "X-Majordomus-Edge-Context";

/// The header that names one request on the edge, at the origin and in both journals.
pub(crate) const REQUEST_ID_HEADER: &str = "X-Request-Id";

/// Lower-case hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

/// Hexadecimal back to bytes; `None` for an odd length or a character that is not a digit.
pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let hi = (pair[0] as char).to_digit(16)?;
            let lo = (pair[1] as char).to_digit(16)?;
            Some((hi * 16 + lo) as u8)
        })
        .collect()
}

/// Milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The SHA-256 of `bytes`, hexadecimal.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_refuses_what_is_not_hex() {
        assert_eq!(hex(&[0, 15, 16, 255]), "000f10ff");
        assert_eq!(unhex("000f10ff"), Some(vec![0, 15, 16, 255]));
        assert_eq!(unhex("0"), None, "an odd length");
        assert_eq!(unhex("zz"), None, "not a digit");
        assert_eq!(unhex("0z"), None, "the second digit of a pair is not one");
        assert_eq!(unhex(""), Some(vec![]));
    }

    #[test]
    fn sha256_is_hex_of_the_digest() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert!(now_ms() > 1_700_000_000_000);
    }
}
