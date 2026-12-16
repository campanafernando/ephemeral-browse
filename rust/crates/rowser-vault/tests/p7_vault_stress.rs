//! Fase 7 (`p7-engine-stress`): crate-level stress/security for the vault path: single-use
//! capabilities under thread contention and replay-cache pressure, lease scope/expiry/revocation,
//! TOTP skew/replay over many steps, OTP/recovery single-use cache bounds, canary non-leakage and
//! throughput/latency measurements. No network, no OpenBao, no real credential; canaries are fake
//! test strings.

use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use rowser_vault::{
    Base32Error, CapabilityError, CapabilityExpect, CapabilityIssuer, CapabilityKey, LeaseError, LeaseRegistry, LeaseScope, MAX_CACHE_ENTRIES, Operation,
    OtpCode, OtpError, OtpUseCache, ReplayCache, SecretValue, Totp, decode_base32, totp, verify,
};

const ORIGIN: &str = "https://app.example";
const REF: &str = "vault://team/app/password";

fn expect<'a>(origin: &'a str, reference: &'a str, operation: Operation) -> CapabilityExpect<'a> {
    CapabilityExpect::new(origin, reference, operation)
}

fn p95(values: &[Duration]) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    sorted[((sorted.len() as f64 * 0.95).ceil() as usize).saturating_sub(1).min(sorted.len() - 1)]
}

fn median(values: &[Duration]) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    sorted[sorted.len() / 2]
}

