//! Minimal IMAP OTP source.
//!
//! The protocol exchange is a short, bounded conversation: greeting → `LOGIN`
//! (username plus the [`SecretValue`] password, only on the wire) →
//! `SELECT` mailbox → `UID SEARCH UNSEEN` → `UID FETCH ... BODY.PEEK[TEXT]` for
//! the newest messages → strict 6–8 digit extraction. Every read is capped
//! ([`MAX_IMAP_LINE_BYTES`], [`MAX_IMAP_LITERAL_BYTES`]) and the whole exchange
//! runs under one timeout.
//!
//! IO goes through the injected [`ImapTransport`] trait: tests script fakes or
//! a loopback TCP server, and [`TlsImapTransport`](super::imap_tls::TlsImapTransport)
//! (implicit TLS, IMAPS 993) plugs in through [`ImapClient::connect_tls`].
//! [`TcpImapTransport`] is deliberately **plaintext TCP**, for loopback and
//! explicitly local servers only: there is no silent fallback to it. Credentials,
//! message bodies and codes never reach an error or `Debug`; `LOGIN` lines are
//! zeroized after being written.
//!
//! The real mailbox is a human gate (`handoff`): no test or caller here
//! contacts a real server, and the credential comes from a `vault://` ref (or
//! an inline [`SecretValue`]) through the same provider seam as the webhook.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use zeroize::Zeroizing;

use super::{DEFAULT_OTP_TIMEOUT, OtpCode, OtpCredential, OtpError, OtpSecretProvider, extract_code_from_text, validate_timeout};
use crate::secret::SecretValue;

/// Largest accepted protocol line.
pub const MAX_IMAP_LINE_BYTES: usize = 8 * 1024;
/// Largest accepted FETCH literal (message body).
pub const MAX_IMAP_LITERAL_BYTES: usize = 64 * 1024;

const MAX_RESPONSE_LINES: usize = 64;
const MAX_SEARCH_UIDS: usize = 1000;
const MAX_TAG: u32 = 999;
const MAX_IMAP_STRING: usize = 1024;
const MAX_HOST_LEN: usize = 253;
const MAX_USERNAME_LEN: usize = 256;
const MAX_MAILBOX_LEN: usize = 128;
const MAX_MESSAGES: usize = 20;

/// Async byte transport for the IMAP client. Implementations own their IO
/// errors: they must return [`OtpError`] labels and never echo credentials,
/// bodies or codes.
#[async_trait]
pub trait ImapTransport: Send {
    /// Reads one line (up to and including `\n`), refusing more than
    /// `max_bytes`.
    async fn read_line(&mut self, max_bytes: usize) -> Result<Vec<u8>, OtpError>;
    /// Reads exactly `len` literal bytes.
    async fn read_exact(&mut self, len: usize) -> Result<Vec<u8>, OtpError>;
    /// Writes raw bytes (may contain a credential: never log them).
    async fn write_all(&mut self, bytes: &[u8]) -> Result<(), OtpError>;
    /// Flushes buffered writes.
    async fn flush(&mut self) -> Result<(), OtpError>;
}

/// Plaintext TCP transport. For real IMAP over implicit TLS (993) the caller
/// injects a TLS-capable [`ImapTransport`] instead; this one exists for
/// loopback tests and explicitly local servers.
pub struct TcpImapTransport {
    reader: BufReader<tokio::net::tcp::OwnedReadHalf>,
    writer: tokio::net::tcp::OwnedWriteHalf,
}

impl TcpImapTransport {
    /// Connects to `host:port` over plain TCP (no TLS).
    pub async fn connect(host: &str, port: u16) -> Result<Self, OtpError> {
        let stream = TcpStream::connect((host, port)).await.map_err(|_| OtpError::Unavailable)?;
        let (read, write) = stream.into_split();
        Ok(Self { reader: BufReader::new(read), writer: write })
    }
}

#[async_trait]
impl ImapTransport for TcpImapTransport {
    async fn read_line(&mut self, max_bytes: usize) -> Result<Vec<u8>, OtpError> {
        let mut line = Vec::new();
        loop {
            let byte = self.reader.read_u8().await.map_err(|_| OtpError::Unavailable)?;
            line.push(byte);
            if byte == b'\n' {
                return Ok(line);
            }
            if line.len() >= max_bytes {
                return Err(OtpError::Protocol);
            }
        }
    }

    async fn read_exact(&mut self, len: usize) -> Result<Vec<u8>, OtpError> {
        let mut buffer = vec![0u8; len];
        self.reader.read_exact(&mut buffer).await.map_err(|_| OtpError::Unavailable)?;
        Ok(buffer)
    }

    async fn write_all(&mut self, bytes: &[u8]) -> Result<(), OtpError> {
        self.writer.write_all(bytes).await.map_err(|_| OtpError::Unavailable)
    }

