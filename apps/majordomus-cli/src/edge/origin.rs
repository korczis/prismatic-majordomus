//! The origin's half of the edge (I5177): the process the edge forwards to verifies each
//! request's signed context and decides it itself, from what the request reaches.
//!
//! It is configured by [`TRUST_ENV`], the path of a file that names the audience this origin
//! answers to, the edges it trusts by public key, the capabilities each principal is granted
//! and the journal it writes. Without the variable nothing here runs and the server judges
//! every request as it always has. With it:
//!
//! - a request that carries no context is judged as it always was, except that one arriving
//!   on loopback with a forwarding header is judged as a caller on another host: a proxy on
//!   this machine never lends its callers this machine's authority;
//! - a request that carries a context is admitted only when the signature is a trusted
//!   edge's, the audience is this origin, it was issued after this process started and is
//!   still valid, it covers exactly this method, target, body and request id, the request id
//!   was never seen before, and every capability the request reaches — derived by the router
//!   from the request, the same way for REST, MCP `tools/call` and `executions.start` — is
//!   granted to its principal. Anything less is refused here, and nothing is dispatched;
//! - an admitted request is answered as its principal's: a caller on another host that
//!   reads what such a caller reads and runs beyond that exactly what its grant names, in
//!   every capability the request reaches (`crate::capability::Caller::Granted`). It is
//!   never this machine, and the edge's key alone reaches nothing the grant does not name.
//!
//! Every request that reaches this half with a context is written to the journal before it
//! is dispatched (`received`), and its status after (`answered`): a request id the journal
//! does not hold never reached the origin, and one received without an answer is an outcome
//! nobody can know, which is what the edge said when it answered `unknown_outcome`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ed25519_dalek::VerifyingKey;
use serde::Deserialize;
use serde_json::json;

use crate::http::{Request, Response};

/// The environment variable naming the trust file.
pub(crate) const TRUST_ENV: &str = "MAJORDOMUS_EDGE_TRUST";

/// The trust file's schema.
pub(crate) const TRUST_SCHEMA: &str = "majordomus/edge-trust/v1";

/// The headers a proxy writes; on loopback they mean the caller is somewhere else.
pub(crate) const FORWARDING_HEADERS: [&str; 3] = ["forwarded", "x-forwarded-for", "x-real-ip"];

/// The longest a context may be valid, issued to expiry, in milliseconds.
const MAX_VALIDITY_MS: u64 = 300_000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustFile {
    schema: String,
    audience: String,
    edges: Vec<TrustedEdge>,
    grants: BTreeMap<String, Vec<String>>,
    journal: PathBuf,
    #[serde(default = "default_skew_ms")]
    skew_ms: u64,
}