/// 512 capabilities verified concurrently by 8 threads: every token is accepted exactly once and
/// replayed exactly once; replay cache full fails closed; wrong bind/expired/revoked/lease-scope
/// refusals never spend the token; bearer material never appears in Debug/errors. Prints
/// mint+verify throughput/latency.
#[test]
fn p7_vault_capability_stress_single_use_quota_and_canary() {
    let key = Arc::new(CapabilityKey::from_bytes([9u8; 32]));
    let issuer = CapabilityIssuer::new(key, Duration::from_secs(120)).expect("issuer");
    let leases = Arc::new(LeaseRegistry::new().with_max_entries(4096));
    let leases_ids: Vec<String> =
        (0..8).map(|index| leases.grant(LeaseScope::All, Duration::from_secs(3600), 1_000 + index).expect("lease").id().to_string()).collect();
    let verifier = Arc::new(issuer.verifier(Arc::clone(&leases)).with_max_entries(4096));

    const TOKENS_PER_LEASE: usize = 64;
    let mut tokens: Vec<String> = Vec::with_capacity(leases_ids.len() * TOKENS_PER_LEASE);
    let mint_started = Instant::now();
    let mut mint_latencies = Vec::with_capacity(leases_ids.len() * TOKENS_PER_LEASE);
    for lease_id in &leases_ids {
        for _ in 0..TOKENS_PER_LEASE {
            let started = Instant::now();
            let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Write), lease_id, 1_000).expect("mint");
            mint_latencies.push(started.elapsed());
            let token = issued.token().to_string();
            let debug = format!("{issued:?}");
            assert!(!debug.contains(&token), "token leaked in Debug: {debug}");
            assert!(debug.contains("[redacted]"), "{debug}");
            assert!(!debug.contains(lease_id), "lease id leaked in Debug: {debug}");
            assert_eq!(issued.jti_hash().len(), 16);
            assert!(!issued.jti_hash().contains(&token));
            tokens.push(token);
        }
    }
    let mint_elapsed = mint_started.elapsed();

    // Concurrent first use + replay: 8 threads, 64 tokens each, all released at the same barrier.
    let barrier = Arc::new(Barrier::new(8));
    let mut handles = Vec::new();
    for chunk in tokens.chunks(tokens.len() / 8).map(|chunk| chunk.to_vec()).collect::<Vec<_>>() {
        let verifier = Arc::clone(&verifier);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            let mut first_ok = 0usize;
            let mut replays = 0usize;
            let mut latencies = Vec::with_capacity(chunk.len());
            for token in chunk {
                let started = Instant::now();
                let verified = verifier.verify_at(&token, &expect(ORIGIN, REF, Operation::Write), 1_001).expect("first use accepted");
                latencies.push(started.elapsed());
                assert_eq!(verified.bind().origin(), ORIGIN);
                assert_eq!(verified.bind().secret_ref(), REF);
                assert_eq!(verified.lease_scope(), LeaseScope::All);
                first_ok += 1;
                match verifier.verify_at(&token, &expect(ORIGIN, REF, Operation::Write), 1_001) {
                    Err(CapabilityError::Replayed) => replays += 1,
                    other => panic!("expected Replayed, got {:?}", other.map(|v| v.bind().origin().to_string())),
                }
                let shown = format!("{verified:?}");
                assert!(!shown.contains(&token), "token leaked in VerifiedCapability Debug: {shown}");
            }
            (first_ok, replays, latencies)
        }));
    }
    let mut verify_latencies = Vec::new();
    let mut total_ok = 0usize;
    let mut total_replays = 0usize;
    for handle in handles {
        let (ok, replays, latencies) = handle.join().expect("thread joins");
        total_ok += ok;
        total_replays += replays;
        verify_latencies.extend(latencies);
    }
    assert_eq!(total_ok, tokens.len());
    assert_eq!(total_replays, tokens.len());
    assert_eq!(verifier.replay_cache_len(), tokens.len());
    let elapsed = mint_elapsed;
    assert!(elapsed < Duration::from_secs(10), "mint took {elapsed:?}");
    eprintln!(
        "P7_VAULT_CAPABILITY n={} mint_elapsed={mint_elapsed:?} mint_p50={:?} mint_p95={:?} verify_p50={:?} verify_p95={:?}",
        tokens.len(),
        median(&mint_latencies),
        p95(&mint_latencies),
        median(&verify_latencies),
        p95(&verify_latencies)
    );

    // Single token raced by 16 threads: exactly one thread wins; wrong bind does not spend it.
    let lease = leases.grant(LeaseScope::Write, Duration::from_secs(600), 2_000).expect("lease");
    let issued = issuer.mint_at(&expect(ORIGIN, REF, Operation::Write), lease.id(), 2_000).expect("mint race");
    let token = issued.token().to_string();
    let race_verifier = Arc::new(issuer.verifier(Arc::clone(&leases)));
    // Wrong scope/ref/origin/operation do not spend the jti.
    assert_eq!(
        race_verifier.verify_at(&token, &expect("https://evil.example", REF, Operation::Write), 2_001).unwrap_err(),
        CapabilityError::WrongBind { field: "origin" }
    );
    assert_eq!(
        race_verifier.verify_at(&token, &expect(ORIGIN, "vault://other", Operation::Write), 2_001).unwrap_err(),
        CapabilityError::WrongBind { field: "secret_ref" }
    );
    assert_eq!(race_verifier.verify_at(&token, &expect(ORIGIN, REF, Operation::Read), 2_001).unwrap_err(), CapabilityError::WrongBind { field: "operation" });
    let barrier = Arc::new(Barrier::new(16));
    let mut handles = Vec::new();
    for _ in 0..16 {
        let verifier = Arc::clone(&race_verifier);
        let barrier = Arc::clone(&barrier);
        let token = token.clone();
        handles.push(thread::spawn(move || {
            barrier.wait();
            verifier.verify_at(&token, &expect(ORIGIN, REF, Operation::Write), 2_001).is_ok()
        }));
    }
    let wins = handles.into_iter().map(|handle| handle.join().expect("thread joins")).filter(|won| *won).count();
    assert_eq!(wins, 1, "exactly one concurrent verification may spend the jti");
    // Errors never carry the bearer token.
    for error in [CapabilityError::BadSignature, CapabilityError::Malformed("token is too long"), CapabilityError::Replayed, CapabilityError::ReplayCacheFull] {
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("cap1."), "{shown}");
        assert!(!shown.contains(&token), "{shown}");
    }

    // Replay cache full fails closed and does not evict/spend.
    let small_leases = Arc::new(LeaseRegistry::new());
    let small_lease = small_leases.grant(LeaseScope::All, Duration::from_secs(600), 3_000).expect("lease");
    let small_issuer = CapabilityIssuer::new(Arc::new(CapabilityKey::from_bytes([4u8; 32])), Duration::from_secs(60)).expect("issuer");
    let small_verifier = small_issuer.verifier(Arc::clone(&small_leases)).with_max_entries(8);
    let mut small_tokens = Vec::new();
    for _ in 0..16 {
        small_tokens.push(small_issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), small_lease.id(), 3_000).expect("mint").token().to_string());
    }
    for token in &small_tokens[..8] {
        assert!(small_verifier.verify_at(token, &expect(ORIGIN, REF, Operation::Read), 3_001).is_ok());
    }
    assert_eq!(small_verifier.verify_at(&small_tokens[8], &expect(ORIGIN, REF, Operation::Read), 3_001).unwrap_err(), CapabilityError::ReplayCacheFull);
    assert_eq!(small_verifier.replay_cache_len(), 8);

    // Lease scope/expiry/revocation mapping stays typed and value-free.
    let read_lease = leases.grant(LeaseScope::Read, Duration::from_secs(600), 4_000).expect("lease");
    let write_cap = issuer.mint_at(&expect(ORIGIN, REF, Operation::Write), read_lease.id(), 4_000).expect("mint");
    assert_eq!(verifier.verify_at(write_cap.token(), &expect(ORIGIN, REF, Operation::Write), 4_001).unwrap_err(), CapabilityError::LeaseScopeDenied);
    let expiring = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), read_lease.id(), 4_000).expect("mint");
    assert_eq!(verifier.verify_at(expiring.token(), &expect(ORIGIN, REF, Operation::Read), 4_120).unwrap_err(), CapabilityError::Expired);
    let revoked_lease = leases.grant(LeaseScope::All, Duration::from_secs(600), 5_000).expect("lease");
    let revoked_cap = issuer.mint_at(&expect(ORIGIN, REF, Operation::Read), revoked_lease.id(), 5_000).expect("mint");
    assert!(leases.revoke(revoked_lease.id(), 5_001));
    assert_eq!(verifier.verify_at(revoked_cap.token(), &expect(ORIGIN, REF, Operation::Read), 5_002).unwrap_err(), CapabilityError::LeaseRevoked);
    assert_eq!(leases.check("never-issued", Operation::Read, 5_002).unwrap_err(), LeaseError::Unknown);
}

