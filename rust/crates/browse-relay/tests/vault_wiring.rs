//! P5 wiring (G1+G2): the live `SecretRegistry` now stores through
//! `rowser_vault::ScopedSecretRegistry`, and the relay dispatch emits a closed
//! `VaultAuditRecord` line per `fill_secret`/`vault_fill`/`vault_totp` outcome.
//!
//! The registry half runs against a fake `Browser` (per-tab `TabState`, like the
//! live relay): forms scrubbing (raw/URL/JSON), tab isolation, the 64/tab quota
//! failing closed without echoing the value, `clear`/drop wiping, and the B10
//! password-target surface. The audit half starts a real relay with stub fill
//! tools (no Chrome) and reads the actual log file the dispatch wrote. All
//! values are fake test canaries.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use browse_core::secrets::{PasswordTarget, SecretRegistry, tab_registry, tab_values};
use browse_core::{Browser, HandoffResult, TabId, TabInfo, TabOptions, TabState, Tool, ToolCallRequest, ToolContext, ToolOutput, ToolSpec};
use browse_relay::log::{VaultAuditContext, relay_vault_outcome};
use browse_relay::paths::Paths;
use rowser_vault::{AuditError, RegistryError, VaultAuditEvent, VaultAuditReason, VaultAuditRecord, tab_ref_hash};
use serde_json::{Value, json};

const CANARY: &str = "CANARY-p@ss w0rd";
const OTHER: &str = "OTHER-tab-canary-value";
const DISPATCH_CANARY: &str = "CANARY-dispatch-error-value";
const CANARY_JTI: &str = "s3cr3t-jti-canary-value";
const FILL_JTI_HASH: &str = "0123456789abcdef";
const INNER_JTI_HASH: &str = "fedcba9876543210";

// ---------------------------------------------------------------------------
// G1: live registry over ScopedSecretRegistry

/// A `Browser` double with one `TabState` per tab id, like the relay's tabs.
struct FakeBrowser {
    states: Mutex<HashMap<TabId, Arc<TabState>>>,
}

impl FakeBrowser {
    fn new() -> Arc<Self> {
        Arc::new(Self { states: Mutex::new(HashMap::new()) })
    }

    fn ctx(self: &Arc<Self>) -> ToolContext {
        ToolContext { browser: self.clone() as Arc<dyn Browser>, file_roots: Vec::new() }
    }
}

#[async_trait]
impl Browser for FakeBrowser {
    async fn open_tab(&self, _url: Option<&str>, _options: &TabOptions) -> anyhow::Result<TabInfo> {
        anyhow::bail!("not in tests")
    }
    async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>> {
        Ok(vec![TabInfo::simple(7), TabInfo::simple(8)])
    }
    async fn close_tab(&self, _tab: TabId) -> anyhow::Result<()> {
        Ok(())
    }
    async fn tab_driver(&self, _tab: TabId) -> anyhow::Result<Arc<dyn browse_core::TabDriver>> {
        anyhow::bail!("not in tests")
    }
    async fn state(&self, tab: TabId) -> anyhow::Result<Arc<TabState>> {
        Ok(self.states.lock().unwrap().entry(tab).or_default().clone())
    }
    async fn handoff(&self, _tab: TabId, _message: &str) -> anyhow::Result<HandoffResult> {
        anyhow::bail!("not in tests")
    }
    async fn read_only(&self, _tab: TabId) -> bool {
        false
    }
    /// Tab 7 is a named Rowser Raptor; tab 8 is not (extension/profile shape).
    fn raptor_id(&self, tab: TabId) -> Option<String> {
        (tab == 7).then(|| "r-7".to_string())
    }
}

