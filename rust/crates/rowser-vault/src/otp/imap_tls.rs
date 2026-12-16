//! Implicit-TLS (IMAPS) transport for the IMAP OTP source.
//!
//! [`TlsImapTransport`] wraps a [`TcpStream`] in a [`rustls`] client session and
//! implements [`ImapTransport`], so [`ImapClient`](super::imap::ImapClient) runs
//! the same bounded IMAP conversation it runs over plaintext. Certificate
//! verification is always on: production uses the platform/native root store
//! ([`rustls_platform_verifier`]) and hostname verification from the injected
//! [`ServerName`], with no insecure flag. Only the local test fixture may inject
//! a custom root; that constructor is compiled out of production builds.
//!
//! The whole connect (TCP + TLS handshake) shares one timeout, every read stays
//! bounded by the caller ([`ImapTransport`] caps lines and literals), and all IO
//! or TLS failures collapse to closed [`OtpError`] labels: no certificate text,
//! credential, message body or code ever reaches an error or `Debug`. The
//! session sends `close_notify` on an explicit [`TlsImapTransport::shutdown`]
//! and best-effort on drop.
//!
//! Real mailboxes are a human gate (`handoff`): tests use a loopback fixture
//! with a synthetic self-signed certificate and never contact a real server.

use std::fmt;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use super::imap::ImapTransport;
use super::{DEFAULT_OTP_TIMEOUT, OtpError, validate_timeout};

/// Default port of IMAP over implicit TLS (IMAPS).
pub const DEFAULT_IMAPS_PORT: u16 = 993;

/// Largest TLS record chunk read from the socket at once.
const TLS_RECORD_CHUNK: usize = 8 * 1024;

/// IMAP transport over implicit TLS (IMAPS, typically port 993).
pub struct TlsImapTransport {
    stream: TlsConnection,
}

impl TlsImapTransport {
    /// Connects to `host:port` over implicit TLS using the platform root store
    /// and the default OTP timeout.
    pub async fn connect(host: &str, port: u16) -> Result<Self, OtpError> {
        Self::connect_with_timeout(host, port, DEFAULT_OTP_TIMEOUT).await
    }

    /// Connects to `host:port` over implicit TLS; TCP connect and the TLS
    /// handshake share `timeout`. The host is both the connect address and the
    /// verified server name (SNI).
    pub async fn connect_with_timeout(host: &str, port: u16, timeout: Duration) -> Result<Self, OtpError> {
        let config = platform_client_config()?;
        Self::connect_with_config(host, host, port, timeout, config).await
    }

    /// Local fixture only: connects to `connect_host:port` but verifies the
    /// certificate against `server_name` and the injected `roots` instead of
    /// the platform store. Compiled out of production builds.
    #[cfg(test)]
    async fn connect_with_roots(connect_host: &str, server_name: &str, port: u16, timeout: Duration, roots: rustls::RootCertStore) -> Result<Self, OtpError> {
        let config = fixture_client_config(roots)?;
        Self::connect_with_config(connect_host, server_name, port, timeout, config).await
    }

    async fn connect_with_config(connect_host: &str, server_name: &str, port: u16, timeout: Duration, config: Arc<ClientConfig>) -> Result<Self, OtpError> {
        let timeout = validate_timeout(timeout)?;
        let server_name = ServerName::try_from(server_name.to_string()).map_err(|_| OtpError::InvalidConfig("the IMAP TLS server name is invalid"))?;
        tokio::time::timeout(timeout, async {
            let tcp = TcpStream::connect((connect_host, port)).await.map_err(|_| OtpError::Unavailable)?;
            let conn = ClientConnection::new(config, server_name).map_err(|_| OtpError::Unavailable)?;
            let mut stream = TlsConnection { tcp, conn };
            stream.handshake().await?;
            Ok(Self { stream })
        })
        .await
        .map_err(|_| OtpError::Timeout)?
    }