/// TOTP over many steps: 6/30/SHA1 (the vault_totp path) matches RFC vectors, verification accepts
/// skew ±1 and refuses ±2/skew>10, ReplayCache burns each step across the skew window, and code
/// generation latency is measured. Base32 parsing stays strict and never echoes the input.
#[test]
fn p7_vault_totp_skew_replay_and_latency() {
    const SEED: &[u8] = b"12345678901234567890";
    let seed_b32 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    let decoded = decode_base32(seed_b32).expect("valid base32");
    let totp_handle = Totp::new(decoded).with_params(30, 6, rowser_vault::Algorithm::Sha1);
    assert_eq!(totp_handle.code_at(59).expect("code"), "287082");
    assert_eq!(totp(SEED, 59, 30, 6, rowser_vault::Algorithm::Sha1).expect("code"), "287082");
    assert_eq!(totp(SEED, 1_111_111_109, 30, 8, rowser_vault::Algorithm::Sha1).expect("code"), "07081804");
    assert!(verify(SEED, "07081804", 1_111_111_109, 30, 8, 1, rowser_vault::Algorithm::Sha1).expect("verify"));
    assert!(!verify(SEED, "07081804", 1_111_111_109 + 60, 30, 8, 1, rowser_vault::Algorithm::Sha1).expect("verify"));

    // 2,000 codes across consecutive steps; latency percentiles for the report.
    let started = Instant::now();
    let mut latencies = Vec::with_capacity(2_000);
    for step in 0..2_000u64 {
        let now = 1_700_000_000u64 + step * 30;
        let code_started = Instant::now();
        let code = totp_handle.code_at(now as i64).expect("code");
        latencies.push(code_started.elapsed());
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|byte| byte.is_ascii_digit()));
    }
    let elapsed = started.elapsed();
    eprintln!(
        "P7_VAULT_TOTP n=2000 elapsed={elapsed:?} p50={:?} p95={:?} total_throughput={:.0} codes/s",
        median(&latencies),
        p95(&latencies),
        2_000.0 / elapsed.as_secs_f64().max(f64::EPSILON)
    );

    // Replay cache: a code is accepted once per step; replay is refused at the same and next
    // (skewed) step; fresh codes keep flowing; wrong codes burn nothing.
    let cache = ReplayCache::new();
    let mut clock = 1_700_000_000i64;
    let code = totp_handle.code_at(clock).expect("code");
    assert!(cache.verify_once(&totp_handle, &code, clock, 1).expect("verify"));
    assert!(!cache.verify_once(&totp_handle, &code, clock, 1).expect("verify"), "same-step replay");
    clock += 30;
    assert!(!cache.verify_once(&totp_handle, &code, clock, 1).expect("verify"), "skew-window replay");
    let fresh = totp_handle.code_at(clock).expect("code");
    assert!(cache.verify_once(&totp_handle, &fresh, clock, 1).expect("verify"));
    assert!(!cache.verify_once(&totp_handle, "000000", clock, 1).expect("verify") && fresh != "000000");
    // A long jump prunes old steps; a much newer code is accepted.
    clock += 30 * 500;
    let later = totp_handle.code_at(clock).expect("code");
    assert!(cache.verify_once(&totp_handle, &later, clock, 1).expect("verify"));

    // Strict Base32: lowercase, whitespace, misplaced padding and non-canonical tails are refused
    // without echoing the input; skew above the cap is a typed error.
    for bad in ["canary lowercase seed", "GEZD GNBV", "GEZ=", "MZ"] {
        let error = match decode_base32(bad) {
            Err(error) => error,
            Ok(_) => panic!("{bad:?} must be rejected"),
        };
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("canary"), "input echoed: {shown}");
        assert!(matches!(error, Base32Error::InvalidChar { .. } | Base32Error::InvalidPadding | Base32Error::NonCanonical | Base32Error::InvalidLength));
    }
    assert!(verify(SEED, "287082", 59, 30, 6, 11, rowser_vault::Algorithm::Sha1).is_err());
    let totp_debug = format!("{totp_handle:?}");
    assert!(!totp_debug.contains(seed_b32), "{totp_debug}");
    assert!(!totp_debug.contains("GEZD"), "{totp_debug}");
}

