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
//!   [`FORWARDED_HEADERS`] or [`FORWARDED_PREFIXES`] was relayed by a proxy pointed at the wrong port, and is remote too.
//!   The headers never make a request local, and on a door no ingress declared they are
//!   never honoured for anything else.
//!
//! On an ingress door the forwarded host and scheme are honoured, from the proxy the
//! deployment declared and from nowhere else. `Host` is judged there whether or not a
//! forwarded host is present, both must be the ingress's external host (a proxy may rewrite
//! `Host` to loopback when it forwards the external one), and a request outside it is refused
//! before any surface answers ([`outside`]).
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

/// The headers a proxy adds to say whom it relays. A loopback request carrying any of them,
/// or one that starts with one of [`FORWARDED_PREFIXES`], was relayed and is judged remote.
/// Lower case, compared without regard to case.
pub const FORWARDED_HEADERS: [&str; 6] = [
    "forwarded",
    "via",
    "x-real-ip",
    "cf-connecting-ip",
    "cf-access-jwt-assertion",
    "true-client-ip",
];

/// The families of such headers, by prefix: `X-Forwarded-For`, `-Host`, `-Proto`, `-Port`,
/// `-Server` and whatever else a proxy names this way, and the identity `tailscale serve`
/// asserts.
pub const FORWARDED_PREFIXES: [&str; 2] = ["x-forwarded-", "tailscale-user-"];

/// Does the request carry a header a proxy adds?
///
/// ```
/// use majordomus_cli::http::{ingress::forwarded, Request};
/// let r = |h: &str| Request::parse_target("GET", "/", vec![]).with_headers(vec![(h.into(), "x".into())]);
/// for h in ["X-Forwarded-For", "X-Forwarded-Port", "Tailscale-User-Profile-Pic", "CF-Connecting-IP", "Via"] {
///     assert!(forwarded(&r(h)), "{h}");
/// }
/// assert!(!forwarded(&r("Host")));
/// assert!(!forwarded(&r("X-Forwarded")));
/// ```
pub fn forwarded(req: &Request) -> bool {
    req.headers.iter().any(|(name, _)| {
        let name = name.to_ascii_lowercase();
        FORWARDED_HEADERS.contains(&name.as_str())
            || FORWARDED_PREFIXES.iter().any(|p| name.starts_with(p))
    })
}

/// Every value of a header, each copy of it and each member of a list, lower case and
/// without the default HTTPS port.
fn values(req: &Request, name: &str) -> Vec<String> {
    req.headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .flat_map(|(_, v)| v.split(','))
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            v.strip_suffix(":443").map(str::to_string).unwrap_or(v)
        })
        .collect()
}

/// Is the host this machine's loopback, by address or as `localhost`, with or without a port?
/// What a proxy that rewrites `Host` to its origin sends; no domain can be one.
fn names_loopback(host: &str) -> bool {
    use std::net::{Ipv4Addr, SocketAddr};
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    host.parse::<SocketAddr>()
        .is_ok_and(|a| a.ip().is_loopback())
        || host.parse::<Ipv4Addr>().is_ok_and(|a| a.is_loopback())
        || host == "[::1]"
        || name == "localhost"
}

/// The refusal for a request through `ingress` that names a host outside it, or arrived over
/// a scheme other than HTTPS, when it is one.
///
/// `Host` is the one name a browser page cannot choose, so it is always judged: it is the
/// external host, or this machine's loopback when the proxy rewrote it and says the external
/// host in `X-Forwarded-Host`. A forwarded host never stands in for a foreign `Host`.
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
/// assert_eq!(outside(&req("other.example.invalid"), &ingress).unwrap().status, 403);
/// ```
pub fn outside(req: &Request, ingress: &Ingress) -> Option<Response> {
    let expected = ingress.external_url.authority();
    let hosts = values(req, "host");
    let forwarded = values(req, "x-forwarded-host");
    let scheme = values(req, "x-forwarded-proto").into_iter().next();
    let rewritten = |host: &str| !forwarded.is_empty() && names_loopback(host);
    let stray = hosts
        .iter()
        .find(|h| *h != expected && !rewritten(h))
        .or_else(|| forwarded.iter().find(|h| *h != expected));
    let why = if let Some(host) = stray {
        format!("it names '{host}', not '{expected}'")
    } else if hosts.is_empty() {
        format!("it names no host, not '{expected}'")
    } else {
        let scheme = scheme.filter(|s| s != "https")?;
        format!("it arrived over '{scheme}', not https")
    };
    tracing::warn!(
        ingress = %ingress.name,
        path = %req.path,
        "a request through an ingress under a host or scheme outside it was refused: {why}"
    );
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

    /// `Host` and the forwarded host are both judged on the ingress door: the external host,
    /// or a loopback `Host` beside the external host forwarded. A forwarded host never excuses
    /// a foreign `Host`, and neither does a second copy or a list.
    #[test]
    fn a_forwarded_host_never_stands_in_for_the_host() {
        let i = ingress();
        const OWN: &str = "hub.example.invalid";
        const OTHER: &str = "other.example.invalid";
        for admitted in [
            &[("Host", OWN)][..],
            &[("Host", "Hub.Example.invalid:443")],
            &[("Host", OWN), ("X-Forwarded-Host", OWN)],
            &[("Host", "127.0.0.1:8793"), ("X-Forwarded-Host", OWN)],
            &[("Host", "127.0.0.1"), ("X-Forwarded-Host", OWN)],
            &[("Host", "[::1]:8793"), ("X-Forwarded-Host", OWN)],
            &[("Host", "[::1]"), ("X-Forwarded-Host", OWN)],
            &[("Host", "localhost:8793"), ("X-Forwarded-Host", OWN)],
        ] {
            assert!(outside(&through(admitted), &i).is_none(), "{admitted:?}");
        }
        for refused in [
            &[("Host", OTHER), ("X-Forwarded-Host", OWN)][..],
            &[("Host", OWN), ("X-Forwarded-Host", OTHER)],
            &[
                ("Host", OWN),
                (
                    "X-Forwarded-Host",
                    "hub.example.invalid, other.example.invalid",
                ),
            ],
            &[("Host", OWN), ("Host", OTHER)],
            &[("Host", "127.0.0.1:8793")],
            &[("Host", "192.0.2.1"), ("X-Forwarded-Host", OWN)],
            &[
                ("Host", "localhost.example.invalid"),
                ("X-Forwarded-Host", OWN),
            ],
            &[("X-Forwarded-Host", OWN)],
        ] {
            let answer = outside(&through(refused), &i);
            assert_eq!(answer.map(|r| r.status), Some(403), "{refused:?}");
        }
    }

    /// A downgraded scheme and a missing host are refused, and the refusal names the ingress
    /// and its URL.
    #[test]
    fn the_door_refuses_a_downgraded_scheme_and_a_missing_host() {
        let i = ingress();
        let forwarded = through(&[
            ("Host", "127.0.0.1:8793"),
            ("X-Forwarded-Host", "hub.example.invalid"),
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
