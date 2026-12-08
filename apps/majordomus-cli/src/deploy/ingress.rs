//! How a caller outside the machine reaches a deployment: its ingress, one typed fact of the
//! listen block (I3196, ADR 0204, ADR 0249).
//!
//! `tailscale serve` and `cloudflared` both run on the deployment's own machine and connect to
//! the origin from `127.0.0.1`. Judged by its peer address alone, every caller they carry — a
//! phone on the tailnet, a browser behind Cloudflare Access — would be this machine, and could
//! reach every writer ADR 0126 keeps from a remote caller. So an ingress names the loopback
//! port its proxy connects to, `origin_port`, distinct from `listen.port`: the server binds that
//! port as a door of its own, and every request that arrives through it is a remote caller,
//! with or without the forwarded headers the proxy may add. The socket decides, never a
//! header a proxy could forget to send.
//!
//! The external URL is data in the deployment object; no host name is written in source.
//!
//! The lifecycle of one ingress, from the object to the door the server binds:
//!
//! ```
//! use majordomus_cli::deploy::{ingress::refusals, Ingress, IngressVisibility, Port};
//! // read from the listen block of a deployment object
//! let edge: Ingress = serde_json::from_value(serde_json::json!({
//!     "name": "edge", "provider": "cloudflare_tunnel",
//!     "external_url": "https://Hub.Example.invalid/", "visibility": "public",
//!     "auth": "cloudflare_access", "origin_port": 9443,
//! }))
//! .unwrap();
//! assert_eq!(edge.external_url.origin(), "https://hub.example.invalid");
//!
//! // checked against the listen port it must not share
//! let listen = Port::new(8791).unwrap();
//! assert!(refusals("hub.yaml", listen, &[edge.clone()]).is_empty());
//!
//! // an anonymous public ingress is refused before anything is bound
//! let open: Ingress = serde_json::from_value(serde_json::json!({
//!     "name": "open", "provider": "cloudflare_tunnel",
//!     "external_url": "https://open.example.invalid", "visibility": "public",
//!     "auth": "none", "origin_port": 9444,
//! }))
//! .unwrap();
//! assert_eq!(open.visibility, IngressVisibility::Public);
//! assert!(!refusals("hub.yaml", listen, &[open]).is_empty());
//!
//! // what the server binds for it: a loopback door of its own
//! assert_eq!(edge.origin_address(), "127.0.0.1:9443");
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Port, Refusal};

/// The address a caller outside the machine types to reach the deployment: `https://`, a
/// host and an optional port, and nothing after them. Kept lower-case, without a trailing
/// slash and without the default port, so that it is also the browser origin of every page
/// served through it.
///
/// ```
/// use majordomus_cli::deploy::ExternalUrl;
/// let u = ExternalUrl::new("https://Hub.Example.ts.net/").unwrap();
/// assert_eq!(u.origin(), "https://hub.example.ts.net");
/// assert_eq!(u.authority(), "hub.example.ts.net");
/// assert_eq!(ExternalUrl::new("https://[fd7a::1]:8443").unwrap().authority(), "[fd7a::1]:8443");
/// assert!(ExternalUrl::new("http://hub.example.ts.net").is_err(), "an ingress answers over TLS");
/// assert!(ExternalUrl::new("https://hub.example.ts.net/ui").is_err(), "no path");
/// assert!(ExternalUrl::new("https://user@hub.example.ts.net").is_err(), "no user");
/// assert!(ExternalUrl::new("https://").is_err(), "a host");
/// assert!(ExternalUrl::new("https://hub:x").is_err(), "a port is digits");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct ExternalUrl(String);

