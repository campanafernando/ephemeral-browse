//! `fill_secret`: blind injection of a `vault://` secret into a text field.
//!
//! The value is resolved inside Rust and only ever handed to the page's fill call. The guard order is target →
//! tab allowlist on the element's frame → resolve (once) → ref↔origin pair binding → fill-time re-check on the
//! element actually filled. The value is registered in the tab's secret registry before the first fill attempt, so
//! snapshots, eval results, captures and tool errors for this tab afterwards have it replaced with `[redacted]` —
//! at any length. The site still receives the value when filled; that is the honest limit of blind injection.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use browse_core::secrets::{
    CAPABILITY_ENV, FillAuditToken, PasswordTarget, ResolvedSecret, SecretRef, SecretRegistry, SecretResolveContext, SecretResolver, SecretValue,
    begin_fill_audit, capability_flag_on, finish_fill_audit, refuse_fill_audit, retry_fill_audit, tab_registry,
};
use browse_core::{TabId, ToolContext, ToolOutput, sha256_hex};
use rowser_vault::{
    BlindFillTarget, CapabilityGate, FieldIdentity, FillError, FillOutcome, FillRequest, ResolvedFillSecret, SecretValue as VaultSecretValue, VaultAuditReason,
};
use serde_json::{Value, json};

use crate::actions;
use crate::aftermath::AfterOptions;
use crate::input::{Input, Interrupted};
use crate::page::{Element, TabPage, v};
use crate::target::{self, ResolveOptions, Spec};
use crate::tools::{Ctx, bool_arg, open_input, run_action, str_arg, target_label, timeout_arg};

/// How long one resolve may take; the whole call is bounded by the tool timeout on top of this.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);
/// B10 sensitive window after an automatic TOTP code fill into a text field (<= 30 s; cleared
/// earlier by navigation/submit/clear API). No code/seed is stored in the window.
pub(crate) const TOTP_SENSITIVE_WINDOW: Duration = Duration::from_secs(30);

/// Capability gating: `OPENCODE_BROWSER_CAPABILITY=1|true|yes` enables the
/// capability path; anything else (including unset) is off and fills keep the
/// legacy headerless resolve. The panel mints (lane 02 wire spec); the relay
/// resolver carries. With the flag on, `fill_secret` computes the field hash
/// live from the resolved element (after the tab-allowlist check) and passes
/// `{tab, field_hash}` through the resolver trait's capability context; a
/// resolver without capability support refuses fail-closed before any
/// resolve instead of silently going headerless. The variable and its
/// truthiness live in `browse_core::secrets` (shared with the relay resolver).
fn capability_enabled() -> bool {
    capability_flag_on(std::env::var(CAPABILITY_ENV).ok().as_deref())
}

/// The field-hash normalizer (security-blind SS3.2): first 16 hex of
/// `sha256("v1|"+tag+"|"+type+"|"+name+"|"+id+"|"+autocomplete+"|"+origin)`
/// over the resolved element's attributes, never the agent's selector text.
/// Tag/type/name/autocomplete are trimmed and lowercased (autocomplete
/// whitespace-collapsed); `origin` is the caller-normalized frame origin.
/// Unstable generated ids (a run of >= 3 digits, a UUID-shaped value, or a
/// `:`-bearing React-style id) are dropped to the empty string, so a password
/// field keeps one stable hash across framework re-renders. Unit-tested with
/// pinned vectors below, and over live-shaped `inputState` payloads via
/// [field_hash_from_input_state]. The digest is the shared `browse_core` one (public inputs only --
/// this is identification, not authentication).
pub(crate) fn field_hash(tag: &str, ty: &str, name: &str, id: &str, autocomplete: &str, origin: &str) -> String {
    let material = format!(
        "v1|{}|{}|{}|{}|{}|{}",
        tag.trim().to_ascii_lowercase(),
        ty.trim().to_ascii_lowercase(),
        name.trim().to_ascii_lowercase(),
        stable_field_id(id),
        autocomplete.to_ascii_lowercase().split_whitespace().collect::<Vec<_>>().join(" "),
        origin.trim().to_ascii_lowercase(),
    );
    sha256_hex(material.as_bytes())[..16].to_string()
}

fn stable_field_id(raw: &str) -> String {
    let id = raw.trim();
    if id.is_empty() || id.contains(':') {
        return String::new();
    }
    let mut digit_run = 0usize;
    for ch in id.chars() {
        if ch.is_ascii_digit() {
            digit_run += 1;
            if digit_run >= 3 {
                return String::new();
            }
        } else {
            digit_run = 0;
        }
    }
    let parts: Vec<&str> = id.split('-').collect();
    let uuid_shape =
        parts.len() == 5 && [8usize, 4, 4, 4, 12].iter().zip(&parts).all(|(len, part)| part.len() == *len && part.chars().all(|c| c.is_ascii_hexdigit()));
    if uuid_shape {
        return String::new();
    }
    id.to_string()
}

/// The field hash over one live `inputState` payload (see `helpers.js`): the resolved element's
/// tag/type/name/id/autocomplete plus the frame origin, through the pinned normalizer. `None` -- fail
/// closed -- when the element is gone (`"notconnected"`) or the payload carries no tag, so a stale helper
/// version can never silently bind a capability to an empty-tag hash.
fn field_hash_from_input_state(state: &Value, origin: &str) -> Option<String> {
    if state.as_str() == Some("notconnected") {
        return None;
    }
    let tag = state.get("tag")?.as_str()?;
    if tag.trim().is_empty() {
        return None;
    }
    let get = |key: &str| state.get(key).and_then(Value::as_str).unwrap_or("");
    Some(field_hash(tag, get("type"), get("name"), get("id"), get("autocomplete"), origin))
}

/// The capability context for one fill: the page's tab and the live field hash over the resolved element.
/// Any failure (no origin, unreadable or disconnected element) refuses with the generic mint refusal; the
/// caller runs this only after the tab-allowlist check and only when the resolver supports the context.
async fn capability_context(c: &Ctx, element: &Element, frame_origin: Option<&str>, reference: &SecretRef) -> Result<SecretResolveContext> {
    let refuse = || anyhow!("could not mint a secret capability for {reference}, so nothing was filled");
    let origin = frame_origin.ok_or_else(refuse)?;
    let state = c.page.call_element(element, "inputState", vec![], false).await.map_err(|_| refuse())?;
    let field_hash = field_hash_from_input_state(&state, origin).ok_or_else(refuse)?;
    Ok(SecretResolveContext { tab: c.page.tab().to_string(), field_hash })
}

/// Resolve exactly once, with the capability context when the flag built one. A context on a resolver
/// without capability support refuses before any resolve -- never a headerless fill under the flag. The
/// resolver's own error text is never forwarded: it may carry the value it failed on. Each refusal
/// records its closed audit reason at the point it is decided.
async fn resolve_once(
    resolver: &Arc<dyn SecretResolver>,
    reference: &SecretRef,
    frame_origin: Option<&str>,
    context: Option<&SecretResolveContext>,
    bound: Duration,
    audit: Option<FillAuditToken>,
) -> Result<ResolvedSecret> {
    if context.is_some() && !resolver.supports_capability_context() {
        refuse_fill_audit(audit, VaultAuditReason::CapabilityRefused);
        bail!("could not mint a secret capability for {reference}, so nothing was filled");
    }
    let outcome = tokio::time::timeout(bound, async {
        match context {
            Some(ctx) => resolver.resolve_with_context(reference, frame_origin, Some(ctx)).await,
            None => resolver.resolve_in_context(reference, frame_origin).await,
        }
    })
    .await;
    match outcome {
        Ok(Ok(resolved)) => Ok(resolved),
        Ok(Err(error)) => {
            // Typed failures classify structurally; anything else is the resolver being unavailable.
            let reason = match error.downcast_ref::<browse_core::secrets::SecretResolveError>() {
                Some(browse_core::secrets::SecretResolveError::CapabilityRefused) => VaultAuditReason::CapabilityRefused,
                _ => VaultAuditReason::VaultUnavailable,
            };
            refuse_fill_audit(audit, reason);
            bail!("could not resolve {reference}: the resolver failed, so nothing was filled");
        }
        Err(_) => {
            refuse_fill_audit(audit, VaultAuditReason::VaultUnavailable);
            bail!("could not resolve {reference} within {} ms: the resolver timed out, so nothing was filled", bound.as_millis());
        }
    }
}

/// What [fill_secret_with] writes into the field: the resolved secret itself, or an RFC 6238 TOTP
/// code derived from it at `time_unix` (base32 seed, SHA-1, 6 digits, 30 s step).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transform {
    Raw,
    Totp(i64),
}

pub(crate) async fn fill_secret(ctx: ToolContext, args: Value) -> Result<ToolOutput> {
    fill_secret_with(ctx, args, Transform::Raw).await
}

/// `vault_totp`: the same blind resolution and guardrails as `fill_secret`, but the field receives a
/// TOTP code derived from the resolved base32 seed instead of the seed itself.
pub(crate) async fn vault_totp(ctx: ToolContext, args: Value) -> Result<ToolOutput> {
    vault_totp_at(ctx, args, unix_now()?).await
}

/// [vault_totp] at an injected Unix time, so RFC vectors are pinned without touching the clock.
pub(crate) async fn vault_totp_at(ctx: ToolContext, args: Value, time_unix: i64) -> Result<ToolOutput> {
    fill_secret_with(ctx, args, Transform::Totp(time_unix)).await
}

fn unix_now() -> Result<i64> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| anyhow!("the system clock is before the Unix epoch, so no TOTP code was generated"))?
        .as_secs();
    i64::try_from(seconds).map_err(|_| anyhow!("the system clock is out of range, so no TOTP code was generated"))
}

async fn fill_secret_with(ctx: ToolContext, args: Value, transform: Transform) -> Result<ToolOutput> {
    let tool = match transform {
        Transform::Raw => "fill_secret",
        Transform::Totp(_) => "vault_totp",
    };
    // One audit fact per fill attempt, updated in place: the relay dispatch emits it as a closed
    // `VaultAuditRecord` line (also for fills made inside `execute`), or nothing outside the relay.
    let audit = begin_fill_audit(args.get("tab").and_then(Value::as_i64));
    // Parse first: an invalid ref or a missing target refuses before the page is touched and before any resolve.
    let (reference, spec) = parse_secret_args_for(&args, tool).map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    let resolver = ctx.browser.secret_resolver().ok_or_else(|| {
        let cause = ctx.browser.secret_resolver_error().map(|error| format!(": {error}")).unwrap_or_default();
        refused(
            anyhow!("no secret resolver is configured{cause}, so {reference} cannot be filled; nothing was filled"),
            audit,
            VaultAuditReason::VaultUnavailable,
        )
    })?;
    let c = open_input(&ctx, &args, tool).await.map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    let timeout = timeout_arg(&args, crate::tools::ACTION_TIMEOUT_MS);
    let force = bool_arg(&args, "force");
    run_action(&c, AfterOptions::default(), move |c, input, out| {
        Box::pin(async move {
            // Target first, then the tab check on that element's frame: an invalid target or a refused frame means
            // the resolver is never called.
            let first = target::resolve(&c.page, &c.tab_state, &spec, ResolveOptions { timeout, act: true })
                .await
                .map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
            // The frame generation captured before the resolve (TOCTOU): the fill-time re-check refuses on a flip.
            let (frame_url, generation) =
                frame_url_generation(&c.page, &first.element).map_err(|error| refused(error, audit, VaultAuditReason::TargetMismatch))?;
            let expected_frame = (first.element.frame.clone(), generation);
            check_target(c, &frame_url, &[]).await.map_err(|error| refused(error, audit, VaultAuditReason::TargetMismatch))?;

            // Capability path (SS3): with the flag on, this fill must carry a
            // panel-minted capability bound to (ref, frame origin, tab,
            // field-hash). After the tab-allowlist check above: a resolver
            // without capability support refuses here, before any resolve;
            // a capable one receives the live `{tab, field_hash}` context
            // and performs the mint+resolve itself. Flag off: unchanged
            // legacy path (no live read, no context).
            let bound = timeout.min(RESOLVE_TIMEOUT);
            let frame_origin = origin_of(&frame_url);
            let context = if capability_enabled() {
                if !resolver.supports_capability_context() {
                    refuse_fill_audit(audit, VaultAuditReason::CapabilityRefused);
                    bail!("could not mint a secret capability for {reference}, so nothing was filled");
                }
                Some(
                    capability_context(c, &first.element, frame_origin.as_deref(), &reference)
                        .await
                        .map_err(|error| refused(error, audit, VaultAuditReason::CapabilityRefused))?,
                )
            } else {
                None
            };

            // Resolve exactly once, even if the fill below retries on a stale element.
            let resolved = resolve_once(&resolver, &reference, frame_origin.as_deref(), context.as_ref(), bound, audit).await?;
            // Pair binding: the ref's own origins must include this frame's origin, not only the tab allowlist.
            check_target(c, &frame_url, resolved.origins()).await.map_err(|error| refused(error, audit, VaultAuditReason::TargetMismatch))?;

            // The value that will be typed: the resolved secret, or a TOTP code derived from it. The code
            // lives in its own zeroizing SecretValue and the resolved seed is zeroized when `resolved`
            // drops; neither ever reaches output, errors or logs.
            let code;
            let value = match transform {
                Transform::Raw => resolved.value(),
                Transform::Totp(time_unix) => {
                    code = totp_code_value(resolved.value().expose(), time_unix).map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
                    &code
                }
            };
            let chars = value.chars();
            let registry = tab_registry(&c.ctx, c.page.tab()).await.map_err(|error| refused(error, audit, VaultAuditReason::RegistryUnavailable))?;
            // Fail closed on a registry quota/error: never type a value this tab cannot scrub afterwards.
            // The error is a static label (no value), safe to surface as-is.
            registry
                .try_register(value.expose())
                .map_err(|error| refused(anyhow!("{error}, so nothing was filled"), audit, VaultAuditReason::RegistryUnavailable))?;

            let label =
                fill_with_one_stale_retry(c, input, &spec, value.expose(), timeout, force, resolved.origins(), &registry, &expected_frame, audit).await?;
            if matches!(transform, Transform::Totp(_)) {
                // B10: the TOTP code sits in a text field and pixels are not redacted, so refuse
                // captures on this tab for a bounded window (<=30 s) or until submit/navigation.
                mark_totp_sensitive_window(&c.tab_state, &c.page);
            }
            finish_fill_audit(audit, resolved.jti_hash());
            out.insert("ref".into(), json!(reference.to_string()));
            out.insert("target".into(), label);
            out.insert("filled".into(), json!(format!("[hidden: {chars} characters]")));
            Ok(())
        })
    })
    .await
}

