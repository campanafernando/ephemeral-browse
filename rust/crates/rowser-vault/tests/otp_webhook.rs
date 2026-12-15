//! Loopback proof for the webhook OTP source: fake HTTP server, fake secret
//! provider, no real mailbox or credential. Canaries only exist in this test.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use rowser_vault::{OtpCredential, OtpError, OtpRetry, OtpSecretProvider, SecretValue, WebhookAuth, WebhookClient, WebhookConfig};

const CANARY_TOKEN: &str = "canary-webhook-token";
const CANARY_CODE: &str = "123456";
const REF: &str = "vault://test/webhook";

struct FakeProvider;

#[async_trait]
impl OtpSecretProvider for FakeProvider {
    async fn resolve(&self, reference: &str) -> Result<SecretValue, OtpError> {
        if reference == REF { Ok(SecretValue::from(CANARY_TOKEN)) } else { Err(OtpError::Unavailable) }
    }
}

enum Reply {
    Http { status: u16, body: String },
    Delay { delay: Duration, status: u16, body: String },
}

struct FakeWebhook {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl FakeWebhook {
    async fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let task = tokio::spawn(async move {
            let mut index = 0usize;
            loop {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 1024];
                while let Ok(read) = stream.read(&mut chunk).await {
                    if read == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&chunk[..read]);
                    if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                    if buffer.len() > 64 * 1024 {
                        break;
                    }
                }
                recorded.lock().unwrap().push(String::from_utf8_lossy(&buffer).into_owned());
                let reply = replies.get(index).or_else(|| replies.last());
                index += 1;
                match reply {
                    Some(Reply::Http { status, body }) => {
                        let _ = write_response(&mut stream, *status, body).await;
                    }
                    Some(Reply::Delay { delay, status, body }) => {
                        tokio::time::sleep(*delay).await;
                        let _ = write_response(&mut stream, *status, body).await;
                    }
                    None => {}
                }
            }
        });
        Self { url, requests, task }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for FakeWebhook {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn write_response(stream: &mut tokio::net::TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        401 => "Unauthorized",
        403 => "Forbidden",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        _ => "Status",
    };
    let response = format!("HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}

fn new_client(url: &str, retry: OtpRetry, timeout: Duration, auth: WebhookAuth) -> WebhookClient {
    let config = WebhookConfig::new(url, OtpCredential::vault_ref(REF).unwrap()).unwrap().with_timeout(timeout).unwrap().with_retry(retry).with_auth(auth);
    WebhookClient::new(config, Arc::new(FakeProvider)).unwrap()
}

fn assert_no_canary(shown: &str) {
    assert!(!shown.contains(CANARY_TOKEN), "{shown}");
    assert!(!shown.contains(CANARY_CODE), "{shown}");
}

#[tokio::test]
async fn otp_webhook_success_extracts_the_code_without_leaking_the_canary() {
    let server = FakeWebhook::start(vec![Reply::Http { status: 200, body: format!(r#"{{"code":"{CANARY_CODE}"}}"#) }]).await;
    let mut client = new_client(&server.url, OtpRetry::default(), Duration::from_secs(2), WebhookAuth::Bearer);
    let code = client.fetch_code().await.unwrap();
    assert_eq!(code.len(), 6);
    assert_eq!(format!("{code:?}"), "OtpCode([redacted])");
    let debug = format!("{client:?}");
    assert_no_canary(&debug);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let request = requests[0].to_lowercase();
    assert!(request.starts_with("get / http/1.1"), "{request}");
    assert!(request.contains(&format!("authorization: bearer {}", CANARY_TOKEN.to_lowercase())), "{request}");
}

#[tokio::test]
async fn otp_webhook_basic_auth_encodes_user_and_secret() {
    let server = FakeWebhook::start(vec![Reply::Http { status: 200, body: format!(r#"{{"otp":"{CANARY_CODE}"}}"#) }]).await;
    let mut client = new_client(&server.url, OtpRetry::default(), Duration::from_secs(2), WebhookAuth::basic("agent").unwrap());
    assert!(client.fetch_code().await.is_ok());
    let request = server.requests().remove(0);
    // base64("agent:canary-webhook-token")
    assert!(request.to_lowercase().contains("authorization: basic"), "{request}");
    assert!(request.contains("YWdlbnQ6Y2FuYXJ5LXdlYmhvb2stdG9rZW4="), "{request}");
    assert_no_canary(&format!("{client:?}"));
}

#[tokio::test]
async fn otp_webhook_timeout_is_a_timeout() {
    let server = FakeWebhook::start(vec![Reply::Delay { delay: Duration::from_secs(2), status: 200, body: "{}".into() }]).await;
    let mut client =
        new_client(&server.url, OtpRetry::new(1, Duration::from_millis(1), Duration::from_millis(1)).unwrap(), Duration::from_millis(100), WebhookAuth::Bearer);
    let started = Instant::now();
    let error = client.fetch_code().await.unwrap_err();
    assert_eq!(error, OtpError::Timeout);
    assert!(started.elapsed() < Duration::from_secs(1), "timeout must be bounded");
    assert_no_canary(&format!("{error} {error:?}"));
}

#[tokio::test]
async fn otp_webhook_401_and_403_are_auth_refused() {
    for status in [401u16, 403] {
        let server = FakeWebhook::start(vec![Reply::Http { status, body: "{}".into() }]).await;
        let mut client = new_client(&server.url, OtpRetry::default(), Duration::from_secs(2), WebhookAuth::Bearer);
        let error = client.fetch_code().await.unwrap_err();
        assert_eq!(error, OtpError::AuthRefused, "status {status}");
        assert_no_canary(&format!("{error} {error:?}"));
    }
}

#[tokio::test]
async fn otp_webhook_retries_5xx_then_succeeds_and_exhausts_429() {
    let server =
        FakeWebhook::start(vec![Reply::Http { status: 500, body: "{}".into() }, Reply::Http { status: 200, body: format!(r#"{{"code":"{CANARY_CODE}"}}"#) }])
            .await;
    let retry = OtpRetry::new(2, Duration::from_millis(20), Duration::from_millis(50)).unwrap();
    let mut client = new_client(&server.url, retry, Duration::from_secs(2), WebhookAuth::Bearer);
    let started = Instant::now();
    assert!(client.fetch_code().await.is_ok());
    assert!(started.elapsed() >= Duration::from_millis(20), "backoff must be waited out");
    assert_eq!(server.requests().len(), 2);

    let server = FakeWebhook::start(vec![Reply::Http { status: 429, body: "{}".into() }]).await;
    let retry = OtpRetry::new(2, Duration::from_millis(1), Duration::from_millis(2)).unwrap();
    let mut client = new_client(&server.url, retry, Duration::from_secs(2), WebhookAuth::Bearer);
    assert_eq!(client.fetch_code().await.unwrap_err(), OtpError::Unavailable);
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn otp_webhook_malformed_missing_and_ambiguous_answers_are_typed() {
    let cases = [
        (r#"not json"#.to_string(), OtpError::Malformed("the OTP answer is not JSON")),
        (r#"{"other":"123456"}"#.to_string(), OtpError::NotFound),
        (format!(r#"{{"code":"{CANARY_CODE}","otp":"654321"}}"#), OtpError::Malformed("the OTP answer has more than one candidate code")),
    ];
    for (body, expected) in cases {
        let server = FakeWebhook::start(vec![Reply::Http { status: 200, body }]).await;
        let mut client = new_client(&server.url, OtpRetry::default(), Duration::from_secs(2), WebhookAuth::Bearer);
        let error = client.fetch_code().await.unwrap_err();
        assert_eq!(error, expected);
        assert_no_canary(&format!("{error} {error:?}"));
    }
}
