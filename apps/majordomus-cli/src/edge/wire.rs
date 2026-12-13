//! HTTP/1.1 as the edge speaks it to the origin: one request per connection
//! (`Connection: close`), a response read whole unless it is a stream. A response whose head
//! or body ends early is an error, so the caller can tell a lost answer from a short one.

use std::io::{ErrorKind, Read};

/// The largest response head the edge reads.
pub(crate) const MAX_HEAD: usize = 64 * 1024;

/// The largest response body the edge reads whole.
pub(crate) const MAX_BODY: usize = 16 * 1024 * 1024;

/// A response's status line and headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Head {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
}

impl Head {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn short(what: &str) -> std::io::Error {
    std::io::Error::new(ErrorKind::UnexpectedEof, what.to_string())
}

/// The bytes of one request.
pub(crate) fn request(
    method: &str,
    target: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Vec<u8> {
    let mut out = format!("{method} {target} HTTP/1.1\r\n");
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        out.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

/// Read a response head; returns it and the bytes already read past it.
pub(crate) fn read_head(stream: &mut impl Read) -> std::io::Result<(Head, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if buf.len() > MAX_HEAD {
            return Err(std::io::Error::new(
                ErrorKind::InvalidData,
                "the origin's response head is too long",
            ));
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(short("the origin closed the connection before its answer"));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let text = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidData, "not an HTTP status line"))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    Ok((Head { status, headers }, buf[end + 4..].to_vec()))
}

/// Read the whole body the head announces; an answer that ends early is an error.
pub(crate) fn read_body(
    stream: &mut impl Read,
    head: &Head,
    mut have: Vec<u8>,
) -> std::io::Result<Vec<u8>> {
    let chunked = head
        .header("transfer-encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("chunked"));
    if chunked {
        return dechunk(stream, have);
    }
    match head.header("content-length").map(|v| v.parse::<usize>()) {
        Some(Ok(n)) if n > MAX_BODY => Err(std::io::Error::new(
            ErrorKind::InvalidData,
            "the origin's response is too large",
        )),
        Some(Ok(n)) => {
            fill(stream, &mut have, n)?;
            have.truncate(n);
            Ok(have)
        }
        Some(Err(_)) => Err(std::io::Error::new(
            ErrorKind::InvalidData,
            "the origin's Content-Length is not a number",
        )),
        None => {
            // no length: the body is what comes before the close
            stream.take(MAX_BODY as u64).read_to_end(&mut have)?;
            Ok(have)
        }
    }
}

/// Read until `have` holds `n` bytes.
fn fill(stream: &mut impl Read, have: &mut Vec<u8>, n: usize) -> std::io::Result<()> {
    let mut chunk = [0u8; 8192];
    while have.len() < n {
        let got = stream.read(&mut chunk)?;
        if got == 0 {
            return Err(short("the origin closed the connection inside its answer"));
        }
        have.extend_from_slice(&chunk[..got]);
    }
    Ok(())
}

/// Decode a chunked body.
fn dechunk(stream: &mut impl Read, mut have: Vec<u8>) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line_end = loop {
            if let Some(at) = have.windows(2).position(|w| w == b"\r\n") {
                break at;
            }
            let before = have.len();
            fill(stream, &mut have, before + 1)?;
        };
        let size_text = String::from_utf8_lossy(&have[..line_end]).into_owned();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| std::io::Error::new(ErrorKind::InvalidData, "a chunk size is not hex"))?;
        have.drain(..line_end + 2);
        if body.len() + size > MAX_BODY {
            return Err(std::io::Error::new(
                ErrorKind::InvalidData,
                "the origin's response is too large",
            ));
        }
        fill(stream, &mut have, size + 2)?;
        if size == 0 {
            return Ok(body);
        }
        body.extend_from_slice(&have[..size]);
        have.drain(..size + 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(bytes: &[u8]) -> std::io::Result<(Head, Vec<u8>)> {
        let mut r = bytes;
        let (head, rest) = read_head(&mut r)?;
        let body = read_body(&mut r, &head, rest)?;
        Ok((head, body))
    }

    #[test]
    fn a_request_is_written_with_its_length() {
        let r = request("POST", "/mcp?x=1", &[("Host".into(), "o".into())], b"{}");
        assert_eq!(
            r,
            b"POST /mcp?x=1 HTTP/1.1\r\nHost: o\r\nContent-Length: 2\r\n\r\n{}"
        );
        let g = request("GET", "/", &[], b"");
        assert_eq!(g, b"GET / HTTP/1.1\r\n\r\n");
        let empty_post = request("POST", "/", &[], b"");
        assert!(String::from_utf8(empty_post)
            .unwrap()
            .contains("Content-Length: 0"));
    }

    #[test]
    fn a_response_is_read_by_its_length_its_chunks_or_its_close() {
        let (h, b) =
            parse(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nX-A: 1\r\n\r\nhelloEXTRA").unwrap();
        assert_eq!((h.status, b.as_slice()), (200, &b"hello"[..]));
        assert_eq!(h.header("x-a"), Some("1"));
        let (_, b) =
            parse(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5;ext\r\nhello\r\n1\r\n!\r\n0\r\n\r\n")
                .unwrap();
        assert_eq!(b, b"hello!");
        let (_, b) = parse(b"HTTP/1.1 200 OK\r\n\r\nuntil close").unwrap();
        assert_eq!(b, b"until close");
    }

    #[test]
    fn an_answer_that_ends_early_or_lies_is_an_error() {
        let cases: [&[u8]; 10] = [
            b"",
            b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort",
            b"HTTP/1.1 200 OK\r\nContent-Length: nine\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 999999999999\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nfffffff\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5",
            b"NOT HTTP\r\n\r\n",
        ];
        for bad in cases {
            assert!(parse(bad).is_err(), "{}", String::from_utf8_lossy(bad));
        }
        let huge = vec![b'a'; MAX_HEAD + 8192];
        assert!(parse(&huge).unwrap_err().to_string().contains("too long"));
    }
}