/// Records the closed audit reason at a refusal point (when a dispatch sink is in scope) and returns the
/// error unchanged: the reason is decided by the failure's kind, never by its text.
fn refused(error: anyhow::Error, audit: Option<FillAuditToken>, reason: VaultAuditReason) -> anyhow::Error {
    refuse_fill_audit(audit, reason);
    error
}

/// The secret ref and the target spec from `fill_secret` arguments. The vault ref rides in `secret_ref`, or in
/// `ref` when it starts with `vault://`; the target is a `selector`, a `target_ref`, or a snapshot `ref` when
/// `secret_ref` named the secret.
#[cfg(test)]
pub(crate) fn parse_secret_args(args: &Value) -> Result<(SecretRef, Spec)> {
    parse_secret_args_for(args, "fill_secret")
}

/// [parse_secret_args] with the tool name in its refusals: `vault_totp` takes the same arguments.
fn parse_secret_args_for(args: &Value, tool: &str) -> Result<(SecretRef, Spec)> {
    let secret_ref = str_arg(args, "secret_ref").filter(|text| !text.trim().is_empty());
    let plain_ref = str_arg(args, "ref").filter(|text| !text.trim().is_empty());
    let raw = secret_ref
        .or_else(|| plain_ref.filter(|text| text.trim().starts_with("vault://")))
        .ok_or_else(|| anyhow!("{tool} needs a secret ref: secret_ref (or ref) like vault://team/app/password"))?;
    let reference = SecretRef::parse(raw)?;
    let selector = str_arg(args, "selector").filter(|text| !text.trim().is_empty());
    let target_ref = str_arg(args, "target_ref")
        .filter(|text| !text.trim().is_empty())
        .or_else(|| secret_ref.and(plain_ref).filter(|text| !text.trim().starts_with("vault://")));
    let spec = match (selector, target_ref) {
        (Some(selector), _) => Spec::Selector(selector.to_string()),
        (None, Some(reference_ref)) => Spec::Ref(reference_ref.trim().to_string()),
        (None, None) => bail!("{tool} needs a target: a selector, or the field's snapshot ref"),
    };
    Ok((reference, spec))
}

/// The TOTP code for `time_unix` from a base32 seed (RFC 6238 defaults: SHA-1, 6 digits, 30 s),
/// held in a zeroizing [SecretValue]. Any unusable seed (bad base32, empty, shorter than RFC 4226's
/// 128 bits) refuses generically: no error string carries the seed or a code.
fn totp_code_value(seed: &str, time_unix: i64) -> Result<SecretValue> {
    let refuse = || anyhow!("the secret is not a usable TOTP seed (base32, at least 128 bits), so nothing was filled");
    let decoded = rowser_vault::decode_base32(seed).map_err(|_| refuse())?;
    let code = rowser_vault::Totp::new(decoded).code_at(time_unix).map_err(|_| refuse())?;
    SecretValue::new(code).map_err(|_| refuse())
}

/// `scheme://authority` of a frame URL, lowercased (userinfo kept); None when the URL names no authority.
/// Shared core normalizer (ORIGIN-DUP), this caller's flags pinned by `origin_of_matches_pinned_table`.
fn origin_of(url: &str) -> Option<String> {
    browse_core::origin::origin_of(
        url,
        browse_core::origin::OriginOptions { userinfo: browse_core::origin::Userinfo::Keep, lowercase: true, ..Default::default() },
    )
}

fn frame_url_generation(page: &TabPage, element: &Element) -> Result<(String, u64)> {
    let info = page.frame(&element.frame).ok_or_else(|| anyhow!("The field's frame is gone (it navigated away or was removed), so no secret was filled"))?;
    if info.url.is_empty() {
        bail!("The field's frame has no URL yet, so no secret was filled where it cannot be checked");
    }
    Ok((info.url, info.generation))
}

async fn check_target(c: &Ctx, frame_url: &str, origins: &[String]) -> Result<()> {
    c.ctx.browser.check_secret_target(c.page.tab(), frame_url, origins).await
}

/// One fill attempt: re-resolve the target, refuse non-text kinds, wait until editable/reachable, re-check the
/// frame at fill time, then fill. A stale first attempt is retried once by the caller without re-resolving.
/// Returns the label and, for a password-typed field, how to find it again (remembered for the B10 guard).
#[allow(clippy::too_many_arguments)]
async fn fill_attempt(
    c: &Ctx,
    input: &mut Input<'_>,
    spec: &Spec,
    text: &str,
    timeout: Duration,
    force: bool,
    origins: &[String],
    expected_frame: &(String, u64),
    audit: Option<FillAuditToken>,
) -> Result<(Value, Option<PasswordTarget>)> {
    let resolved = target::resolve(&c.page, &c.tab_state, spec, ResolveOptions { timeout, act: true })
        .await
        .map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    let kind = c.page.call_element(&resolved.element, "kind", vec![], false).await.map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    match kind.as_str().unwrap_or("other") {
        "checkbox" | "radio" | "select" | "select-multiple" | "file" => {
            refuse_fill_audit(audit, VaultAuditReason::InvalidRequest);
            bail!("fill_secret fills text fields, not a {} ({})", kind.as_str().unwrap_or("other"), target_label(spec, &resolved.label))
        }
        _ => {}
    }
    // Live input type: a password field is remembered so captures can refuse while the site shows it in plain text.
    let live = c.page.call_element(&resolved.element, "inputState", vec![], false).await.unwrap_or(Value::Null);
    let password_target = live.get("type").and_then(Value::as_str) == Some("password");
    let deadline = Instant::now() + timeout;
    actions::wait_editable(&c.page, &resolved, deadline, force).await.map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    let resolved = actions::ensure_reachable(&c.page, &c.tab_state, input, spec, deadline, force)
        .await
        .map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    // Re-check at fill time on the element actually about to be filled: a navigation since the first check (or a
    // re-resolution onto another frame) refuses here, still before any fill call. The generation captured before
    // the resolve must still match: a new document in the same frame (even at the same URL) is a different page
    // than the one that was checked, so it refuses too (TOCTOU).
    let (frame_url, generation) = frame_url_generation(&c.page, &resolved.element).map_err(|error| refused(error, audit, VaultAuditReason::TargetMismatch))?;
    if generation != expected_frame.1 || resolved.element.frame != expected_frame.0 {
        refuse_fill_audit(audit, VaultAuditReason::TargetMismatch);
        bail!("the field's frame changed while the secret was being resolved, so nothing was filled");
    }
    check_target(c, &frame_url, origins).await.map_err(|error| refused(error, audit, VaultAuditReason::TargetMismatch))?;
    let label = target_label(spec, &resolved.label);
    let state =
        c.page.call_element(&resolved.element, "fill", vec![v(text)], true).await.map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
    match state.as_str() {
        Some("needsinput") => {
            let focused = c
                .page
                .call_element(&resolved.element, "isFocused", vec![], false)
                .await
                .map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
            if focused.as_bool() != Some(true) {
                refuse_fill_audit(audit, VaultAuditReason::InvalidRequest);
                bail!("{} did not take focus (it may be disabled, hidden, covered or not editable), so nothing was typed", label);
            }
            input.insert_text(text).await.map_err(|error| refused(error, audit, VaultAuditReason::InvalidRequest))?;
        }
        Some("error:notconnected") => {
            refuse_fill_audit(audit, VaultAuditReason::InvalidRequest);
            bail!("{} was removed from the page while filling it", label);
        }
        _ => {}
    }
    let target = password_target.then(|| {
        let (selector, snapshot_ref) = match spec {
            Spec::Selector(selector) => (Some(selector.clone()), None),
            Spec::Ref(reference) => (None, Some(reference.clone())),
        };
        PasswordTarget { frame: resolved.element.frame.clone(), generation, selector, snapshot_ref }
    });
    Ok((label, target))
}

#[allow(clippy::too_many_arguments)]
async fn fill_with_one_stale_retry(
    c: &Ctx,
    input: &mut Input<'_>,
    spec: &Spec,
    text: &str,
    timeout: Duration,
    force: bool,
    origins: &[String],
    registry: &Arc<SecretRegistry>,
    expected_frame: &(String, u64),
    audit: Option<FillAuditToken>,
) -> Result<Value> {
    let mut attempt = 0;
    loop {
        attempt += 1;
        match fill_attempt(c, input, spec, text, timeout, force, origins, expected_frame, audit).await {
            Ok((label, password_target)) => {
                if let Some(target) = password_target {
                    registry.remember_password_target(target);
                }
                return Ok(label);
            }
            Err(error) if attempt == 1 && (crate::page::is_stale(&error) || error.to_string().contains("navigated or re-rendered")) => {
                retry_fill_audit(audit);
                continue;
            }
            Err(error) => return Err(scrub_error(registry, error)),
        }
    }
}

fn scrub_error(registry: &SecretRegistry, error: anyhow::Error) -> anyhow::Error {
    if error.downcast_ref::<Interrupted>().is_some() {
        return error;
    }
    anyhow!(registry.redact_text(&format!("{error:#}")))
}

// ---------------------------------------------------------------------------
// P5-05: blind fill through the rowser-vault engine.
//
// The adapter below is the browser half of `rowser_vault::blind_fill`: live
// identity, one resolve, frame allowlist + TOCTOU re-check, registry, and an
// isolated-world insert. It is deliberately NOT on the `fill_secret` path yet
// (v1 behavior stays pinned byte-for-byte); the next capability flag flip calls
// `blind_fill_in_raptor` from the fill path.

/// Runs one blind fill for `spec`/`request`. Resolves once, re-checks the
/// frame/generation before typing and returns only `[hidden: N characters]`.
#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) async fn blind_fill_in_raptor(
    c: &Ctx,
    input: &mut Input<'_>,
    spec: &Spec,
    request: FillRequest<'_>,
    gate: CapabilityGate<'_>,
    timeout: Duration,
    force: bool,
    now_unix: u64,
) -> Result<FillOutcome> {
    let mut target = RaptorBlindFill { c, input, spec, timeout, force, last_element: None };
    rowser_vault::blind_fill(&mut target, &request, gate, now_unix).await.map_err(|error| anyhow!("the blind fill was refused: {error}"))
}