impl ExternalUrl {
    /// The URL, or why this string is not one an ingress can answer on.
    ///
    /// ```
    /// use majordomus_cli::deploy::ExternalUrl;
    /// assert_eq!(ExternalUrl::new("https://Hub.Example.invalid/").unwrap().to_string(), "https://hub.example.invalid");
    /// let why = ExternalUrl::new("http://hub.example.invalid").unwrap_err();
    /// assert!(why.contains("is not an https URL"), "{why}");
    /// assert!(ExternalUrl::new("https://hub.example.invalid:70000").is_err(), "a port fits in 16 bits");
    /// assert!(ExternalUrl::new("https://[not-v6]").is_err(), "brackets hold an IPv6 address");
    /// assert!(ExternalUrl::new("https://[fd7a::1]x").is_err(), "only a port follows them");
    /// assert_eq!(ExternalUrl::new("https://hub.example.invalid:443").unwrap().authority(), "hub.example.invalid");
    /// ```
    pub fn new(s: &str) -> Result<Self, String> {
        let refuse = |why: &str| {
            Err(format!(
                "'{s}', which {why}; write https://<host>[:<port>] as the provider publishes it"
            ))
        };
        let Some(rest) = s.strip_prefix("https://") else {
            return refuse("is not an https URL");
        };
        let rest = rest.strip_suffix('/').unwrap_or(rest).to_ascii_lowercase();
        let (host, port) = if let Some(v6) = rest.strip_prefix('[') {
            let Some((Ok(addr), tail)) = v6
                .split_once(']')
                .map(|(addr, tail)| (addr.parse::<std::net::Ipv6Addr>(), tail))
            else {
                return refuse("carries a bracketed host that is not an IPv6 address");
            };
            if !tail.is_empty() && !tail.starts_with(':') {
                return refuse("carries text after its bracketed host that is not a port");
            }
            (format!("[{addr}]"), tail.strip_prefix(':'))
        } else {
            let (host, port) = rest
                .split_once(':')
                .map_or((rest.as_str(), None), |(h, p)| (h, Some(p)));
            if host.is_empty() {
                return refuse("names no host");
            }
            if !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            {
                return refuse(
                    "carries a path, a user, a query or a character a host name has not",
                );
            }
            (host.to_string(), port)
        };
        let Some(port) = port else {
            return Ok(ExternalUrl(format!("https://{host}")));
        };
        if !port.chars().all(|c| c.is_ascii_digit()) {
            return refuse("carries a port that is not a number");
        }
        match port.parse::<u16>() {
            // a browser and a proxy leave the default port out, so the URL does too
            Ok(443) => Ok(ExternalUrl(format!("https://{host}"))),
            Ok(port) if port > 0 => Ok(ExternalUrl(format!("https://{host}:{port}"))),
            _ => refuse("carries a port that is not between 1 and 65535"),
        }
    }

    /// The browser origin of a page served through the ingress: the whole URL.
    pub fn origin(&self) -> &str {
        &self.0
    }

    /// `host[:port]`, as a request through the ingress names it in `Host`.
    ///
    /// ```
    /// use majordomus_cli::deploy::ExternalUrl;
    /// assert_eq!(ExternalUrl::new("https://hub.example.invalid").unwrap().authority(), "hub.example.invalid");
    /// assert_eq!(ExternalUrl::new("https://hub.example.invalid:8443").unwrap().authority(), "hub.example.invalid:8443");
    /// ```
    pub fn authority(&self) -> &str {
        &self.0["https://".len()..]
    }
}

impl std::fmt::Display for ExternalUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ExternalUrl {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        ExternalUrl::new(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// The proxy that carries callers to the origin. Only a proxy the contract knows is
/// accepted; both run on the deployment's machine and connect from loopback.
///
/// ```
/// use majordomus_cli::deploy::IngressProvider;
/// let p: IngressProvider = serde_json::from_value(serde_json::json!("cloudflare_tunnel")).unwrap();
/// assert_eq!(p, IngressProvider::CloudflareTunnel);
/// assert!(serde_json::from_value::<IngressProvider>(serde_json::json!("ngrok")).is_err(), "only a known proxy");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IngressProvider {
    /// `tailscale serve`: HTTPS on the machine's tailnet name, reachable on the tailnet only.
    TailscaleServe,
    /// `cloudflared`: a Cloudflare Tunnel, a public hostname in front of the origin.
    CloudflareTunnel,
}

impl IngressProvider {
    /// The word the object spells it with.
    ///
    /// ```
    /// use majordomus_cli::deploy::IngressProvider;
    /// assert_eq!(IngressProvider::TailscaleServe.as_str(), "tailscale_serve");
    /// assert_eq!(IngressProvider::CloudflareTunnel.as_str(), "cloudflare_tunnel");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            IngressProvider::TailscaleServe => "tailscale_serve",
            IngressProvider::CloudflareTunnel => "cloudflare_tunnel",
        }
    }
}

