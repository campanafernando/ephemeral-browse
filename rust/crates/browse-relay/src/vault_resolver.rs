//! An OpenBao-backed `SecretResolver` for the relay (opt-in path, not wired
//! by default).
//!
//! The live relay resolver remains the panel-backed
//! [`crate::http_resolver::HttpSecretResolver`]; nothing here changes that
//! wiring. This resolver exists so a relay can resolve `vault://` refs
//! directly against an OpenBao KV v2 mount through
//! [`rowser_vault::OpenBaoClient`] when an operator explicitly constructs
//! and installs it, and so the "vault down" contract is exercisable
//! end to end at the relay layer with a fake loopback vault.
//!
//! Contract:
//! - The token is injected as a `rowser_vault::SecretValue` into the client
//!   at construction. This module never reads it (or any secret value) from
//!   the environment or a plaintext file, and has no env/plaintext fallback:
//!   when the vault fails, resolution fails.
//! - Every ref must be pre-bound in an [`OpenBaoBinding`] (KV reference, key
//!   and a non-empty allowlist of bare http(s) origins). An unbound ref, or
//!   a frame origin outside the binding, is refused before any network call.
//! - Capability context is not supported (`supports_capability_context`
//!   stays `false`): a capability-flagged fill keeps failing closed at the
//!   fill gate instead of a headerless resolve silently succeeding.
//! - Failures are typed by a stable label in the error text and carry no
//!   token, URL, connection detail, response body or secret value:
//!   `vault_unavailable` (backoff exhausted / timeout / 5xx / 429),
//!   `vault_forbidden` (403, or an origin the binding does not allow),
//!   `vault_not_found` (404 / unknown ref) and `vault_bad_response`
//!   (malformed answer, non-UTF-8 or empty value, misconfiguration).
//!   Backoff itself lives in the client ([`rowser_vault::RetryPolicy`]).

use std::fmt;

use anyhow::{Result, anyhow, bail};
use async_trait::async_trait;
use browse_core::secrets::{ResolvedSecret, SecretRef, SecretResolver, SecretValue};
use rowser_vault::{OpenBaoClient, OpenBaoError};

const MAX_KEY_LEN: usize = 256;

/// One logical ref bound to a KV location and its allowed frame origins.
///
/// `reference` is the logical `vault://` ref the fill asks for,
/// `kv_reference` is the OpenBao KV v2 location (`vault://mount/path` or
/// `mount/path`) and `key` is the entry inside it. `origins` must be
/// non-empty bare http(s) origins (`scheme://authority`): the resolved
/// secret is bound to exactly this normalized set.
#[derive(Clone, PartialEq, Eq)]
pub struct OpenBaoBinding {
    /// Logical ref path (`SecretRef::path()` form, no `vault://` prefix).
    reference: String,
    /// KV v2 reference passed to the client (mount/path form).
    kv_reference: String,
    /// Key inside the KV entry.
    key: String,
    /// Normalized allowed origins, deduped in declaration order.
    origins: Vec<String>,
}

impl OpenBaoBinding {
    /// Builds a binding, validating every part fail-closed. Error text is a
    /// static label only: an offending ref, key or origin (which may carry
    /// userinfo) is never echoed.
    pub fn new(
        reference: impl Into<String>,
        kv_reference: impl Into<String>,
        key: impl Into<String>,
        origins: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self> {
        let reference = ref_path(&reference.into())?;
        let kv_reference = ref_path(&kv_reference.into())?;
        let key = key.into();
        if key.is_empty() || key.len() > MAX_KEY_LEN || key.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
            bail!("vault_bad_response: invalid KV key in binding, so nothing was filled");
        }
        let mut normalized: Vec<String> = Vec::new();
        for raw in origins {
            let origin = normalize_origin(&raw.into())
                .ok_or_else(|| anyhow!("vault_bad_response: a binding origin is not a bare http(s) origin, so nothing was filled"))?;
            if !normalized.contains(&origin) {
                normalized.push(origin);
            }
        }
        if normalized.is_empty() {
            bail!("vault_bad_response: a binding must allow at least one origin, so nothing was filled");
        }
        Ok(Self { reference, kv_reference, key, origins: normalized })
    }

    /// The logical ref path this binding answers for.
    pub fn reference(&self) -> &str {
        &self.reference
    }

    /// The normalized origins the resolved secret is bound to.
    pub fn origins(&self) -> &[String] {
        &self.origins
    }
}

impl fmt::Debug for OpenBaoBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The KV reference and key name resolution metadata, never a value;
        // still kept out of Debug so resolver dumps stay count-shaped.
        formatter
            .debug_struct("OpenBaoBinding")
            .field("reference", &"[redacted]")
            .field("kv_reference", &"[redacted]")
            .field("key", &"[redacted]")
            .field("origins", &self.origins)
            .finish()
    }
}

/// A `SecretResolver` over [`OpenBaoClient`]: pre-bound refs in, bound
/// [`ResolvedSecret`]s out, typed refusal otherwise. See the module docs
/// for the full contract; construction never touches the network or env.
pub struct OpenBaoSecretResolver {
    client: OpenBaoClient,
    bindings: Vec<OpenBaoBinding>,
}