struct RaptorBlindFill<'c, 'i, 'p> {
    c: &'c Ctx,
    input: &'i mut Input<'p>,
    spec: &'c Spec,
    timeout: Duration,
    force: bool,
    /// The element re-checked immediately before the insert.
    last_element: Option<Element>,
}

impl RaptorBlindFill<'_, '_, '_> {
    async fn live_identity(&self) -> Result<FieldIdentity, FillError> {
        let resolved = target::resolve(&self.c.page, &self.c.tab_state, self.spec, ResolveOptions { timeout: self.timeout, act: true })
            .await
            .map_err(|_| FillError::TargetUnavailable)?;
        let (frame_url, generation) = frame_url_generation(&self.c.page, &resolved.element).map_err(|_| FillError::TargetUnavailable)?;
        check_target(self.c, &frame_url, &[]).await.map_err(|_| FillError::TargetUnavailable)?;
        let origin = origin_of(&frame_url).ok_or(FillError::TargetMismatch)?;
        Ok(FieldIdentity { tab: self.c.page.tab().to_string(), frame: resolved.element.frame.clone(), generation, origin })
    }
}

#[async_trait]
impl BlindFillTarget for RaptorBlindFill<'_, '_, '_> {
    async fn identity(&self) -> Result<FieldIdentity, FillError> {
        self.live_identity().await
    }

    async fn resolve(&self, reference: &str, origin: &str) -> Result<ResolvedFillSecret, FillError> {
        let resolver = self.c.ctx.browser.secret_resolver().ok_or(FillError::TargetUnavailable)?;
        let reference = SecretRef::parse(reference).map_err(|_| FillError::InvalidRequest("secret_ref"))?;
        let bound = self.timeout.min(RESOLVE_TIMEOUT);
        let resolved = tokio::time::timeout(bound, resolver.resolve_in_context(&reference, Some(origin)))
            .await
            .map_err(|_| FillError::TargetUnavailable)?
            .map_err(|_| FillError::TargetUnavailable)?;
        ResolvedFillSecret::new(VaultSecretValue::from(resolved.value().expose()), resolved.origins().to_vec())
    }

    async fn recheck(&mut self, _expected: &FieldIdentity) -> Result<FieldIdentity, FillError> {
        let resolved = target::resolve(&self.c.page, &self.c.tab_state, self.spec, ResolveOptions { timeout: self.timeout, act: true })
            .await
            .map_err(|_| FillError::TargetUnavailable)?;
        let (frame_url, generation) = frame_url_generation(&self.c.page, &resolved.element).map_err(|_| FillError::TargetUnavailable)?;
        check_target(self.c, &frame_url, &[]).await.map_err(|_| FillError::TargetUnavailable)?;
        let deadline = Instant::now() + self.timeout;
        actions::wait_editable(&self.c.page, &resolved, deadline, self.force).await.map_err(|_| FillError::TargetUnavailable)?;
        let origin = origin_of(&frame_url).ok_or(FillError::TargetMismatch)?;
        let identity = FieldIdentity { tab: self.c.page.tab().to_string(), frame: resolved.element.frame.clone(), generation, origin };
        self.last_element = Some(resolved.element);
        Ok(identity)
    }

    async fn register_for_scrub(&self, _tab: &str, value: &str) -> Result<(), FillError> {
        let registry = tab_registry(&self.c.ctx, self.c.page.tab()).await.map_err(|_| FillError::RegistryUnavailable)?;
        registry.try_register(value).map_err(|_| FillError::RegistryUnavailable)?;
        Ok(())
    }

    async fn insert_isolated(&mut self, _handle: &rowser_vault::FieldHandle, value: &str) -> Result<(), FillError> {
        let element = self.last_element.take().ok_or(FillError::TargetUnavailable)?;
        // Isolated world on purpose: the value never reaches the main world.
        let state = self.c.page.call_element(&element, "fill", vec![v(value)], true).await.map_err(|_| FillError::FillRefused)?;
        match state.as_str() {
            Some("needsinput") => {
                let focused = self.c.page.call_element(&element, "isFocused", vec![], false).await.map_err(|_| FillError::FillRefused)?;
                if focused.as_bool() != Some(true) {
                    return Err(FillError::FillRefused);
                }
                self.input.insert_text(value).await.map_err(|_| FillError::FillRefused)?;
            }
            Some("error:notconnected") => return Err(FillError::FillRefused),
            _ => {}
        }
        Ok(())
    }
}

/// Scrubs this tab's filled secrets from tool text (snapshot output). No registry yet, or none filled: unchanged.
pub(crate) async fn scrub_text(ctx: &ToolContext, tab: TabId, text: &str) -> String {
    match tab_registry(ctx, tab).await {
        Ok(registry) if !registry.is_empty() => registry.redact_text(text),
        _ => text.to_string(),
    }
}

/// Scrubs this tab's filled secrets from a structured result (eval output), at any length and encoding.
pub(crate) async fn scrub_value(ctx: &ToolContext, tab: TabId, value: &mut Value) {
    if let Ok(registry) = tab_registry(ctx, tab).await
        && !registry.is_empty()
    {
        registry.redact_value(value);
    }
}

/// The generic refusal while a filled password field is revealed (B10). No element, ref or value detail: the
/// message must be safe to log and to show any caller.
pub(crate) const REVEALED_PASSWORD_REFUSAL: &str = "re-mask the password field before capturing: a password field filled on this tab is currently shown in plain text (a show-password toggle is on), and a capture would leak it. Restore the field to a password type (toggle show password off), then capture again.";

/// Generic B10 refusal for the bounded sensitive window after an automatic TOTP code fill into a
/// text field (no code, seed, ref or page text in the message).
pub(crate) const SENSITIVE_FILL_REFUSAL: &str = "capture refused: a TOTP code filled on this tab may still be on screen (B10 sensitive window, at most 30 seconds or until submit/navigation). Submit or wait for the window to end, then capture again.";

/// Start/refresh the B10 sensitive window for this tab after a TOTP code fill.
fn mark_totp_sensitive_window(tab_state: &crate::state::PageTab, page: &Arc<TabPage>) {
    let main = page.main_frame();
    let main_generation = page.frame(&main).map(|frame| frame.generation).unwrap_or(0);
    let main_url = page.main_url();
    *tab_state.sensitive_window.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(crate::state::SensitiveCaptureWindow {
        until: Instant::now() + TOTP_SENSITIVE_WINDOW.min(Duration::from_secs(30)),
        main_frame: main,
        main_generation,
        main_url,
    });
}