#[tokio::test]
async fn vault_wiring_registry_scrubs_forms_isolates_tabs_quota_clear_and_b10() {
    let browser = FakeBrowser::new();
    let ctx = browser.ctx();

    let reg7 = tab_registry(&ctx, 7).await.unwrap();
    // G1-a: the live registry is keyed by the tab's real Raptor, with "tab" only as the fallback.
    assert_eq!(reg7.raptor_id(), "r-7");
    reg7.try_register(CANARY).unwrap();
    reg7.register("4821");
    reg7.register("say \"hi\"");

    // Raw, URL-encoded and JSON-escaped spellings are all scrubbed (forms_of preserved over the scoped store).
    assert_eq!(reg7.redact_text(&format!("pw is {CANARY}")), "pw is [redacted]");
    let encoded = browse_core::secrets::encode_uri_component(CANARY);
    assert_eq!(reg7.redact_text(&format!("q={encoded}")), "q=[redacted]");
    assert_eq!(reg7.redact_text(r#"{"note":"say \"hi\""}"#), r#"{"note":"[redacted]"}"#);
    // Every occurrence is replaced in place (no per-form whole-text copy leaks the old buffer unzeroized).
    assert_eq!(reg7.redact_text(&format!("{CANARY} then {CANARY}")), "[redacted] then [redacted]");
    let mut structured = json!({ "value": CANARY, "pin": 4821 });
    reg7.redact_value(&mut structured);
    assert_eq!(structured, json!({ "value": "[redacted]", "pin": "[redacted]" }));

    // Isolation: tab 8 sees neither tab 7's values nor its scrubbing, and vice versa.
    let reg8 = tab_registry(&ctx, 8).await.unwrap();
    assert_eq!(reg8.raptor_id(), "tab", "a tab that is not a named Raptor keeps the fallback scope");
    assert!(reg8.is_empty());
    assert_eq!(reg8.redact_text(CANARY), CANARY);
    assert!(tab_values(&ctx, 8).await.is_empty());
    assert!(tab_values(&ctx, 7).await.iter().any(|value| value == CANARY));
    reg8.register(OTHER);
    assert_eq!(reg7.redact_text(OTHER), OTHER, "tab 8's value must not scrub tab 7 output");
    assert_eq!(reg8.redact_text(OTHER), "[redacted]");

    // B10 password targets still remember/dedupe/forget on the wired registry.
    let target = PasswordTarget { frame: "main".to_string(), generation: 1, selector: Some("#pw".to_string()), snapshot_ref: None };
    reg7.remember_password_target(target.clone());
    reg7.remember_password_target(target.clone());
    assert_eq!(reg7.password_targets(), vec![target.clone()]);
    reg7.forget_password_target(&target);
    assert!(reg7.password_targets().is_empty());
    reg7.remember_password_target(target);

    // Quota fails closed with a typed, value-free error (64/tab; 3 already held on tab 7).
    assert_eq!(reg7.try_register("").unwrap_err(), RegistryError::EmptyValue);
    let mut quota_error = None;
    for index in 0..128 {
        if let Err(error) = reg7.try_register(&format!("quota-{index}-value")) {
            quota_error = Some(error);
            break;
        }
    }
    let error = quota_error.expect("the 64/tab quota must refuse");
    assert_eq!(error, RegistryError::QuotaExceeded);
    let shown = format!("{error} {error:?}");
    assert!(!shown.contains(CANARY) && !shown.contains("quota-"), "{shown}");

    // clear() wipes values (zeroized scoped storage) and B10 targets: the canary is gone, text passes through.
    assert_eq!(reg7.clear(), 64);
    assert!(reg7.is_empty());
    assert!(reg7.values().is_empty());
    assert_eq!(reg7.redact_text(CANARY), CANARY);
    assert!(reg7.password_targets().is_empty(), "clear forgets remembered password targets too");

    // clear_raptor is the Raptor-wide wipe used when a Raptor is destroyed: it clears the scope and B10.
    reg7.try_register(CANARY).unwrap();
    reg7.remember_password_target(PasswordTarget { frame: "main".to_string(), generation: 2, selector: Some("#pw".to_string()), snapshot_ref: None });
    assert_eq!(reg7.clear_raptor(), 1);
    assert!(reg7.is_empty() && reg7.password_targets().is_empty());
    assert_eq!(reg7.redact_text(CANARY), CANARY);

    // Drop releases the registry (its scoped storage zeroizes on drop; the rowser-vault
    // registry_zeroize suite proves the wipe itself).
    let weak = {
        let registry = Arc::new(SecretRegistry::new());
        let weak = Arc::downgrade(&registry);
        registry.register(CANARY);
        assert_eq!(registry.values(), vec![CANARY.to_string()]);
        weak
    };
    assert!(weak.upgrade().is_none(), "dropping the last Arc drops the registry");
}

// ---------------------------------------------------------------------------
// G2: dispatch audit lines in the real relay log file

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A stub fill tool: success answers the blind-fill shape, failure answers an
/// error carrying a canary (the audit line must never carry it). It records its
/// audit facts exactly like a real fill does (begin, then finish/refuse), so the
/// dispatch must use the recorded reason and jti hash, never the error text.
struct StubFill {
    name: &'static str,
    fail: bool,
    jti_hash: Option<&'static str>,
    reason: Option<VaultAuditReason>,
}

#[async_trait]
impl Tool for StubFill {
    fn spec(&self) -> ToolSpec {
        ToolSpec { name: self.name.to_string(), description: "stub".into(), input_schema: json!({ "type": "object", "properties": {} }), output_schema: None }
    }
    async fn call(&self, _ctx: ToolContext, _args: Value) -> anyhow::Result<ToolOutput> {
        let token = browse_core::secrets::begin_fill_audit(Some(7));
        if let Some(reason) = self.reason {
            browse_core::secrets::refuse_fill_audit(token, reason);
        }
        if self.fail {
            Ok(ToolOutput::error(format!("could not mint a capability: the secret registry is unavailable ({DISPATCH_CANARY})")))
        } else {
            browse_core::secrets::finish_fill_audit(token, self.jti_hash);
            Ok(ToolOutput::text("[hidden: 7 characters]"))
        }
    }
}

/// A stub `execute`: records two inner fill facts (one success with a jti hash, one refusal) the way
/// fills made by a script in the same task would, and returns success.
struct StubExecute;

#[async_trait]
impl Tool for StubExecute {
    fn spec(&self) -> ToolSpec {
        ToolSpec { name: "execute".into(), description: "stub".into(), input_schema: json!({ "type": "object", "properties": {} }), output_schema: None }
    }
    async fn call(&self, _ctx: ToolContext, _args: Value) -> anyhow::Result<ToolOutput> {
        let filled = browse_core::secrets::begin_fill_audit(Some(11));
        browse_core::secrets::finish_fill_audit(filled, Some(INNER_JTI_HASH));
        let refused = browse_core::secrets::begin_fill_audit(Some(12));
        browse_core::secrets::refuse_fill_audit(refused, VaultAuditReason::RegistryUnavailable);
        Ok(ToolOutput::text("script ran"))
    }
}

#[tokio::test]
async fn vault_wiring_dispatch_and_helper_audit_lines_carry_ids_without_canary() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let scratch = Scratch(std::env::temp_dir().join(format!("browse-vault-wiring-{}-{nanos}", std::process::id())));
    let paths = Paths::rooted(scratch.0.join("browse"));
    let tools: Vec<Arc<dyn Tool>> = vec![
        Arc::new(StubFill { name: "fill_secret", fail: false, jti_hash: Some(FILL_JTI_HASH), reason: None }),
        Arc::new(StubFill { name: "vault_fill", fail: false, jti_hash: None, reason: None }),
        Arc::new(StubFill { name: "vault_totp", fail: true, jti_hash: None, reason: Some(VaultAuditReason::TargetMismatch) }),
    ];
    let options = browse_relay::ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..Default::default() };
    let handle = browse_relay::start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();

    // One log file, written by the real dispatch (`call_tool`) and the helper below.
    let log_path = scratch.0.join("relay.log");
    browse_relay::log::set_path(log_path.clone());

    let call = |name: &str, arguments: Value| {
        let relay = relay.clone();
        let name = name.to_string();
        async move { browse_relay::call_tool(&relay, ToolCallRequest { name, arguments }, None).await }
    };
    let filled = call("fill_secret", json!({ "tab": 7, "secret_ref": "vault://team/app/password", "selector": "#pw" })).await.unwrap();
    assert!(!filled.is_error, "{filled:?}");
    let vault_filled = call("vault_fill", json!({ "tab": 7, "secret_ref": "vault://team/app/password", "selector": "#pw" })).await.unwrap();
    assert!(!vault_filled.is_error, "{vault_filled:?}");
    let refused = call("vault_totp", json!({ "tab": 7, "secret_ref": "vault://team/app/otp", "selector": "#otp" })).await.unwrap();
    assert!(refused.is_error, "{refused:?}");

    // The helper path (what a caller with a jti/session supplies): ids render when valid,
    // an invalid session id is omitted without echoing it.
    let jti_hash = rowser_vault::jti_hash(CANARY_JTI);
    relay_vault_outcome(
        VaultAuditEvent::FillSucceeded,
        Some(7),
        &VaultAuditContext {
            raptor_id: Some("raptor-7"),
            session_id: Some("ses_test123"),
            hunt_id: Some("hunt-3"),
            imprint_id: Some("imprint-5"),
            jti_hash: Some(&jti_hash),
        },
        None,
    );
    relay_vault_outcome(
        VaultAuditEvent::FillRefused,
        Some(7),
        &VaultAuditContext { session_id: Some(&format!("bad id {CANARY}")), ..Default::default() },
        Some(VaultAuditReason::RegistryUnavailable),
    );

    handle.stop();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(10), handle.wait()).await;

    let logged = std::fs::read_to_string(&log_path).unwrap();
    let audit_lines: Vec<&str> = logged.lines().filter(|line| line.contains("vault_audit")).collect();
    assert_eq!(audit_lines.len(), 5, "{logged}");
    let succeeded: Vec<&&str> = audit_lines.iter().filter(|line| line.contains("event=vault.fill_succeeded")).collect();
    let refused_lines: Vec<&&str> = audit_lines.iter().filter(|line| line.contains("event=vault.fill_refused")).collect();
    assert_eq!(succeeded.len(), 3, "fill_secret + vault_fill dispatch lines + helper line: {logged}");
    assert_eq!(refused_lines.len(), 2, "vault_totp dispatch refusal + helper refusal: {logged}");
    for line in &audit_lines {
        assert!(line.contains(&format!("tab_hash={}", tab_ref_hash("7"))), "{line}");
        assert!(!line.contains(CANARY) && !line.contains(DISPATCH_CANARY) && !line.contains(CANARY_JTI), "{line}");
        assert!(!line.contains("vault://"), "no secret ref reaches an audit line: {line}");
    }
    for line in &succeeded {
        assert!(!line.contains("reason="), "{line}");
    }
    // The fill's own audit fact carries the jti hash (never the raw jti): only the fill_secret line has one.
    let jti_lines = succeeded.iter().filter(|line| line.contains(&format!("jti_hash={FILL_JTI_HASH}"))).count();
    assert_eq!(jti_lines, 1, "one line carries the recorded jti hash: {logged}");
    // The dispatch refusal uses the reason recorded at the refusal point (TargetMismatch), not the
    // error text: that text mentions the registry and a capability, which a substring map would misread.
    assert!(refused_lines.iter().any(|line| line.contains("reason=target_mismatch")), "{logged}");
    assert!(refused_lines.iter().any(|line| line.contains("reason=registry_unavailable")), "{logged}");
    assert!(!logged.contains("reason=capability_refused"), "the text is not the source of the reason: {logged}");

    // The helper line carries every Swarm id and the jti hash (never the raw jti/tab).
    let helper_line = succeeded.iter().find(|line| line.contains("raptor_id=")).expect("the helper line");
    for fragment in ["raptor_id=raptor-7", "session_id=ses_test123", "hunt_id=hunt-3", "imprint_id=imprint-5", &format!("jti_hash={jti_hash}")] {
        assert!(helper_line.contains(fragment), "{helper_line}");
    }
    // An invalid session id is omitted fail-closed, value never echoed (the helper refusal line).
    let helper_refusal = refused_lines.iter().find(|line| line.contains("reason=registry_unavailable")).expect("helper refusal");
    assert!(!helper_refusal.contains("session_id="), "{helper_refusal}");

    // Extras stay rejected on the closed field set, without echoing the canary.
    let error = VaultAuditRecord::from_field_pairs(&[("event", "vault.fill_succeeded"), ("secret", CANARY)]).unwrap_err();
    assert_eq!(error, AuditError::UnknownField);
    assert!(!format!("{error} {error:?}").contains(CANARY));
}

