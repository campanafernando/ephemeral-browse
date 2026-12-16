//! P1 factor engine: the real `RelayFactorBackend` shape over stub tool/evidence seams.
//!
//! No Chrome and no relay process: the invoker and the page-evidence source are the seams. The
//! automatic path runs only when the static policy proves flag + capability + lease + binding +
//! quota; any doubt is a handoff and the factor tool is never called. Every value is a fake
//! canary and is checked to never reach the closed JSON result.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use browse_core::ToolOutput;
use browse_relay::human_control::{
    EvidenceError, EvidenceSample, EvidenceTargets, FactorEngine, FactorReplay, FactorRun, FactorToolInvoker, PageEvidenceSource, RelayFactorBackend,
    TargetKind, evidence_signals,
};
use rowser_stream::auth::{
    ChallengeKind, FactorBackend, FactorOutcome, FactorRequest, FactorScope, HandoffReason, ProviderKind, RejectReason, RelayKind, SuccessEvidence,
    UnavailableReason,
};
use serde_json::Value;

const CANARY_REF: &str = "vault://team/app/CANARY-totp-seed";
const CANARY_TARGET: &str = "#CANARY-field";
const NOW: i64 = 1_111_111_109; // RFC 6238 vector time.

// ---------------------------------------------------------------------------
// Seams

#[derive(Default)]
struct StubInvoker {
    calls: Mutex<Vec<(String, Value)>>,
    fail: bool,
}

impl StubInvoker {
    fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().expect("stub invoker").clone()
    }
}

#[async_trait]
impl FactorToolInvoker for StubInvoker {
    async fn invoke(&self, tool: &'static str, args: Value) -> anyhow::Result<ToolOutput> {
        self.calls.lock().expect("stub invoker").push((tool.to_string(), args));
        if self.fail {
            anyhow::bail!("stub failure: the arguments are never in the error");
        }
        Ok(ToolOutput::text("[hidden: 6 characters]"))
    }
}

struct StubEvidence {
    challenge_before: bool,
    sample: EvidenceSample,
    fail: bool,
}

impl StubEvidence {
    fn new(sample: EvidenceSample) -> Self {
        Self { challenge_before: true, sample, fail: false }
    }
}

#[async_trait]
impl PageEvidenceSource for StubEvidence {
    async fn before(&self, _targets: &EvidenceTargets) -> Result<bool, EvidenceError> {
        if self.fail {
            return Err(EvidenceError::PageUnavailable);
        }
        Ok(self.challenge_before)
    }

    async fn after(&self, _targets: &EvidenceTargets) -> Result<EvidenceSample, EvidenceError> {
        if self.fail {
            return Err(EvidenceError::PageUnavailable);
        }
        Ok(self.sample)
    }
}

fn targets() -> EvidenceTargets {
    EvidenceTargets { challenge_selector: Some("#otp".into()), authenticated_marker: Some("#account-menu".into()), error_selector: Some("#otp-error".into()) }
}

fn full_scope() -> FactorScope {
    FactorScope {
        origin: "https://github.com".into(),
        tab_id: "12".into(),
        field_hash: "fh-1234".into(),
        capability_valid: true,
        lease_active: true,
        quota_ok: true,
        feature_enabled: true,
        vault_ref_present: true,
        otp_resolver_configured: false,
    }
}

fn request(kind: ChallengeKind, scope: FactorScope, vault_ref: Option<&str>) -> FactorRequest {
    FactorRequest {
        flow_id: "flow-p1".into(),
        step_index: 0,
        kind,
        scope,
        target_spec: Some(CANARY_TARGET.into()),
        vault_ref: vault_ref.map(str::to_string),
        timeout_secs: 60,
        now_unix: NOW,
    }
}

fn engine(invoker: Arc<StubInvoker>, evidence: StubEvidence) -> FactorEngine {
    let backend = Arc::new(RelayFactorBackend::new(invoker, Arc::new(evidence), true, targets(), TargetKind::Selector));
    FactorEngine::new(backend, &FactorReplay::default())
}

fn strong_sample() -> EvidenceSample {
    EvidenceSample { challenge_present: false, marker_present: true, error_present: false, left_challenge_url: true }
}