/// Clear the B10 sensitive window now (used by submit/navigation hooks and tests). No secret is
/// stored, so clearing only drops ids/timestamps.
pub(crate) fn clear_sensitive_fill_window(tab_state: &crate::state::PageTab) {
    *tab_state.sensitive_window.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// Whether the sensitive TOTP fill window is still active for this page/tab. Expires on TTL or
/// when the main frame document/URL changed (navigation/submit), failing open only after expiry.
pub(crate) fn sensitive_fill_active(page: &Arc<TabPage>, tab_state: &crate::state::PageTab) -> bool {
    let mut slot = tab_state.sensitive_window.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(window) = slot.as_ref() else { return false };
    if Instant::now() >= window.until {
        *slot = None;
        return false;
    }
    let main = page.main_frame();
    let generation = page.frame(&main).map(|frame| frame.generation);
    let url = page.main_url();
    if window.main_frame != main || generation != Some(window.main_generation) || window.main_url != url {
        *slot = None;
        return false;
    }
    true
}

/// Whether this tab has any filled secret registered (B9).
pub(crate) async fn registry_non_empty(ctx: &ToolContext, tab: TabId) -> bool {
    matches!(tab_registry(ctx, tab).await, Ok(registry) if !registry.is_empty())
}

/// B10: refuse a capture while a remembered password field is visible with a live `type` other than `password`.
/// Element handles do not survive a tool call, so each remembered field is re-resolved by its spec and checked
/// in its remembered frame generation; only a field whose frame is gone or whose document changed is forgotten.
/// Runs before any capture call; a re-masked or hidden field does not refuse. A live read that fails for a
/// transient reason (a timeout included) fails closed with the same generic refusal, keeping the guard.
pub(crate) async fn refuse_if_password_revealed(ctx: &ToolContext, page: &Arc<TabPage>, tab_state: &crate::state::PageTab) -> Result<()> {
    // B10 TOTP sensitive window first: the code was filled into a text field; any capture while
    // it may still be visible is refused (TTL <= 30 s, cleared by navigation/submit/clear API).
    if sensitive_fill_active(page, tab_state) {
        bail!("{SENSITIVE_FILL_REFUSAL}");
    }
    let Ok(registry) = tab_registry(ctx, page.tab()).await else { return Ok(()) };
    for target in registry.password_targets() {
        let spec = match (&target.selector, &target.snapshot_ref) {
            (Some(selector), _) => Spec::Selector(selector.clone()),
            (_, Some(reference)) => Spec::Ref(reference.clone()),
            (None, None) => {
                registry.forget_password_target(&target);
                continue;
            }
        };
        let resolved = match target::resolve(page, tab_state, &spec, ResolveOptions { timeout: Duration::from_secs(2), act: false }).await {
            Ok(resolved) => resolved,
            Err(error) => {
                // Identity miss only: the remembered frame is detached or its document changed, so the field
                // cannot be the one that was filled any more. A timeout or any other live-read error proves
                // nothing about the field, so the guard stays and the call fails closed (same generic refusal
                // as the inputState branch below) instead of silently forgetting it.
                let frame_gone =
                    error.downcast_ref::<crate::target::TargetGone>().is_some_and(|gone| matches!(gone, crate::target::TargetGone::DetachedFrame(_)));
                let document_changed = page.frame(&target.frame).map(|frame| frame.generation) != Some(target.generation);
                if frame_gone || document_changed {
                    registry.forget_password_target(&target);
                    continue;
                }
                bail!("{REVEALED_PASSWORD_REFUSAL}");
            }
        };
        // Identity, not just resolvability: the same frame at the same generation as when it was filled. A
        // spec that now lands elsewhere (a new document, a reassigned ref) is a different element; forget it.
        let generation = page.frame(&resolved.element.frame).map(|frame| frame.generation);
        if resolved.element.frame != target.frame || generation != Some(target.generation) {
            registry.forget_password_target(&target);
            continue;
        }
        match page.call_element(&resolved.element, "inputState", vec![], false).await {
            Ok(state) => {
                let live_type = state.get("type").and_then(Value::as_str).unwrap_or("");
                if state.as_str() == Some("notconnected") || live_type.is_empty() {
                    // Gone, or no longer an input at all: not the filled field any more.
                    registry.forget_password_target(&target);
                    continue;
                }
                let visible = state.get("visible").and_then(Value::as_bool).unwrap_or(false);
                if visible && live_type != "password" {
                    bail!("{REVEALED_PASSWORD_REFUSAL}");
                }
            }
            Err(error) => {
                let message = format!("{error:#}").to_lowercase();
                if message.contains("navigated or re-rendered") || message.contains("document changed") || message.contains("notconnected") {
                    registry.forget_password_target(&target);
                    continue;
                }
                bail!("{REVEALED_PASSWORD_REFUSAL}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use browse_core::secrets::{ResolvedSecret, SecretResolver, SecretValue};
    use browse_core::{
        Arg as DriverArg, Browser, CallOptions, CaptureDriver, Content, DocumentId, DragOutcome, DriverError, Eval, Evaluated, Frame, FrameId, HandoffResult,
        PageEvent, PointerEvent, Realm, Receiver, RemoteRef, TabDriver, TabInfo, TabOptions, TabState, World,
    };
    use serde_json::json;
    use tokio::sync::broadcast;

    const CANARY: &str = "CANARY-p@ss w0rd";
    const REF: &str = "vault://team/app/password";
    /// RFC 4648 base32 of RFC 4226's test secret "12345678901234567890".
    const RFC_SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    // -- argument parsing ---------------------------------------------------

    #[test]
    fn secret_args_parse_both_ref_spellings_and_targets() {
        let (reference, spec) = parse_secret_args(&json!({ "secret_ref": REF, "selector": "#pw" })).unwrap();
        assert_eq!(reference.path(), "team/app/password");
        assert_eq!(spec.label(), "#pw");

        let (reference, spec) = parse_secret_args(&json!({ "ref": REF, "selector": "#pw" })).unwrap();
        assert_eq!(reference.to_string(), REF);
        assert_eq!(spec.label(), "#pw");

        let (_, spec) = parse_secret_args(&json!({ "secret_ref": REF, "ref": "e12" })).unwrap();
        assert_eq!(spec.label(), "e12");

        let (_, spec) = parse_secret_args(&json!({ "ref": REF, "target_ref": "e7" })).unwrap();
        assert_eq!(spec.label(), "e7");

        // A selector beats a snapshot ref, as in the other page tools.
        let (_, spec) = parse_secret_args(&json!({ "secret_ref": REF, "ref": "e12", "selector": "#pw" })).unwrap();
        assert_eq!(spec.label(), "#pw");

        for args in [
            json!({ "selector": "#pw" }),
            json!({ "secret_ref": REF }),
            json!({ "ref": REF }),
            json!({ "ref": "e12" }),
            json!({ "secret_ref": "  ", "selector": "#pw" }),
        ] {
            assert!(parse_secret_args(&args).is_err(), "{args} must refuse");
        }
    }

    #[test]
    fn secret_refs_refuse_traversal_and_smuggling() {
        for raw in [
            "",
            "vault://",
            "vault://../pii/x",
            "vault://kv/%2e%2e/pii",
            "vault://kv//data//x",
            r"vault://kv\data\x",
            "VAULT://kv/x",
            "vault://kv/x?y=1",
            "vault://kv/x#../y",
            "vault://kv/x y",
            "vault://kv/x\u{0}y",
            "vault://kv/x\ninjected",
            "https://kv/x",
        ] {
            let args = json!({ "secret_ref": raw, "selector": "#pw" });
            assert!(parse_secret_args(&args).is_err(), "{raw:?} must refuse at parse");
        }
        let huge = format!("vault://{}", "a".repeat(10_000));
        assert!(parse_secret_args(&json!({ "secret_ref": huge, "selector": "#pw" })).is_err());
    }

    // -- fakes --------------------------------------------------------------

    enum ResolverMode {
        Value { canary: String, origins: Vec<String> },
        Fail(String),
        Typed(browse_core::secrets::SecretResolveError),
        Hang,
    }

    struct FakeResolver {
        calls: Mutex<Vec<String>>,
        mode: ResolverMode,
    }

    impl FakeResolver {
        fn value(canary: &str, origins: &[&str]) -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Vec::new()),
                mode: ResolverMode::Value { canary: canary.to_string(), origins: origins.iter().map(|o| o.to_string()).collect() },
            })
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl SecretResolver for FakeResolver {
        async fn resolve(&self, reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
            self.calls.lock().unwrap().push(reference.path().to_string());
            match &self.mode {
                ResolverMode::Value { canary, origins } => Ok(ResolvedSecret::new(SecretValue::new(canary.clone())?, origins.clone())?),
                ResolverMode::Fail(message) => Err(anyhow!("{message}")),
                ResolverMode::Typed(kind) => Err(anyhow::Error::new(*kind)),
                ResolverMode::Hang => {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    unreachable!()
                }
            }
        }
    }

    /// A resolver with capability support: records each per-call context and refuses the legacy path, so a
    /// test can pin exactly which facts crossed the trait.
    struct CapableResolver {
        contexts: Mutex<Vec<(String, String, String, String)>>,
        legacy_calls: AtomicUsize,
    }

    #[async_trait]
    impl SecretResolver for CapableResolver {
        async fn resolve(&self, _reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
            self.legacy_calls.fetch_add(1, Ordering::SeqCst);
            ResolvedSecret::new(SecretValue::new(CANARY)?, vec!["https://app.example".to_string()])
        }

        fn supports_capability_context(&self) -> bool {
            true
        }

        async fn resolve_with_context(
            &self,
            reference: &SecretRef,
            frame_origin: Option<&str>,
            context: Option<&SecretResolveContext>,
        ) -> anyhow::Result<ResolvedSecret> {
            let context = context.expect("resolve_once passes the context it built");
            self.contexts.lock().unwrap().push((
                reference.path().to_string(),
                frame_origin.unwrap_or_default().to_string(),
                context.tab.clone(),
                context.field_hash.clone(),
            ));
            ResolvedSecret::new(SecretValue::new(CANARY)?, vec!["https://app.example".to_string()])
        }
    }

    /// A resolver whose answer carries a capability jti correlation hash: the fill must hand only the
    /// hash to the audit sink, never the raw jti it stands for.
    struct JtiResolver {
        jti_hash: String,
    }

    #[async_trait]
    impl SecretResolver for JtiResolver {
        async fn resolve(&self, _reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
            ResolvedSecret::new(SecretValue::new(CANARY)?, vec!["https://app.example".to_string()])?.with_jti_hash(Some(&self.jti_hash))
        }
    }

    fn eval_ok(value: Evaluated) -> Eval {
        Ok(Ok(value))
    }

    struct FakeState_ {
        frames: Mutex<Vec<Frame>>,
        kind: String,
        fill_status: String,
        stale_left: AtomicUsize,
        fills: Mutex<Vec<String>>,
        inserts: Mutex<Vec<String>>,
        content_frame: Option<String>,
        events: broadcast::Sender<PageEvent>,
        /// T-RES-06 flips: (frame id, new URL, new document/generation), applied once at the named moment.
        flip_at_kind: Mutex<Option<(String, String, DocumentId)>>,
        flip_at_stale: Mutex<Option<(String, String, DocumentId)>>,
        /// T-RES-13: when set, the element is swapped for a decoy at the first `kind` read; the original
        /// element is then disconnected, so a later `fill` on it answers `error:notconnected` and records
        /// no fill (the decoy is never the element this call resolved, so it is never filled either).
        swap_at_kind: Mutex<bool>,
        swapped: AtomicUsize,
        /// B10 live field state reported by `inputState`; empty type derives from `kind` ("password" iff kind is).
        live_type: Mutex<String>,
        live_visible: Mutex<bool>,
        /// Enriched `inputState` attributes (tag/name/id/autocomplete) for the live field-hash path.
        input_tag: Mutex<String>,
        input_name: Mutex<String>,
        input_id: Mutex<String>,
        input_autocomplete: Mutex<String>,
        /// Capture-shaped helper calls (`capture*`) and driver screenshot calls, for "refused before capture".
        capture_calls: AtomicUsize,
        /// Driver `evaluate` calls (eval runs), for "refused before eval ran".
        eval_calls: AtomicUsize,
        /// When set, the next `query` helper calls answer with a driver timeout (a transient live-read failure).
        query_timeout: Mutex<bool>,
    }

    impl FakeState_ {
        /// Flips a frame's URL+generation in the driver and announces it the way a real navigation would
        /// (a `Committed` page event), then yields so the page's pump applies it to its frame cache before
        /// the fill path reads the frame again.
        async fn apply_flip(&self, slot: &Mutex<Option<(String, String, DocumentId)>>) {
            let Some((id, url, document)) = slot.lock().unwrap().take() else { return };
            {
                let mut frames = self.frames.lock().unwrap();
                if let Some(frame) = frames.iter_mut().find(|frame| frame.id.as_str() == id) {
                    frame.url = url.clone();
                    frame.document = document;
                }
            }
            let _ = self.events.send(PageEvent::Committed { frame: FrameId::from(id.as_str()), document, navigation: None, url, name: String::new() });
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        async fn flip_at_kind_once(&self) {
            self.apply_flip(&self.flip_at_kind).await;
        }
        async fn flip_at_stale_once(&self) {
            self.apply_flip(&self.flip_at_stale).await;
        }
    }

    struct FakeDriver {
        state: Arc<FakeState_>,
    }

    impl FakeDriver {
        fn document_of(&self, frame: &str) -> DocumentId {
            self.state
                .frames
                .lock()
                .unwrap()
                .iter()
                .find(|frame_info| frame_info.id.as_str() == frame)
                .map(|frame_info| frame_info.document)
                .unwrap_or(DocumentId(1))
        }
        fn element_ref(&self, frame: &str) -> RemoteRef {
            RemoteRef::new(FrameId::from(frame), World::Isolated, self.document_of(frame), "element")
        }
        fn parent_of(&self, frame: &str) -> Option<String> {
            self.state
                .frames
                .lock()
                .unwrap()
                .iter()
                .find(|info| info.id.as_str() == frame)
                .and_then(|info| info.parent.as_ref().map(|parent| parent.as_str().to_string()))
        }
    }

    #[async_trait]
    impl CaptureDriver for FakeDriver {
        async fn console(&self) -> browse_core::DriverResult<browse_core::Subscription<browse_core::ConsoleEvent>> {
            Err(DriverError::Unsupported("console"))
        }
        async fn network(&self, _: browse_core::NetworkOptions) -> browse_core::DriverResult<browse_core::Subscription<browse_core::NetworkEvent>> {
            Err(DriverError::Unsupported("network"))
        }
        async fn body(&self, _: &browse_core::RequestId, _: browse_core::BodyKind) -> browse_core::DriverResult<Option<Vec<u8>>> {
            Ok(None)
        }
    }

    #[async_trait]
    impl TabDriver for FakeDriver {
        fn events(&self) -> broadcast::Receiver<PageEvent> {
            self.state.events.subscribe()
        }
        async fn frames(&self) -> browse_core::DriverResult<Vec<Frame>> {
            Ok(self.state.frames.lock().unwrap().clone())
        }
        async fn navigate(&self, _: &str, _: Option<&str>) -> browse_core::DriverResult<Option<browse_core::NavigationId>> {
            Err(DriverError::Unsupported("navigate"))
        }
        async fn reload(&self, _: bool) -> browse_core::DriverResult<()> {
            Err(DriverError::Unsupported("reload"))
        }
        async fn traverse_history(&self, _: i32) -> browse_core::DriverResult<bool> {
            Ok(false)
        }
        async fn evaluate(&self, realm: &Realm, _: &str, _: CallOptions) -> Eval {
            self.state.eval_calls.fetch_add(1, Ordering::SeqCst);
            eval_ok(Evaluated::Object(RemoteRef::new(realm.frame.clone(), World::Isolated, self.document_of(realm.frame.as_str()), "helpers")))
        }
        async fn call(&self, on: &Receiver, function: &str, args: &[DriverArg], _: CallOptions) -> Eval {
            let frame = match on {
                Receiver::Ref(handle) => handle.frame.as_str().to_string(),
                Receiver::Global(realm) => realm.frame.as_str().to_string(),
            };
            if !function.starts_with("function (spec") {
                return eval_ok(Evaluated::Json(json!(true)));
            }
            let method = function.split("this.").nth(1).and_then(|rest| rest.split('(').next()).unwrap_or("").to_string();
            let spec_values: Vec<Value> = match args.first() {
                Some(DriverArg::Json(Value::String(text))) => serde_json::from_str(text).unwrap_or_default(),
                _ => Vec::new(),
            };
            let arg = |index: usize| spec_values.get(index).and_then(|entry| entry.get("v")).cloned().unwrap_or(Value::Null);
            match method.as_str() {
                "query" => {
                    if *self.state.query_timeout.lock().unwrap() {
                        Err(DriverError::Timeout(Duration::from_secs(2)))
                    } else {
                        eval_ok(Evaluated::Node(self.element_ref(&frame)))
                    }
                }
                "describe" => eval_ok(Evaluated::Json(json!("textbox \"Password\""))),
                "kind" => {
                    self.state.flip_at_kind_once().await;
                    if *self.state.swap_at_kind.lock().unwrap() {
                        *self.state.swap_at_kind.lock().unwrap() = false;
                        self.state.swapped.store(1, Ordering::SeqCst);
                    }
                    eval_ok(Evaluated::Json(json!(self.state.kind)))
                }
                "checkStates" => eval_ok(Evaluated::Json(json!("ok"))),
                "clickPoint" => eval_ok(Evaluated::Json(json!({ "x": 10, "y": 10, "inViewport": true }))),
                "frameOffset" => eval_ok(Evaluated::Json(json!({ "x": 0, "y": 0 }))),
                "hitTest" => eval_ok(Evaluated::Json(json!("done"))),
                "isFocused" => eval_ok(Evaluated::Json(json!(true))),
                "inputState" => {
                    let live = self.state.live_type.lock().unwrap().clone();
                    let ty = if live.is_empty() { if self.state.kind == "password" { "password".to_string() } else { self.state.kind.clone() } } else { live };
                    eval_ok(Evaluated::Json(json!({
                        "type": ty,
                        "visible": *self.state.live_visible.lock().unwrap(),
                        "tag": *self.state.input_tag.lock().unwrap(),
                        "name": *self.state.input_name.lock().unwrap(),
                        "id": *self.state.input_id.lock().unwrap(),
                        "autocomplete": *self.state.input_autocomplete.lock().unwrap(),
                    })))
                }
                "capture" | "captureWithin" | "captureRef" | "captureSelector" => {
                    self.state.capture_calls.fetch_add(1, Ordering::SeqCst);
                    eval_ok(Evaluated::Json(json!({ "nodes": [], "epoch": 0 })))
                }
                "fill" => {
                    if self.state.swapped.load(Ordering::SeqCst) > 0 {
                        // The resolved element was swapped out for a decoy before the fill: it is disconnected,
                        // so the real fill helper refuses it and nothing is written anywhere.
                        return eval_ok(Evaluated::Json(json!("error:notconnected")));
                    }
                    if self.state.stale_left.load(Ordering::SeqCst) > 0 {
                        self.state.stale_left.fetch_sub(1, Ordering::SeqCst);
                        self.state.flip_at_stale_once().await;
                        return Err(DriverError::Stale);
                    }
                    self.state.fills.lock().unwrap().push(arg(1).as_str().unwrap_or("").to_string());
                    eval_ok(Evaluated::Json(json!(self.state.fill_status)))
                }
                _ => eval_ok(Evaluated::Json(Value::Null)),
            }
        }
        async fn release(&self, _: Vec<RemoteRef>) {}
        async fn adopt(&self, _: &RemoteRef, _: World) -> browse_core::DriverResult<RemoteRef> {
            Err(DriverError::Unsupported("adopt"))
        }
        async fn frame_element(&self, frame: &FrameId) -> browse_core::DriverResult<RemoteRef> {
            let parent = self.parent_of(frame.as_str()).unwrap_or_else(|| "main".to_string());
            Ok(RemoteRef::new(FrameId::from(parent.as_str()), World::Isolated, self.document_of(&parent), format!("owner:{frame}")))
        }
        async fn content_frame(&self, _: &RemoteRef) -> browse_core::DriverResult<Option<FrameId>> {
            Ok(self.state.content_frame.as_ref().map(|id| FrameId::from(id.as_str())))
        }
        async fn set_files(&self, _: &RemoteRef, _: &[std::path::PathBuf]) -> browse_core::DriverResult<()> {
            Err(DriverError::Unsupported("set_files"))
        }
        async fn pointer(&self, _: PointerEvent) -> browse_core::DriverResult<()> {
            Ok(())
        }
        async fn key(&self, _: browse_core::KeyEvent) -> browse_core::DriverResult<()> {
            Ok(())
        }
        async fn insert_text(&self, text: &str) -> browse_core::DriverResult<()> {
            self.state.inserts.lock().unwrap().push(text.to_string());
            Ok(())
        }
        async fn drag(
            &self,
            _: (f64, f64),
            _: (f64, f64),
            _: &[browse_core::PointerStep],
            _: browse_core::Modifiers,
        ) -> browse_core::DriverResult<browse_core::DragOutcome> {
            Ok(DragOutcome::NotDraggable)
        }
        async fn answer_dialog(&self, _: bool, _: Option<&str>) -> browse_core::DriverResult<()> {
            Ok(())
        }
        async fn viewport(&self) -> browse_core::DriverResult<browse_core::Viewport> {
            Err(DriverError::Unsupported("viewport"))
        }
        async fn screenshot(&self, _: browse_core::Screenshot) -> browse_core::DriverResult<browse_core::Image> {
            self.state.capture_calls.fetch_add(1, Ordering::SeqCst);
            Err(DriverError::Unsupported("screenshot"))
        }
        fn capture(&self) -> &dyn CaptureDriver {
            self
        }
    }

    fn origin_of(url: &str) -> String {
        let after = url.strip_prefix("https://").unwrap_or(url);
        let host = after.split('/').next().unwrap_or(after);
        host.strip_suffix(":443").unwrap_or(host).to_string()
    }

    struct FakeBrowser {
        driver: Arc<FakeDriver>,
        states: Mutex<HashMap<TabId, Arc<TabState>>>,
        read_only: bool,
        resolver: Option<Arc<dyn SecretResolver>>,
        /// What the host knows about a resolver that could not be installed (CAP-MINT-MSG tests).
        resolver_error: Mutex<Option<String>>,
        allowed_origins: Vec<String>,
        checks: Mutex<Vec<(String, Vec<String>)>>,
        pair_checks: AtomicUsize,
        /// When set, pair checks (origins non-empty) refuse from this count on: a frame that goes bad between the
        /// first check and the fill-time re-check.
        deny_pair_from: Option<usize>,
    }

    #[async_trait]
    impl Browser for FakeBrowser {
        async fn open_tab(&self, _: Option<&str>, _: &TabOptions) -> anyhow::Result<TabInfo> {
            anyhow::bail!("not in tests")
        }
        async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>> {
            let mut info = TabInfo::simple(1);
            info.options.read_only = self.read_only;
            Ok(vec![info])
        }
        async fn close_tab(&self, _: TabId) -> anyhow::Result<()> {
            Ok(())
        }
        async fn tab_driver(&self, _: TabId) -> anyhow::Result<Arc<dyn TabDriver>> {
            Ok(self.driver.clone())
        }
        async fn state(&self, tab: TabId) -> anyhow::Result<Arc<TabState>> {
            let mut states = self.states.lock().unwrap();
            Ok(states.entry(tab).or_insert_with(|| Arc::new(TabState::default())).clone())
        }
        async fn handoff(&self, _: TabId, _: &str) -> anyhow::Result<HandoffResult> {
            anyhow::bail!("not in tests")
        }
        async fn human_input(&self, _: TabId) -> bool {
            false
        }
        async fn read_only(&self, _: TabId) -> bool {
            self.read_only
        }
        fn secret_resolver(&self) -> Option<Arc<dyn SecretResolver>> {
            self.resolver.clone()
        }
        fn secret_resolver_error(&self) -> Option<String> {
            self.resolver_error.lock().unwrap().clone()
        }
        async fn check_secret_target(&self, _: TabId, frame_url: &str, origins: &[String]) -> anyhow::Result<()> {
            self.checks.lock().unwrap().push((frame_url.to_string(), origins.to_vec()));
            let origin = origin_of(frame_url);
            if !frame_url.starts_with("https://") || !self.allowed_origins.iter().any(|allowed| origin_of(allowed) == origin) {
                anyhow::bail!("{frame_url} is not an explicitly allowed https origin");
            }
            if !origins.is_empty() {
                let count = self.pair_checks.fetch_add(1, Ordering::SeqCst) + 1;
                if self.deny_pair_from.is_some_and(|from| count >= from) {
                    anyhow::bail!("{frame_url} refused at fill-time re-check");
                }
                if !origins.iter().any(|bound| origin_of(bound) == origin) {
                    anyhow::bail!("{frame_url} is not an origin this secret is bound to");
                }
            }
            Ok(())
        }
    }

    struct Harness {
        ctx: ToolContext,
        driver_state: Arc<FakeState_>,
        browser: Arc<FakeBrowser>,
    }

    #[allow(clippy::too_many_arguments)]
    fn setup(
        main_url: &str,
        child_url: Option<&str>,
        allowed: &[&str],
        resolver: Option<Arc<dyn SecretResolver>>,
        kind: &str,
        fill_status: &str,
        stale_once: bool,
        deny_pair_from: Option<usize>,
        read_only: bool,
    ) -> Harness {
        let mut frames = vec![Frame { id: FrameId::from("main"), parent: None, url: main_url.to_string(), name: String::new(), document: DocumentId(1) }];
        if let Some(url) = child_url {
            frames.push(Frame {
                id: FrameId::from("child"),
                parent: Some(FrameId::from("main")),
                url: url.to_string(),
                name: String::new(),
                document: DocumentId(1),
            });
        }
        let driver_state = Arc::new(FakeState_ {
            frames: Mutex::new(frames),
            kind: kind.to_string(),
            fill_status: fill_status.to_string(),
            stale_left: AtomicUsize::new(if stale_once { 1 } else { 0 }),
            fills: Mutex::new(Vec::new()),
            inserts: Mutex::new(Vec::new()),
            content_frame: child_url.map(|_| "child".to_string()),
            events: broadcast::channel(16).0,
            flip_at_kind: Mutex::new(None),
            flip_at_stale: Mutex::new(None),
            swap_at_kind: Mutex::new(false),
            swapped: AtomicUsize::new(0),
            live_type: Mutex::new(String::new()),
            live_visible: Mutex::new(true),
            input_tag: Mutex::new("input".to_string()),
            input_name: Mutex::new("pw".to_string()),
            input_id: Mutex::new("pw".to_string()),
            input_autocomplete: Mutex::new(String::new()),
            capture_calls: AtomicUsize::new(0),
            eval_calls: AtomicUsize::new(0),
            query_timeout: Mutex::new(false),
        });
        let driver = Arc::new(FakeDriver { state: driver_state.clone() });
        let browser = Arc::new(FakeBrowser {
            driver,
            states: Mutex::new(HashMap::new()),
            read_only,
            resolver,
            resolver_error: Mutex::new(None),
            allowed_origins: allowed.iter().map(|origin| origin.to_string()).collect(),
            checks: Mutex::new(Vec::new()),
            pair_checks: AtomicUsize::new(0),
            deny_pair_from,
        });
        Harness { ctx: ToolContext { browser: browser.clone(), file_roots: Vec::new() }, driver_state, browser }
    }

    fn fills(harness: &Harness) -> Vec<String> {
        let mut filled = harness.driver_state.fills.lock().unwrap().clone();
        filled.extend(harness.driver_state.inserts.lock().unwrap().iter().cloned());
        filled
    }

    async fn call_fill_secret(harness: &Harness, args: Value) -> ToolOutput {
        call_tool(harness, "fill_secret", args).await
    }

    async fn call_tool(harness: &Harness, name: &str, args: Value) -> ToolOutput {
        let tools = crate::tools();
        let tool = tools.iter().find(|tool| tool.spec().name == name).unwrap();
        tool.call(harness.ctx.clone(), args).await.unwrap()
    }

    async fn call_rowse_tool(harness: &Harness, name: &str, args: Value) -> ToolOutput {
        let tools = crate::rowse_tools();
        let tool = tools.iter().find(|tool| tool.spec().name == name).unwrap();
        tool.call(harness.ctx.clone(), args).await.unwrap()
    }

    fn output_text(output: &ToolOutput) -> String {
        let mut text = output
            .content
            .iter()
            .filter_map(|content| match content {
                Content::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(structured) = &output.structured_content {
            text.push_str(&serde_json::to_string(structured).unwrap());
        }
        text
    }

    fn child_setup(child_url: &str, resolver: Arc<FakeResolver>) -> Harness {
        setup("https://evil.example/", Some(child_url), &["https://app.example"], Some(resolver), "password", "ok", false, None, false)
    }

    // -- happy paths ----------------------------------------------------------

    #[tokio::test]
    async fn fills_into_an_oopif_frame_on_the_bound_origin() {
        // T-RES-01: the main frame is evil; the element's frame (the checked URL) is the bound origin.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = child_setup("https://app.example/login", resolver.clone());
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#payframe >> frame >> text=Password" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        let text = output_text(&output);
        assert!(text.contains(REF), "{text}");
        assert!(text.contains("[hidden: 16 characters]"), "{text}");
        assert!(!text.contains(CANARY), "the canary reached tool output: {text}");
        assert_eq!(resolver.calls(), vec!["team/app/password"]);
        assert_eq!(fills(&harness), vec![CANARY]);
        let checks = harness.browser.checks.lock().unwrap().clone();
        assert!(checks.iter().all(|(url, _)| url.starts_with("https://app.example/")), "every check used the element frame URL: {checks:?}");
        assert!(checks.iter().any(|(_, origins)| origins == &["https://app.example".to_string()]), "the pair check ran: {checks:?}");
        // Registered for later scrubbing of this tab, at any length.
        let registry = tab_registry(&harness.ctx, 1).await.unwrap();
        assert_eq!(registry.values(), vec![CANARY.to_string()]);
    }

    #[tokio::test]
    async fn fills_via_insert_text_when_the_field_needs_input() {
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "text", "needsinput", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        assert_eq!(harness.driver_state.inserts.lock().unwrap().clone(), vec![CANARY]);
        assert!(!output_text(&output).contains(CANARY));
    }

    #[tokio::test]
    async fn a_stale_first_fill_retries_without_resolving_twice() {
        // T-RES-14: the page re-renders under the first fill; the retry re-resolves the target but not the secret.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", true, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        assert_eq!(resolver.calls().len(), 1, "the resolver is called once, even across the stale retry");
        assert_eq!(fills(&harness), vec![CANARY]);
    }

    // -- TOTP (vault_totp) ------------------------------------------------------

    #[test]
    fn totp_code_matches_the_rfc_vectors_at_the_default_parameters() {
        // RFC 6238 SHA-1 vectors at 8 digits, truncated to the 6-digit default: T=59 -> 94287082 -> 287082
        // (RFC 4226 counter 1) and T=1111111109 -> 07081804 -> 081804.
        assert_eq!(totp_code_value(RFC_SEED, 59).unwrap().expose(), "287082");
        assert_eq!(totp_code_value(RFC_SEED, 1111111109).unwrap().expose(), "081804");
        // The 30 s window: the same step gives the same code, the next step a different one.
        assert_eq!(totp_code_value(RFC_SEED, 60).unwrap().expose(), totp_code_value(RFC_SEED, 89).unwrap().expose());
        assert_ne!(totp_code_value(RFC_SEED, 59).unwrap().expose(), totp_code_value(RFC_SEED, 90).unwrap().expose());
    }

    #[test]
    fn totp_code_refuses_unusable_seeds_generically() {
        // Empty, too short for RFC 4226, not base32, lowercase and bad padding: one generic refusal, no seed.
        for seed in ["", "MY", "not base32!", "gezdgnbvgy3tqojqgezdgnbvgy3tqojq", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ===="] {
            let error = totp_code_value(seed, 59).unwrap_err();
            let text = format!("{error:#}");
            assert!(text.contains("not a usable TOTP seed"), "{seed:?}: {text}");
            if !seed.is_empty() {
                assert!(!text.contains(seed), "{seed:?} leaked into its error: {text}");
            }
            assert!(!text.contains("287082"), "{seed:?}: a code leaked into the error: {text}");
        }
    }

    #[tokio::test]
    async fn vault_totp_fills_the_code_and_registers_it_not_the_seed() {
        let resolver = FakeResolver::value(RFC_SEED, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "text", "ok", false, None, false);
        let output = vault_totp_at(harness.ctx.clone(), json!({ "tab": 1, "secret_ref": REF, "selector": "#otp" }), 59).await.unwrap();
        assert!(!output.is_error, "{}", output_text(&output));
        let text = output_text(&output);
        assert!(text.contains(REF), "{text}");
        assert!(text.contains("[hidden: 6 characters]"), "{text}");
        assert!(!text.contains(RFC_SEED), "the seed reached tool output: {text}");
        assert!(!text.contains("287082"), "the code reached tool output: {text}");
        assert_eq!(resolver.calls(), vec!["team/app/password"]);
        assert_eq!(fills(&harness), vec!["287082"], "the field receives the code, not the seed");
        let registry = tab_registry(&harness.ctx, 1).await.unwrap();
        assert_eq!(registry.values(), vec!["287082".to_string()], "the code is registered for scrubbing, never the seed");
        assert_eq!(scrub_text(&harness.ctx, 1, "otp 287082").await, "otp [redacted]");
    }

    #[tokio::test]
    async fn vault_totp_with_the_system_clock_fills_one_six_digit_code() {
        let resolver = FakeResolver::value(RFC_SEED, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "text", "ok", false, None, false);
        let output = call_rowse_tool(&harness, "vault_totp", json!({ "tab": 1, "secret_ref": REF, "selector": "#otp" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        assert!(output_text(&output).contains("[hidden: 6 characters]"), "{}", output_text(&output));
        let filled = fills(&harness);
        assert_eq!(filled.len(), 1);
        assert_eq!(filled[0].len(), 6);
        assert!(filled[0].chars().all(|ch| ch.is_ascii_digit()), "{filled:?}");
        assert_eq!(tab_registry(&harness.ctx, 1).await.unwrap().values(), filled);
        assert!(!output_text(&output).contains(&filled[0]), "the code reached tool output");
    }

    #[tokio::test]
    async fn vault_totp_refuses_an_unusable_seed_without_filling_or_leaking_it() {
        let seed = "not-base32!";
        let resolver = FakeResolver::value(seed, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "text", "ok", false, None, false);
        let output = call_rowse_tool(&harness, "vault_totp", json!({ "tab": 1, "secret_ref": REF, "selector": "#otp" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        let text = output_text(&output);
        assert!(text.contains("not a usable TOTP seed"), "{text}");
        assert!(!text.contains(seed), "{text}");
        assert!(fills(&harness).is_empty(), "an unusable seed fills nothing");
        assert!(tab_registry(&harness.ctx, 1).await.unwrap().is_empty(), "nothing is registered for a code that was never made");
    }

    #[tokio::test]
    async fn vault_totp_sensitive_window_refuses_capture_until_cleared_or_expired() {
        let resolver = FakeResolver::value(RFC_SEED, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "text", "ok", false, None, false);
        // B10 T6: a TOTP code is filled into a text field; capture is refused during the window.
        let output = vault_totp_at(harness.ctx.clone(), json!({ "tab": 1, "secret_ref": REF, "selector": "#otp" }), 59).await.unwrap();
        assert!(!output.is_error, "{}", output_text(&output));
        assert_eq!(fills(&harness), vec!["287082"]);
        let refused = crate::refuse_if_password_revealed(&harness.ctx, 1).await;
        let message = format!("{refused:?}");
        assert!(refused.is_err(), "capture must be refused while the TOTP window is active");
        assert!(message.contains("TOTP code filled"), "generic B10 refusal: {message}");
        assert!(!message.contains(RFC_SEED), "seed leaked in refusal: {message}");
        assert!(!message.contains("287082"), "code leaked in refusal: {message}");
        // TTL is capped at 30 s.
        let tab_state = crate::state::tab(&harness.ctx, 1).await.unwrap();
        {
            let slot = tab_state.sensitive_window.lock().unwrap();
            let window = slot.as_ref().expect("sensitive window marked");
            let remaining = window.until.saturating_duration_since(Instant::now());
            assert!(remaining <= Duration::from_secs(30), "window must be <=30 s: {remaining:?}");
        }
        // Submit/clear hook releases the guard immediately.
        crate::clear_sensitive_fill(&harness.ctx, 1).await.unwrap();
        assert!(crate::refuse_if_password_revealed(&harness.ctx, 1).await.is_ok(), "cleared window allows capture again");
        // A new fill re-arms it; expiry releases the guard without leaking anything.
        let output = vault_totp_at(harness.ctx.clone(), json!({ "tab": 1, "secret_ref": REF, "selector": "#otp" }), 60).await.unwrap();
        assert!(!output.is_error, "{}", output_text(&output));
        assert!(crate::refuse_if_password_revealed(&harness.ctx, 1).await.is_err());
        {
            let mut slot = tab_state.sensitive_window.lock().unwrap();
            slot.as_mut().unwrap().until = Instant::now() - Duration::from_millis(1);
        }
        assert!(crate::refuse_if_password_revealed(&harness.ctx, 1).await.is_ok(), "expired window allows capture");
        let slot = tab_state.sensitive_window.lock().unwrap();
        assert!(slot.is_none(), "lazy expiry clears the window");
    }

    #[tokio::test]
    async fn fill_secret_still_fills_the_resolved_value_raw() {
        // The shared fill helper with Transform::Raw: a base32-looking secret is filled as is, never as a code.
        let resolver = FakeResolver::value(RFC_SEED, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        assert!(output_text(&output).contains("[hidden: 32 characters]"), "{}", output_text(&output));
        assert_eq!(fills(&harness), vec![RFC_SEED]);
    }

    // -- refusals before any fill ----------------------------------------------

    #[tokio::test]
    async fn refuses_a_frame_outside_the_tab_allowlist_before_resolving() {
        // T-RES-02 (mirror): main frame allowed, element frame evil -> refused, resolver never called.
        let resolver = FakeResolver::value(CANARY, &["https://app.example", "https://evil.example"]);
        let harness = setup(
            "https://app.example/",
            Some("https://evil.example/login"),
            &["https://app.example"],
            Some(resolver.clone()),
            "password",
            "ok",
            false,
            None,
            false,
        );
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#payframe >> frame >> text=Password" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert!(resolver.calls().is_empty(), "a refused frame must not dispense the secret");
        assert!(fills(&harness).is_empty());
        let checks = harness.browser.checks.lock().unwrap().clone();
        assert_eq!(checks.len(), 1);
        assert!(checks[0].0.starts_with("https://evil.example/"), "the element frame URL was checked, not the main URL: {checks:?}");
    }

    #[tokio::test]
    async fn refuses_a_ref_bound_to_another_origin() {
        // T-RES-12/F8: both origins are tab-allowed, but this ref is bound to app.example only.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup(
            "https://forms.example/",
            None,
            &["https://app.example", "https://forms.example"],
            Some(resolver.clone()),
            "password",
            "ok",
            false,
            None,
            false,
        );
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert!(output_text(&output).contains("bound to"), "{}", output_text(&output));
        assert_eq!(resolver.calls().len(), 1);
        assert!(fills(&harness).is_empty(), "no fill may happen on a pair mismatch");
        assert!(!output_text(&output).contains(CANARY));
    }

    #[tokio::test]
    async fn refuses_when_the_frame_goes_bad_before_the_fill() {
        // T-RES-06: the fill-time re-check refuses (the frame navigated between the first check and the fill).
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, Some(2), false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert_eq!(resolver.calls().len(), 1);
        assert!(fills(&harness).is_empty(), "the canary must never reach a fill call");
    }

    #[tokio::test]
    async fn refuses_when_the_frame_flips_to_evil_between_check_and_fill() {
        // T-RES-06 (driver-level flip): after the pair check passed on the good frame, the frame navigates
        // to an evil URL in a new generation before the fill attempt re-reads it -> refuse, zero fills.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, false);
        *harness.driver_state.flip_at_kind.lock().unwrap() = Some(("main".to_string(), "https://evil.example/login".to_string(), DocumentId(99)));
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert!(!output_text(&output).contains(CANARY));
        assert!(output_text(&output).contains("frame changed"), "{}", output_text(&output));
        assert_eq!(resolver.calls().len(), 1, "the resolver ran once before the flip; the flip refuses after");
        assert!(fills(&harness).is_empty(), "the canary must never reach a fill or insert call");
    }

    #[tokio::test]
    async fn stale_retry_onto_an_evil_frame_refuses_without_filling() {
        // T-RES-06 stale variant: the first fill goes stale and the frame flips to evil in the same beat;
        // the retry re-resolves and re-checks onto the evil frame -> refuse, resolver still called once,
        // the canary filled zero times (the stale attempt recorded no fill).
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", true, None, false);
        *harness.driver_state.flip_at_stale.lock().unwrap() = Some(("main".to_string(), "https://evil.example/login".to_string(), DocumentId(99)));
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert!(!output_text(&output).contains(CANARY));
        assert_eq!(resolver.calls().len(), 1, "the stale retry must not re-resolve the secret");
        assert!(fills(&harness).is_empty(), "the canary must never reach a fill or insert call");
        assert!(output_text(&output).contains("frame changed"), "{}", output_text(&output));
    }

    #[tokio::test]
    async fn a_generation_only_flip_to_the_same_url_refuses_before_the_fill() {
        // TOCTOU (backlog #7): the generation captured before the resolve is compared at fill time; a new
        // document at the *same* allowed URL is a different page than the one checked, so it refuses (the
        // resolver ran once, zero fills) instead of filling into the unchecked document.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, false);
        *harness.driver_state.flip_at_kind.lock().unwrap() = Some(("main".to_string(), "https://app.example/".to_string(), DocumentId(99)));
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert!(output_text(&output).contains("frame changed"), "{}", output_text(&output));
        assert!(!output_text(&output).contains(CANARY));
        assert_eq!(resolver.calls().len(), 1);
        assert!(fills(&harness).is_empty(), "the canary must never reach a fill or insert call");
    }

    #[tokio::test]
    async fn fails_closed_without_a_resolver() {
        let harness = setup("https://app.example/", None, &["https://app.example"], None, "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error);
        assert!(output_text(&output).contains("no secret resolver"), "{}", output_text(&output));
        assert!(fills(&harness).is_empty(), "no empty-string fill either");
    }

    #[tokio::test]
    async fn fill_secret_records_the_capability_jti_hash_in_the_audit_sink() {
        const JTI: &str = "s3cr3t-jti-canary-value";
        let hash = rowser_vault::jti_hash(JTI);
        let resolver = Arc::new(JtiResolver { jti_hash: hash.clone() });
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let sink = browse_core::secrets::FillAuditSink::new();
        let output =
            browse_core::secrets::FILL_AUDIT.scope(sink.clone(), call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" }))).await;
        assert!(!output.is_error, "{}", output_text(&output));
        let facts = sink.take();
        assert_eq!(facts.len(), 1, "one fact per fill");
        assert_eq!(facts[0].tab, Some(1));
        assert_eq!(facts[0].jti_hash.as_deref(), Some(hash.as_str()));
        assert!(facts[0].reason.is_none());
        // The raw jti never enters the sink or the output.
        assert!(!format!("{facts:?}").contains(JTI));
        assert!(!output_text(&output).contains(JTI));
        assert!(sink.is_empty(), "take drains the sink");
    }

    #[tokio::test]
    async fn fill_refusals_record_structural_reasons_in_the_audit_sink() {
        // The reason is decided by the failure's kind at its refusal point, not derived from the text.
        type Case = (&'static str, Option<Arc<dyn SecretResolver>>, Value, VaultAuditReason);
        let cases: Vec<Case> = vec![
            (
                "ref bound to another origin",
                Some(FakeResolver::value(CANARY, &["https://other.example"])),
                json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" }),
                VaultAuditReason::TargetMismatch,
            ),
            ("no resolver configured", None, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" }), VaultAuditReason::VaultUnavailable),
            (
                "capability mint refused (typed, no text matching)",
                Some(Arc::new(FakeResolver {
                    calls: Mutex::new(Vec::new()),
                    mode: ResolverMode::Typed(browse_core::secrets::SecretResolveError::CapabilityRefused),
                })),
                json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" }),
                VaultAuditReason::CapabilityRefused,
            ),
            ("no target given", None, json!({ "tab": 1, "secret_ref": REF }), VaultAuditReason::InvalidRequest),
        ];
        for (label, resolver, args, expected) in cases {
            let harness = setup("https://app.example/", None, &["https://app.example"], resolver, "password", "ok", false, None, false);
            let sink = browse_core::secrets::FillAuditSink::new();
            let output = browse_core::secrets::FILL_AUDIT.scope(sink.clone(), call_fill_secret(&harness, args)).await;
            assert!(output.is_error, "{label}: {}", output_text(&output));
            let facts = sink.take();
            assert_eq!(facts.len(), 1, "{label}");
            assert_eq!(facts[0].reason, Some(expected), "{label}");
            assert!(facts[0].jti_hash.is_none(), "{label}");
        }
    }

    #[tokio::test]
    async fn resolver_errors_never_reach_the_output() {
        // T-RES-09/11: a resolver error carrying the canary is mapped to a generic refusal.
        let resolver = Arc::new(FakeResolver { calls: Mutex::new(Vec::new()), mode: ResolverMode::Fail(format!("backend exploded with {CANARY}")) });
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error);
        let text = output_text(&output);
        assert!(text.contains(REF), "{text}");
        assert!(!text.contains(CANARY), "resolver error text leaked: {text}");
        assert_eq!(resolver.calls().len(), 1);
        assert!(fills(&harness).is_empty());
    }

    #[tokio::test]
    async fn a_hanging_resolver_times_out_without_filling() {
        let resolver = Arc::new(FakeResolver { calls: Mutex::new(Vec::new()), mode: ResolverMode::Hang });
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw", "timeout": 200 })).await;
        assert!(output.is_error, "{}", output_text(&output));
        assert!(output_text(&output).contains("timed out"), "{}", output_text(&output));
        assert!(fills(&harness).is_empty());
    }

    #[tokio::test]
    async fn an_empty_resolver_value_refuses_before_any_fill() {
        // T-RES-09 (empty-value path through the tool, not only at SecretValue construction): a resolver that
        // answers with an empty value fails closed -- generic resolve refusal, resolver called once, and neither
        // the empty string nor anything else reaches a fill/insert call.
        let resolver = FakeResolver::value("", &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        let text = output_text(&output);
        assert!(text.contains("could not resolve"), "{text}");
        assert!(text.contains(REF), "{text}");
        assert_eq!(resolver.calls().len(), 1, "the resolver ran once and its empty answer filled nothing");
        assert!(fills(&harness).is_empty(), "no empty-string fill either");
    }

    #[tokio::test]
    async fn a_decoy_swap_before_the_fill_refuses_without_filling() {
        // T-RES-13 (wrong-field decoy): the selector resolves to the intended field, then the DOM swaps it
        // for a visible decoy before the fill lands. The resolved element is disconnected, so the fill path
        // refuses (`error:notconnected` -> "removed while filling") and the canary reaches no fill or insert
        // call -- neither into the decoy nor into the swapped-out element.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, false);
        *harness.driver_state.swap_at_kind.lock().unwrap() = true;
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error, "{}", output_text(&output));
        let text = output_text(&output);
        assert!(text.contains("removed from the page while filling"), "{text}");
        assert!(!text.contains(CANARY), "{text}");
        assert_eq!(resolver.calls().len(), 1, "resolved once; the swap refuses after, at the fill");
        assert!(fills(&harness).is_empty(), "the canary must never reach a fill or insert call (decoy or original)");
        assert_eq!(harness.driver_state.swapped.load(Ordering::SeqCst), 1, "the swap really happened before the fill");
    }

    #[tokio::test]
    async fn invalid_refs_refuse_before_the_resolver() {
        // T-RES-08: every malformed ref refuses at parse; the resolver is never invoked.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, false);
        for raw in ["", "vault://", "vault://../pii/x", "vault://kv/%2e%2e/pii", "vault://kv//data//x", "VAULT://kv/x", "vault://kv/x?y=1", "vault://kv/x#y"] {
            let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": raw, "selector": "#pw" })).await;
            assert!(output.is_error, "{raw:?} must refuse");
        }
        assert!(resolver.calls().is_empty());
        assert!(fills(&harness).is_empty());
    }

    #[tokio::test]
    async fn non_text_kinds_refuse_before_any_fill() {
        // T-RES-10: select/checkbox/file kinds are pinned refused, so no plaintext-shaped output exists at all.
        for kind in ["select", "checkbox", "radio", "file"] {
            let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
            let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), kind, "ok", false, None, false);
            let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
            assert!(output.is_error, "{kind} must refuse: {}", output_text(&output));
            assert!(fills(&harness).is_empty(), "{kind} must not be filled");
            assert!(!output_text(&output).contains(CANARY));
        }
    }

    #[tokio::test]
    async fn read_only_tabs_refuse_before_any_resolve() {
        // T-RES-15/R-33: no allowReadOnly bypass; the input-tool gate refuses first.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver.clone()), "password", "ok", false, None, true);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(output.is_error);
        assert!(output_text(&output).contains("read-only"), "{}", output_text(&output));
        assert!(resolver.calls().is_empty());
        assert!(fills(&harness).is_empty());
    }

    #[tokio::test]
    async fn secret_value_hygiene_holds_through_the_tool() {
        // T-RES-11: no Debug/Display plaintext (core), and no Serialize at all (compile-level: SecretValue has no
        // Serialize impl, so `serde_json::to_string(&value)` does not typecheck — pinned there, not here).
        let value = SecretValue::new(CANARY).unwrap();
        assert!(!format!("{value:?}").contains(CANARY));
        assert!(!format!("{value}").contains(CANARY));
    }

    // -- leakage after a fill (T-LEAK-01/03/05/11/12) ---------------------------

    #[tokio::test]
    async fn filled_values_are_scrubbed_from_later_snapshot_and_eval_text() {
        // A short PIN: registered via the tab registry, so snapshot/eval scrubbing replaces it at any length.
        let resolver = FakeResolver::value("4821", &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        assert!(output_text(&output).contains("[hidden: 4 characters]"));
        assert!(!output_text(&output).contains("4821"), "the PIN reached the fill_secret output itself");

        // Snapshot text (compact and aria both flow through scrub_text in snapshot_tool).
        let snapshot = scrub_text(&harness.ctx, 1, "textbox \"PIN\" [value=4821]").await;
        assert_eq!(snapshot, "textbox \"PIN\" [value=[redacted]]");
        // Eval results (structured values scrub through scrub_value in eval).
        let mut value = json!({ "value": "4821", "pin": 4821, "echo": "the pin is 4821 ok" });
        scrub_value(&harness.ctx, 1, &mut value).await;
        assert_eq!(value, json!({ "value": "[redacted]", "pin": "[redacted]", "echo": "the pin is [redacted] ok" }));
        // A URL-encoded echo is scrubbed too (registry forms).
        let resolver2 = FakeResolver::value("p@ss w0rd", &["https://app.example"]);
        let second = setup("https://app.example/", None, &["https://app.example"], Some(resolver2), "password", "ok", false, None, false);
        call_fill_secret(&second, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert_eq!(scrub_text(&second.ctx, 1, "q=p%40ss%20w0rd").await, "q=[redacted]");
    }

    #[tokio::test]
    async fn filled_values_of_every_length_class_are_scrubbed() {
        // T-LEAK-11: PIN4, OTP7, MID8-15 and LONG16+ all scrub from later snapshot text and eval values.
        // (OTP7 previously existed in no test; only PIN4 and one 16-char symbol value were exercised.)
        for value in ["4821", "7392046", "midcanary9", "CANARY-p@ss w0rd"] {
            let resolver = FakeResolver::value(value, &["https://app.example"]);
            let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
            let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
            let text = output_text(&output);
            assert!(!output.is_error, "{value}: {text}");
            assert!(text.contains(&format!("[hidden: {} characters]", value.chars().count())), "{value}: {text}");
            assert!(!text.contains(value), "{value} reached the fill_secret output: {text}");
            assert_eq!(scrub_text(&harness.ctx, 1, &format!("echo {value} end")).await, "echo [redacted] end", "{value} (snapshot path)");
            let mut evaluated = json!({ "v": format!("the value is {value}"), "n": 42 });
            scrub_value(&harness.ctx, 1, &mut evaluated).await;
            assert_eq!(evaluated, json!({ "v": "the value is [redacted]", "n": 42 }), "{value} (eval path)");
        }
    }

    #[tokio::test]
    async fn the_registry_scope_is_per_tab() {
        // T-LEAK-12 (pinned scope): a value filled into tab 1 scrubs tab 1's later output and does not scrub tab 2's.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error);
        assert_eq!(scrub_text(&harness.ctx, 1, CANARY).await, "[redacted]");
        assert_eq!(scrub_text(&harness.ctx, 2, CANARY).await, CANARY, "another tab's output is untouched by this tab's registry");
    }

    // -- B10 revealed password / G02 eval refusal -----------------------------------

    #[tokio::test]
    async fn a_revealed_password_field_refuses_snapshot_and_eval_before_capture() {
        // B10: fill_secret into a password field remembers it; once the site toggles it to plain text, snapshot
        // and eval refuse with the generic re-mask error and zero capture/eval calls. Re-masked (or hidden),
        // the guard passes again.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        let registry = tab_registry(&harness.ctx, 1).await.unwrap();
        assert_eq!(registry.password_targets().len(), 1, "the filled password field is remembered");

        *harness.driver_state.live_type.lock().unwrap() = "text".to_string();
        let captures_before = harness.driver_state.capture_calls.load(Ordering::SeqCst);
        let snapshot = call_tool(&harness, "snapshot", json!({ "tab": 1 })).await;
        assert!(snapshot.is_error, "{}", output_text(&snapshot));
        assert!(output_text(&snapshot).contains("re-mask the password field before capturing"), "{}", output_text(&snapshot));
        assert!(!output_text(&snapshot).contains(CANARY));
        assert_eq!(harness.driver_state.capture_calls.load(Ordering::SeqCst), captures_before, "zero capture calls while revealed");

        let evals_before = harness.driver_state.eval_calls.load(Ordering::SeqCst);
        let eval = call_tool(&harness, "eval", json!({ "tab": 1, "expression": "1" })).await;
        assert!(eval.is_error, "{}", output_text(&eval));
        assert!(output_text(&eval).contains("re-mask the password field before capturing"), "{}", output_text(&eval));
        assert_eq!(harness.driver_state.eval_calls.load(Ordering::SeqCst), evals_before, "the expression never ran");

        // Hidden while revealed: not capturable, so the guard passes (no re-mask refusal).
        *harness.driver_state.live_visible.lock().unwrap() = false;
        let hidden = call_tool(&harness, "snapshot", json!({ "tab": 1 })).await;
        assert!(!output_text(&hidden).contains("re-mask"), "{}", output_text(&hidden));

        // Re-masked: captures proceed past the guard again.
        *harness.driver_state.live_visible.lock().unwrap() = true;
        *harness.driver_state.live_type.lock().unwrap() = "password".to_string();
        let remasked = call_tool(&harness, "snapshot", json!({ "tab": 1 })).await;
        assert!(!output_text(&remasked).contains("re-mask"), "{}", output_text(&remasked));
    }

    #[tokio::test]
    async fn a_misconfigured_resolver_environment_is_named_in_the_fill_refusal() {
        // CAP-MINT-MSG: the host could not install the resolver (capability flag on, mint URL missing). The
        // refusal names that cause instead of claiming no resolver was configured at all.
        let harness = setup("https://app.example/", None, &["https://app.example"], None, "password", "ok", false, None, false);
        *harness.browser.resolver_error.lock().unwrap() = Some("OPENCODE_BROWSER_CAPABILITY is on but the capability mint URL is not configured".to_string());
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        let text = output_text(&output);
        assert!(
            output.is_error
                && text.contains("no secret resolver is configured: OPENCODE_BROWSER_CAPABILITY is on but the capability mint URL is not configured"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn a_transient_resolve_timeout_refuses_and_keeps_the_guard() {
        // B10-FORGET: a resolve timeout cannot prove the field is masked, so the capture is refused with the
        // generic error and the remembered target is kept; the kept guard still refuses once the page answers.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));
        let registry = tab_registry(&harness.ctx, 1).await.unwrap();
        assert_eq!(registry.password_targets().len(), 1);
        *harness.driver_state.query_timeout.lock().unwrap() = true;
        let snapshot = call_tool(&harness, "snapshot", json!({ "tab": 1 })).await;
        assert!(snapshot.is_error && output_text(&snapshot).contains("re-mask the password field before capturing"), "{}", output_text(&snapshot));
        assert_eq!(registry.password_targets().len(), 1, "a timeout must not forget the guard");
        *harness.driver_state.query_timeout.lock().unwrap() = false;
        *harness.driver_state.live_type.lock().unwrap() = "text".to_string();
        let revealed = call_tool(&harness, "snapshot", json!({ "tab": 1 })).await;
        assert!(revealed.is_error && output_text(&revealed).contains("re-mask"), "{}", output_text(&revealed));
    }

    #[tokio::test]
    async fn eval_is_refused_in_both_worlds_while_a_secret_is_registered() {
        // G02 (supersedes B9's main-world-only refusal): after a fill, eval refuses before running in either
        // world — script in either world can transform the filled value past the exact-form redactor — and
        // an unfilled tab's eval in either world is unaffected.
        let resolver = FakeResolver::value(CANARY, &["https://app.example"]);
        let harness = setup("https://app.example/", None, &["https://app.example"], Some(resolver), "password", "ok", false, None, false);
        let output = call_fill_secret(&harness, json!({ "tab": 1, "secret_ref": REF, "selector": "#pw" })).await;
        assert!(!output.is_error, "{}", output_text(&output));

        let evals_before = harness.driver_state.eval_calls.load(Ordering::SeqCst);
        for args in [
            json!({ "tab": 1, "expression": "() => document.title", "world": "main" }),
            json!({ "tab": 1, "expression": "1" }),
            json!({ "tab": 1, "expression": "1", "world": "isolated" }),
        ] {
            let refused = call_tool(&harness, "eval", args.clone()).await;
            assert!(refused.is_error, "{args}: {}", output_text(&refused));
            assert!(output_text(&refused).contains("eval is refused on a tab where fill_secret filled a secret"), "{args}: {}", output_text(&refused));
            assert!(!output_text(&refused).contains(CANARY));
        }
        assert_eq!(harness.driver_state.eval_calls.load(Ordering::SeqCst), evals_before, "no refused script ever ran");

        let unfilled = setup(
            "https://app.example/",
            None,
            &["https://app.example"],
            Some(FakeResolver::value(CANARY, &["https://app.example"])),
            "password",
            "ok",
            false,
            None,
            false,
        );
        for world in ["main", "isolated"] {
            let unfilled_eval = call_tool(&unfilled, "eval", json!({ "tab": 1, "expression": "1", "world": world })).await;
            assert!(!output_text(&unfilled_eval).contains("eval is refused"), "an unfilled tab keeps {world} eval: {}", output_text(&unfilled_eval));
        }
    }

    // -- capability field-hash + flag (SS3.2) ---------------------------------------

    #[test]
    fn origin_of_matches_pinned_table() {
        // Equivalence pin (ORIGIN-DUP): this caller's semantics (lowercase, userinfo kept) must survive the
        // shared core helper unchanged. `super::` because the fake browser below shadows the name.
        let cases: &[(&str, Option<&str>)] = &[
            ("https://Ex.COM:8443/a/B?x=1#f", Some("https://ex.com:8443")),
            ("https://user:pw@Ex.com/a", Some("https://user:pw@ex.com")),
            ("http://ex.com/a", Some("http://ex.com")),
            ("chrome-extension://abc123/page", Some("chrome-extension://abc123")),
            ("about:blank", None),
            ("https:///a", None),
            ("", None),
        ];
        for (url, expected) in cases {
            assert_eq!(super::origin_of(url).as_deref(), *expected, "{url:?}");
        }
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex("a".repeat(100).as_bytes()), "2816597888e4a0d3a36b82b83316ab32680eb8f00f8cd3b904d681246d285a0e");
    }

    #[test]
    fn field_hash_pins_password_inputs_with_and_without_autocomplete() {
        let origin = "https://app.example";
        assert_eq!(field_hash("input", "password", "pw", "pw", "current-password", origin), "68a7ef36bcf4f203");
        assert_eq!(field_hash("input", "password", "pw", "pw", "", origin), "ba0a19f2bd5c44d9");
        assert_eq!(field_hash("textarea", "", "bio", "bio", "", origin), "7d34e4f391d03b85");
        // Case/whitespace normalization: the same field spelled loudly hashes identically.
        assert_eq!(field_hash(" INPUT ", "PASSWORD", "PW", "pw", " Current-Password ", origin), "68a7ef36bcf4f203");
    }

    #[test]
    fn field_hash_excludes_unstable_generated_ids() {
        let origin = "https://app.example";
        let dropped = field_hash("input", "password", "pw", "pw-48291", "current-password", origin);
        assert_eq!(dropped, "f76cdd78636e2352", "a digit-run generated id drops to empty");
        assert_eq!(dropped, field_hash("input", "password", "pw", "", "current-password", origin));
        assert_eq!(field_hash("input", "password", "pw", ":r0:", "current-password", origin), dropped, "a React-style id drops too");
        assert_eq!(
            field_hash("input", "password", "pw", "3f2a9c1e-8b4d-4e5f-a6b7-c8d9e0f1a2b3", "current-password", origin),
            dropped,
            "a UUID-shaped id drops too"
        );
        // A stable short id is kept (it is part of the pinned hash above).
        assert_ne!(stable_field_id("pw"), "");
        assert_eq!(stable_field_id("login2fa"), "login2fa", "a short digit run stays");
    }

    #[test]
    fn capability_flag_parsing_defaults_off() {
        for off in [None, Some(""), Some("off"), Some("0"), Some("no"), Some("2")] {
            assert!(!capability_flag_on(off), "{off:?} must be off");
        }
        for on in [Some("1"), Some("true"), Some("TRUE"), Some(" yes ")] {
            assert!(capability_flag_on(on), "{on:?} must be on");
        }
    }

    #[test]
    fn field_hash_matches_pinned_vectors_over_live_input_state() {
        // Payloads shaped exactly like the enriched helpers.js `inputState` returns for a connected
        // element; the four lane-03 vectors must still pin through the live extraction path.
        let origin = "https://app.example";
        let with_autocomplete = json!({ "type": "password", "visible": true, "tag": "input", "name": "pw", "id": "pw", "autocomplete": "current-password" });
        assert_eq!(field_hash_from_input_state(&with_autocomplete, origin).as_deref(), Some("68a7ef36bcf4f203"));
        let without_autocomplete = json!({ "type": "password", "visible": true, "tag": "input", "name": "pw", "id": "pw", "autocomplete": "" });
        assert_eq!(field_hash_from_input_state(&without_autocomplete, origin).as_deref(), Some("ba0a19f2bd5c44d9"));
        for generated_id in ["pw-48291", ":r0:", "3f2a9c1e-8b4d-4e5f-a6b7-c8d9e0f1a2b3"] {
            let generated =
                json!({ "type": "password", "visible": true, "tag": "input", "name": "pw", "id": generated_id, "autocomplete": "current-password" });
            assert_eq!(field_hash_from_input_state(&generated, origin).as_deref(), Some("f76cdd78636e2352"), "generated id {generated_id:?} drops");
        }
        let textarea = json!({ "type": "", "visible": true, "tag": "textarea", "name": "bio", "id": "bio", "autocomplete": "" });
        assert_eq!(field_hash_from_input_state(&textarea, origin).as_deref(), Some("7d34e4f391d03b85"));
        // A loudly spelled live payload re-normalizes to the same hash (the normalizer owns the rules).
        let loud = json!({ "type": "PASSWORD", "visible": true, "tag": " INPUT ", "name": " PW ", "id": "pw", "autocomplete": " Current-Password " });
        assert_eq!(field_hash_from_input_state(&loud, origin).as_deref(), Some("68a7ef36bcf4f203"));

        // Fail-closed shapes: disconnected, tag-less (pre-enrichment payload), and non-object states.
        assert_eq!(field_hash_from_input_state(&json!("notconnected"), origin), None);
        assert_eq!(field_hash_from_input_state(&json!({ "type": "password", "visible": true }), origin), None, "no tag, no capability");
        assert_eq!(field_hash_from_input_state(&Value::Null, origin), None);
    }

    #[tokio::test]
    async fn resolve_once_carries_the_context_to_a_capable_resolver() {
        let resolver = Arc::new(CapableResolver { contexts: Mutex::new(Vec::new()), legacy_calls: AtomicUsize::new(0) });
        let dyn_resolver: Arc<dyn SecretResolver> = resolver.clone();
        let reference = SecretRef::parse(REF).unwrap();
        let context = SecretResolveContext { tab: "1".to_string(), field_hash: "68a7ef36bcf4f203".to_string() };

        let resolved = resolve_once(&dyn_resolver, &reference, Some("https://app.example"), Some(&context), Duration::from_secs(5), None).await.unwrap();
        assert_eq!(resolved.value().expose(), CANARY);
        assert_eq!(
            resolver.contexts.lock().unwrap().clone(),
            vec![("team/app/password".to_string(), "https://app.example".to_string(), "1".to_string(), "68a7ef36bcf4f203".to_string())],
            "exactly one resolve, carrying ref, origin, tab and field hash"
        );
        assert_eq!(resolver.legacy_calls.load(Ordering::SeqCst), 0);

        // Flag-off shape: no context, legacy delegation, recorded nowhere new.
        resolve_once(&dyn_resolver, &reference, Some("https://app.example"), None, Duration::from_secs(5), None).await.unwrap();
        assert_eq!(resolver.legacy_calls.load(Ordering::SeqCst), 1);
        assert_eq!(resolver.contexts.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn resolve_once_refuses_a_context_on_a_resolver_without_support() {
        // The plain FakeResolver has no capability support (trait default): a context under the flag
        // refuses before any resolve -- never a headerless fill, never a resolve call.
        let fake = FakeResolver::value(CANARY, &["https://app.example"]);
        let dyn_resolver: Arc<dyn SecretResolver> = fake.clone();
        let reference = SecretRef::parse(REF).unwrap();
        let context = SecretResolveContext { tab: "1".to_string(), field_hash: "68a7ef36bcf4f203".to_string() };
        let error = resolve_once(&dyn_resolver, &reference, Some("https://app.example"), Some(&context), Duration::from_secs(5), None).await.unwrap_err();
        assert!(format!("{error:#}").contains("could not mint a secret capability"), "{error:#}");
        assert!(!format!("{error:#}").contains(CANARY), "{error:#}");
        assert!(fake.calls().is_empty(), "an incapable resolver is never called under the flag");
    }
}
