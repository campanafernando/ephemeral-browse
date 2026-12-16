//! A tiny blocking HTTP/1.1 client for the local relay. The relay is always on loopback, so no TLS, no pooling.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub enum Error {
    /// Nothing accepted the connection: the request was never sent.
    Unreachable(io::Error),
    /// The request may have reached the server.
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreachable(e) | Error::Io(e) => e.fmt(f),
        }
    }
}

/// Defense in depth at the writer (T-SESS-01): headers are written raw below, so a CR/LF in a header
/// name or value (or in the method, path or authority) would smuggle whole extra header lines into the
/// request head. Call sites already validate (session allowlist, client-name tokens), but the writer
/// refuses any control character itself, before connecting, and never echoes the offending text.
fn validate_no_smuggled_head(method: &str, path: &str, authority: &str, headers: &[(&str, &str)]) -> Result<(), Error> {
    let refuse = |what: &str| {
        Error::Io(io::Error::new(io::ErrorKind::InvalidInput, format!("refusing to send an HTTP request with CR/LF or a control character in {what}")))
    };
    let head_token = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|b| {
                b.is_ascii_alphanumeric()
                    || matches!(b, b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~')
            })
    };
    if !head_token(method) {
        return Err(refuse("the method"));
    }
    if path.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return Err(refuse("the path"));
    }
    if authority.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return Err(refuse("the authority"));
    }
    for (name, value) in headers {
        if !head_token(name) {
            return Err(refuse("a header name"));
        }
        // Header values may use HTAB and visible ASCII / obs-text, but never CR, LF or other controls.
        if value.bytes().any(|b| (b < b' ' && b != b'\t') || b == 0x7f) {
            return Err(refuse("a header value"));
        }
    }
    Ok(())
}

pub fn request(endpoint: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&[u8]>, timeout: Option<Duration>) -> Result<Response, Error> {
    let authority = endpoint.trim_start_matches("http://").trim_end_matches('/');
    validate_no_smuggled_head(method, path, authority, headers)?;
    let addr = authority.to_socket_addrs().map_err(Error::Unreachable)?.next().ok_or_else(|| Error::Unreachable(io::Error::other("no address")))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(Error::Unreachable)?;
    stream.set_read_timeout(timeout).map_err(Error::Io)?;
    stream.set_nodelay(true).ok();
    let body = body.unwrap_or_default();
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\nAccept: application/json\r\nOpenCode-Browser-Client-Pid: {}\r\n",
        std::process::id()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if method != "GET" {
        head.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body)).map_err(Error::Io)?;
    read_response(stream).map_err(Error::Io)
}

fn read_response(stream: TcpStream) -> io::Result<Response> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let status =
        line.split_whitespace().nth(1).and_then(|code| code.parse().ok()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an HTTP response"))?;
    let (mut length, mut chunked) = (None, false);
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse::<usize>().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = value.eq_ignore_ascii_case("chunked");
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            line.clear();
            reader.read_line(&mut line)?;
            let size =
                usize::from_str_radix(line.trim().split(';').next().unwrap_or(""), 16).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad chunk"))?;
            if size == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..])?;
            reader.read_line(&mut line)?;
        }
    } else if let Some(length) = length {
        body.resize(length, 0);
        reader.read_exact(&mut body)?;
    } else {
        reader.read_to_end(&mut body)?;
    }
    Ok(Response { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// A one-connection spy: accepts, reports the raw request it received, answers a minimal 200.
    /// The accept thread reports every connection it gets, so a refused request proves itself by
    /// the channel staying silent.
    fn spy() -> (String, mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(stream) => stream,
                    Err(_) => continue,
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                // Read until the head and its Content-Length body are complete.
                loop {
                    let complete = raw.windows(4).position(|w| w == b"\r\n\r\n").is_some_and(|at| {
                        let head = String::from_utf8_lossy(&raw[..at]).to_lowercase();
                        let len: usize = head.lines().find_map(|line| line.strip_prefix("content-length:").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
                        raw.len() >= at + 4 + len
                    });
                    if complete {
                        break;
                    }
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&raw).into_owned());
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            }
        });
        (endpoint, rx)
    }

    #[test]
    fn a_clean_request_reaches_the_wire_verbatim() {
        let (endpoint, seen) = spy();
        let response = request(
            &endpoint,
            "POST",
            "/tools/call",
            &[("Authorization", "Bearer t"), ("OpenCode-Browser-Session", "ses_alpha-1")],
            Some(b"ok-body"),
            Some(Duration::from_secs(5)),
        )
        .unwrap();
        assert_eq!(response.status, 200);
        let head = seen.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(head.starts_with("POST /tools/call HTTP/1.1\r\n"), "{head:?}");
        assert!(head.contains("OpenCode-Browser-Session: ses_alpha-1\r\n"), "{head:?}");
        assert!(head.contains("Authorization: Bearer t\r\n"), "{head:?}");
        assert!(head.ends_with("ok-body"), "{head:?}");
    }

    #[test]
    fn crlf_anywhere_in_the_head_is_refused_before_any_byte_is_sent() {
        // T-SESS-01 (writer level): the session value classic `a\r\nX-Injected: 1\r\nOpenCode-Browser-Session:
        // ses_victim` must never reach the wire, whatever the call site that built it believed.
        type HeadCase<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);
        let cases: Vec<HeadCase<'_>> = vec![
            ("POST", "/tools/call", &[("OpenCode-Browser-Session", "a\r\nX-Injected: 1\r\nOpenCode-Browser-Session: ses_victim")]),
            ("POST", "/tools/call", &[("OpenCode-Browser-Session", "a\nX-Injected: 1")]),
            ("POST", "/tools/call", &[("X-Bad\r\nInjected", "v")]),
            ("POST", "/tools/call", &[("Bad Name", "v")]),
            ("PO\r\nST", "/tools/call", &[("Authorization", "Bearer t")]),
            ("POST", "/tools/call\r\nX-Injected: 1", &[("Authorization", "Bearer t")]),
            ("POST", "/tools/call", &[("Authorization", "Bearer t\u{1}")]),
        ];
        for (method, path, headers) in cases {
            let (endpoint, seen) = spy();
            let error = match request(&endpoint, method, path, headers, Some(b"{}"), Some(Duration::from_secs(5))) {
                Ok(response) => panic!("CRLF head must refuse, got status {}", response.status),
                Err(error) => error,
            };
            let message = error.to_string();
            assert!(message.contains("refusing to send"), "{message}");
            // The refusal never echoes the offending (possibly secret-bearing) text.
            assert!(!message.contains("ses_victim") && !message.contains("X-Injected"), "{message}");
            assert!(seen.recv_timeout(Duration::from_millis(300)).is_err(), "no connection may be opened for a refused head: {method} {path} {headers:?}");
        }
    }
}