/// Who can reach the external URL at all. Network reach is never authorisation (ADR 0204).
///
/// ```
/// use majordomus_cli::deploy::IngressVisibility;
/// let v: IngressVisibility = serde_json::from_value(serde_json::json!("public")).unwrap();
/// assert_eq!(v, IngressVisibility::Public);
/// assert!(serde_json::from_value::<IngressVisibility>(serde_json::json!("lan")).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IngressVisibility {
    /// The devices of the tailnet, and nobody else.
    Tailnet,
    /// Anyone who can resolve the name; the edge's authentication is what stands in front.
    Public,
}

impl IngressVisibility {
    /// The word the object spells it with.
    ///
    /// ```
    /// use majordomus_cli::deploy::IngressVisibility;
    /// assert_eq!(IngressVisibility::Tailnet.as_str(), "tailnet");
    /// assert_eq!(IngressVisibility::Public.as_str(), "public");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            IngressVisibility::Tailnet => "tailnet",
            IngressVisibility::Public => "public",
        }
    }
}

/// What the edge proves about a caller before the request reaches the origin. The origin
/// admits no write on it: until a decision amending ADR 0126 admits an edge identity, a
/// request through any ingress is an unauthenticated remote caller (ADR 0249).
///
/// ```
/// use majordomus_cli::deploy::IngressAuth;
/// let a: IngressAuth = serde_json::from_value(serde_json::json!("cloudflare_access")).unwrap();
/// assert_eq!(a, IngressAuth::CloudflareAccess);
/// assert!(serde_json::from_value::<IngressAuth>(serde_json::json!("password")).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IngressAuth {
    /// The edge proves nothing; only the network decides who arrives.
    None,
    /// `tailscale serve` names the tailnet user it carries (`Tailscale-User-Login`).
    TailnetIdentity,
    /// Cloudflare Access signs in the caller and asserts it (`Cf-Access-Jwt-Assertion`).
    CloudflareAccess,
}

impl IngressAuth {
    /// The word the object spells it with.
    ///
    /// ```
    /// use majordomus_cli::deploy::IngressAuth;
    /// assert_eq!(IngressAuth::None.as_str(), "none");
    /// assert_eq!(IngressAuth::TailnetIdentity.as_str(), "tailnet_identity");
    /// assert_eq!(IngressAuth::CloudflareAccess.as_str(), "cloudflare_access");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            IngressAuth::None => "none",
            IngressAuth::TailnetIdentity => "tailnet_identity",
            IngressAuth::CloudflareAccess => "cloudflare_access",
        }
    }
}

/// One way in from outside the machine: the proxy, the URL a caller types, who can reach it,
/// what the edge proves, and the loopback port the proxy connects to.
///
/// ```
/// use majordomus_cli::deploy::{Ingress, IngressAuth, IngressProvider};
/// let i: Ingress = serde_json::from_value(serde_json::json!({
///     "name": "tailnet",
///     "provider": "tailscale_serve",
///     "external_url": "https://hub.example.ts.net",
///     "visibility": "tailnet",
///     "auth": "tailnet_identity",
///     "origin_port": 8792,
/// }))
/// .unwrap();
/// assert_eq!(i.provider, IngressProvider::TailscaleServe);
/// assert_eq!(i.auth, IngressAuth::TailnetIdentity);
/// assert_eq!(i.origin_address(), "127.0.0.1:8792");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ingress {
    /// What it is called in a listing, a log line and a refusal, `[a-z][a-z0-9-]*`.
    pub name: String,
    /// The proxy that carries callers to the origin.
    pub provider: IngressProvider,
    /// The address a caller outside the machine types; always `https://`.
    pub external_url: ExternalUrl,
    /// Who can reach the external URL.
    pub visibility: IngressVisibility,
    /// What the edge proves about a caller; no proof admits a write (ADR 0249).
    pub auth: IngressAuth,
    /// The port on `127.0.0.1` the proxy connects to. The server binds it as a door of its
    /// own and judges every request through it a remote caller; it differs from
    /// `listen.port`, which local callers keep.
    pub origin_port: Port,
}

