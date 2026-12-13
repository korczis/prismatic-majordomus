//! The public edge (ADR 0257): a public process that authenticates a caller, mints a signed
//! context for one request, and forwards it to the one origin it is declared to front over
//! the tailnet; and the origin's half, which verifies that context and decides the request
//! itself.
//!
//! The edge holds no capability. It answers its own liveness and readiness and nothing else:
//! every other request is authenticated (`policy` names the principals and the environment
//! variable each one's bearer is read from), held to the exposure policy (a route the policy
//! does not publish is refused, deny by default), refused unless its path is canonical
//! (`path`), and then sent once to the origin (`proxy`). A request is never retried: what
//! failed before a byte was sent is `503 origin_unavailable`, what failed after is
//! `502 origin_failed` for a read and `504 unknown_outcome` for a mutation, with the request
//! id the origin journal records it under.
//!
//! The origin's half (`origin`) is configured by `MAJORDOMUS_EDGE_TRUST`, a file naming the
//! edges it trusts by public key, the audience it answers to, the capabilities each principal
//! is granted and the journal it writes. A request that carries an edge context is admitted
//! only when the signature, the audience, the validity, the request binding and the replay
//! check hold and every capability the request reaches is granted to its principal; REST,
//! MCP `tools/call` and `executions.start` reach the same decision because the capability is
//! derived from the request by the router, never taken from the edge.
//!
//! v1 serves one principal in production, the owner (ADR 0257, review 1): the principal list
//! is what lets the tests prove a limited caller's refusal, not a general permission model.

pub(crate) mod context;
pub(crate) mod origin;
pub(crate) mod path;
pub(crate) mod policy;
pub(crate) mod proxy;
pub(crate) mod socks;
pub(crate) mod wire;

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

/// A fresh request id: 16 random bytes, hexadecimal. Also the context's nonce, so a replayed
/// context is a repeated request id.
pub(crate) fn request_id() -> String {
    // the time and a counter are mixed into the random bytes, so two ids of this process
    // differ even on a host whose entropy source failed: a shared id would be a replay the
    // origin refuses, never a second request it runs
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut bytes = [0u8; 16];
    let _ = getrandom::getrandom(&mut bytes);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    for (b, m) in bytes
        .iter_mut()
        .zip(now_ms().to_be_bytes().into_iter().chain(n.to_be_bytes()))
    {
        *b ^= m;
    }
    hex(&bytes)
}

/// The SHA-256 of `bytes`, hexadecimal.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(bytes))
}

/// Constant-time equality of two byte strings of the same length; a different length is
/// unequal at once, which reveals only the length.
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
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
        assert_eq!(unhex(""), Some(vec![]));
    }

    #[test]
    fn request_ids_are_distinct_hex_of_sixteen_bytes() {
        let a = request_id();
        let b = request_id();
        assert_eq!(a.len(), 32);
        assert!(unhex(&a).is_some());
        assert_ne!(a, b);
        assert!(now_ms() > 1_700_000_000_000);
    }

    #[test]
    fn sha256_and_constant_time_equality() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert!(constant_time_eq(b"same", b"same"));
        assert!(!constant_time_eq(b"same", b"sane"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }
}
