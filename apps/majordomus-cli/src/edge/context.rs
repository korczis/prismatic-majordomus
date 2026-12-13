//! The signed context the edge mints for one request and the origin verifies (I5177).
//!
//! It says who the edge authenticated (`principal`), which edge says so (`edge`, whose
//! ed25519 key signs it), which origin it is for (`aud`), exactly which request it covers
//! (`method`, `target` as sent, the SHA-256 of the body, the request id that is also its
//! nonce) and when it is valid (`iat`, `exp`, in milliseconds). It travels as
//! `v1.<hex of the JSON>.<hex of the signature>` in [`super::CONTEXT_HEADER`]; the signature
//! covers a domain tag and the JSON bytes exactly as sent, so nothing is re-serialised
//! before it is checked.
//!
//! The context carries no capability. The origin derives what a request reaches from the
//! request itself, so an edge cannot widen a grant by naming one.

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
#[cfg(test)]
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};

/// The context's format version.
pub(crate) const VERSION: u32 = 1;

/// What the signature covers before the JSON: a context can never be read as another
/// message the same key signs.
const DOMAIN: &[u8] = b"majordomus-edge-context/v1\n";

/// What one context states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Claims {
    pub(crate) v: u32,
    pub(crate) edge: String,
    pub(crate) aud: String,
    pub(crate) principal: String,
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) body_sha256: String,
    pub(crate) request_id: String,
    pub(crate) iat: u64,
    pub(crate) exp: u64,
}

/// The edge's signing key. Only the tests mint here; the edge process that mints for real
/// lands with it (ADR 0257, #3653).
#[cfg(test)]
pub(crate) struct Minter {
    key: SigningKey,
}

#[cfg(test)]
impl Minter {
    /// The key from its 32-byte seed, written as 64 hex characters.
    pub(crate) fn from_seed_hex(seed: &str) -> Result<Minter, String> {
        let bytes = super::unhex(seed.trim())
            .filter(|b| b.len() == 32)
            .ok_or("the edge key is not a 32-byte seed written as 64 hex characters")?;
        let mut seed = [0u8; 32];
        seed.copy_from_slice(&bytes);
        Ok(Minter {
            key: SigningKey::from_bytes(&seed),
        })
    }

    /// The public key an origin trusts, hexadecimal.
    pub(crate) fn public_hex(&self) -> String {
        super::hex(self.key.verifying_key().as_bytes())
    }

    /// The header value for `claims`.
    pub(crate) fn mint(&self, claims: &Claims) -> String {
        let json = serde_json::to_vec(claims).expect("claims serialise");
        let mut message = DOMAIN.to_vec();
        message.extend_from_slice(&json);
        let signature = self.key.sign(&message);
        format!(
            "v{VERSION}.{}.{}",
            super::hex(&json),
            super::hex(&signature.to_bytes())
        )
    }
}

/// A public key from its hex form.
pub(crate) fn public_key(text: &str) -> Result<VerifyingKey, String> {
    let bytes = super::unhex(text.trim())
        .filter(|b| b.len() == 32)
        .ok_or("an edge public key is 32 bytes written as 64 hex characters")?;
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    VerifyingKey::from_bytes(&key).map_err(|e| format!("not an ed25519 public key: {e}"))
}

/// The claims of `header`, when its signature is one of `trusted`'s, keyed by edge id.
pub(crate) fn verify(
    header: &str,
    trusted: &std::collections::BTreeMap<String, VerifyingKey>,
) -> Result<Claims, String> {
    let rest = header
        .strip_prefix(&format!("v{VERSION}."))
        .ok_or("the edge context is not of a version this origin reads")?;
    let (json_hex, signature_hex) = rest
        .split_once('.')
        .ok_or("the edge context is not `v1.<claims>.<signature>`")?;
    let json = super::unhex(json_hex).ok_or("the edge context's claims are not hex")?;
    let signature = super::unhex(signature_hex)
        .and_then(|s| <[u8; 64]>::try_from(s).ok())
        .ok_or("the edge context's signature is not 64 bytes of hex")?;
    let claims: Claims = serde_json::from_slice(&json)
        .map_err(|e| format!("the edge context's claims do not parse: {e}"))?;
    let key = trusted
        .get(&claims.edge)
        .ok_or_else(|| format!("the edge '{}' is not trusted here", claims.edge))?;
    let mut message = DOMAIN.to_vec();
    message.extend_from_slice(&json);
    key.verify(&message, &Signature::from_bytes(&signature))
        .map_err(|_| "the edge context's signature does not verify".to_string())?;
    if claims.v != VERSION {
        return Err("the edge context's claims are of another version".into());
    }
    Ok(claims)
}

