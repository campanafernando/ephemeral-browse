//! Best-effort handoff notifications: metadata-only events to an operator webhook.
//!
//! The payload never carries a token, typed text, cookie or frame: only ids, state and time.
//! Delivery is fire-and-forget (the caller spawns it), with an optional HMAC-SHA256 signature
//! and a hard timeout; a failing endpoint never blocks or fails the lease.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::state::{LeaseView, PROTOCOL_VERSION};
use crate::token::StreamKey;
use crate::{Result, StreamError};

const SIGN_CONTEXT: &[u8] = b"rowser-stream-webhook-v1";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_PATH: usize = 1024;

/// One notification: metadata only (ids, state, time). Never content or credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffEvent {
    pub protocol: u32,
    /// `handoff.requested|active|resolved|failed|expired|disconnected`
    pub event: String,
    pub challenge_id: String,
    pub raptor_id: String,
    pub tab_id: String,
    pub origin: String,
    pub state: String,
    pub at_unix: u64,
}

impl HandoffEvent {
    pub fn new(event: &str, view: &LeaseView, at_unix: u64) -> Self {
        Self {
            protocol: PROTOCOL_VERSION,
            event: event.to_string(),
            challenge_id: view.challenge_id.clone(),
            raptor_id: view.raptor_id.clone(),
            tab_id: view.tab_id.clone(),
            origin: view.origin.clone(),
            state: view.state.as_str().to_string(),
            at_unix,
        }
    }
}

/// Where handoff events go. Implementations must be best-effort: the lease never waits on them.
#[async_trait]
pub trait HandoffNotifier: Send + Sync {
    async fn notify(&self, event: &HandoffEvent) -> Result<()>;
}

/// Minimal HTTP/1.1 POST notifier (loopback or any plain-http URL; no TLS).
pub struct WebhookNotifier {
    endpoint: Endpoint,
    key: Option<Arc<StreamKey>>,
    timeout: Duration,
}

impl WebhookNotifier {
    pub fn new(url: &str) -> Result<Self> {
        Ok(Self {
            endpoint: Endpoint::parse(url)?,
            key: None,
            timeout: DEFAULT_TIMEOUT,
        })
    }

    /// Sign the body with HMAC-SHA256; the key is never printed or serialized.
    pub fn with_key(mut self, key: Arc<StreamKey>) -> Self {
        self.key = Some(key);
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.clamp(Duration::from_millis(10), Duration::from_secs(30));
        self
    }

    async fn post(&self, body: &[u8]) -> Result<()> {
        let connect = TcpStream::connect((self.endpoint.host.as_str(), self.endpoint.port));
        let mut stream = tokio::time::timeout(self.timeout, connect)
            .await
            .map_err(|_| StreamError::Internal)?
            .map_err(|_| StreamError::Internal)?;
        let mut head = format!(
            "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.endpoint.path,
            self.endpoint.host_header,
            body.len()
        );
        if let Some(key) = &self.key {
            let mac = key.sign(SIGN_CONTEXT, body);
            head.push_str(&format!("X-Rowser-Signature: sha256={}\r\n", hex(&mac)));
        }
        head.push_str("\r\n");
        let write = async {
            stream.write_all(head.as_bytes()).await?;
            stream.write_all(body).await?;
            stream.flush().await
        };
        tokio::time::timeout(self.timeout, write)
            .await
            .map_err(|_| StreamError::Internal)?
            .map_err(|_| StreamError::Internal)?;
        // The response is irrelevant: read a little so the peer sees an orderly exchange.
        let mut buf = [0u8; 256];
        let _ = tokio::time::timeout(self.timeout, stream.read(&mut buf)).await;
        Ok(())
    }
}

impl fmt::Debug for WebhookNotifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookNotifier")
            .field("endpoint", &self.endpoint)
            .field("key", &self.key.as_ref().map(|_| "[redacted]"))
            .field("timeout", &self.timeout)
            .finish()
    }
}

