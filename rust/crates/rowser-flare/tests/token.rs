//! Token contract: format, HMAC, bind, TTL, replay and redaction.

use std::sync::Arc;
use std::time::Duration;

use rowser_flare::{FlareError, FlareExpect, FlareIssuer, FlareKey, FlareVerifier};

const ORIGIN: &str = "https://example.com";

fn pair(ttl: Duration) -> (Arc<FlareIssuer>, FlareVerifier) {
    let key = Arc::new(FlareKey::generate());
    let issuer = Arc::new(FlareIssuer::new(Arc::clone(&key), ttl).expect("valid ttl"));
    let verifier = issuer.verifier();
    (issuer, verifier)
}

fn expect<'a>(raptor_id: &'a str, tab_id: &'a str, origin: &'a str) -> FlareExpect<'a> {
    FlareExpect::new(raptor_id, tab_id, origin)
}

/// Flip one base64url character without changing the segment length.
fn flip(segment: &str) -> String {
    let mut chars: Vec<char> = segment.chars().collect();
    chars[0] = if chars[0] == 'A' { 'B' } else { 'A' };
    chars.into_iter().collect()
}

#[test]
fn roundtrip_binds_every_field() {
    let (issuer, verifier) = pair(Duration::from_secs(60));
    let issued = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    assert_eq!(issued.bind().exp_unix, 1_060);
    assert_eq!(issued.bind().raptor_id, "r1");
    assert_eq!(issued.bind().tab_id, "t1");
    assert_eq!(issued.bind().origin, ORIGIN);
    assert_eq!(issued.bind().jti.len(), 22);

    let token = issued.token();
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], "flr1");
    assert!(parts.iter().skip(1).all(|part| !part.is_empty()));

    let bind = verifier
        .verify(token, &expect("r1", "t1", ORIGIN), 1_001)
        .expect("verify");
    assert_eq!(&bind, issued.bind());
    assert_eq!(verifier.replay_cache_len(), 1);
}

#[test]
fn token_is_single_use() {
    let (issuer, verifier) = pair(Duration::from_secs(60));
    let issued = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    let expected = expect("r1", "t1", ORIGIN);
    verifier
        .verify(issued.token(), &expected, 1_001)
        .expect("first use");
    assert_eq!(
        verifier.verify(issued.token(), &expected, 1_001),
        Err(FlareError::Replayed)
    );
    assert_eq!(verifier.replay_cache_len(), 1);
}

#[test]
fn wrong_bind_field_is_rejected_without_spending_the_jti() {
    let (issuer, verifier) = pair(Duration::from_secs(60));
    for (field, expected) in [
        ("raptor_id", expect("other", "t1", ORIGIN)),
        ("tab_id", expect("r1", "other", ORIGIN)),
        ("origin", expect("r1", "t1", "https://other.example")),
    ] {
        let issued = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
        assert_eq!(
            verifier.verify(issued.token(), &expected, 1_001),
            Err(FlareError::WrongBind { field })
        );
        // A rejected bind must not burn the token: the right supervisor can still use it.
        verifier
            .verify(issued.token(), &expect("r1", "t1", ORIGIN), 1_001)
            .expect("correct bind");
    }
}

#[test]
fn tampered_payload_and_mac_are_rejected() {
    let (issuer, verifier) = pair(Duration::from_secs(60));
    let issued = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    let parts: Vec<&str> = issued.token().split('.').collect();
    let expected = expect("r1", "t1", ORIGIN);

    let bad_payload = format!("{}.{}.{}", parts[0], flip(parts[1]), parts[2]);
    assert_eq!(
        verifier.verify(&bad_payload, &expected, 1_001),
        Err(FlareError::BadSignature)
    );

    let bad_mac = format!("{}.{}.{}", parts[0], parts[1], flip(parts[2]));
    assert_eq!(
        verifier.verify(&bad_mac, &expected, 1_001),
        Err(FlareError::BadSignature)
    );

    // The original is untouched and still valid exactly once.
    verifier
        .verify(issued.token(), &expected, 1_001)
        .expect("original");
}

#[test]
fn expired_tokens_are_rejected_at_the_boundary() {
    let (issuer, verifier) = pair(Duration::from_secs(10));
    let expected = expect("r1", "t1", ORIGIN);

    let just_valid = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    assert_eq!(just_valid.bind().exp_unix, 1_010);
    verifier
        .verify(just_valid.token(), &expected, 1_009)
        .expect("one second before expiry");

    let at_expiry = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    assert_eq!(
        verifier.verify(at_expiry.token(), &expected, 1_010),
        Err(FlareError::Expired)
    );

    let after_expiry = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    assert_eq!(
        verifier.verify(after_expiry.token(), &expected, 2_000),
        Err(FlareError::Expired)
    );
}