#[cfg(test)]
pub(crate) const TEST_SEED: &str =
    "0101010101010101010101010101010101010101010101010101010101010101";

#[cfg(test)]
pub(crate) fn claims(request_id: &str) -> Claims {
    Claims {
        v: VERSION,
        edge: "test-edge".into(),
        aud: "test-origin".into(),
        principal: "owner".into(),
        method: "GET".into(),
        target: "/api/v1/ready".into(),
        body_sha256: super::sha256(b""),
        request_id: request_id.into(),
        iat: super::now_ms(),
        exp: super::now_ms() + 30_000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trusted(m: &Minter) -> std::collections::BTreeMap<String, VerifyingKey> {
        [(
            "test-edge".to_string(),
            public_key(&m.public_hex()).unwrap(),
        )]
        .into()
    }

    #[test]
    fn a_minted_context_verifies_with_the_edges_public_key() {
        let m = Minter::from_seed_hex(TEST_SEED).unwrap();
        let c = claims("r1");
        let header = m.mint(&c);
        assert!(header.starts_with("v1."));
        assert_eq!(verify(&header, &trusted(&m)).unwrap(), c);
    }

    #[test]
    fn a_forged_altered_or_untrusted_context_is_refused() {
        let m = Minter::from_seed_hex(TEST_SEED).unwrap();
        let other = Minter::from_seed_hex(&"02".repeat(32)).unwrap();
        let header = m.mint(&claims("r1"));
        let keys = trusted(&m);
        // signed by a key the origin does not hold for this edge
        assert!(verify(&other.mint(&claims("r1")), &keys)
            .unwrap_err()
            .contains("does not verify"));
        // the claims changed after signing: the principal widened
        let mut c = claims("r1");
        c.principal = "root".into();
        let forged_json = super::super::hex(&serde_json::to_vec(&c).unwrap());
        let sig = header.rsplit_once('.').unwrap().1;
        assert!(verify(&format!("v1.{forged_json}.{sig}"), &keys)
            .unwrap_err()
            .contains("does not verify"));
        // an edge the origin never heard of
        let mut stranger = claims("r1");
        stranger.edge = "elsewhere".into();
        assert!(verify(&m.mint(&stranger), &keys)
            .unwrap_err()
            .contains("not trusted"));
        // a claims version this origin does not read, even when signed
        let mut v2 = claims("r1");
        v2.v = 2;
        assert!(verify(&m.mint(&v2), &keys)
            .unwrap_err()
            .contains("another version"));
        // malformed
        for bad in [
            "v2.00.00",
            "v1.00",
            "v1.zz.00",
            &format!("v1.00.{}", "00".repeat(63)),
            &format!("v1.7b7d.{}", "00".repeat(64)),
        ] {
            assert!(verify(bad, &keys).is_err(), "{bad}");
        }
    }

    #[test]
    fn keys_are_read_only_from_their_hex_forms() {
        assert!(Minter::from_seed_hex("00").is_err());
        assert!(Minter::from_seed_hex(&"zz".repeat(32)).is_err());
        assert!(public_key("00").is_err());
        let m = Minter::from_seed_hex(TEST_SEED).unwrap();
        assert_eq!(m.public_hex().len(), 64);
        assert!(public_key(&m.public_hex()).is_ok());
        // y = 2 (little-endian) is not the y coordinate of any point on the curve
        let off_curve = format!("02{}", "00".repeat(31));
        assert!(public_key(&off_curve)
            .unwrap_err()
            .contains("not an ed25519 public key"));
    }
}
