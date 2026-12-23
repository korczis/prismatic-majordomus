//! `Access::from_declaration` reads the process's environment: the access token from
//! `MAJORDOMUS_HTTP_TOKEN`, and `MAJORDOMUS_HTTP_BEHIND_PROXY=1` from a proxy on this machine
//! that strips the forwarding headers. The variable can only close the door; opening it is
//! the policy's (ADR 0256).
//!
//! One test, in a binary of its own, because it writes this process's environment: a test
//! beside it would read a token or a proxy it never set.

use majordomus_cli::http::access::{
    Access, RemoteCallers, RemoteReads, BEHIND_PROXY_ENV, TOKEN_ENV,
};
use majordomus_cli::http::Request;

/// Behind a proxy that says so, every peer is a stranger and a declared token is ignored;
/// with any other value of the variable the declaration decides, and a token too short to
/// keep a guess out stops the process.
#[test]
fn the_environment_can_close_the_door_and_never_open_it() {
    let loopback = Request::parse_target("GET", "/api/v1/repository", Vec::new())
        .with_remote(Some("127.0.0.1".parse().unwrap()));
    let declared = RemoteCallers {
        reads: RemoteReads::Token,
        reason: Some("a test".into()),
    };
    std::env::remove_var(TOKEN_ENV);
    std::env::remove_var(BEHIND_PROXY_ENV);
    // nothing set and nothing declared: closed, and this machine is the caller itself
    let plain = Access::from_declaration(&RemoteCallers::default(), false).expect("closed");
    assert!(!plain.configured());
    assert!(!plain.stranger(&loopback));

    // a proxy on this machine that strips the forwarding headers: every peer is a stranger
    std::env::set_var(BEHIND_PROXY_ENV, " 1 ");
    let proxied = Access::from_declaration(&RemoteCallers::default(), false).expect("closed");
    assert!(!proxied.configured());
    assert!(
        proxied.stranger(&loopback),
        "loopback is a stranger behind a proxy"
    );
    // and the token the policy declares is ignored behind it
    std::env::set_var(TOKEN_ENV, "t".repeat(32));
    let ignored = Access::from_declaration(&declared, false).expect("the token is ignored");
    assert!(!ignored.configured());

    // any other value is not the switch: the declaration decides, and opens to the token
    std::env::set_var(BEHIND_PROXY_ENV, "yes");
    let open = Access::from_declaration(&declared, false).expect("the declared token");
    assert!(open.configured());
    assert!(!open.stranger(&loopback));
    // a token too short is refused, never honoured
    std::env::set_var(TOKEN_ENV, "short");
    let err = Access::from_declaration(&declared, false).unwrap_err();
    assert!(err.contains("5 bytes; a token is at least 32"), "{err}");

    std::env::remove_var(TOKEN_ENV);
    std::env::remove_var(BEHIND_PROXY_ENV);
}
