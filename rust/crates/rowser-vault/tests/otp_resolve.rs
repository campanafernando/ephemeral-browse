//! OTP→Flare coordination over fake sources: a successful OTP never opens the
//! Flare hook, a failed one opens it exactly once with a closed reason, codes
//! are single-use and the total deadline bounds every source. No real mailbox,
//! no real credential; canaries only exist in this test.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use rowser_vault::{
    FlareReason, ImapClient, ImapConfig, ImapTransport, OtpCredential, OtpError, OtpResolution, OtpResolver, OtpSecretProvider, OtpSource, OtpUseCache,
    SecretValue,
};

const CANARY_PASSWORD: &str = "canary-resolve-password";
const CANARY_CODE: &str = "424242";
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
    Fail(OtpError),
    Hang,
}

struct RepeatingTransport {
    script: Vec<Step>,
    cursor: usize,
}

impl RepeatingTransport {
    fn next_step(&mut self) -> Step {
        if self.script.is_empty() {
            return Step::Fail(OtpError::Protocol);
        }
        let step = self.script[self.cursor % self.script.len()].clone();
        self.cursor = (self.cursor + 1) % self.script.len();
        step
    }
}

#[async_trait]
impl ImapTransport for RepeatingTransport {
    async fn read_line(&mut self, _max_bytes: usize) -> Result<Vec<u8>, OtpError> {
        match self.next_step() {
            Step::Line(line) => Ok(line.into_bytes()),
            Step::Fail(error) => Err(error),
            Step::Hang => {
                std::future::pending::<()>().await;
                Err(OtpError::Timeout)
            }
            _ => Err(OtpError::Protocol),
        }
    }

    async fn read_exact(&mut self, len: usize) -> Result<Vec<u8>, OtpError> {
        match self.next_step() {
            Step::Literal(bytes) if bytes.len() == len => Ok(bytes),
            _ => Err(OtpError::Protocol),
        }
    }

    async fn write_all(&mut self, _bytes: &[u8]) -> Result<(), OtpError> {
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), OtpError> {
        Ok(())
    }
}

fn success_script() -> Vec<Step> {
    let body = format!("Your code: {CANARY_CODE}\r\n");
    vec![
        Step::Line("* OK ready\r\n".into()),
        Step::Line("a1 OK LOGIN completed\r\n".into()),
        Step::Line("a2 OK SELECT completed\r\n".into()),
        Step::Line("* SEARCH 5\r\n".into()),
        Step::Line("a3 OK SEARCH completed\r\n".into()),
        Step::Line(format!("* 1 FETCH (UID 5 BODY[TEXT] {{{}}}\r\n", body.len())),
        Step::Literal(body.into_bytes()),
        Step::Line(")\r\n".into()),
        Step::Line("a4 OK FETCH completed\r\n".into()),
    ]
}

fn imap_source(script: Vec<Step>, timeout: Duration) -> OtpSource {
    let config =
        ImapConfig::new("127.0.0.1", 143, "agent@example.test", "INBOX", OtpCredential::vault_ref(REF).unwrap()).unwrap().with_timeout(timeout).unwrap();
    let client = ImapClient::new(config, RepeatingTransport { script, cursor: 0 }, Arc::new(FakeProvider)).unwrap();
    OtpSource::Imap(client)
}

fn resolver(sources: Vec<OtpSource>, deadline: Duration) -> OtpResolver {
    OtpResolver::new(sources, deadline, OtpUseCache::new(8).unwrap()).unwrap()
}

fn assert_no_canary(shown: &str) {
    assert!(!shown.contains(CANARY_PASSWORD), "{shown}");
    assert!(!shown.contains(CANARY_CODE), "{shown}");
}

#[tokio::test]
async fn otp_resolve_success_never_opens_flare() {
    let mut resolver = resolver(vec![imap_source(success_script(), Duration::from_secs(2))], Duration::from_secs(5));
    let mut flares = 0u32;
    let resolution = resolver
        .resolve_before_flare(|_reason| {
            flares += 1;
        })
        .await;
    match resolution {
        OtpResolution::Otp(code) => {
            assert_eq!(code.len(), 6);
            assert_eq!(format!("{code:?}"), "OtpCode([redacted])");
        }
        OtpResolution::NeedsFlare { reason } => panic!("unexpected flare: {reason}"),
    }
    assert_eq!(flares, 0);
}

#[tokio::test]
async fn otp_resolve_failure_needs_flare_once_with_a_closed_reason() {
    let script = vec![Step::Line("* OK ready\r\n".into()), Step::Fail(OtpError::AuthRefused)];
    let mut resolver = resolver(vec![imap_source(script, Duration::from_secs(2))], Duration::from_secs(5));
    let mut flares = 0u32;
    let resolution = resolver
        .resolve_before_flare(|reason| {
            assert_eq!(reason, FlareReason::AuthRefused);
            flares += 1;
        })
        .await;
    match resolution {
        OtpResolution::NeedsFlare { reason } => {
            assert_eq!(reason, FlareReason::AuthRefused);
            assert_eq!(reason.as_str(), "auth_refused");
            assert_no_canary(&format!("{reason} {reason:?}"));
            assert_eq!(format!("{resolution:?}"), "OtpResolution::NeedsFlare { reason: AuthRefused }");
        }
        OtpResolution::Otp(_) => panic!("OTP must not resolve"),
    }
    assert_eq!(flares, 1);
}

#[tokio::test]
async fn otp_resolve_burns_a_code_only_once() {
    let mut resolver = resolver(vec![imap_source(success_script(), Duration::from_secs(2))], Duration::from_secs(5));
    assert!(resolver.resolve().await.is_ok());
    assert_eq!(resolver.resolve().await.unwrap_err(), OtpError::Reused);
    let cache = format!("{:?}", resolver.cache());
    assert!(!cache.contains(CANARY_CODE), "{cache}");
    assert!(cache.contains("used: 1"), "{cache}");
}

#[tokio::test(start_paused = true)]
async fn otp_resolve_respects_the_total_deadline() {
    let hanging = || imap_source(vec![Step::Line("* OK ready\r\n".into()), Step::Hang], Duration::from_secs(60));
    let mut resolver = resolver(vec![hanging(), hanging()], Duration::from_millis(100));
    let started = tokio::time::Instant::now();
    assert_eq!(resolver.resolve().await.unwrap_err(), OtpError::Timeout);
    assert!(started.elapsed() >= Duration::from_millis(100), "{:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
}

#[tokio::test]
async fn otp_resolve_without_sources_is_not_found() {
    let mut resolver = resolver(Vec::new(), Duration::from_secs(1));
    assert_eq!(resolver.resolve().await.unwrap_err(), OtpError::NotFound);
    assert!(OtpResolver::new(Vec::new(), Duration::ZERO, OtpUseCache::default()).is_err());
}