    async fn flush(&mut self) -> Result<(), OtpError> {
        self.writer.flush().await.map_err(|_| OtpError::Unavailable)
    }
}

/// IMAP source configuration. Credential and identity are held privately;
/// `Debug` prints only connection knobs.
pub struct ImapConfig {
    host: String,
    port: u16,
    username: String,
    mailbox: String,
    credential: OtpCredential,
    timeout: Duration,
    max_messages: usize,
}

impl ImapConfig {
    /// Validates the connection values. `credential` is a `vault://` ref or an
    /// inline secret; nothing is logged.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        username: impl Into<String>,
        mailbox: impl Into<String>,
        credential: OtpCredential,
    ) -> Result<Self, OtpError> {
        let host = host.into();
        if host.is_empty() || host.len() > MAX_HOST_LEN || host.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
            return Err(OtpError::InvalidConfig("the IMAP host is invalid"));
        }
        if port == 0 {
            return Err(OtpError::InvalidConfig("the IMAP port must be nonzero"));
        }
        let username = username.into();
        if username.is_empty() || username.len() > MAX_USERNAME_LEN || username.chars().any(char::is_control) {
            return Err(OtpError::InvalidConfig("the IMAP username is invalid"));
        }
        let mailbox = mailbox.into();
        if mailbox.is_empty() || mailbox.len() > MAX_MAILBOX_LEN || mailbox.chars().any(char::is_control) {
            return Err(OtpError::InvalidConfig("the IMAP mailbox is invalid"));
        }
        Ok(Self { host, port, username, mailbox, credential, timeout: DEFAULT_OTP_TIMEOUT, max_messages: 3 })
    }

    /// Overrides the whole-exchange timeout (1 ms..=120 s).
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, OtpError> {
        self.timeout = validate_timeout(timeout)?;
        Ok(self)
    }

    /// Caps how many of the newest unseen messages are fetched (1..=20).
    pub fn with_max_messages(mut self, max_messages: usize) -> Result<Self, OtpError> {
        if max_messages == 0 || max_messages > MAX_MESSAGES {
            return Err(OtpError::InvalidConfig("the IMAP message cap must be between 1 and 20"));
        }
        self.max_messages = max_messages;
        Ok(self)
    }

    /// Server host.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Server port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Whole-exchange timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Newest-messages cap.
    pub fn max_messages(&self) -> usize {
        self.max_messages
    }
}

impl fmt::Debug for ImapConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &"[redacted]")
            .field("mailbox", &"[redacted]")
            .field("credential", &self.credential)
            .field("timeout", &self.timeout)
            .field("max_messages", &self.max_messages)
            .finish()
    }
}

/// A minimal IMAP OTP client over an injected transport.
pub struct ImapClient {
    config: ImapConfig,
    transport: Box<dyn ImapTransport>,
    provider: Arc<dyn OtpSecretProvider>,
    tag_counter: u32,
}

impl ImapClient {
    /// Builds a client from a validated config, an injected transport and the
    /// credential provider.
    pub fn new(config: ImapConfig, transport: impl ImapTransport + 'static, provider: Arc<dyn OtpSecretProvider>) -> Result<Self, OtpError> {
        Ok(Self { config, transport: Box::new(transport), provider, tag_counter: 0 })
    }

    /// Connects to `config.host():config.port()` over implicit TLS (IMAPS; the
    /// usual port is [`DEFAULT_IMAPS_PORT`](super::imap_tls::DEFAULT_IMAPS_PORT))
    /// with platform certificate verification, then builds the client. TCP
    /// connect and TLS handshake share the config timeout; there is no insecure
    /// mode and no plaintext fallback.
    pub async fn connect_tls(config: ImapConfig, provider: Arc<dyn OtpSecretProvider>) -> Result<Self, OtpError> {
        let transport = super::imap_tls::TlsImapTransport::connect_with_timeout(config.host(), config.port(), config.timeout()).await?;
        Self::new(config, transport, provider)
    }

    /// Runs the bounded IMAP conversation and returns one fresh code. The
    /// credential is resolved first and never returned.
    pub async fn fetch_code(&mut self) -> Result<OtpCode, OtpError> {
        let credential = self.config.credential.resolve(self.provider.as_ref()).await?;
        let timeout = self.config.timeout;
        tokio::time::timeout(timeout, self.fetch_code_inner(&credential)).await.map_err(|_| OtpError::Timeout)?
    }