// ---------------------------------------------------------------------------
// Automatic only with every binding, and the tool really runs

#[tokio::test]
async fn automatic_totp_runs_the_registered_tool_and_keeps_output_metadata_only() {
    let invoker = Arc::new(StubInvoker::default());
    let engine = engine(invoker.clone(), StubEvidence::new(strong_sample()));
    let request = request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF));
    let run = engine.run(&request).await;
    let FactorRun::Outcome { provider, outcome } = &run else { panic!("expected an automatic outcome, got {run:?}") };
    assert_eq!(*provider, ProviderKind::VaultTotp);
    let FactorOutcome::Applied { evidence } = outcome else { panic!("expected applied, got {outcome:?}") };
    assert!(evidence.contains(&SuccessEvidence::LeftChallengeUrl));
    assert!(evidence.contains(&SuccessEvidence::ChallengeElementGone));
    assert!(evidence.contains(&SuccessEvidence::AuthenticatedMarker));
    assert!(evidence.contains(&SuccessEvidence::NoFactorError));

    // The real tool was called once with the tab and the declared ref/target.
    let calls = invoker.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "vault_totp");
    assert_eq!(calls[0].1["tab"], 12);
    assert_eq!(calls[0].1["secret_ref"], CANARY_REF);
    assert_eq!(calls[0].1["selector"], CANARY_TARGET);

    // Closed JSON result: no ref, target, seed or code.
    let shown = run.to_json().to_string();
    assert!(!shown.contains("CANARY") && !shown.contains("vault://"), "{shown}");
    assert!(!shown.contains("287082"), "{shown}");
    // The request Debug redacts the opaque metadata.
    let debug = format!("{request:?}");
    assert!(!debug.contains(CANARY_REF) && !debug.contains(CANARY_TARGET), "{debug}");
    assert!(debug.contains("[redacted]"), "{debug}");
}

#[tokio::test]
async fn one_signal_is_rejected_fail_closed() {
    let invoker = Arc::new(StubInvoker::default());
    let only_marker = EvidenceSample { challenge_present: true, marker_present: true, error_present: true, left_challenge_url: false };
    let engine = engine(invoker.clone(), StubEvidence::new(only_marker));
    let run = engine.run(&request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF))).await;
    assert_eq!(run, FactorRun::Outcome { provider: ProviderKind::VaultTotp, outcome: FactorOutcome::Rejected { reason: RejectReason::ProviderError } });
    // The fill did run (the outcome is about evidence, not about skipping the tool).
    assert_eq!(invoker.calls().len(), 1);
}

#[tokio::test]
async fn evidence_unavailable_is_not_treated_as_applied() {
    let invoker = Arc::new(StubInvoker::default());
    let backend = Arc::new(RelayFactorBackend::new(
        invoker.clone(),
        Arc::new(StubEvidence { challenge_before: true, sample: strong_sample(), fail: true }),
        true,
        targets(),
        TargetKind::Selector,
    ));
    let engine = FactorEngine::new(backend, &FactorReplay::default());
    let run = engine.run(&request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF))).await;
    assert_eq!(
        run,
        FactorRun::Outcome { provider: ProviderKind::VaultTotp, outcome: FactorOutcome::Unavailable { reason: UnavailableReason::EvidenceUnavailable } }
    );
    assert!(invoker.calls().is_empty(), "no fill without observable evidence");
}

#[tokio::test]
async fn a_failing_factor_tool_is_rejected_without_echoing_arguments() {
    let invoker = Arc::new(StubInvoker { fail: true, ..StubInvoker::default() });
    let engine = engine(invoker.clone(), StubEvidence::new(strong_sample()));
    let run = engine.run(&request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF))).await;
    assert_eq!(run, FactorRun::Outcome { provider: ProviderKind::VaultTotp, outcome: FactorOutcome::Rejected { reason: RejectReason::ProviderError } });
    let shown = format!("{run:?} {}", run.to_json());
    assert!(!shown.contains("CANARY") && !shown.contains("vault://"), "{shown}");
}

// ---------------------------------------------------------------------------
// Any doubt is a handoff, never a fill