impl Ingress {
    /// The address the server binds for this ingress: loopback, on its origin port.
    ///
    /// ```
    /// use majordomus_cli::deploy::Ingress;
    /// let i: Ingress = serde_json::from_value(serde_json::json!({
    ///     "name": "edge", "provider": "cloudflare_tunnel",
    ///     "external_url": "https://hub.example.invalid", "visibility": "public",
    ///     "auth": "cloudflare_access", "origin_port": 9443,
    /// }))
    /// .unwrap();
    /// assert_eq!(i.origin_address(), "127.0.0.1:9443");
    /// ```
    pub fn origin_address(&self) -> String {
        format!("127.0.0.1:{}", self.origin_port)
    }
}

/// Every refusal the ingress blocks of one listen block earn, keyed under `listen.ingress.N`.
///
/// ```
/// use majordomus_cli::deploy::{ingress::refusals, Ingress, Port};
/// let tailnet: Ingress = serde_json::from_value(serde_json::json!({
///     "name": "tailnet", "provider": "tailscale_serve",
///     "external_url": "https://hub.example.ts.net", "visibility": "tailnet",
///     "auth": "none", "origin_port": 8792,
/// })).unwrap();
/// let listen_port = Port::new(8791).unwrap();
/// assert!(refusals("d.yaml", listen_port, &[tailnet.clone()]).is_empty());
/// let same = Ingress { origin_port: listen_port, ..tailnet };
/// assert_eq!(refusals("d.yaml", listen_port, &[same])[0].key, "listen.ingress.0.origin_port");
/// ```
pub fn refusals(file: &str, listen_port: Port, ingress: &[Ingress]) -> Vec<Refusal> {
    let mut out = Vec::new();
    for (n, i) in ingress.iter().enumerate() {
        let at = |key: &str| format!("listen.ingress.{n}.{key}");
        let name_ok = i.name.starts_with(|c: char| c.is_ascii_lowercase())
            && i.name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !name_ok {
            out.push(Refusal::new(
                file,
                &at("name"),
                &i.name,
                "not a name of the form [a-z][a-z0-9-]*",
                "name the ingress in lower case, as a log line and a refusal will name it",
            ));
        }
        if i.origin_port == listen_port {
            out.push(Refusal::new(
                file,
                &at("origin_port"),
                i.origin_port,
                "the same port as listen.port: the proxy connects from loopback, so on a shared port its callers could not be told from this machine's own",
                "give the ingress a loopback port of its own and point the proxy at it",
            ));
        }
        for earlier in &ingress[..n] {
            if earlier.origin_port == i.origin_port {
                out.push(Refusal::new(
                    file,
                    &at("origin_port"),
                    i.origin_port,
                    &format!("already the origin port of ingress '{}'", earlier.name),
                    "give every ingress a port of its own",
                ));
            }
            if earlier.external_url.authority() == i.external_url.authority() {
                out.push(Refusal::new(
                    file,
                    &at("external_url"),
                    &i.external_url,
                    &format!("already the external URL of ingress '{}'", earlier.name),
                    "declare one ingress per external URL",
                ));
            }
            if earlier.name == i.name {
                out.push(Refusal::new(
                    file,
                    &at("name"),
                    &i.name,
                    "already the name of an earlier ingress",
                    "give every ingress a name of its own",
                ));
            }
        }
        match (i.provider, i.visibility) {
            (IngressProvider::TailscaleServe, IngressVisibility::Public) => {
                out.push(Refusal::new(
                    file,
                    &at("visibility"),
                    "public",
                    "tailscale serve answers on the tailnet; a public Tailscale name is Funnel, which ADR 0204 rejects as a default",
                    "state `visibility: tailnet`, or declare a cloudflare_tunnel for the public ingress",
                ))
            }
            (IngressProvider::CloudflareTunnel, IngressVisibility::Tailnet) => {
                out.push(Refusal::new(
                    file,
                    &at("visibility"),
                    "tailnet",
                    "a Cloudflare Tunnel publishes its hostname to anyone who resolves it",
                    "state `visibility: public`, with `auth: cloudflare_access` in front",
                ))
            }
            _ => {}
        }
        if i.visibility == IngressVisibility::Public && i.auth == IngressAuth::None {
            out.push(Refusal::new(
                file,
                &at("auth"),
                "none",
                "a public ingress with no edge authentication is an anonymous public Cockpit, which ADR 0204 rejects",
                "put Cloudflare Access in front and state `auth: cloudflare_access`",
            ));
        }
        let auth_fits = match i.auth {
            IngressAuth::None => true,
            IngressAuth::TailnetIdentity => i.provider == IngressProvider::TailscaleServe,
            IngressAuth::CloudflareAccess => i.provider == IngressProvider::CloudflareTunnel,
        };
        if !auth_fits {
            out.push(Refusal::new(
                file,
                &at("auth"),
                i.auth.as_str(),
                &format!("not an identity {} asserts", i.provider.as_str()),
                "tailnet_identity goes with tailscale_serve and cloudflare_access with cloudflare_tunnel",
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ingress(provider: &str, visibility: &str, auth: &str, port: u32) -> Ingress {
        serde_json::from_value(serde_json::json!({
            "name": "edge",
            "provider": provider,
            "external_url": "https://edge.example.invalid",
            "visibility": visibility,
            "auth": auth,
            "origin_port": port,
        }))
        .expect("an ingress")
    }

    fn keys(found: &[Refusal]) -> Vec<&str> {
        found.iter().map(|r| r.key.as_str()).collect()
    }

    const LISTEN: u32 = 8791;

    fn check(list: &[Ingress]) -> Vec<Refusal> {
        refusals("d.yaml", Port::new(LISTEN).unwrap(), list)
    }

    /// The two coherent shapes ADR 0204 names pass: the tailnet first, the tunnel behind
    /// Access second, both at once.
    #[test]
    fn the_tailnet_and_the_tunnel_behind_access_pass_together() {
        let tailnet = ingress("tailscale_serve", "tailnet", "tailnet_identity", 8792);
        let mut tunnel = ingress("cloudflare_tunnel", "public", "cloudflare_access", 8793);
        tunnel.name = "public".into();
        tunnel.external_url = ExternalUrl::new("https://hub.example.invalid").unwrap();
        assert!(check(&[tailnet, tunnel]).is_empty());
    }

    /// Every incoherent shape is refused by its key: Funnel, a tunnel called private, an
    /// anonymous public ingress, an identity the provider does not assert.
    #[test]
    fn an_incoherent_ingress_is_refused_by_its_key() {
        let funnel = ingress("tailscale_serve", "public", "tailnet_identity", 8792);
        assert_eq!(keys(&check(&[funnel])), ["listen.ingress.0.visibility"]);
        let private_tunnel = ingress("cloudflare_tunnel", "tailnet", "cloudflare_access", 8792);
        assert_eq!(
            keys(&check(&[private_tunnel])),
            ["listen.ingress.0.visibility"]
        );
        let anonymous = ingress("cloudflare_tunnel", "public", "none", 8792);
        assert_eq!(keys(&check(&[anonymous])), ["listen.ingress.0.auth"]);
        let wrong_identity = ingress("tailscale_serve", "tailnet", "cloudflare_access", 8792);
        assert_eq!(keys(&check(&[wrong_identity])), ["listen.ingress.0.auth"]);
        let other = ingress("cloudflare_tunnel", "public", "tailnet_identity", 8792);
        assert_eq!(keys(&check(&[other])), ["listen.ingress.0.auth"]);
    }

    /// Two ingresses share neither a port, a URL nor a name; a bad name is refused; the
    /// listen port is never an origin port.
    #[test]
    fn two_ingresses_share_nothing_and_neither_takes_the_listen_port() {
        let a = ingress("tailscale_serve", "tailnet", "none", 8792);
        let b = a.clone();
        let found = check(&[a.clone(), b]);
        assert_eq!(
            keys(&found),
            [
                "listen.ingress.1.origin_port",
                "listen.ingress.1.external_url",
                "listen.ingress.1.name"
            ],
            "{found:?}"
        );
        let mut bad = ingress("tailscale_serve", "tailnet", "none", LISTEN);
        bad.name = "Edge_1".into();
        assert_eq!(
            keys(&check(&[bad])),
            ["listen.ingress.0.name", "listen.ingress.0.origin_port"]
        );
    }

    /// An unknown provider, an unknown key and a URL that is not https are refused at parse.
    #[test]
    fn a_value_outside_the_contract_is_refused_at_parse() {
        let base = serde_json::json!({
            "name": "edge", "provider": "tailscale_serve",
            "external_url": "https://edge.example.invalid", "visibility": "tailnet",
            "auth": "none", "origin_port": 8792,
        });
        assert!(serde_json::from_value::<Ingress>(base.clone()).is_ok());
        for (key, value) in [
            ("provider", serde_json::json!("ngrok")),
            (
                "external_url",
                serde_json::json!("http://edge.example.invalid"),
            ),
            ("origin_port", serde_json::json!(80)),
            ("token", serde_json::json!("x")),
        ] {
            let mut v = base.clone();
            v[key] = value;
            assert!(
                serde_json::from_value::<Ingress>(v).is_err(),
                "{key} must be refused"
            );
        }
        assert_eq!(
            ExternalUrl::new("https://edge.example.invalid")
                .unwrap()
                .to_string(),
            "https://edge.example.invalid"
        );
        assert!(ExternalUrl::new("https://[zz]").is_err());
        assert!(ExternalUrl::new("https://edge:99999").is_err());
        assert!(ExternalUrl::new("https://edge:").is_err());
    }

    /// Every word an enum is spelled with, as the object and a log line spell it; a value of
    /// the wrong type and a name with digits and hyphens are judged too.
    #[test]
    fn every_word_is_the_objects_own() {
        assert_eq!(IngressVisibility::Tailnet.as_str(), "tailnet");
        assert_eq!(IngressVisibility::Public.as_str(), "public");
        assert_eq!(IngressAuth::None.as_str(), "none");
        assert_eq!(IngressAuth::TailnetIdentity.as_str(), "tailnet_identity");
        assert_eq!(IngressAuth::CloudflareAccess.as_str(), "cloudflare_access");
        assert_eq!(IngressProvider::TailscaleServe.as_str(), "tailscale_serve");
        assert!(serde_json::from_value::<ExternalUrl>(serde_json::json!(443)).is_err());
        let mut named = ingress("tailscale_serve", "tailnet", "none", 8792);
        named.name = "edge-2".into();
        assert!(check(&[named]).is_empty());
    }

    /// The default port is dropped, as a browser's origin and a proxy's `Host` drop it, any
    /// other is kept as a number, and only a port may follow a bracketed address.
    #[test]
    fn an_external_url_is_kept_as_a_browser_names_it() {
        for (written, kept) in [
            (
                "https://edge.example.invalid:443",
                "https://edge.example.invalid",
            ),
            (
                "https://edge.example.invalid:443/",
                "https://edge.example.invalid",
            ),
            (
                "https://edge.example.invalid:08443",
                "https://edge.example.invalid:8443",
            ),
            ("https://[FD7A:0::1]", "https://[fd7a::1]"),
            ("https://[fd7a::1]:443", "https://[fd7a::1]"),
            ("https://[fd7a::1]:8443", "https://[fd7a::1]:8443"),
        ] {
            assert_eq!(
                ExternalUrl::new(written).unwrap().origin(),
                kept,
                "{written}"
            );
        }
        for refused in [
            "https://[fd7a::1]x",
            "https://[fd7a::1]8443",
            "https://[fd7a::1]:",
            "https://[fd7a::1",
            "https://:8443",
            "https://edge:0",
            "https://edge:+1",
            "https://edge/path",
        ] {
            assert!(ExternalUrl::new(refused).is_err(), "{refused}");
        }
    }
}