    /// Sends `close_notify`, flushes it and shuts the TCP write side down.
    pub async fn shutdown(&mut self) -> Result<(), OtpError> {
        self.stream.shutdown().await
    }
}

impl fmt::Debug for TlsImapTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TlsImapTransport([tls])")
    }
}

impl Drop for TlsImapTransport {
    fn drop(&mut self) {
        // Best effort in Drop: queue close_notify and push whatever the socket
        // accepts without blocking.
        self.stream.conn.send_close_notify();
        while self.stream.conn.wants_write() {
            match self.stream.conn.write_tls(&mut TcpWriter(&self.stream.tcp)) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }
}

#[async_trait]
impl ImapTransport for TlsImapTransport {
    async fn read_line(&mut self, max_bytes: usize) -> Result<Vec<u8>, OtpError> {
        let mut line = Vec::new();
        loop {
            let mut byte = [0u8; 1];
            if self.stream.read_plain(&mut byte).await? == 0 {
                return Err(OtpError::Unavailable);
            }
            line.push(byte[0]);
            if byte[0] == b'\n' {
                return Ok(line);
            }
            if line.len() >= max_bytes {
                return Err(OtpError::Protocol);
            }
        }
    }

    async fn read_exact(&mut self, len: usize) -> Result<Vec<u8>, OtpError> {
        let mut buffer = vec![0u8; len];
        let mut filled = 0;
        while filled < len {
            let read = self.stream.read_plain(&mut buffer[filled..]).await?;
            if read == 0 {
                return Err(OtpError::Unavailable);
            }
            filled += read;
        }
        Ok(buffer)
    }

    async fn write_all(&mut self, bytes: &[u8]) -> Result<(), OtpError> {
        self.stream.write_plain(bytes).await
    }

    async fn flush(&mut self) -> Result<(), OtpError> {
        self.stream.flush_tls().await
    }
}

/// Client-side TLS session over a non-blocking TCP socket, driven by the tokio
/// readiness API (no blocking IO, no unbounded buffers of our own).
struct TlsConnection {
    tcp: TcpStream,
    conn: ClientConnection,
}

impl TlsConnection {
    async fn handshake(&mut self) -> Result<(), OtpError> {
        while self.conn.is_handshaking() {
            self.flush_tls().await?;
            if !self.conn.is_handshaking() {
                break;
            }
            if !self.conn.wants_read() {
                return Err(OtpError::Unavailable);
            }
            let mut record = [0u8; TLS_RECORD_CHUNK];
            let read = self.read_tcp(&mut record).await?;
            if read == 0 {
                return Err(OtpError::Unavailable);
            }
            self.feed_tls(&record[..read])?;
        }
        // The last handshake flight (client Finished) may still be buffered.
        self.flush_tls().await
    }

    /// Hands a socket chunk to rustls. `read_tls` may consume only part of it
    /// (its deframer buffer is bounded), so the remainder is fed after each
    /// `process_new_packets` drains the buffer: no TLS bytes are ever dropped.
    fn feed_tls(&mut self, mut pending: &[u8]) -> Result<(), OtpError> {
        // `Read for &[u8]` advances `pending` itself, so it always holds the
        // not-yet-consumed remainder.
        while !pending.is_empty() {
            let consumed = self.conn.read_tls(&mut pending).map_err(|_| OtpError::Unavailable)?;
            if consumed == 0 {
                return Err(OtpError::Unavailable);
            }
            self.conn.process_new_packets().map_err(|_| OtpError::Unavailable)?;
        }
        Ok(())
    }

    async fn shutdown(&mut self) -> Result<(), OtpError> {
        self.conn.send_close_notify();
        self.flush_tls().await?;
        self.tcp.shutdown().await.map_err(|_| OtpError::Unavailable)
    }