#[test]
fn malformed_tokens_are_rejected() {
    let (_, verifier) = pair(Duration::from_secs(60));
    let expected = expect("r1", "t1", ORIGIN);
    let long = format!("flr1.{}", "A".repeat(3_000));
    for token in [
        "",
        "flr1",
        "flr1.abc",
        "flr1.abc.def.ghi",
        "flr2.abc.def",
        "flr1..AAAA",
        "flr1.AAAA.",
        "flr1.!!!!.AAAA",
        "flr1.AAAA.!!!!",
        "flr1.AAAA.AAAA",
        long.as_str(),
    ] {
        let error = verifier.verify(token, &expected, 1_000).expect_err(token);
        assert!(
            matches!(error, FlareError::Malformed(_)),
            "{token:?} -> {error:?}"
        );
    }
    assert_eq!(verifier.replay_cache_len(), 0);
}

#[test]
fn ttl_is_bounded_and_configurable() {
    let key = Arc::new(FlareKey::generate());
    assert!(matches!(
        FlareIssuer::new(Arc::clone(&key), Duration::ZERO),
        Err(FlareError::TtlOutOfRange { .. })
    ));
    assert!(matches!(
        FlareIssuer::new(Arc::clone(&key), Duration::from_millis(999)),
        Err(FlareError::TtlOutOfRange { .. })
    ));
    assert!(matches!(
        FlareIssuer::new(Arc::clone(&key), Duration::from_secs(301)),
        Err(FlareError::TtlOutOfRange { .. })
    ));
    let one_second =
        FlareIssuer::new(Arc::clone(&key), Duration::from_secs(1)).expect("one second");
    let max = FlareIssuer::new(key, Duration::from_secs(300)).expect("max");
    assert_eq!(one_second.ttl(), Duration::from_secs(1));
    assert_eq!(max.ttl(), Duration::from_secs(300));
}

#[test]
fn each_token_has_a_unique_jti() {
    let (issuer, _) = pair(Duration::from_secs(60));
    let first = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    let second = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    assert_ne!(first.bind().jti, second.bind().jti);
    assert_ne!(first.token(), second.token());
}

#[test]
fn replay_cache_purges_expired_entries() {
    let (issuer, verifier) = pair(Duration::from_secs(10));
    let expected = expect("r1", "t1", ORIGIN);

    let first = issuer.issue_at("r1", "t1", ORIGIN, 100).expect("issue"); // exp 110
    verifier
        .verify(first.token(), &expected, 105)
        .expect("first");
    assert_eq!(verifier.replay_cache_len(), 1);

    let second = issuer.issue_at("r1", "t1", ORIGIN, 200).expect("issue"); // exp 210
    verifier
        .verify(second.token(), &expected, 205)
        .expect("second");
    assert_eq!(
        verifier.replay_cache_len(),
        1,
        "expired entry is purged on verify"
    );

    assert_eq!(
        verifier.verify(first.token(), &expected, 205),
        Err(FlareError::Expired)
    );
    assert_eq!(
        verifier.verify(second.token(), &expected, 205),
        Err(FlareError::Replayed)
    );

    verifier.purge_expired(1_000);
    assert_eq!(verifier.replay_cache_len(), 0);
}

#[test]
fn full_replay_cache_fails_closed() {
    let (issuer, verifier) = pair(Duration::from_secs(10));
    let verifier = verifier.with_max_entries(1);
    let expected = expect("r1", "t1", ORIGIN);

    let first = issuer.issue_at("r1", "t1", ORIGIN, 100).expect("issue"); // exp 110
    let second = issuer.issue_at("r1", "t1", ORIGIN, 105).expect("issue"); // exp 115
    verifier
        .verify(first.token(), &expected, 100)
        .expect("first");
    assert_eq!(
        verifier.verify(second.token(), &expected, 100),
        Err(FlareError::ReplayCacheFull)
    );

    // The refused token was not spent; once the cache purges, it verifies normally.
    verifier
        .verify(second.token(), &expected, 111)
        .expect("second after purge");
}

#[test]
fn issuer_rejects_invalid_binds() {
    let (issuer, _) = pair(Duration::from_secs(60));
    assert!(matches!(
        issuer.issue_at("", "t1", ORIGIN, 1_000),
        Err(FlareError::InvalidBind("raptor_id"))
    ));
    assert!(matches!(
        issuer.issue_at("r1", "t1", "", 1_000),
        Err(FlareError::InvalidBind("origin"))
    ));
    assert!(matches!(
        issuer.issue_at(&"r".repeat(257), "t1", ORIGIN, 1_000),
        Err(FlareError::InvalidBind("raptor_id"))
    ));
}

#[test]
fn debug_output_never_contains_the_token_or_key() {
    let key = FlareKey::from_bytes([7u8; 32]);
    assert_eq!(format!("{key:?}"), "FlareKey([redacted])");

    let (issuer, _) = pair(Duration::from_secs(60));
    let issued = issuer.issue_at("r1", "t1", ORIGIN, 1_000).expect("issue");
    let debug = format!("{issued:?}");
    assert!(debug.contains("[redacted]"));
    assert!(!debug.contains(issued.token()));
}