#[async_trait]
impl HandoffNotifier for WebhookNotifier {
    async fn notify(&self, event: &HandoffEvent) -> Result<()> {
        let body = serde_json::to_vec(event).map_err(|_| StreamError::Internal)?;
        self.post(&body).await
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Endpoint {
    host: String,
    port: u16,
    path: String,
    host_header: String,
}

impl Endpoint {
    fn parse(url: &str) -> Result<Self> {
        let rest = url.strip_prefix("http://").ok_or(StreamError::BadRequest)?;
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, "/"),
        };
        if authority.is_empty() || authority.contains('@') || path.len() > MAX_PATH {
            return Err(StreamError::BadRequest);
        }
        let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
            let (host, tail) = v6.split_once(']').ok_or(StreamError::BadRequest)?;
            let port = match tail.strip_prefix(':') {
                Some(port) => port.parse().map_err(|_| StreamError::BadRequest)?,
                None if tail.is_empty() => 80,
                None => return Err(StreamError::BadRequest),
            };
            (host.to_string(), port)
        } else {
            match authority.rsplit_once(':') {
                Some((host, port))
                    if !host.is_empty() && port.chars().all(|c| c.is_ascii_digit()) =>
                {
                    (
                        host.to_string(),
                        port.parse().map_err(|_| StreamError::BadRequest)?,
                    )
                }
                _ => (authority.to_string(), 80),
            }
        };
        if host.is_empty() {
            return Err(StreamError::BadRequest);
        }
        Ok(Self {
            host,
            port,
            path: path.to_string(),
            host_header: authority.to_string(),
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LeaseState;
    use tokio::net::TcpListener;

    fn view() -> LeaseView {
        LeaseView {
            protocol: 1,
            challenge_id: "challenge-1".into(),
            raptor_id: "raptor-1".into(),
            tab_id: "tab-1".into(),
            origin: "http://127.0.0.1:9".into(),
            challenge_kind: "captcha".into(),
            state: LeaseState::HumanActive,
            created_unix: 10,
            expires_unix: 60,
            outcome: None,
        }
    }

    async fn read_request(stream: &mut TcpStream) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = stream.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(head_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let length: usize = head
                    .lines()
                    .find_map(|line| line.strip_prefix("Content-Length: "))
                    .and_then(|value| value.trim().parse().ok())
                    .unwrap_or(0);
                if buf.len() >= head_end + 4 + length {
                    break;
                }
            }
        }
        buf
    }

    fn split_request(request: &[u8]) -> (String, Vec<u8>) {
        let head_end = request
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("request head");
        (
            String::from_utf8_lossy(&request[..head_end]).to_string(),
            request[head_end + 4..].to_vec(),
        )
    }