#[tokio::test]
async fn missing_binding_hands_off_without_calling_the_tool() {
    for mutate in [
        |scope: &mut FactorScope| scope.lease_active = false,
        |scope: &mut FactorScope| scope.capability_valid = false,
        |scope: &mut FactorScope| scope.quota_ok = false,
        |scope: &mut FactorScope| scope.field_hash.clear(),
        |scope: &mut FactorScope| scope.origin.clear(),
        |scope: &mut FactorScope| scope.tab_id.clear(),
    ] {
        let invoker = Arc::new(StubInvoker::default());
        let engine = engine(invoker.clone(), StubEvidence::new(strong_sample()));
        let mut scope = full_scope();
        mutate(&mut scope);
        let run = engine.run(&request(ChallengeKind::Totp, scope, Some(CANARY_REF))).await;
        assert!(matches!(run, FactorRun::Handoff { .. }), "doubt must hand off: {run:?}");
        assert!(invoker.calls().is_empty(), "a handoff never fills");
    }
}

#[tokio::test]
async fn feature_flag_off_and_missing_ref_are_handoffs() {
    let invoker = Arc::new(StubInvoker::default());
    let engine = engine(invoker.clone(), StubEvidence::new(strong_sample()));
    let mut scope = full_scope();
    scope.feature_enabled = false;
    let run = engine.run(&request(ChallengeKind::Totp, scope, Some(CANARY_REF))).await;
    assert_eq!(run, FactorRun::Handoff { relay: RelayKind::Totp, reason: HandoffReason::ProviderUnavailable });
    let run = engine.run(&request(ChallengeKind::Totp, full_scope(), None)).await;
    assert!(matches!(run, FactorRun::Handoff { .. }), "{run:?}");
    assert!(invoker.calls().is_empty(), "flag off or no ref never fills");
}

#[tokio::test]
async fn human_only_and_unwired_otp_kinds_hand_off() {
    let invoker = Arc::new(StubInvoker::default());
    let engine = engine(invoker.clone(), StubEvidence::new(strong_sample()));
    let run = engine.run(&request(ChallengeKind::Passkey, full_scope(), None)).await;
    assert_eq!(run, FactorRun::Handoff { relay: RelayKind::Passkey, reason: HandoffReason::PolicyHumanOnly });
    let run = engine.run(&request(ChallengeKind::EmailOtp, full_scope(), None)).await;
    assert_eq!(run, FactorRun::Handoff { relay: RelayKind::EmailOtp, reason: HandoffReason::ProviderNeedsHuman });
    assert!(invoker.calls().is_empty(), "human-only kinds never fill");
}

// ---------------------------------------------------------------------------
// Single use across calls of one relay

#[tokio::test]
async fn a_totp_step_is_single_use_across_engine_calls() {
    let invoker = Arc::new(StubInvoker::default());
    let replay = FactorReplay::default();
    let backend = Arc::new(RelayFactorBackend::new(invoker.clone(), Arc::new(StubEvidence::new(strong_sample())), true, targets(), TargetKind::Selector));
    let engine = FactorEngine::new(backend, &replay);
    let request = request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF));
    assert!(matches!(engine.run(&request).await, FactorRun::Outcome { outcome: FactorOutcome::Applied { .. }, .. }));
    assert_eq!(
        engine.run(&request).await,
        FactorRun::Outcome { provider: ProviderKind::VaultTotp, outcome: FactorOutcome::Rejected { reason: RejectReason::Replayed } }
    );
    assert_eq!(invoker.calls().len(), 1, "the replay is refused before the tool runs again");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_duplicates_accept_exactly_one() {
    let invoker = Arc::new(StubInvoker::default());
    let replay = FactorReplay::default();
    let backend = Arc::new(RelayFactorBackend::new(invoker.clone(), Arc::new(StubEvidence::new(strong_sample())), true, targets(), TargetKind::Selector));
    let engine = Arc::new(FactorEngine::new(backend, &replay));
    let request = request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF));
    let first = tokio::spawn({
        let engine = engine.clone();
        let request = request.clone();
        async move { engine.run(&request).await }
    });
    let second = tokio::spawn({
        let engine = engine.clone();
        let request = request.clone();
        async move { engine.run(&request).await }
    });
    let runs = [first.await.expect("first joins"), second.await.expect("second joins")];
    let accepted = runs.iter().filter(|run| matches!(run, FactorRun::Outcome { outcome: FactorOutcome::Applied { .. }, .. })).count();
    let replayed = runs.iter().filter(|run| matches!(run, FactorRun::Outcome { outcome: FactorOutcome::Rejected { .. }, .. })).count();
    assert_eq!((accepted, replayed), (1, 1), "{runs:?}");
}

