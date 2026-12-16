//! IMAP OTP source over a scripted fake transport and a loopback TCP server:
//! no real mailbox, no real credential. Canaries only exist in this test.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

use rowser_vault::{ImapClient, ImapConfig, ImapTransport, OtpCredential, OtpError, OtpSecretProvider, SecretValue, TcpImapTransport};

const CANARY_PASSWORD: &str = "canary-imap-password";
const CANARY_CODE: &str = "123456";
const REF: &str = "vault://test/imap";

struct FakeProvider;

#[async_trait]
impl OtpSecretProvider for FakeProvider {
    async fn resolve(&self, reference: &str) -> Result<SecretValue, OtpError> {
        if reference == REF { Ok(SecretValue::from(CANARY_PASSWORD)) } else { Err(OtpError::Unavailable) }
    }
}

#[derive(Clone)]
enum Step {
    Line(String),
    Literal(Vec<u8>),
    Hang,
}

struct ScriptedTransport {
    script: VecDeque<Step>,
    written: Arc<Mutex<Vec<u8>>>,
}

impl ScriptedTransport {
    fn new(script: Vec<Step>) -> (Self, Arc<Mutex<Vec<u8>>>) {
        let written = Arc::new(Mutex::new(Vec::new()));
        (Self { script: script.into(), written: written.clone() }, written)
    }
}

#[async_trait]
impl ImapTransport for ScriptedTransport {
    async fn read_line(&mut self, _max_bytes: usize) -> Result<Vec<u8>, OtpError> {
        match self.script.pop_front() {
            Some(Step::Line(line)) => Ok(line.into_bytes()),
            Some(Step::Hang) => {
                std::future::pending::<()>().await;
                Err(OtpError::Timeout)
            }
            _ => Err(OtpError::Protocol),
        }
    }

    async fn read_exact(&mut self, len: usize) -> Result<Vec<u8>, OtpError> {
        match self.script.pop_front() {
            Some(Step::Literal(bytes)) if bytes.len() == len => Ok(bytes),
            _ => Err(OtpError::Protocol),
        }
    }

    async fn write_all(&mut self, bytes: &[u8]) -> Result<(), OtpError> {
        self.written.lock().unwrap().extend_from_slice(bytes);
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), OtpError> {
        Ok(())
    }
}

fn config() -> ImapConfig {
    ImapConfig::new("127.0.0.1", 143, "agent@example.test", "INBOX", OtpCredential::vault_ref(REF).unwrap()).unwrap()
}

fn success_script(body: &[u8]) -> Vec<Step> {
    vec![
        Step::Line("* OK IMAP4rev1 ready\r\n".into()),
        Step::Line("a1 OK LOGIN completed\r\n".into()),
        Step::Line("a2 OK [READ-WRITE] SELECT completed\r\n".into()),
        Step::Line("* SEARCH 7\r\n".into()),
        Step::Line("a3 OK SEARCH completed\r\n".into()),
        Step::Line(format!("* 1 FETCH (UID 7 BODY[TEXT] {{{}}}\r\n", body.len())),
        Step::Literal(body.to_vec()),
        Step::Line(")\r\n".into()),
        Step::Line("a4 OK FETCH completed\r\n".into()),
    ]
}

fn new_client(script: Vec<Step>, timeout: Duration) -> ImapClient {
    let (transport, _written) = ScriptedTransport::new(script);
    let config = config().with_timeout(timeout).unwrap();
    ImapClient::new(config, transport, Arc::new(FakeProvider)).unwrap()
}

fn assert_no_canary(shown: &str) {
    assert!(!shown.contains(CANARY_PASSWORD), "{shown}");
    assert!(!shown.contains(CANARY_CODE), "{shown}");
}

#[tokio::test]
async fn otp_imap_fake_transport_resolves_the_newest_unseen_code() {
    let body = format!("Your verification code is {CANARY_CODE}\r\n");
    let (transport, written) = ScriptedTransport::new(success_script(body.as_bytes()));
    let mut client = ImapClient::new(config(), transport, Arc::new(FakeProvider)).unwrap();
    let code = client.fetch_code().await.unwrap();
    assert_eq!(code.len(), 6);
    assert_eq!(format!("{code:?}"), "OtpCode([redacted])");
    let wire = String::from_utf8_lossy(&written.lock().unwrap()).into_owned();
    // The credential goes on the wire (that is IMAP) and nowhere else.
    assert!(wire.contains(&format!("LOGIN \"agent@example.test\" \"{CANARY_PASSWORD}\"")), "{wire}");
    assert!(wire.contains("UID SEARCH UNSEEN"), "{wire}");
    assert!(wire.contains("UID FETCH 7 (BODY.PEEK[TEXT])"), "{wire}");
    let debug = format!("{client:?}");
    assert_no_canary(&debug);
}

