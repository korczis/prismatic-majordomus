//! A request that came through a proxy is a remote caller (ADR 0249, amending ADR 0126).
//!
//! `tailscale serve` and `cloudflared` connect to the origin from `127.0.0.1`, so the peer
//! address alone would make every caller they carry this machine. Two facts decide instead:
//!
//! - **the door.** A deployment's ingress names a loopback port of its own
//!   ([`crate::deploy::Ingress::origin_port`]); the server binds it apart from its listen
//!   address and stamps every request accepted there with the ingress
//!   ([`super::Request::through`]). Such a request is remote whatever headers it carries or
//!   omits: the proxy cannot forget to make its callers remote.
//! - **the forwarded headers.** A loopback request on any other door that carries one of
//!   [`FORWARDED_HEADERS`] was relayed by a proxy pointed at the wrong port, and is remote too.
//!   The headers never make a request local, and on a door no ingress declared they are
//!   never honoured for anything else.
//!
//! On an ingress door the forwarded host and scheme are honoured, from the proxy the
//! deployment declared and from nowhere else: the host a request names must be the ingress's
//! external URL, and a host outside it is refused before any surface answers ([`outside`]).
//! The identity an edge asserts (`Tailscale-User-Login`, `Cf-Access-Jwt-Assertion`) admits
//! nothing yet: a request through an ingress is an unauthenticated remote caller, which
//! [`crate::capability::ExecutionPolicy::admits_remote`] lets read and nothing more.
//!
//! The lifecycle of one request, from the socket to the verdict:
//!
//! ```
//! use std::net::{IpAddr, Ipv4Addr};
//! use std::sync::Arc;
//! use majordomus_cli::deploy::Ingress;
//! use majordomus_cli::http::{ingress, Request};
//! let tailnet: Arc<Ingress> = Arc::new(serde_json::from_value(serde_json::json!({
//!     "name": "tailnet", "provider": "tailscale_serve",
//!     "external_url": "https://hub.example.invalid", "visibility": "tailnet",
//!     "auth": "tailnet_identity", "origin_port": 8792,
//! })).unwrap());
//! let loopback = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
//! let host = |h: &str| vec![("Host".to_string(), h.to_string())];
//!
//! // a local caller on the listen port: loopback, no proxy headers, local
//! let local = Request::parse_target("POST", "/x", vec![]).with_remote(loopback);
//! assert!(!local.is_remote());
//!
//! // the same caller relayed by a proxy pointed at the listen port: remote by its headers
//! let relayed = Request::parse_target("POST", "/x", vec![])
//!     .with_headers(vec![("X-Forwarded-For".into(), "100.64.0.7".into())])
//!     .with_remote(loopback);
//! assert!(ingress::forwarded(&relayed) && relayed.is_remote());
//!
//! // through the ingress door: remote with no header at all, answered under its host only
//! let through = Request::parse_target("GET", "/", vec![])
//!     .with_headers(host("hub.example.invalid"))
//!     .with_remote(loopback)
//!     .through(Some(tailnet.clone()));
//! assert!(!ingress::forwarded(&through) && through.is_remote());
//! assert!(ingress::outside(&through, &tailnet).is_none());
//! let elsewhere = Request::parse_target("GET", "/", vec![])
//!     .with_headers(host("other.example.invalid"))
//!     .through(Some(tailnet.clone()));
//! assert_eq!(ingress::outside(&elsewhere, &tailnet).unwrap().status, 403);
//! ```

use super::router::Response;
use super::Request;
use crate::deploy::Ingress;

/// The headers a proxy adds to say whom it relays. A loopback request carrying any of them
/// was relayed and is judged remote. Lower case, compared without regard to case.
pub const FORWARDED_HEADERS: [&str; 10] = [
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-real-ip",
    "cf-connecting-ip",
    "cf-access-jwt-assertion",
    "true-client-ip",
    "tailscale-user-login",
    "tailscale-user-name",
];

/// Does the request carry a header a proxy adds?
///
/// ```
/// use majordomus_cli::http::{ingress::forwarded, Request};
/// let r = |h: &str| Request::parse_target("GET", "/", vec![]).with_headers(vec![(h.into(), "x".into())]);
/// assert!(forwarded(&r("X-Forwarded-For")));
/// assert!(forwarded(&r("Tailscale-User-Login")));
/// assert!(forwarded(&r("CF-Connecting-IP")));
/// assert!(!forwarded(&r("Host")));
/// ```
pub fn forwarded(req: &Request) -> bool {
    FORWARDED_HEADERS.iter().any(|h| req.header(h).is_some())
}

/// The first value of a header that may carry a list (`X-Forwarded-Host: a, b`), trimmed.
fn first(req: &Request, name: &str) -> Option<String> {
    req.header(name)
        .map(|v| v.split(',').next().unwrap_or_default().trim().to_string())
}