// ---------------------------------------------------------------------------
// Pure pieces

#[tokio::test]
async fn snapshot_ref_targets_use_the_target_ref_argument() {
    let invoker = Arc::new(StubInvoker::default());
    let backend = RelayFactorBackend::new(invoker.clone(), Arc::new(StubEvidence::new(strong_sample())), true, targets(), TargetKind::Ref);
    let outcome = backend.vault_fill(&request(ChallengeKind::RecoveryCode, full_scope(), Some(CANARY_REF))).await;
    assert!(matches!(outcome, FactorOutcome::Applied { .. }), "{outcome:?}");
    let calls = invoker.calls();
    assert_eq!(calls[0].0, "fill_secret");
    assert_eq!(calls[0].1["target_ref"], CANARY_TARGET);
    assert!(calls[0].1.get("selector").is_none(), "{}", calls[0].1);
}

#[test]
fn evidence_mapping_uses_only_closed_labels() {
    let targets = targets();
    let all = EvidenceSample { challenge_present: false, marker_present: true, error_present: false, left_challenge_url: true };
    assert_eq!(
        evidence_signals(&targets, true, all),
        vec![SuccessEvidence::LeftChallengeUrl, SuccessEvidence::ChallengeElementGone, SuccessEvidence::AuthenticatedMarker, SuccessEvidence::NoFactorError]
    );
    // The challenge-gone signal needs the challenge to have been present before.
    assert_eq!(
        evidence_signals(&targets, false, all),
        vec![SuccessEvidence::LeftChallengeUrl, SuccessEvidence::AuthenticatedMarker, SuccessEvidence::NoFactorError]
    );
    // No error selector declared: no no-factor-error claim is invented.
    let bare = EvidenceTargets::default();
    let quiet = EvidenceSample::default();
    assert!(evidence_signals(&bare, false, quiet).is_empty());
}

#[test]
fn request_debug_never_shows_the_ref_or_target() {
    let request = request(ChallengeKind::RecoveryCode, full_scope(), Some(CANARY_REF));
    let debug = format!("{request:?}");
    assert!(!debug.contains(CANARY_REF) && !debug.contains(CANARY_TARGET), "{debug}");
}

#[tokio::test]
async fn backend_with_the_feature_off_is_unavailable_without_a_call() {
    let invoker = Arc::new(StubInvoker::default());
    let backend = RelayFactorBackend::new(invoker.clone(), Arc::new(StubEvidence::new(strong_sample())), false, targets(), TargetKind::Selector);
    let outcome = backend.vault_totp(&request(ChallengeKind::Totp, full_scope(), Some(CANARY_REF))).await;
    assert_eq!(outcome, FactorOutcome::Unavailable { reason: UnavailableReason::FeatureDisabled });
    assert!(invoker.calls().is_empty());
    let outcome = backend.otp_resolve(&request(ChallengeKind::EmailOtp, full_scope(), None)).await;
    assert_eq!(outcome, FactorOutcome::Unavailable { reason: UnavailableReason::OtpResolverUnavailable });
}

#[test]
fn closed_labels_round_trip_as_expected() {
    // Stable labels the tool output and audit rely on.
    assert_eq!(ChallengeKind::Totp.as_str(), "totp");
    assert_eq!(RelayKind::Totp.as_str(), "totp");
    assert_eq!(ProviderKind::VaultTotp.as_str(), "vault_totp");
    assert_eq!(HandoffReason::BindingMissing.as_str(), "binding_missing");
    assert_eq!(UnavailableReason::EvidenceUnavailable.as_str(), "evidence_unavailable");
}