fn default_skew_ms() -> u64 {
    5_000
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustedEdge {
    id: String,
    public_key: String,
}

/// What this origin trusts, and its journal.
pub(crate) struct OriginTrust {
    audience: String,
    keys: BTreeMap<String, VerifyingKey>,
    grants: BTreeMap<String, BTreeSet<String>>,
    journal: Mutex<std::fs::File>,
    started_ms: u64,
    skew_ms: u64,
    seen: Mutex<HashMap<String, u64>>,
}

/// What happens to one request.
pub(crate) enum Admission {
    /// No edge is involved: the request is judged as it always was.
    Pass,
    /// A forwarded request without a context: judged as a caller on another host.
    Remote(Request),
    /// Refused here; nothing was dispatched.
    Refused(Response),
    /// Admitted as its principal's; record its status with [`OriginTrust::answered`].
    Admitted(Request, String),
}

impl OriginTrust {
    /// The trust [`TRUST_ENV`] names, when it names one.
    pub(crate) fn from_env() -> Result<Option<OriginTrust>, String> {
        Self::from_setting(std::env::var_os(TRUST_ENV))
    }

    /// The trust a value of [`TRUST_ENV`] names: none when it is unset or empty.
    pub(crate) fn from_setting(
        setting: Option<std::ffi::OsString>,
    ) -> Result<Option<OriginTrust>, String> {
        match setting {
            Some(path) if !path.is_empty() => Self::from_file(Path::new(&path)).map(Some),
            _ => Ok(None),
        }
    }

    /// The trust in `path`; the journal it names is opened for appending.
    pub(crate) fn from_file(path: &Path) -> Result<OriginTrust, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read the edge trust {}: {e}", path.display()))?;
        let file: TrustFile = serde_json::from_str(&text)
            .map_err(|e| format!("{} is not an edge trust file: {e}", path.display()))?;
        if file.schema != TRUST_SCHEMA {
            return Err(format!(
                "{} is {}, and this executable reads {TRUST_SCHEMA}",
                path.display(),
                file.schema
            ));
        }
        let mut keys = BTreeMap::new();
        for edge in &file.edges {
            let key = super::context::public_key(&edge.public_key)
                .map_err(|e| format!("the edge '{}': {e}", edge.id))?;
            keys.insert(edge.id.clone(), key);
        }
        if keys.is_empty() {
            return Err(format!("{} trusts no edge", path.display()));
        }
        let journal = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file.journal)
            .map_err(|e| {
                format!(
                    "cannot open the edge journal {}: {e}",
                    file.journal.display()
                )
            })?;
        tracing::info!(
            audience = %file.audience,
            edges = keys.len(),
            journal = %file.journal.display(),
            "this origin admits requests from the edges it trusts, each decided against its principal's grant"
        );
        Ok(OriginTrust {
            audience: file.audience,
            keys,
            grants: file
                .grants
                .into_iter()
                .map(|(p, caps)| (p, caps.into_iter().collect()))
                .collect(),
            journal: Mutex::new(journal),
            started_ms: super::now_ms(),
            skew_ms: file.skew_ms,
            seen: Mutex::new(HashMap::new()),
        })
    }

    fn write(&self, line: serde_json::Value) {
        let mut journal = self.journal.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = writeln!(journal, "{line}").and_then(|_| journal.flush()) {
            tracing::warn!("the edge journal could not be written: {e}");
        }
    }

    fn refuse(&self, req: &Request, status: u16, code: &str, reason: &str) -> Admission {
        self.write(json!({
            "at": super::now_ms(),
            "event": "refused",
            "request_id": req.header(super::REQUEST_ID_HEADER),
            "method": req.method,
            "path": req.path,
            "status": status,
            "reason": reason,
        }));
        tracing::warn!(code, reason, path = %req.path, "a request from an edge was refused");
        Admission::Refused(Response::error(status, code, reason))
    }

    /// Decide `req`. `targets` names every capability the request reaches, as the router
    /// reads the request, or why it cannot be admitted at all.
    pub(crate) fn admit(
        &self,
        req: &Request,
        targets: impl FnOnce(&Request) -> Result<Vec<String>, String>,
    ) -> Admission {
        let Some(header) = req.header(super::CONTEXT_HEADER) else {
            let forwarded = FORWARDING_HEADERS.iter().any(|h| req.header(h).is_some());
            let loopback = req.remote.is_some_and(|ip| ip.to_canonical().is_loopback());
            if forwarded && loopback {
                let elsewhere = std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED);
                return Admission::Remote(req.clone().with_remote(Some(elsewhere)));
            }
            return Admission::Pass;
        };
        let claims = match super::context::verify(header, &self.keys) {
            Ok(c) => c,
            // anybody who reaches the port can send a context that does not verify: it is
            // answered with no detail and journals nothing, so a stranger can neither learn
            // the context's schema nor grow the journal (the security review of #3658)
            Err(e) => {
                tracing::debug!(reason = %e, path = %req.path, "an edge context did not verify");
                return Admission::Refused(Response::error(
                    401,
                    "edge_context_invalid",
                    "the edge context does not verify",
                ));
            }
        };
        let now = super::now_ms();
        if claims.aud != self.audience {
            return self.refuse(
                req,
                401,
                "edge_context_invalid",
                "the context is addressed to another origin",
            );
        }
        if claims.iat < self.started_ms {
            return self.refuse(
                req,
                401,
                "edge_context_invalid",
                "the context was issued before this origin started",
            );
        }
        if claims.iat > now + self.skew_ms
            || now > claims.exp.saturating_add(self.skew_ms)
            || claims.exp < claims.iat
            || claims.exp - claims.iat > MAX_VALIDITY_MS
        {
            return self.refuse(
                req,
                401,
                "edge_context_invalid",
                "the context is not valid now",
            );
        }
        let bound = claims.method == req.method
            && claims.target == req.target()
            && claims.body_sha256 == super::sha256(&req.body)
            && req.header(super::REQUEST_ID_HEADER) == Some(claims.request_id.as_str());
        if !bound {
            return self.refuse(
                req,
                401,
                "edge_context_invalid",
                "the context covers another request",
            );
        }
        {
            let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            seen.retain(|_, exp| exp.saturating_add(self.skew_ms) >= now);
            if seen.insert(claims.request_id.clone(), claims.exp).is_some() {
                drop(seen);
                return self.refuse(req, 409, "replayed", "this request id was already received");
            }
        }
        let Some(granted) = self.grants.get(&claims.principal) else {
            return self.refuse(
                req,
                403,
                "forbidden",
                &format!(
                    "the principal '{}' is granted nothing here",
                    claims.principal
                ),
            );
        };
        let reached = match targets(req) {
            Ok(t) => t,
            Err(e) => return self.refuse(req, 403, "forbidden", &e),
        };
        if let Some(missing) = reached.iter().find(|t| !granted.contains(*t)) {
            return self.refuse(
                req,
                403,
                "forbidden",
                &format!(
                    "'{missing}' is not granted to '{}' through an edge",
                    claims.principal
                ),
            );
        }
        self.write(json!({
            "at": now,
            "event": "received",
            "request_id": claims.request_id,
            "edge": claims.edge,
            "principal": claims.principal,
            "method": req.method,
            "path": req.path,
            "forwarded_for": req.header("x-forwarded-for"),
            "targets": reached,
        }));
        // the admitted request is the principal's, never this machine's: it keeps a peer
        // beyond loopback, so every surface judges it as a caller on another host, and it
        // carries the grant, so every capability the request reaches — through a route, a
        // tool, a resource, `executions.start`, a page or another capability — is decided
        // by `Context::admits` against it (ADR 0256, I5177)
        let peer = req
            .remote
            .filter(|ip| !ip.to_canonical().is_loopback())
            .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
        let mut admitted =
            req.clone()
                .with_remote(Some(peer))
                .with_grant(crate::capability::Grant::new(
                    &claims.principal,
                    granted.iter().cloned(),
                ));
        admitted
            .headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case(super::CONTEXT_HEADER));
        Admission::Admitted(admitted, claims.request_id)
    }

    /// Record the status an admitted request was answered with.
    pub(crate) fn answered(&self, request_id: &str, status: u16) {
        self.write(json!({
            "at": super::now_ms(),
            "event": "answered",
            "request_id": request_id,
            "status": status,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::super::context::{claims, Claims, Minter, TEST_SEED};
    use super::*;

    struct Fixture {
        _dir: tempfile::TempDir,
        journal: PathBuf,
        trust: OriginTrust,
        minter: Minter,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let minter = Minter::from_seed_hex(TEST_SEED).unwrap();
        let journal = dir.path().join("journal.jsonl");
        let file = dir.path().join("trust.json");
        std::fs::write(
            &file,
            json!({
                "schema": TRUST_SCHEMA,
                "audience": "test-origin",
                "edges": [{ "id": "test-edge", "public_key": minter.public_hex() }],
                "grants": { "owner": ["health.ready", "executions.start", "health.live"],
                            "reader": ["health.ready"] },
                "journal": journal,
            })
            .to_string(),
        )
        .unwrap();
        let mut trust = OriginTrust::from_file(&file).unwrap();
        trust.started_ms -= 1_000;
        Fixture {
            _dir: dir,
            journal,
            trust,
            minter,
        }
    }

    fn signed(f: &Fixture, c: &Claims, method: &str, target: &str, body: &[u8]) -> Request {
        Request::parse_target(method, target, body.to_vec())
            .with_headers(vec![
                (super::super::CONTEXT_HEADER.into(), f.minter.mint(c)),
                (super::super::REQUEST_ID_HEADER.into(), c.request_id.clone()),
                ("X-Forwarded-For".into(), "198.51.100.7".into()),
            ])
            .with_remote(Some("100.64.0.9".parse().unwrap()))
    }

    fn ready(_: &Request) -> Result<Vec<String>, String> {
        Ok(vec!["health.ready".into()])
    }

    fn journal(f: &Fixture) -> Vec<serde_json::Value> {
        std::fs::read_to_string(&f.journal)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn a_request_without_an_edge_is_untouched_and_a_local_proxy_lends_no_authority() {
        let f = fixture();
        let plain = Request::parse_target("GET", "/api/v1/ready", vec![])
            .with_remote(Some("127.0.0.1".parse().unwrap()));
        assert!(matches!(f.trust.admit(&plain, ready), Admission::Pass));
        let proxied = plain
            .clone()
            .with_headers(vec![("X-Forwarded-For".into(), "203.0.113.1".into())]);
        match f.trust.admit(&proxied, ready) {
            Admission::Remote(r) => assert!(r.is_remote()),
            _ => panic!("a forwarded loopback request is a remote one"),
        }
        let remote = Request::parse_target("GET", "/", vec![])
            .with_headers(vec![("X-Forwarded-For".into(), "203.0.113.1".into())])
            .with_remote(Some("100.64.0.2".parse().unwrap()));
        assert!(matches!(f.trust.admit(&remote, ready), Admission::Pass));
        assert!(
            journal(&f).is_empty(),
            "nothing without a context is journalled"
        );
    }

    #[test]
    fn a_sound_context_is_admitted_as_its_principals_and_journalled() {
        let f = fixture();
        let c = claims("r-ok");
        let req = signed(&f, &c, "GET", "/api/v1/ready", b"");
        let Admission::Admitted(admitted, id) = f.trust.admit(&req, ready) else {
            panic!("admitted")
        };
        assert_eq!(id, "r-ok");
        // the principal's, never this machine's: a caller beyond loopback with its grant
        assert!(
            admitted.is_remote(),
            "an admitted request is never this machine's"
        );
        let grant = admitted
            .grant
            .as_ref()
            .expect("the grant travels with the request");
        assert_eq!(grant.principal, "owner");
        assert!(matches!(
            admitted.caller(),
            crate::capability::Caller::Granted(_)
        ));
        assert!(admitted.header(super::super::CONTEXT_HEADER).is_none());
        f.trust.answered(&id, 200);
        let lines = journal(&f);
        assert_eq!(lines[0]["event"], "received");
        assert_eq!(lines[0]["principal"], "owner");
        assert_eq!(lines[0]["forwarded_for"], "198.51.100.7");
        assert_eq!(lines[1]["event"], "answered");
        assert_eq!(lines[1]["status"], 200);
    }

    fn refused(a: Admission) -> (u16, String) {
        match a {
            Admission::Refused(r) => (r.status, r.body.text().into_owned()),
            _ => panic!("refused"),
        }
    }

    /// One broken condition: its name, how it breaks the claims, the status and the reason.
    type Broken = (&'static str, Box<dyn Fn(&mut Claims)>, u16, &'static str);

    #[test]
    fn every_broken_condition_refuses_before_anything_is_dispatched() {
        let f = fixture();
        let base = claims("r-base");
        let cases: Vec<Broken> = vec![
            (
                "audience",
                Box::new(|c| c.aud = "elsewhere".into()),
                401,
                "another origin",
            ),
            (
                "before start",
                Box::new(|c| c.iat = 1),
                401,
                "before this origin started",
            ),
            (
                "expired",
                Box::new(|c| c.exp = c.iat + 1 - 60_000),
                401,
                "not valid now",
            ),
            (
                "too long",
                Box::new(|c| c.exp = c.iat + 400_000),
                401,
                "not valid now",
            ),
            (
                "an expiry at the end of time",
                Box::new(|c| c.exp = u64::MAX),
                401,
                "not valid now",
            ),
            (
                "future",
                Box::new(|c| {
                    c.iat += 60_000;
                    c.exp = c.iat + 1_000
                }),
                401,
                "not valid now",
            ),
            (
                "method",
                Box::new(|c| c.method = "POST".into()),
                401,
                "another request",
            ),
            (
                "target",
                Box::new(|c| c.target = "/api/v1/live".into()),
                401,
                "another request",
            ),
            (
                "body",
                Box::new(|c| c.body_sha256 = "00".into()),
                401,
                "another request",
            ),
            (
                "principal",
                Box::new(|c| c.principal = "mallory".into()),
                403,
                "granted nothing",
            ),
        ];
        for (n, (what, change, status, text)) in cases.into_iter().enumerate() {
            let mut c = base.clone();
            c.request_id = format!("r-{n}");
            change(&mut c);
            let (s, body) = refused(
                f.trust
                    .admit(&signed(&f, &c, "GET", "/api/v1/ready", b""), ready),
            );
            assert_eq!(s, status, "{what}: {body}");
            assert!(body.contains(text), "{what}: {body}");
        }
        // a request id header that is not the context's
        let c = claims("r-id");
        let mut req = signed(&f, &c, "GET", "/api/v1/ready", b"");
        req.headers
            .retain(|(k, _)| k != super::super::REQUEST_ID_HEADER);
        assert_eq!(refused(f.trust.admit(&req, ready)).0, 401);
        // a forged signature
        let mut req = signed(&f, &claims("r-sig"), "GET", "/api/v1/ready", b"");
        req.headers[0].1 = Minter::from_seed_hex(&"03".repeat(32))
            .unwrap()
            .mint(&claims("r-sig"));
        assert!(refused(f.trust.admit(&req, ready))
            .1
            .contains("does not verify"));
        // what the request reaches is not granted, or cannot be told
        let c = claims("r-grant");
        let mut reader = c.clone();
        reader.principal = "reader".into();
        reader.request_id = "r-reader".into();
        let start = |_: &Request| -> Result<Vec<String>, String> {
            Ok(vec!["executions.start".into(), "objects.verify".into()])
        };
        assert!(refused(
            f.trust
                .admit(&signed(&f, &c, "GET", "/api/v1/ready", b""), start)
        )
        .1
        .contains("'objects.verify' is not granted to 'owner'"));
        assert!(refused(
            f.trust
                .admit(&signed(&f, &reader, "GET", "/api/v1/ready", b""), start)
        )
        .1
        .contains("'executions.start' is not granted to 'reader'"));
        let mut batch = claims("r-batch");
        batch.request_id = "r-batch".into();
        let refuse_batch = |_: &Request| -> Result<Vec<String>, String> {
            Err("a JSON-RPC batch is not admitted".into())
        };
        assert!(refused(f.trust.admit(
            &signed(&f, &batch, "GET", "/api/v1/ready", b""),
            refuse_batch
        ))
        .1
        .contains("batch"));
        let refusals = journal(&f)
            .iter()
            .filter(|l| l["event"] == "refused")
            .count();
        assert_eq!(refusals, 14);
        assert!(journal(&f).iter().all(|l| l["event"] != "received"));
    }

    #[test]
    fn a_request_id_is_received_once() {
        let f = fixture();
        let c = claims("r-once");
        let req = signed(&f, &c, "GET", "/api/v1/ready", b"");
        assert!(matches!(
            f.trust.admit(&req, ready),
            Admission::Admitted(..)
        ));
        let (status, body) = refused(f.trust.admit(&req, ready));
        assert_eq!(status, 409, "{body}");
    }

    #[test]
    fn a_trust_file_it_cannot_hold_stops_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("t.json");
        let write = |v: serde_json::Value| std::fs::write(&file, v.to_string()).unwrap();
        let minter = Minter::from_seed_hex(TEST_SEED).unwrap();
        let good = json!({
            "schema": TRUST_SCHEMA, "audience": "o",
            "edges": [{ "id": "e", "public_key": minter.public_hex() }],
            "grants": {}, "journal": dir.path().join("j"),
        });
        let err = |f: &Path| OriginTrust::from_file(f).err().unwrap();
        assert!(err(&dir.path().join("none")).contains("cannot read"));
        write(json!({ "schema": TRUST_SCHEMA }));
        assert!(err(&file).contains("not an edge trust file"));
        let mut v = good.clone();
        v["schema"] = "x/v0".into();
        write(v);
        assert!(err(&file).contains("reads majordomus/edge-trust/v1"));
        let mut v = good.clone();
        v["edges"] = json!([]);
        write(v);
        assert!(err(&file).contains("trusts no edge"));
        let mut v = good.clone();
        v["edges"][0]["public_key"] = "00".into();
        write(v);
        assert!(err(&file).contains("the edge 'e'"));
        let mut v = good.clone();
        v["journal"] = dir.path().join("no/such/dir/j").to_string_lossy().into();
        write(v);
        assert!(err(&file).contains("cannot open the edge journal"));
        write(good);
        assert!(OriginTrust::from_file(&file).is_ok());
        assert!(OriginTrust::from_setting(None).unwrap().is_none());
        assert!(OriginTrust::from_setting(Some("".into()))
            .unwrap()
            .is_none());
        assert!(
            OriginTrust::from_setting(Some(file.clone().into_os_string()))
                .unwrap()
                .is_some()
        );
        assert!(
            OriginTrust::from_env().is_ok(),
            "the test process names no trust, or a sound one"
        );
    }

    /// The origin says which edges it trusts when it starts, and keeps deciding when its
    /// journal cannot be written or a thread holding one of its locks died: a lost journal
    /// line is warned about, never a request answered differently.
    #[test]
    fn a_journal_that_cannot_be_written_or_a_poisoned_lock_changes_no_decision() {
        let log = tracing_subscriber::fmt()
            .with_writer(std::io::sink)
            .with_max_level(tracing::Level::INFO)
            .finish();
        crate::logging::with_scoped(log, || {
            let f = fixture();
            std::thread::scope(|s| {
                let _ = s
                    .spawn(|| {
                        let _held = f.trust.journal.lock().unwrap();
                        let _seen = f.trust.seen.lock().unwrap();
                        panic!("a thread dies holding the origin's locks");
                    })
                    .join();
            });
            assert!(f.trust.journal.is_poisoned() && f.trust.seen.is_poisoned());
            // a journal opened for reading refuses every line written to it
            *f.trust.journal.lock().unwrap_or_else(|e| e.into_inner()) =
                std::fs::File::open(&f.journal).unwrap();
            let c = claims("r-poisoned");
            let req = signed(&f, &c, "GET", "/api/v1/ready", b"");
            assert!(
                matches!(f.trust.admit(&req, ready), Admission::Admitted(..)),
                "decided as before"
            );
            f.trust.answered("r-poisoned", 200);
        });
    }
}
