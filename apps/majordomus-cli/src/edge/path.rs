//! The one request-target grammar the platform router, the edge and the origin agree on:
//! a target is canonical or it is refused, never normalised (ADR 0257, review 1, P0-3).
//!
//! A normaliser at the edge would be a second parser, and a parser that reads `/api/%2e%2e/`
//! or `/mcp//x` differently from the router behind it is how a route the policy never
//! published gets reached. So the edge accepts only a target every reader reads the same way:
//!
//! - printable ASCII only, no fragment, at most [`MAX_TARGET`] bytes;
//! - a path that starts with `/`, holds no backslash, no `.` or `..` segment and no empty
//!   segment (a single trailing `/` is allowed: it is how a prefix is written);
//! - a percent escape only for a byte that is not itself a delimiter: an encoded `/`, `\`,
//!   `.`, `%`, `?` or `#`, or a control or non-ASCII byte, is refused rather than decoded;
//! - the query string is passed through byte for byte and never decoded here.
//!
//! The route matcher compares the canonical path as it was written: an exact route equals
//! it, a prefix route (one that ends in `/`) starts it.

/// The longest request target the edge forwards.
pub(crate) const MAX_TARGET: usize = 2048;

/// A canonical request target: its path, and its query exactly as sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target<'a> {
    pub(crate) path: &'a str,
    pub(crate) query: Option<&'a str>,
}

/// The canonical target, or why `target` is not one.
pub(crate) fn canonical(target: &str) -> Result<Target<'_>, String> {
    if target.len() > MAX_TARGET {
        return Err(format!("the request target is over {MAX_TARGET} bytes"));
    }
    if !target.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return Err("the request target holds a byte that is not printable ASCII".into());
    }
    if target.contains('#') {
        return Err("the request target holds a fragment".into());
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    if !path.starts_with('/') {
        return Err("the path does not start with /".into());
    }
    if path.contains('\\') {
        return Err("the path holds a backslash".into());
    }
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        let digit = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
        let (Some(hi), Some(lo)) = (digit(i + 1), digit(i + 2)) else {
            return Err("the path holds a malformed percent escape".into());
        };
        let decoded = (hi * 16 + lo) as u8;
        if !(0x20..0x7f).contains(&decoded)
            || matches!(decoded, b'/' | b'\\' | b'.' | b'%' | b'?' | b'#')
        {
            return Err(format!(
                "the path encodes %{decoded:02X}, which is written as itself or not at all"
            ));
        }
        i += 3;
    }
    let segments: Vec<&str> = path[1..].split('/').collect();
    let last = segments.len() - 1;
    for (n, segment) in segments.iter().enumerate() {
        if *segment == "." || *segment == ".." {
            return Err("the path holds a dot segment".into());
        }
        if segment.is_empty() && n != last {
            return Err("the path holds an empty segment".into());
        }
    }
    Ok(Target { path, query })
}

/// Whether the canonical `path` is reached by a route written as `route`: equal to it, or,
/// when the route ends in `/`, under it.
pub(crate) fn reaches(route: &str, path: &str) -> bool {
    if route.ends_with('/') {
        path.starts_with(route)
    } else {
        path == route
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_target_is_canonical_and_keeps_its_query_as_sent() {
        let t = canonical("/api/v1/search?query=a%20b&x=%2F").unwrap();
        assert_eq!(t.path, "/api/v1/search");
        assert_eq!(
            t.query,
            Some("query=a%20b&x=%2F"),
            "the query is never decoded"
        );
        assert_eq!(canonical("/").unwrap().path, "/");
        assert_eq!(
            canonical("/ui/").unwrap().path,
            "/ui/",
            "one trailing slash is a prefix"
        );
        assert_eq!(
            canonical("/a%20b").unwrap().path,
            "/a%20b",
            "a space may be escaped"
        );
    }

    #[test]
    fn every_ambiguous_target_is_refused_rather_than_normalised() {
        for target in [
            "/api/%2e%2e/mcp",
            "/api/%2E/x",
            "/api%2fv1/ready",
            "/api%5cv1",
            "/a%25b",
            "/a%3fb",
            "/a%23b",
            "/a%00b",
            "/a%7Fb",
            "/a%c3%a9",
            "/a%2",
            "/a%zz",
            "/api/../mcp",
            "/api/./mcp",
            "/..",
            "/mcp//x",
            "//mcp",
            "/a\\b",
            "/x#frag",
            "api/v1",
            "/a b",
            "/caf\u{e9}",
        ] {
            assert!(canonical(target).is_err(), "{target} must be refused");
        }
        assert!(canonical(&format!("/{}", "a".repeat(MAX_TARGET))).is_err());
        assert!(
            canonical("/x%2e").unwrap_err().contains("%2E"),
            "the refusal names the escape"
        );
    }

    #[test]
    fn a_route_reaches_its_own_path_or_what_is_under_its_prefix() {
        assert!(reaches("/mcp", "/mcp"));
        assert!(!reaches("/mcp", "/mcpx"), "an exact route is not a prefix");
        assert!(!reaches("/mcp", "/mcp/"));
        assert!(reaches("/ui/", "/ui/mesh"));
        assert!(reaches("/ui/", "/ui/"));
        assert!(!reaches("/ui/", "/ui"));
    }
}