/// The host a request through `ingress` names: the forwarded host when its proxy sent one,
/// otherwise `Host`, lower case and without the default HTTPS port.
///
/// ```
/// use majordomus_cli::http::{ingress::named_host, Request};
/// let r = Request::parse_target("GET", "/", vec![])
///     .with_headers(vec![("Host".into(), "127.0.0.1:8792".into()), ("X-Forwarded-Host".into(), "Hub.Example.invalid:443".into())]);
/// assert_eq!(named_host(&r).as_deref(), Some("hub.example.invalid"));
/// ```
pub fn named_host(req: &Request) -> Option<String> {
    let host = first(req, "x-forwarded-host").or_else(|| req.header("host").map(str::to_string))?;
    let host = host.trim().to_ascii_lowercase();
    Some(
        host.strip_suffix(":443")
            .map(str::to_string)
            .unwrap_or(host),
    )
}

/// The refusal for a request through `ingress` that names a host outside it, or arrived over
/// a scheme other than HTTPS, when it is one.
///
/// ```
/// use std::sync::Arc;
/// use majordomus_cli::deploy::Ingress;
/// use majordomus_cli::http::{ingress::outside, Request};
/// let ingress: Ingress = serde_json::from_value(serde_json::json!({
///     "name": "tailnet", "provider": "tailscale_serve",
///     "external_url": "https://hub.example.invalid", "visibility": "tailnet",
///     "auth": "none", "origin_port": 8792,
/// })).unwrap();
/// let req = |host: &str| Request::parse_target("GET", "/", vec![])
///     .with_headers(vec![("Host".into(), host.into())])
///     .through(Some(Arc::new(ingress.clone())));
/// assert!(outside(&req("hub.example.invalid"), &ingress).is_none());
/// assert_eq!(outside(&req("evil.example.invalid"), &ingress).unwrap().status, 403);
/// ```
pub fn outside(req: &Request, ingress: &Ingress) -> Option<Response> {
    let expected = ingress.external_url.authority();
    let named = named_host(req);
    let scheme = first(req, "x-forwarded-proto");
    let host_ok = named.as_deref() == Some(expected);
    let scheme_ok = scheme
        .as_deref()
        .is_none_or(|s| s.eq_ignore_ascii_case("https"));
    if host_ok && scheme_ok {
        return None;
    }
    tracing::warn!(
        ingress = %ingress.name,
        host = named.as_deref().unwrap_or(""),
        path = %req.path,
        "a request through an ingress under a host or scheme outside it was refused"
    );
    let why = if host_ok {
        format!(
            "it arrived over '{}', not https",
            scheme.unwrap_or_default()
        )
    } else {
        format!("it names '{}', not '{expected}'", named.unwrap_or_default())
    };
    Some(Response::error(
        403,
        "forbidden",
        &format!(
            "a request through the ingress '{}' is refused: {why}; this ingress answers only at {}",
            ingress.name, ingress.external_url
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn ingress() -> Ingress {
        serde_json::from_value(serde_json::json!({
            "name": "public", "provider": "cloudflare_tunnel",
            "external_url": "https://hub.example.invalid", "visibility": "public",
            "auth": "cloudflare_access", "origin_port": 8793,
        }))
        .unwrap()
    }

    fn through(headers: &[(&str, &str)]) -> Request {
        Request::parse_target("POST", "/api/v1/plan/transition", vec![])
            .with_headers(
                headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            )
            .with_remote(Some("127.0.0.1".parse().unwrap()))
            .through(Some(Arc::new(ingress())))
    }

    /// The forwarded host is honoured on the ingress door, a downgraded scheme and a missing
    /// host are refused, and the refusal names the ingress and its URL.
    #[test]
    fn the_door_honours_the_forwarded_host_and_refuses_what_is_outside_it() {
        let i = ingress();
        let forwarded = through(&[
            ("Host", "127.0.0.1:8793"),
            ("X-Forwarded-Host", "hub.example.invalid, other"),
            ("X-Forwarded-Proto", "https"),
        ]);
        assert!(outside(&forwarded, &i).is_none());
        let downgraded = through(&[
            ("Host", "hub.example.invalid"),
            ("X-Forwarded-Proto", "http"),
        ]);
        let refused = outside(&downgraded, &i).expect("refused");
        assert!(
            refused.body.text().contains("not https"),
            "{}",
            refused.body.text()
        );
        let nameless = through(&[]);
        let refused = outside(&nameless, &i).expect("refused");
        assert!(
            refused.body.text().contains("https://hub.example.invalid"),
            "{}",
            refused.body.text()
        );
        assert!(refused.body.text().contains("'public'"));
    }
}