impl OpenBaoSecretResolver {
    /// Builds a resolver from a client (already configured with base URL,
    /// origin allowlist, timeout and retry policy, token held as a
    /// `SecretValue`) and the ref bindings. At least one binding is
    /// required and logical refs must be unique; a misconfiguration is an
    /// error here, not a fallback later.
    pub fn new(client: OpenBaoClient, bindings: impl IntoIterator<Item = OpenBaoBinding>) -> Result<Self> {
        let bindings: Vec<OpenBaoBinding> = bindings.into_iter().collect();
        if bindings.is_empty() {
            bail!("vault_bad_response: the OpenBao resolver needs at least one binding, so nothing was filled");
        }
        for (index, binding) in bindings.iter().enumerate() {
            if bindings[..index].iter().any(|seen| seen.reference == binding.reference) {
                bail!("vault_bad_response: duplicate binding for a secret ref, so nothing was filled");
            }
        }
        Ok(Self { client, bindings })
    }
}

impl fmt::Debug for OpenBaoSecretResolver {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Neither the client's Debug (which names the base URL) nor the
        // bindings (which name KV locations) belongs in a dump: counts only.
        formatter.debug_struct("OpenBaoSecretResolver").field("client", &"[redacted]").field("bindings", &self.bindings.len()).finish()
    }
}

#[async_trait]
impl SecretResolver for OpenBaoSecretResolver {
    async fn resolve(&self, reference: &SecretRef) -> Result<ResolvedSecret> {
        self.resolve_in_context(reference, None).await
    }

    fn supports_capability_context(&self) -> bool {
        // No mint is performed here: with the capability flag on, the fill
        // gate keeps failing closed rather than resolving headerless.
        false
    }

    async fn resolve_in_context(&self, reference: &SecretRef, frame_origin: Option<&str>) -> Result<ResolvedSecret> {
        let Some(binding) = self.bindings.iter().find(|binding| binding.reference == reference.path()) else {
            bail!("could not resolve vault secret: vault_not_found, so nothing was filled");
        };
        if let Some(origin) = frame_origin {
            let normalized = normalize_origin(origin).ok_or_else(|| anyhow!("could not resolve vault secret: vault_forbidden, so nothing was filled"))?;
            if !binding.origins.iter().any(|allowed| allowed == &normalized) {
                bail!("could not resolve vault secret: vault_forbidden, so nothing was filled");
            }
        }
        let text = self.client.read_kv_text(&binding.kv_reference, &binding.key).await.map_err(map_openbao_error)?;
        if text.is_empty() {
            bail!("could not resolve vault secret: vault_bad_response, so nothing was filled");
        }
        // `text` moves into the core SecretValue: no second copy, and the
        // buffer is zeroized when that value drops.
        let value = SecretValue::new(text).map_err(|_| anyhow!("could not resolve vault secret: vault_bad_response, so nothing was filled"))?;
        ResolvedSecret::new(value, binding.origins.clone()).map_err(|_| anyhow!("could not resolve vault secret: vault_bad_response, so nothing was filled"))
    }
}

/// Typed translation of a client failure onto its stable label. The client's
/// errors are already value-free; the `BadResponse` detail is a static crate
/// label and is deliberately dropped so this layer's contract is exactly the
/// four labels, with no body, URL, token or connection text ever copied.
fn map_openbao_error(error: OpenBaoError) -> anyhow::Error {
    match error {
        OpenBaoError::VaultUnavailable => anyhow!("could not resolve vault secret: vault_unavailable, so nothing was filled"),
        OpenBaoError::Forbidden => anyhow!("could not resolve vault secret: vault_forbidden, so nothing was filled"),
        OpenBaoError::NotFound => anyhow!("could not resolve vault secret: vault_not_found, so nothing was filled"),
        OpenBaoError::BadResponse(_) => anyhow!("could not resolve vault secret: vault_bad_response, so nothing was filled"),
    }
}

/// Normalizes a logical or KV ref to its path form through the shared
/// `SecretRef` parser (which refuses queries, escapes and dot segments).
/// A bare `mount/path` is accepted by prefixing `vault://`. The parser's
/// own error echoes its input, so it is replaced with a static label.
fn ref_path(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with("vault://") { trimmed.to_string() } else { format!("vault://{trimmed}") };
    SecretRef::parse(&candidate)
        .map(|reference| reference.path().to_string())
        .map_err(|_| anyhow!("vault_bad_response: a secret ref in a binding is invalid, so nothing was filled"))
}

/// A bare `scheme://authority` origin, normalized the way the relay's pair
/// check normalizes frame origins (see `http_resolver::normalize_origin`).
fn normalize_origin(raw: &str) -> Option<String> {
    browse_core::origin::origin_of(
        raw,
        browse_core::origin::OriginOptions {
            scheme: browse_core::origin::OriginScheme::HttpHttps,
            userinfo: browse_core::origin::Userinfo::Reject,
            bare: true,
            ..Default::default()
        },
    )
}