    async fn read_plain(&mut self, out: &mut [u8]) -> Result<usize, OtpError> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            match self.conn.reader().read(out) {
                Ok(read) => return Ok(read),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return Err(OtpError::Unavailable),
            }
            if !self.conn.wants_read() {
                return Ok(0);
            }
            let mut record = [0u8; TLS_RECORD_CHUNK];
            let read = self.read_tcp(&mut record).await?;
            if read == 0 {
                return Err(OtpError::Unavailable);
            }
            self.feed_tls(&record[..read])?;
        }
    }

    async fn write_plain(&mut self, mut bytes: &[u8]) -> Result<(), OtpError> {
        while !bytes.is_empty() {
            let written = self.conn.writer().write(bytes).map_err(|_| OtpError::Unavailable)?;
            if written == 0 {
                return Err(OtpError::Unavailable);
            }
            bytes = &bytes[written..];
        }
        self.flush_tls().await
    }

    async fn read_tcp(&mut self, out: &mut [u8]) -> Result<usize, OtpError> {
        loop {
            self.tcp.readable().await.map_err(|_| OtpError::Unavailable)?;
            match self.tcp.try_read(out) {
                Ok(read) => return Ok(read),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return Err(OtpError::Unavailable),
            }
        }
    }

    async fn flush_tls(&mut self) -> Result<(), OtpError> {
        while self.conn.wants_write() {
            self.tcp.writable().await.map_err(|_| OtpError::Unavailable)?;
            match self.conn.write_tls(&mut TcpWriter(&self.tcp)) {
                Ok(0) => return Err(OtpError::Unavailable),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return Err(OtpError::Unavailable),
            }
        }
        Ok(())
    }
}

/// `std::io::Write` adapter over the non-blocking tokio socket for rustls.
struct TcpWriter<'a>(&'a TcpStream);

impl io::Write for TcpWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.try_write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Production TLS client config: platform root store plus platform/webpki
/// hostname verification. There is deliberately no insecure variant.
fn platform_client_config() -> Result<Arc<ClientConfig>, OtpError> {
    use rustls_platform_verifier::BuilderVerifierExt;

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| OtpError::Unavailable)?
        .with_platform_verifier()
        .map_err(|_| OtpError::Unavailable)?
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Test-only config trusting exactly `roots` (the fixture certificate).
#[cfg(test)]
fn fixture_client_config(roots: rustls::RootCertStore) -> Result<Arc<ClientConfig>, OtpError> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone()).build().map_err(|_| OtpError::Unavailable)?;
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| OtpError::Unavailable)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};

    use super::{DEFAULT_IMAPS_PORT, TlsImapTransport};
    use crate::otp::imap::{ImapClient, ImapConfig, MAX_IMAP_LINE_BYTES, MAX_IMAP_LITERAL_BYTES};
    use crate::otp::{OtpCredential, OtpError, OtpSecretProvider};
    use crate::secret::SecretValue;

    // Synthetic test PKI for the loopback fixture: a throwaway CA plus a
    // localhost leaf (EC P-256, SAN localhost, valid until 2036). Test material
    // only: it guards nothing and is not a secret.
    const TEST_CA_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIBljCCAT2gAwIBAgIUXvis+e8YhpBUMy4kADa31NmO6nwwCgYIKoZIzj0EAwIw
ITEfMB0GA1UEAwwWUm93c2VyIE9UUCBUTFMgVGVzdCBDQTAeFw0yNjEyMTYxOTIy
NDVaFw0zNjEyMTMxOTIyNDVaMCExHzAdBgNVBAMMFlJvd3NlciBPVFAgVExTIFRl
c3QgQ0EwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAAQvNdub+pT4dfjNmMuEr2RV
srm61Elszhm093t3KcEkaKXtQwwxqI1GqjsmgNmog9Bl/3ozKbHCWUUiQiWrCPAI
o1MwUTAdBgNVHQ4EFgQUACIy16NH+Wbf6EqNFLRs1RsB0VIwHwYDVR0jBBgwFoAU
ACIy16NH+Wbf6EqNFLRs1RsB0VIwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQD
AgNHADBEAiAZ8MILAlMYSTgGe2mV6/EZfHbCg5R4ooKJNGOxSjFYxgIgS2fwb+wr
dBHUg/sAFf0LNJn68S9IJGGRvEii1ak+HLE=
-----END CERTIFICATE-----
";
    const TEST_CERT_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIBxDCCAWqgAwIBAgIUJvt9CA9PspCLzV96xvKdd8nK7yQwCgYIKoZIzj0EAwIw