    async fn fetch_code_inner(&mut self, credential: &SecretValue) -> Result<OtpCode, OtpError> {
        // Tags only need to be unique within one exchange (commands are serial).
        self.tag_counter = 0;
        self.expect_greeting().await?;
        self.login(credential).await?;
        self.select_mailbox().await?;
        let uids = self.search_unseen().await?;
        let newest_first: Vec<u32> = uids.iter().rev().take(self.config.max_messages).copied().collect();
        if newest_first.is_empty() {
            return Err(OtpError::NotFound);
        }
        let mut remembered: Option<OtpError> = None;
        for uid in newest_first {
            let body = self.fetch_text(uid).await?;
            match extract_code_from_text(&body) {
                Ok(code) => return Ok(code),
                Err(OtpError::NotFound) => {}
                Err(error) => {
                    remembered.get_or_insert(error);
                }
            }
        }
        Err(remembered.unwrap_or(OtpError::NotFound))
    }

    async fn read_line_text(&mut self) -> Result<String, OtpError> {
        let raw = self.transport.read_line(MAX_IMAP_LINE_BYTES).await?;
        if raw.len() > MAX_IMAP_LINE_BYTES {
            return Err(OtpError::Protocol);
        }
        Ok(String::from_utf8_lossy(&raw).trim_end_matches(['\r', '\n']).to_string())
    }

    fn next_tag(&mut self) -> String {
        self.tag_counter = if self.tag_counter >= MAX_TAG { 1 } else { self.tag_counter + 1 };
        format!("a{}", self.tag_counter)
    }

    async fn send_command(&mut self, name: &str, args: &str) -> Result<String, OtpError> {
        let tag = self.next_tag();
        let line = if args.is_empty() { format!("{tag} {name}\r\n") } else { format!("{tag} {name} {args}\r\n") };
        self.transport.write_all(line.as_bytes()).await?;
        self.transport.flush().await?;
        Ok(tag)
    }

    async fn read_tagged(&mut self, tag: &str, refusal: OtpError) -> Result<Vec<String>, OtpError> {
        let mut untagged = Vec::new();
        for _ in 0..MAX_RESPONSE_LINES {
            let line = self.read_line_text().await?;
            if let Some(rest) = line.strip_prefix(tag).and_then(|rest| rest.strip_prefix(' ')) {
                let upper = rest.to_ascii_uppercase();
                if upper.starts_with("OK") {
                    return Ok(untagged);
                }
                if upper.starts_with("NO") || upper.starts_with("BAD") {
                    return Err(refusal);
                }
                return Err(OtpError::Protocol);
            }
            if line.starts_with("* BYE") {
                return Err(OtpError::Unavailable);
            }
            untagged.push(line);
        }
        Err(OtpError::Protocol)
    }

    async fn expect_greeting(&mut self) -> Result<(), OtpError> {
        let line = self.read_line_text().await?;
        if line.starts_with("* OK") || line.starts_with("* PREAUTH") {
            Ok(())
        } else if line.starts_with("* BYE") {
            Err(OtpError::Unavailable)
        } else {
            Err(OtpError::Protocol)
        }
    }

    async fn login(&mut self, credential: &SecretValue) -> Result<(), OtpError> {
        let tag = self.next_tag();
        let user = quote_imap(self.config.username.as_bytes())?;
        let password = quote_imap(credential.expose_secret())?;
        // The only line carrying a credential: zeroized right after the write.
        let line = Zeroizing::new(format!("{tag} LOGIN {} {}\r\n", user.as_str(), password.as_str()));
        self.transport.write_all(line.as_bytes()).await?;
        self.transport.flush().await?;
        self.read_tagged(&tag, OtpError::AuthRefused).await.map(|_| ())
    }

    async fn select_mailbox(&mut self) -> Result<(), OtpError> {
        let mailbox = quote_imap(self.config.mailbox.as_bytes())?;
        let tag = self.send_command("SELECT", mailbox.as_str()).await?;
        self.read_tagged(&tag, OtpError::Protocol).await.map(|_| ())
    }

    async fn search_unseen(&mut self) -> Result<Vec<u32>, OtpError> {
        let tag = self.send_command("UID SEARCH UNSEEN", "").await?;
        let untagged = self.read_tagged(&tag, OtpError::Protocol).await?;
        let mut uids = Vec::new();
        for line in untagged {
            if let Some(rest) = line.strip_prefix("* SEARCH") {
                for token in rest.split_whitespace() {
                    if let Ok(uid) = token.parse::<u32>()
                        && uid > 0
                        && uids.len() < MAX_SEARCH_UIDS
                    {
                        uids.push(uid);
                    }
                }
            }
        }
        Ok(uids)
    }

    async fn fetch_text(&mut self, uid: u32) -> Result<Vec<u8>, OtpError> {
        let tag = self.send_command("UID FETCH", &format!("{uid} (BODY.PEEK[TEXT])")).await?;
        let tagged = format!("{tag} ");
        let mut literal: Option<Vec<u8>> = None;
        for _ in 0..MAX_RESPONSE_LINES {
            let line = self.read_line_text().await?;
            if let Some(rest) = line.strip_prefix(tagged.as_str()) {
                if rest.to_ascii_uppercase().starts_with("OK") {
                    return literal.ok_or(OtpError::Protocol);
                }
                return Err(OtpError::Protocol);
            }
            if let Some(size) = literal_size(&line) {
                if literal.is_some() || size > MAX_IMAP_LITERAL_BYTES {
                    return Err(OtpError::Protocol);
                }
                literal = Some(self.transport.read_exact(size).await?);
            }
        }
        Err(OtpError::Protocol)
    }
}