    #[tokio::test]
    async fn webhook_posts_metadata_only_with_signature() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let key = Arc::new(StreamKey::from_bytes([42u8; 32]));
        let notifier = WebhookNotifier::new(&format!("http://{addr}/hook"))
            .unwrap()
            .with_key(key.clone())
            .with_timeout(Duration::from_secs(2));
        let event = HandoffEvent::new("handoff.requested", &view(), 1234);
        let deliver = tokio::spawn(async move { notifier.notify(&event).await });
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        deliver.await.unwrap().unwrap();
        let (head, body) = split_request(&request);
        assert!(head.starts_with("POST /hook HTTP/1.1"), "{head}");
        let expected = hex(&key.sign(SIGN_CONTEXT, &body));
        assert!(
            head.contains(&format!("X-Rowser-Signature: sha256={expected}")),
            "{head}"
        );
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["event"], "handoff.requested");
        assert_eq!(value["challenge_id"], "challenge-1");
        assert_eq!(value["state"], "human_active");
        // Metadata only: no credential, text or cookie field.
        let text = String::from_utf8_lossy(&body);
        for forbidden in ["token", "cookie", "text", "frame", "password"] {
            assert!(!text.contains(forbidden), "{forbidden} leaked: {text}");
        }

        // Without a key there is no signature header at all.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let notifier = WebhookNotifier::new(&format!("http://{addr}/plain")).unwrap();
        let event = HandoffEvent::new("handoff.resolved", &view(), 1);
        let deliver = tokio::spawn(async move { notifier.notify(&event).await });
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        deliver.await.unwrap().unwrap();
        let (head, _body) = split_request(&request);
        assert!(!head.contains("X-Rowser-Signature"), "{head}");
    }

    #[tokio::test]
    async fn webhook_timeout_and_unreachable_are_best_effort() {
        // Peer accepts but never answers: the read timeout returns quickly.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let notifier = WebhookNotifier::new(&format!("http://{addr}/hook"))
            .unwrap()
            .with_timeout(Duration::from_millis(50));
        let event = HandoffEvent::new("handoff.active", &view(), 1);
        let started = std::time::Instant::now();
        let accept = tokio::spawn(async move { listener.accept().await });
        notifier.notify(&event).await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        let _ = accept.await;

        // Nothing listening: a clean failure, never a panic or hang.
        let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_addr = dead.local_addr().unwrap();
        drop(dead);
        let notifier = WebhookNotifier::new(&format!("http://{dead_addr}/hook"))
            .unwrap()
            .with_timeout(Duration::from_millis(100));
        assert!(notifier.notify(&event).await.is_err());
    }

    #[tokio::test]
    async fn control_dispatches_metadata_event_and_failure_is_best_effort() {
        use crate::state::HumanControl;
        use crate::token::TokenService;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hc = HumanControl::new(Arc::new(TokenService::new(Arc::new(
            StreamKey::from_bytes([7u8; 32]),
        ))));
        hc.set_notifier(Arc::new(
            WebhookNotifier::new(&format!("http://{addr}/hook")).unwrap(),
        ));
        let take = hc
            .take_over_for("r1", "t1", "http://o1", "captcha", Duration::from_secs(60))
            .unwrap();
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        let (_head, body) = split_request(&request);
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["event"], "handoff.requested");
        assert_eq!(value["challenge_id"], take.lease.challenge_id);
        let text = String::from_utf8_lossy(&body).to_string();
        assert!(!text.contains(take.token.token()), "{text}");
        assert!(!text.contains("token"), "{text}");

        // A dead endpoint never breaks the lease.
        let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_addr = dead.local_addr().unwrap();
        drop(dead);
        hc.set_notifier(Arc::new(
            WebhookNotifier::new(&format!("http://{dead_addr}/hook"))
                .unwrap()
                .with_timeout(Duration::from_millis(50)),
        ));
        let next = hc
            .begin_challenge("r2", "t2", "http://o2", "captcha")
            .unwrap();
        assert!(
            hc.take_over(&next.challenge_id, Duration::from_secs(60))
                .is_ok()
        );
    }

    #[test]
    fn endpoint_parsing_and_debug_redaction() {
        let endpoint = Endpoint::parse("http://127.0.0.1:8080/a/b?c=1").unwrap();
        assert_eq!(endpoint.host, "127.0.0.1");
        assert_eq!(endpoint.port, 8080);
        assert_eq!(endpoint.path, "/a/b?c=1");
        let endpoint = Endpoint::parse("http://[::1]:7/x").unwrap();
        assert_eq!(endpoint.host, "::1");
        assert_eq!(endpoint.port, 7);
        assert!(Endpoint::parse("https://example.com/").is_err());
        assert!(Endpoint::parse("http://user:pass@host/").is_err());
        let notifier = WebhookNotifier::new("http://127.0.0.1:1/hook")
            .unwrap()
            .with_key(Arc::new(StreamKey::from_bytes([1u8; 32])));
        let debug = format!("{notifier:?}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(!debug.contains("01010101"), "{debug}");
    }
}
