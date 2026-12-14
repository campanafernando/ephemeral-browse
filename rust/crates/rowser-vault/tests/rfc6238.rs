//! RFC 6238 Appendix B test vectors (8 digits) plus 6-digit, skew and replay
//! spot checks, through the public API only.

use rowser_vault::{Algorithm, ReplayCache, SecretValue, Totp, totp, verify};

const SEED_SHA1: &[u8] = b"12345678901234567890";
const SEED_SHA256: &[u8] = b"12345678901234567890123456789012";
const SEED_SHA512: &[u8] = b"1234567890123456789012345678901234567890123456789012345678901234";

/// (time, SHA-1, SHA-256, SHA-512) from RFC 6238 Appendix B.
const VECTORS: &[(i64, &str, &str, &str)] = &[
    (59, "94287082", "46119246", "90693936"),
    (1_111_111_109, "07081804", "68084774", "25091201"),
    (1_111_111_111, "14050471", "67062674", "99943326"),
    (1_234_567_890, "89005924", "91819424", "93441116"),
    (2_000_000_000, "69279037", "90698825", "38618901"),
    (20_000_000_000, "65353130", "77737706", "47863826"),
];

#[test]
fn appendix_b_sha1() {
    for &(time, sha1, _, _) in VECTORS {
        assert_eq!(totp(SEED_SHA1, time, 30, 8, Algorithm::Sha1).unwrap(), sha1, "T={time}");
    }
}

#[test]
fn appendix_b_sha256() {
    for &(time, _, sha256, _) in VECTORS {
        assert_eq!(totp(SEED_SHA256, time, 30, 8, Algorithm::Sha256).unwrap(), sha256, "T={time}");
    }
}

#[test]
fn appendix_b_sha512() {
    for &(time, _, _, sha512) in VECTORS {
        assert_eq!(totp(SEED_SHA512, time, 30, 8, Algorithm::Sha512).unwrap(), sha512, "T={time}");
    }
}

#[test]
fn six_digit_codes_match_the_last_six_digits() {
    for &(time, sha1, sha256, sha512) in VECTORS {
        let six = |seed, algorithm| totp(seed, time, 30, 6, algorithm).unwrap();
        assert_eq!(six(SEED_SHA1, Algorithm::Sha1), &sha1[2..], "T={time}");
        assert_eq!(six(SEED_SHA256, Algorithm::Sha256), &sha256[2..], "T={time}");
        assert_eq!(six(SEED_SHA512, Algorithm::Sha512), &sha512[2..], "T={time}");
    }
}

#[test]
fn verify_window_accepts_skew_one_and_rejects_skew_two() {
    let time = 1_111_111_109;
    let code = totp(SEED_SHA1, time, 30, 8, Algorithm::Sha1).unwrap();
    assert!(verify(SEED_SHA1, &code, time - 30, 30, 8, 1, Algorithm::Sha1).unwrap());
    assert!(verify(SEED_SHA1, &code, time, 30, 8, 1, Algorithm::Sha1).unwrap());
    assert!(verify(SEED_SHA1, &code, time + 30, 30, 8, 1, Algorithm::Sha1).unwrap());
    assert!(!verify(SEED_SHA1, &code, time + 60, 30, 8, 1, Algorithm::Sha1).unwrap());
    assert!(!verify(SEED_SHA1, &code, time - 60, 30, 8, 1, Algorithm::Sha1).unwrap());
    assert!(verify(SEED_SHA1, &code, time + 60, 30, 8, 2, Algorithm::Sha1).unwrap());
}

#[test]
fn high_level_totp_type_and_replay_cache_with_injected_clock() {
    // The clock is just a variable here: nothing in the crate reads the system time.
    let mut clock: i64 = 1_234_567_890;
    let totp = Totp::new(SecretValue::from(SEED_SHA1)).with_params(30, 8, Algorithm::Sha1);
    let mut cache = ReplayCache::new();

    let code = totp.code_at(clock).unwrap();
    assert_eq!(code, "89005924");
    assert!(cache.verify_once(&totp, &code, clock, 1).unwrap());
    assert!(!cache.verify_once(&totp, &code, clock, 1).unwrap(), "replay");

    clock += 30;
    let next = totp.code_at(clock).unwrap();
    assert!(cache.verify_once(&totp, &next, clock, 1).unwrap());
}