#[tokio::test]
async fn vault_wiring_execute_audits_each_inner_fill_once_without_its_own_line() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let scratch = Scratch(std::env::temp_dir().join(format!("browse-vault-execute-{}-{nanos}", std::process::id())));
    let paths = Paths::rooted(scratch.0.join("browse"));
    let tools: Vec<Arc<dyn Tool>> = vec![Arc::new(StubExecute)];
    let options = browse_relay::ServeOptions { port: Some(0), paths, version: "0.0.0-test".into(), firefox: None, ..Default::default() };
    let handle = browse_relay::start(options, tools).await.expect("the test relay starts");
    let relay = handle.relay.clone();
    let log_path = scratch.0.join("relay.log");
    browse_relay::log::set_path(log_path.clone());

    let output = browse_relay::call_tool(
        &relay,
        ToolCallRequest {
            name: "execute".into(),
            arguments: json!({ "code": "await browse.fill_secret({ tab: 11 }); await browse.fill_secret({ tab: 12 });" }),
        },
        None,
    )
    .await
    .unwrap();
    assert!(!output.is_error, "{output:?}");
    handle.stop();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(10), handle.wait()).await;

    let logged = std::fs::read_to_string(&log_path).unwrap();
    let audit_lines: Vec<&str> = logged.lines().filter(|line| line.contains("vault_audit")).collect();
    assert_eq!(audit_lines.len(), 2, "one line per inner fill, none for execute itself: {logged}");
    let filled = audit_lines.iter().find(|line| line.contains("event=vault.fill_succeeded")).expect("the successful inner fill");
    assert!(filled.contains(&format!("tab_hash={}", tab_ref_hash("11"))) && filled.contains(&format!("jti_hash={INNER_JTI_HASH}")), "{filled}");
    let refused = audit_lines.iter().find(|line| line.contains("event=vault.fill_refused")).expect("the refused inner fill");
    assert!(refused.contains(&format!("tab_hash={}", tab_ref_hash("12"))) && refused.contains("reason=registry_unavailable"), "{refused}");
}
