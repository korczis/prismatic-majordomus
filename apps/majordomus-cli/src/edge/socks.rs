//! Dialling the origin: directly, or through the SOCKS5 port of the userspace tailnet daemon
//! (`tailscaled --tun=userspace-networking --socks5-server=127.0.0.1:<port>`), which is how a
//! process without a TUN device reaches a tailnet address. Only what that needs is spoken:
//! version 5, no authentication, `CONNECT` to a domain name and port (RFC 1928).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Connect to `target` (`host:port`), through `proxy` when one is given, within `timeout`.
pub(crate) fn dial(
    target: &str,
    proxy: Option<&str>,
    timeout: Duration,
) -> std::io::Result<TcpStream> {
    let stream = connect(proxy.unwrap_or(target), timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.set_nodelay(true)?;
    if proxy.is_some() {
        handshake(&stream, target)?;
    }
    Ok(stream)
}

fn connect(address: &str, timeout: Duration) -> std::io::Result<TcpStream> {
    let mut last = None;
    for a in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, timeout) {
            Ok(s) => return Ok(s),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other(format!("{address} resolves to nothing"))))
}

fn refused(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::ConnectionRefused, what.to_string())
}

/// The SOCKS5 greeting and `CONNECT` for `target` on an open connection to the proxy.
pub(crate) fn handshake(mut stream: &TcpStream, target: &str) -> std::io::Result<()> {
    let (host, port) = target
        .rsplit_once(':')
        .and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?)))
        .filter(|(h, _)| !h.is_empty() && h.len() <= 255)
        .ok_or_else(|| refused("the origin address is not host:port"))?;
    stream.write_all(&[5, 1, 0])?;
    let mut choice = [0u8; 2];
    stream.read_exact(&mut choice)?;
    if choice != [5, 0] {
        return Err(refused(
            "the SOCKS5 proxy wants an authentication this edge does not speak",
        ));
    }
    let mut request = vec![5, 1, 0, 3, host.len() as u8];
    request.extend_from_slice(host.as_bytes());
    request.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&request)?;
    let mut head = [0u8; 4];
    stream.read_exact(&mut head)?;
    if head[0] != 5 || head[1] != 0 {
        return Err(refused(&format!(
            "the SOCKS5 proxy refused the connection to the origin (reply {})",
            head[1]
        )));
    }
    // the bound address the proxy reports, read and dropped
    let rest = match head[3] {
        1 => 4 + 2,
        4 => 16 + 2,
        3 => {
            let mut n = [0u8; 1];
            stream.read_exact(&mut n)?;
            n[0] as usize + 2
        }
        _ => {
            return Err(refused(
                "the SOCKS5 proxy answered an address type it may not",
            ))
        }
    };
    let mut bound = vec![0u8; rest];
    stream.read_exact(&mut bound)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A one-connection SOCKS5 proxy that answers the greeting with `choice`, the connect
    /// with `reply` and address type `atyp`, then echoes, and returns the request it read.
    fn proxy(choice: u8, reply: u8, atyp: u8) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut greeting = [0u8; 3];
            s.read_exact(&mut greeting).unwrap();
            s.write_all(&[5, choice]).unwrap();
            if choice != 0 {
                return greeting.to_vec();
            }
            let mut head = [0u8; 5];
            s.read_exact(&mut head).unwrap();
            let mut rest = vec![0u8; head[4] as usize + 2];
            s.read_exact(&mut rest).unwrap();
            let mut answer = vec![5, reply, 0, atyp];
            match atyp {
                1 => answer.extend_from_slice(&[127, 0, 0, 1, 0, 80]),
                4 => answer.extend_from_slice(&[0; 18]),
                3 => answer.extend_from_slice(&[3, b'a', b'b', b'c', 0, 80]),
                _ => {}
            }
            s.write_all(&answer).unwrap();
            let mut echo = [0u8; 4];
            if reply == 0 && atyp != 9 && s.read_exact(&mut echo).is_ok() {
                s.write_all(&echo).unwrap();
            }
            let mut request = head.to_vec();
            request.extend_from_slice(&rest);
            request
        });
        (addr, t)
    }

    #[test]
    fn a_connect_through_the_proxy_names_the_origin_by_host_and_port() {
        for atyp in [1u8, 3, 4] {
            let (addr, t) = proxy(0, 0, atyp);
            let mut s = dial("proton:8741", Some(&addr), Duration::from_secs(5)).unwrap();
            s.write_all(b"ping").unwrap();
            let mut back = [0u8; 4];
            s.read_exact(&mut back).unwrap();
            assert_eq!(&back, b"ping");
            let request = t.join().unwrap();
            assert_eq!(&request[..5], &[5, 1, 0, 3, 6]);
            assert_eq!(&request[5..11], b"proton");
            assert_eq!(&request[11..], &8741u16.to_be_bytes());
        }
    }

    #[test]
    fn a_proxy_that_refuses_or_misbehaves_is_a_refused_dial() {
        let (addr, t) = proxy(0xff, 0, 1);
        let e = dial("proton:8741", Some(&addr), Duration::from_secs(5)).unwrap_err();
        assert!(e.to_string().contains("authentication"), "{e}");
        t.join().unwrap();
        let (addr, t) = proxy(0, 5, 1);
        let e = dial("proton:8741", Some(&addr), Duration::from_secs(5)).unwrap_err();
        assert!(e.to_string().contains("reply 5"), "{e}");
        t.join().unwrap();
        let (addr, t) = proxy(0, 0, 9);
        let e = dial("proton:8741", Some(&addr), Duration::from_secs(5)).unwrap_err();
        assert!(e.to_string().contains("address type"), "{e}");
        t.join().unwrap();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let e = dial("no-port", Some(&addr), Duration::from_secs(5)).unwrap_err();
        assert!(e.to_string().contains("host:port"), "{e}");
    }

    #[test]
    fn a_direct_dial_reaches_the_origin_and_a_closed_port_is_refused() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        assert!(dial(&addr, None, Duration::from_secs(5)).is_ok());
        drop(l);
        assert!(dial(&addr, None, Duration::from_secs(1)).is_err());
        assert!(dial("[::]:notaport", None, Duration::from_secs(1)).is_err());
    }
}