#[tokio::test]
async fn otp_imap_login_refusal_is_auth_refused() {
    let script = vec![Step::Line("* OK ready\r\n".into()), Step::Line("a1 NO authentication failed\r\n".into())];
    let mut client = new_client(script, Duration::from_secs(2));
    let error = client.fetch_code().await.unwrap_err();
    assert_eq!(error, OtpError::AuthRefused);
    assert_no_canary(&format!("{error} {error:?}"));
}

#[tokio::test]
async fn otp_imap_without_a_code_is_not_found() {
    let script = vec![
        Step::Line("* OK ready\r\n".into()),
        Step::Line("a1 OK LOGIN completed\r\n".into()),
        Step::Line("a2 OK SELECT completed\r\n".into()),
        Step::Line("* SEARCH\r\n".into()),
        Step::Line("a3 OK SEARCH completed\r\n".into()),
    ];
    let mut client = new_client(script, Duration::from_secs(2));
    assert_eq!(client.fetch_code().await.unwrap_err(), OtpError::NotFound);
}

#[tokio::test(start_paused = true)]
async fn otp_imap_hanging_server_times_out() {
    let script = vec![Step::Line("* OK ready\r\n".into()), Step::Hang];
    let mut client = new_client(script, Duration::from_secs(30));
    let started = tokio::time::Instant::now();
    assert_eq!(client.fetch_code().await.unwrap_err(), OtpError::Timeout);
    assert!(started.elapsed() >= Duration::from_secs(30));
    assert!(started.elapsed() < Duration::from_secs(31));
}

#[tokio::test]
async fn otp_imap_malformed_greeting_and_oversized_literal_are_protocol() {
    let mut client = new_client(vec![Step::Line("garbage\r\n".into())], Duration::from_secs(2));
    assert_eq!(client.fetch_code().await.unwrap_err(), OtpError::Protocol);

    let script = vec![
        Step::Line("* OK ready\r\n".into()),
        Step::Line("a1 OK LOGIN completed\r\n".into()),
        Step::Line("a2 OK SELECT completed\r\n".into()),
        Step::Line("* SEARCH 7\r\n".into()),
        Step::Line("a3 OK SEARCH completed\r\n".into()),
        Step::Line(format!("* 1 FETCH (UID 7 BODY[TEXT] {{{}}}\r\n", rowser_vault::otp::imap::MAX_IMAP_LITERAL_BYTES + 1)),
    ];
    let mut client = new_client(script, Duration::from_secs(2));
    assert_eq!(client.fetch_code().await.unwrap_err(), OtpError::Protocol);
}

#[tokio::test]
async fn otp_imap_tcp_loopback_transport_round_trip() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let received = Arc::new(Mutex::new(Vec::new()));
    let recorded = received.clone();
    let body = format!("Your code: {CANARY_CODE}\r\n");
    let body_for_server = body.clone();
    let server = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let (read, mut write) = socket.into_split();
        let mut reader = BufReader::new(read);
        write.write_all(b"* OK IMAP4rev1 ready\r\n").await.unwrap();
        let replies = [
            "a1 OK LOGIN completed\r\n".to_string(),
            "a2 OK SELECT completed\r\n".to_string(),
            "* SEARCH 9\r\na3 OK SEARCH completed\r\n".to_string(),
            format!("* 1 FETCH (UID 9 BODY[TEXT] {{{}}}\r\n{}\r\n)\r\na4 OK FETCH completed\r\n", body_for_server.len(), body_for_server),
        ];
        for reply in replies {
            let mut line = Vec::new();
            reader.read_until(b'\n', &mut line).await.unwrap();
            recorded.lock().unwrap().extend_from_slice(&line);
            write.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    let transport = TcpImapTransport::connect("127.0.0.1", port).await.unwrap();
    let config = ImapConfig::new("127.0.0.1", port, "agent@example.test", "INBOX", OtpCredential::vault_ref(REF).unwrap())
        .unwrap()
        .with_timeout(Duration::from_secs(5))
        .unwrap();
    let mut client = ImapClient::new(config, transport, Arc::new(FakeProvider)).unwrap();
    let code = client.fetch_code().await.unwrap();
    assert_eq!(code.len(), 6);
    server.await.unwrap();
    let wire = String::from_utf8_lossy(&received.lock().unwrap()).into_owned();
    assert!(wire.contains(CANARY_PASSWORD), "{wire}");
    assert!(!format!("{client:?}").contains(CANARY_PASSWORD));
}