impl fmt::Debug for ImapClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapClient").field("config", &self.config).field("transport", &"[injected]").field("provider", &"[redacted]").finish()
    }
}

/// Quotes a string for the IMAP wire (UTF-8 only, `"`/`\` escaped, no CR/LF/NUL).
/// The result is zeroizing because it may hold a credential.
fn quote_imap(raw: &[u8]) -> Result<Zeroizing<String>, OtpError> {
    if raw.is_empty() || raw.len() > MAX_IMAP_STRING {
        return Err(OtpError::InvalidConfig("the IMAP string is empty or too long"));
    }
    let text = std::str::from_utf8(raw).map_err(|_| OtpError::InvalidConfig("the IMAP string is not valid UTF-8"))?;
    if text.chars().any(|ch| matches!(ch, '\r' | '\n' | '\0')) {
        return Err(OtpError::InvalidConfig("the IMAP string has an unsafe character"));
    }
    let mut out = Zeroizing::new(String::with_capacity(text.len() + 2));
    out.push('"');
    for ch in text.chars() {
        if matches!(ch, '"' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    Ok(out)
}

/// Trailing `{N}` of an untagged FETCH line, if any.
fn literal_size(line: &str) -> Option<usize> {
    let line = line.trim_end();
    let open = line.rfind('{')?;
    line[open + 1..].strip_suffix('}')?.parse::<usize>().ok()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{ImapConfig, literal_size, quote_imap};
    use crate::otp::{OtpCredential, OtpError};
    use crate::secret::SecretValue;

    #[test]
    fn otp_imap_strings_are_quoted_and_never_echoed() {
        assert_eq!(quote_imap(b"user").unwrap().as_str(), "\"user\"");
        assert_eq!(quote_imap(b"pa\"ss\\word").unwrap().as_str(), "\"pa\\\"ss\\\\word\"");
        for bad in [&b""[..], b"a\r\nb", b"a\0b", b"\xff\xfe"] {
            let error = quote_imap(bad).unwrap_err();
            assert!(matches!(error, OtpError::InvalidConfig(_)));
            assert!(!format!("{error} {error:?}").contains("a\\r"));
        }
        assert_eq!(literal_size("* 1 FETCH (UID 7 BODY[TEXT] {53}"), Some(53));
        assert_eq!(literal_size("* 1 FETCH (UID 7 BODY[TEXT] {not-a-size}"), None);
        assert_eq!(literal_size("* OK done"), None);
    }

    #[test]
    fn otp_imap_config_validates_and_debugs_without_identity() {
        let credential = OtpCredential::vault_ref("vault://browser/mail/imap").unwrap();
        let config = ImapConfig::new("127.0.0.1", 143, "canary-user", "INBOX", credential).unwrap();
        assert_eq!(config.host(), "127.0.0.1");
        assert_eq!(config.port(), 143);
        assert_eq!(config.timeout(), super::DEFAULT_OTP_TIMEOUT);
        let debug = format!("{config:?}");
        assert!(!debug.contains("canary-user") && !debug.contains("vault://"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");

        let credential = OtpCredential::value(SecretValue::from("canary-password")).unwrap();
        assert!(ImapConfig::new("", 143, "u", "INBOX", credential).is_err());
        let credential = OtpCredential::value(SecretValue::from("canary-password")).unwrap();
        assert!(ImapConfig::new("host", 0, "u", "INBOX", credential).is_err());
        let credential = OtpCredential::value(SecretValue::from("canary-password")).unwrap();
        assert!(ImapConfig::new("host", 143, "u\nser", "INBOX", credential).is_err());
        let credential = OtpCredential::value(SecretValue::from("canary-password")).unwrap();
        let config = ImapConfig::new("host", 143, "user", "INBOX", credential).unwrap();
        assert!(config.with_timeout(Duration::ZERO).is_err());
        let credential = OtpCredential::value(SecretValue::from("canary-password")).unwrap();
        let config = ImapConfig::new("host", 143, "user", "INBOX", credential).unwrap();
        assert!(config.with_max_messages(0).is_err());
        let credential = OtpCredential::value(SecretValue::from("canary-password")).unwrap();
        let config = ImapConfig::new("host", 143, "user", "INBOX", credential).unwrap();
        assert!(config.with_max_messages(super::MAX_MESSAGES + 1).is_err());
    }
}