/// OTP/recovery-code single-use cache at crate level: 16 threads race the same 6-digit code, the
/// cache bounds reject invalid sizes, 8-digit recovery-like codes are accepted and burned once,
/// malformed codes are refused, and neither code nor cache Debug prints digits.
#[test]
fn p7_vault_otp_cache_single_use_bounds_and_concurrency() {
    assert!(matches!(OtpUseCache::new(0), Err(OtpError::InvalidConfig(_))));
    assert!(matches!(OtpUseCache::new(MAX_CACHE_ENTRIES + 1), Err(OtpError::InvalidConfig(_))));
    let cache = Arc::new(OtpUseCache::new(MAX_CACHE_ENTRIES).expect("cache"));
    assert!(cache.is_empty());
    assert_eq!(cache.len(), 0);

    // Malformed codes are refused (length/digits only; error is a static label).
    for bad in [b"12345".as_slice(), b"123456789".as_slice(), b"12a456".as_slice(), b"".as_slice()] {
        let error = match OtpCode::from_digits(bad) {
            Err(error) => error,
            Ok(_) => panic!("{bad:?} must be rejected"),
        };
        assert!(matches!(error, OtpError::Malformed(_)));
    }

    // 16 threads present the same code simultaneously: exactly one burn succeeds.
    let barrier = Arc::new(Barrier::new(16));
    let mut handles = Vec::new();
    for _ in 0..16 {
        let cache = Arc::clone(&cache);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let code = OtpCode::from_digits(b"424242").expect("code");
            let debug = format!("{code:?}");
            assert_eq!(debug, "OtpCode([redacted])");
            assert!(!debug.contains("424242"));
            barrier.wait();
            cache.check_and_burn(&code)
        }));
    }
    let mut ok = 0usize;
    let mut reused = 0usize;
    for handle in handles {
        match handle.join().expect("thread joins") {
            Ok(()) => ok += 1,
            Err(OtpError::Reused) => reused += 1,
            Err(other) => panic!("unexpected error {other:?}"),
        }
    }
    assert_eq!((ok, reused), (1, 15));
    assert_eq!(cache.len(), 1);
    let debug = format!("{cache:?}");
    assert!(!debug.contains("424242"), "{debug}");

    // 8-digit recovery-like codes: single use per distinct code; reuse refused; FIFO cap eviction.
    let small = OtpUseCache::new(2).expect("cache");
    let first = OtpCode::from_digits(b"12345678").expect("code");
    assert_eq!(first.len(), 8);
    small.check_and_burn(&first).expect("first burn");
    let first_again = OtpCode::from_digits(b"12345678").expect("code");
    assert_eq!(small.check_and_burn(&first_again).unwrap_err(), OtpError::Reused);
    small.check_and_burn(&OtpCode::from_digits(b"87654321").expect("code")).expect("second burn");
    // Capacity 2: the oldest digest is evicted per the documented bounded FIFO contract.
    small.check_and_burn(&OtpCode::from_digits(b"11112222").expect("code")).expect("third burn");
    assert_eq!(small.len(), 2);
    // The evicted first code can be burned again (documented FIFO residual; durable single-use is P1).
    small.check_and_burn(&OtpCode::from_digits(b"12345678").expect("code")).expect("evicted code is accepted again");
    let shown = format!("{small:?}");
    for code in ["12345678", "87654321", "11112222"] {
        assert!(!shown.contains(code), "{shown}");
    }

    // SecretValue Debug is always redacted and typed conversions keep the secret opaque.
    let secret = SecretValue::from("CANARY-recovery-value-8f2c");
    let debug = format!("{secret:?}");
    assert_eq!(debug, "SecretValue([redacted])");
    assert!(!debug.contains("CANARY"));
    assert!(!format!("{secret:?}").contains("8f2c"));

    // OTP cache throughput: 2,000 distinct codes burned through the bounded cache (p50/p95 print).
    let perf_cache = OtpUseCache::new(MAX_CACHE_ENTRIES).expect("cache");
    let mut burn_latencies = Vec::with_capacity(2_000);
    for index in 100_000..102_000u32 {
        let code = OtpCode::from_digits(format!("{index}").as_bytes()).expect("6-digit code");
        let started = Instant::now();
        perf_cache.check_and_burn(&code).expect("fresh code burn");
        burn_latencies.push(started.elapsed());
    }
    assert_eq!(perf_cache.len(), 2_000);
    eprintln!("P7_VAULT_OTP_CACHE n=2000 p50={:?} p95={:?}", median(&burn_latencies), p95(&burn_latencies));
}