ITEfMB0GA1UEAwwWUm93c2VyIE9UUCBUTFMgVGVzdCBDQTAeFw0yNjEyMTYxOTIy
NDVaFw0zNjEyMTMxOTIyNDVaMBQxEjAQBgNVBAMMCWxvY2FsaG9zdDBZMBMGByqG
SM49AgEGCCqGSM49AwEHA0IABAKTVqAlwMJAkBSDiVcG9vvZXBifdNJOxUxhmujS
4gDxHlGyhYVFfx+dNZZl6Qd83ibjMaWES/RwimvJVdsB8WOjgYwwgYkwFAYDVR0R
BA0wC4IJbG9jYWxob3N0MAwGA1UdEwEB/wQCMAAwDgYDVR0PAQH/BAQDAgeAMBMG
A1UdJQQMMAoGCCsGAQUFBwMBMB0GA1UdDgQWBBQuvBd8hhJiA999gTkjI025WuUP
+TAfBgNVHSMEGDAWgBQAIjLXo0f5Zt/oSo0UtGzVGwHRUjAKBggqhkjOPQQDAgNI
ADBFAiAW/+x+ZgDWFq4/mu/+C+vk55P3VK57WZarerByO0YnPQIhAL5wNfZ9AmIx
KabiVMovvJ85dV/PFJi5DZsdV5rzE48n
-----END CERTIFICATE-----
";
    const TEST_KEY_PEM: &str = "\
-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg0tSiYAGR/Kp9jukw
YOP7Wad2MzRMTT8QP1tN9erPn66hRANCAAQCk1agJcDCQJAUg4lXBvb72VwYn3TS
TsVMYZro0uIA8R5RsoWFRX8fnTWWZekHfN4m4zGlhEv0cIpryVXbAfFj
-----END PRIVATE KEY-----
";

    const CANARY_PASSWORD: &str = "canary-imap-tls-password";
    const CANARY_CODE: &str = "123456";
    const REF: &str = "vault://test/imap-tls";

    struct CanaryProvider;

    #[async_trait::async_trait]
    impl OtpSecretProvider for CanaryProvider {
        async fn resolve(&self, reference: &str) -> Result<SecretValue, OtpError> {
            if reference == REF { Ok(SecretValue::from(CANARY_PASSWORD)) } else { Err(OtpError::Unavailable) }
        }
    }

    fn fixture_roots() -> RootCertStore {
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from_pem_slice(TEST_CA_PEM.as_bytes()).expect("fixture CA")).expect("fixture root");
        roots
    }

    fn server_config() -> Arc<ServerConfig> {
        let cert = CertificateDer::from_pem_slice(TEST_CERT_PEM.as_bytes()).expect("fixture cert");
        let key = PrivateKeyDer::from_pem_slice(TEST_KEY_PEM.as_bytes()).expect("fixture key");
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("protocol versions")
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .expect("server config");
        Arc::new(config)
    }

    /// Runs a scripted blocking TLS IMAP server on a loopback port (fixture
    /// only). The thread is detached; a script that blocks on a closed client
    /// simply ends.
    fn spawn_server(script: impl FnOnce(&mut StreamOwned<ServerConnection, std::net::TcpStream>) + Send + 'static) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        std::thread::spawn(move || {
            let Ok((socket, _)) = listener.accept() else { return };
            let Ok(conn) = ServerConnection::new(server_config()) else { return };
            script(&mut StreamOwned::new(conn, socket));
        });
        port
    }

    fn send(tls: &mut StreamOwned<ServerConnection, std::net::TcpStream>, bytes: &[u8]) {
        let _ = tls.write_all(bytes);
        let _ = tls.flush();
    }

    fn read_line(tls: &mut StreamOwned<ServerConnection, std::net::TcpStream>) -> String {
        let mut line = Vec::new();
        loop {
            let mut byte = [0u8; 1];
            match tls.read(&mut byte) {
                Ok(1) => {
                    line.push(byte[0]);
                    if byte[0] == b'\n' {
                        return String::from_utf8_lossy(&line).into_owned();
                    }
                }
                _ => return String::from_utf8_lossy(&line).into_owned(),
            }
        }
    }

    fn config(port: u16, timeout: Duration) -> ImapConfig {
        ImapConfig::new("127.0.0.1", port, "agent@example.test", "INBOX", OtpCredential::vault_ref(REF).expect("ref"))
            .expect("config")
            .with_timeout(timeout)
            .expect("timeout")
    }

    #[tokio::test]
    async fn tls_imap_transport_handshakes_and_resolves_the_code() {
        let wire = Arc::new(Mutex::new(Vec::<String>::new()));
        let sni = Arc::new(Mutex::new(None::<String>));
        let recorded = wire.clone();
        let observed_sni = sni.clone();
        let body = format!("Your verification code is {CANARY_CODE}\r\n");
        let port = spawn_server(move |tls| {
            send(tls, b"* OK IMAP4rev1 ready\r\n");
            let replies = [
                "a1 OK LOGIN completed\r\n".to_string(),
                "a2 OK [READ-WRITE] SELECT completed\r\n".to_string(),
                "* SEARCH 7\r\na3 OK SEARCH completed\r\n".to_string(),
                format!("* 1 FETCH (UID 7 BODY[TEXT] {{{}}}\r\n{}\r\n)\r\na4 OK FETCH completed\r\n", body.len(), body),
            ];
            for reply in replies {
                recorded.lock().expect("wire").push(read_line(tls));
                // The handshake is complete once the first command arrived.
                if observed_sni.lock().expect("sni").is_none() {
                    *observed_sni.lock().expect("sni") = tls.conn.server_name().map(str::to_owned);
                }
                send(tls, reply.as_bytes());
            }
        });

        let transport =
            TlsImapTransport::connect_with_roots("127.0.0.1", "localhost", port, Duration::from_secs(5), fixture_roots()).await.expect("tls connect");
        assert!(!format!("{transport:?}").contains(CANARY_PASSWORD));
        let mut client = ImapClient::new(config(port, Duration::from_secs(5)), transport, Arc::new(CanaryProvider)).expect("client");
        let code = client.fetch_code().await.expect("code");
        assert_eq!(code.len(), 6);
        assert_eq!(code.into_secret_value().expose_secret(), CANARY_CODE.as_bytes());

        assert_eq!(sni.lock().expect("sni").as_deref(), Some("localhost"), "SNI carries the verified name");
        let wire = wire.lock().expect("wire").join("");
        assert!(wire.contains(&format!("LOGIN \"agent@example.test\" \"{CANARY_PASSWORD}\"")), "{wire}");
        assert!(wire.contains("SELECT \"INBOX\""), "{wire}");
        assert!(wire.contains("UID SEARCH UNSEEN"), "{wire}");
        assert!(wire.contains("UID FETCH 7 (BODY.PEEK[TEXT])"), "{wire}");
        assert!(!format!("{client:?}").contains(CANARY_PASSWORD));
    }

    #[tokio::test]
    async fn tls_imap_transport_refuses_an_untrusted_certificate() {
        let port = spawn_server(|tls| {
            let _ = tls.read(&mut [0u8; 1]);
        });
        let error = TlsImapTransport::connect_with_roots("127.0.0.1", "localhost", port, Duration::from_secs(5), RootCertStore::empty())
            .await
            .expect_err("untrusted cert must be refused");
        assert_eq!(error, OtpError::Unavailable);
        assert!(!format!("{error} {error:?}").contains(CANARY_PASSWORD));
    }

    #[tokio::test]
    async fn tls_imap_transport_refuses_a_wrong_hostname() {
        let port = spawn_server(|tls| {
            let _ = tls.read(&mut [0u8; 1]);
        });
        let error = TlsImapTransport::connect_with_roots("127.0.0.1", "wrong.invalid", port, Duration::from_secs(5), fixture_roots())
            .await
            .expect_err("hostname mismatch must be refused");
        assert_eq!(error, OtpError::Unavailable);
    }

    #[tokio::test]
    async fn tls_imap_transport_times_out_waiting_for_the_greeting() {
        let port = spawn_server(|tls| {
            // Drives the handshake to completion, then stays silent.
            let _ = tls.read(&mut [0u8; 1]);
        });
        let transport =
            TlsImapTransport::connect_with_roots("127.0.0.1", "localhost", port, Duration::from_secs(5), fixture_roots()).await.expect("tls connect");
        let mut client = ImapClient::new(config(port, Duration::from_millis(500)), transport, Arc::new(CanaryProvider)).expect("client");
        assert_eq!(client.fetch_code().await.expect_err("silent server"), OtpError::Timeout);
    }

    #[tokio::test]
    async fn tls_imap_transport_refuses_an_oversized_line() {
        let port = spawn_server(|tls| {
            send(tls, b"* OK ready\r\n");
            let _ = read_line(tls);
            send(tls, &vec![b'A'; MAX_IMAP_LINE_BYTES + 16]);
        });
        let transport =
            TlsImapTransport::connect_with_roots("127.0.0.1", "localhost", port, Duration::from_secs(5), fixture_roots()).await.expect("tls connect");
        let mut client = ImapClient::new(config(port, Duration::from_secs(5)), transport, Arc::new(CanaryProvider)).expect("client");
        assert_eq!(client.fetch_code().await.expect_err("oversized line"), OtpError::Protocol);
    }

    #[tokio::test]
    async fn tls_imap_transport_refuses_an_oversized_literal() {
        let port = spawn_server(|tls| {
            send(tls, b"* OK ready\r\n");
            let _ = read_line(tls);
            send(tls, b"a1 OK LOGIN completed\r\n");
            let _ = read_line(tls);
            send(tls, b"a2 OK SELECT completed\r\n");
            let _ = read_line(tls);
            send(tls, b"* SEARCH 7\r\na3 OK SEARCH completed\r\n");
            let _ = read_line(tls);
            send(tls, format!("* 1 FETCH (UID 7 BODY[TEXT] {{{}}}\r\n", MAX_IMAP_LITERAL_BYTES + 1).as_bytes());
        });
        let transport =
            TlsImapTransport::connect_with_roots("127.0.0.1", "localhost", port, Duration::from_secs(5), fixture_roots()).await.expect("tls connect");
        let mut client = ImapClient::new(config(port, Duration::from_secs(5)), transport, Arc::new(CanaryProvider)).expect("client");
        assert_eq!(client.fetch_code().await.expect_err("oversized literal"), OtpError::Protocol);
    }

    #[tokio::test]
    async fn tls_imap_transport_validates_the_server_name_offline() {
        assert_eq!(DEFAULT_IMAPS_PORT, 993);
        let error = TlsImapTransport::connect_with_timeout("bad name", DEFAULT_IMAPS_PORT, Duration::from_secs(1)).await.expect_err("invalid server name");
        assert!(matches!(error, OtpError::InvalidConfig(_)), "{error:?}");
    }
}
