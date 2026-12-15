//! Shared contracts between the browse crates. Nothing here talks to a browser or mentions any specific browser
//! protocol: protocol crates (`browse-cdp`, `browse-bidi`, ...) implement `BrowserDriver`, `TabDriver`, and
//! `CaptureDriver`; the relay implements `Browser`; the page, capture, and script crates implement `Tool`s on top
//! of them; and the binary wires everything together.

pub mod driver;
pub mod files;
pub mod image;
pub mod origin;
pub mod rand;
pub mod sha256;
pub mod sys;
#[cfg(feature = "testing")]
pub mod testing;
pub mod time;

pub use sha256::sha256_hex;

pub use driver::{
    Arg, BodyKind, BrowserDriver, BrowserEvent, CallOptions, CaptureDriver, CloseReason, ConsoleEntry, ConsoleEvent, Dialog, DialogKind, DocumentId,
    DragOutcome, DriverError, DriverInfo, DriverResult, Emulation, Eval, Evaluated, FileChooser, FileChooserArm, Frame, FrameId, Geolocation, GuardedTabDriver,
    Image, ImageFormat, JsError, KeyEvent, LoadState, MediaFeature, MediaOverride, Modifiers, MouseButton, NavigationError, NavigationErrorKind, NavigationId,
    NetQuiet, NetQuietDisarm, NetworkEvent, NetworkOptions, NetworkRequest, PageEvent, PdfOptions, PointerEvent, PointerStep, Realm, Receiver, Rect, RemoteRef,
    RequestId, ResponseHead, Returns, Screencast, ScreencastFrame, ScreencastOptions, Screenshot, ScreenshotArea, Subscription, TabDriver, TabPolicy, TargetId,
    Viewport, ViewportOverride, WindowPlacement, World, is_fragment_change, order_frames,
};

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

/// Blind secret injection: logical `vault://` refs resolved inside the relay, values that never print or serialize, and
/// a per-tab registry of filled values that tool output is scrubbed with.
pub mod secrets {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use rowser_vault::{RegistryError, ScopedSecretRegistry, SecretValue as VaultSecretValue};
    use serde_json::Value;
    use zeroize::Zeroize;

    use super::{TabId, ToolContext};

    /// What a registered value is replaced with.
    pub const REDACTED: &str = "[redacted]";
    const MAX_REF_CHARS: usize = 256;

    /// Capability gating: `OPENCODE_BROWSER_CAPABILITY=1|true|yes` enables the capability path; anything else
    /// (including unset) is off. The page fill path and the relay resolver must read the same variable with the
    /// same truthiness, so both use these.
    pub const CAPABILITY_ENV: &str = "OPENCODE_BROWSER_CAPABILITY";

    /// `1|true|yes` (trimmed, case-insensitive) enables; everything else is off.
    pub fn capability_flag_on(value: Option<&str>) -> bool {
        matches!(value.map(str::trim).map(str::to_ascii_lowercase).as_deref(), Some("1" | "true" | "yes"))
    }

    /// A logical secret reference: `vault://<path>`. The path is what a resolver maps to a value; it never carries a
    /// field selector, query or fragment.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SecretRef(String);

    impl SecretRef {
        pub fn parse(raw: &str) -> anyhow::Result<Self> {
            let raw = raw.trim();
            if raw.is_empty() {
                anyhow::bail!("a secret ref is required, like vault://team/app/password");
            }
            let Some(path) = raw.strip_prefix("vault://") else {
                anyhow::bail!("secret refs look like vault://<path>, not {raw:?}");
            };
            if path.is_empty() {
                anyhow::bail!("vault:// needs a path, like vault://team/app/password");
            }
            if path.chars().count() > MAX_REF_CHARS {
                anyhow::bail!("a secret ref path is at most {MAX_REF_CHARS} characters");
            }
            if path.starts_with('/') || path.ends_with('/') {
                anyhow::bail!("a secret ref path does not start or end with `/`");
            }
            if !path.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/')) {
                anyhow::bail!("a secret ref path takes only letters, digits and . _ - / (no query, fragment, spaces or escapes)");
            }
            if path.split('/').any(|segment| matches!(segment, "" | "." | "..")) {
                anyhow::bail!("a secret ref path has no empty, `.` or `..` segments");
            }
            Ok(Self(path.to_string()))
        }

        pub fn path(&self) -> &str {
            &self.0
        }
    }

    impl std::fmt::Display for SecretRef {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "vault://{}", self.0)
        }
    }

    /// A secret's plaintext. It has no `Debug`/`Display` plaintext, no `Serialize` and no `Clone`: the value leaves
    /// only through [SecretValue::expose], at the one place that fills it, and it is zeroed on drop.
    pub struct SecretValue(String);

    impl SecretValue {
        pub fn new(value: impl Into<String>) -> anyhow::Result<Self> {
            let value = value.into();
            if value.is_empty() {
                anyhow::bail!("the resolver returned an empty secret; refusing to fill it");
            }
            Ok(Self(value))
        }

        /// The plaintext, for the fill call only. Never put it in a tool result, log or error.
        pub fn expose(&self) -> &str {
            &self.0
        }

        pub fn chars(&self) -> usize {
            self.0.chars().count()
        }
    }

    impl std::fmt::Debug for SecretValue {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "SecretValue([hidden: {} characters])", self.chars())
        }
    }

    impl std::fmt::Display for SecretValue {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "[hidden: {} characters]", self.chars())
        }
    }

    impl Drop for SecretValue {
        fn drop(&mut self) {
            self.0.zeroize();
        }
    }

    /// A resolved ref: the value and the exact https origins it may be filled into (the ref↔origin pair binding).
    pub struct ResolvedSecret {
        value: SecretValue,
        origins: Vec<String>,
    }

    impl ResolvedSecret {
        pub fn new(value: SecretValue, origins: Vec<String>) -> anyhow::Result<Self> {
            if origins.is_empty() {
                anyhow::bail!("the resolver did not bind the secret to any origin; refusing to fill it");
            }
            Ok(Self { value, origins })
        }

        pub fn value(&self) -> &SecretValue {
            &self.value
        }

        pub fn origins(&self) -> &[String] {
            &self.origins
        }
    }

    impl std::fmt::Debug for ResolvedSecret {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(formatter, "ResolvedSecret({:?} for {:?})", self.value, self.origins)
        }
    }

    /// Per-fill facts a capability-minting resolver binds its capability to: the tab the field lives on and the
    /// field hash (first 16 hex of SHA-256 over the resolved element's public attributes plus frame origin; see
    /// the pinned normalizer in `browse-page`). Neither is a secret: both are identification, not authentication.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SecretResolveContext {
        pub tab: String,
        pub field_hash: String,
    }

    /// Resolves a logical ref. The result must carry the value and the exact origins it may be filled into; leaving
    /// the origins empty is refused by [ResolvedSecret::new]. A resolver is provider-specific and lives outside this
    /// crate: the public fork has no provider, and no resolver means filling fails closed.
    #[async_trait]
    pub trait SecretResolver: Send + Sync {
        async fn resolve(&self, reference: &SecretRef) -> anyhow::Result<ResolvedSecret>;

        /// Resolve for a fill into a frame at `frame_origin` (`scheme://authority`, when the caller knows it). The
        /// default ignores the origin and dispenses by ref only; a resolver that can check the ref↔origin pair on
        /// its side overrides this. The relay still pair-checks the returned origins against the frame afterwards.
        async fn resolve_in_context(&self, reference: &SecretRef, frame_origin: Option<&str>) -> anyhow::Result<ResolvedSecret> {
            let _ = frame_origin;
            self.resolve(reference).await
        }

        /// Whether this resolver can mint and present a capability bound to a [SecretResolveContext] (tab +
        /// field hash). The default is `false`: a fill that must carry a capability fails closed before any
        /// resolve instead of silently going headerless. An impl returning `true` must override
        /// [Self::resolve_with_context] to actually use the context.
        fn supports_capability_context(&self) -> bool {
            false
        }

        /// Resolve carrying `context` for this one fill. The default refuses when a context is present rather
        /// than dropping it, and delegates to [Self::resolve_in_context] when it is not, so existing impls keep
        /// compiling and behaving unchanged. A capable resolver overrides this to mint with the per-call facts
        /// (never shared mutable state: concurrent fills on different tabs must not see each other's context).
        async fn resolve_with_context(
            &self,
            reference: &SecretRef,
            frame_origin: Option<&str>,
            context: Option<&SecretResolveContext>,
        ) -> anyhow::Result<ResolvedSecret> {
            if context.is_some() {
                anyhow::bail!("this secret resolver cannot mint a capability bound to a tab and field, so nothing was filled");
            }
            self.resolve_in_context(reference, frame_origin).await
        }
    }

    /// Values filled into a tab, since it opened (or since its relay state survived): per-tab scope, no TTL. The
    /// registry lives in the tab's `TabState`, so it is dropped with the tab (or a relay restart), and never scrubs
    /// another tab's output. Every length is redacted (`add_redaction_only` semantics), because PINs and one-time
    /// codes are secrets too.
    /// A password field `fill_secret` filled, remembered for the B10 capture guard: where it lives (frame +
    /// generation) and how to find it again (a selector, or a snapshot ref when that is how it was filled).
    /// Element handles are transient per tool call, so the guard re-resolves this spec live instead of holding
    /// a handle. No secret value is stored here.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PasswordTarget {
        pub frame: String,
        pub generation: u64,
        pub selector: Option<String>,
        pub snapshot_ref: Option<String>,
    }

    /// Storage scope's fixed Raptor component. Neither `TabState` nor the `Browser` trait exposes the
    /// tab's Raptor id, so each per-tab registry instance holds exactly one scope whose Raptor component
    /// is this stable key; isolation between tabs is by instance (one registry lives in each tab's
    /// `TabState`) and by the scoped key inside the instance.
    const REGISTRY_RAPTOR_SCOPE: &str = "tab";

    pub struct SecretRegistry {
        /// Zeroizing storage (P5-09 wiring): values live as `rowser_vault::SecretValue`s, wiped by
        /// `clear`/`clear_tab` here or by `Drop` when the registry (with its tab) goes away. Memory-only:
        /// a relay restart loses the entries and closes the scrub window until the next fill registers again.
        scoped: ScopedSecretRegistry,
        raptor_id: String,
        tab_id: String,
        /// Password fields filled by `fill_secret` (B10): while one is shown in plain text (`type` not
        /// `password`), captures on this tab must refuse, because pixels are not scrubbed.
        password_targets: Mutex<Vec<PasswordTarget>>,
    }

    impl Default for SecretRegistry {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SecretRegistry {
        pub fn new() -> Self {
            Self::for_scope(REGISTRY_RAPTOR_SCOPE, "tab")
        }

        fn for_scope(raptor_id: &str, tab_id: &str) -> Self {
            Self { scoped: ScopedSecretRegistry::new(), raptor_id: raptor_id.to_string(), tab_id: tab_id.to_string(), password_targets: Mutex::new(Vec::new()) }
        }

        fn for_tab(tab: TabId) -> Self {
            Self::for_scope(REGISTRY_RAPTOR_SCOPE, &tab.to_string())
        }

        /// Registers `value` for scrubbing, best-effort (the preserved legacy signature): an empty value
        /// or an exhausted quota is silently refused. Fill paths that must not type an unscrubbable secret
        /// use [SecretRegistry::try_register] instead and fail closed on the error.
        pub fn register(&self, value: &str) {
            let _ = self.try_register(value);
        }

        /// Registers `value`, failing closed with the scoped registry's typed error (empty value or quota
        /// 64/tab) when it cannot be held for scrubbing. The error is a static label: it never carries the value.
        pub fn try_register(&self, value: &str) -> Result<(), RegistryError> {
            self.scoped.register(&self.raptor_id, &self.tab_id, VaultSecretValue::from(value))
        }

        /// Wipes every value held by this (per-tab) registry (zeroized in place before removal) plus its
        /// remembered B10 password targets: the tab-close/eviction path. Returns how many values were wiped.
        pub fn clear(&self) -> usize {
            let wiped = self.scoped.clear_tab(&self.raptor_id, &self.tab_id).unwrap_or(0);
            self.password_targets.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
            wiped
        }

        pub fn is_empty(&self) -> bool {
            self.scoped.is_empty()
        }

        pub fn values(&self) -> Vec<String> {
            let mut values = self.scoped.values_text(&self.raptor_id, &self.tab_id).unwrap_or_default();
            values.sort();
            values
        }

        /// Remembers a filled password field for the B10 capture guard (deduplicated).
        pub fn remember_password_target(&self, target: PasswordTarget) {
            let mut targets = self.password_targets.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if !targets.contains(&target) {
                targets.push(target);
            }
        }

        pub fn password_targets(&self) -> Vec<PasswordTarget> {
            self.password_targets.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
        }

        /// Forgets a target whose element is gone (navigated away / disconnected), so it stops guarding captures.
        pub fn forget_password_target(&self, target: &PasswordTarget) {
            self.password_targets.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).retain(|held| held != target);
        }

        pub fn redact_text(&self, text: &str) -> String {
            redact_text_with(&self.values(), text)
        }

        pub fn redact_value(&self, value: &mut Value) {
            redact_value_with(&self.values(), value)
        }
    }

    /// The tab's secret registry (created on first use). Fails when the tab is gone, so a caller that must register a
    /// value refuses instead of filling something it cannot scrub later.
    pub async fn tab_registry(ctx: &ToolContext, tab: TabId) -> anyhow::Result<Arc<SecretRegistry>> {
        let state = ctx.state(tab).await?;
        Ok(state.get_or_insert(|| Arc::new(SecretRegistry::for_tab(tab))).await)
    }

    /// The values registered for a tab, for the capture side that seeds its own redactor.
    pub async fn tab_values(ctx: &ToolContext, tab: TabId) -> Vec<String> {
        tab_registry(ctx, tab).await.map(|registry| registry.values()).unwrap_or_default()
    }

    fn redact_text_with(values: &[String], text: &str) -> String {
        let mut forms: Vec<String> = Vec::new();
        for value in values {
            for form in forms_of(value) {
                if !form.is_empty() && !forms.contains(&form) {
                    forms.push(form);
                }
            }
        }
        forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
        let mut output = text.to_string();
        for form in forms {
            if output.contains(&form) {
                output = output.replace(&form, REDACTED);
            }
        }
        output
    }

    fn redact_value_with(values: &[String], value: &mut Value) {
        match value {
            Value::String(text) => *text = redact_text_with(values, text),
            Value::Array(items) => {
                for item in items {
                    redact_value_with(values, item);
                }
            }
            Value::Object(map) => {
                for item in map.values_mut() {
                    redact_value_with(values, item);
                }
            }
            Value::Number(number) => {
                let text = number.to_string();
                if values.iter().any(|value| value == &text) {
                    *value = Value::String(REDACTED.into());
                }
            }
            Value::Bool(flag) => {
                let text = flag.to_string();
                if values.iter().any(|value| value == &text) {
                    *value = Value::String(REDACTED.into());
                }
            }
            Value::Null => {}
        }
    }

    /// The spellings a value can take in tool text: its bytes, its JSON-escaped form (inside a JSON string) and its
    /// URL-encoded form (a page echoing it in a URL or form).
    fn forms_of(value: &str) -> Vec<String> {
        let mut forms = vec![value.to_string()];
        if let Ok(json) = serde_json::to_string(value)
            && json.len() >= 2
        {
            let inner = json[1..json.len() - 1].to_string();
            if inner != value {
                forms.push(inner);
            }
        }
        let encoded = encode_uri_component(value);
        if encoded != value {
            forms.push(encoded);
        }
        forms
    }

    /// Percent-encodes like JS `encodeURIComponent` (the unreserved set plus `!'()*`): one copy for the
    /// secret redactor and the capture redaction.
    pub fn encode_uri_component(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for byte in text.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')') {
                out.push(byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }
}

/// A tool's failure the agent can act on, returned as a tool error result instead of a transport error.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct UserError(pub String);

#[macro_export]
macro_rules! bail_user {
    ($($arg:tt)*) => {
        return Err(::anyhow::Error::new($crate::UserError(format!($($arg)*))))
    };
}

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

pub type TabId = i64;

/// How an agent tab is opened, kept with it for its life (and across relay restarts). Popups a tab opens inherit
/// these.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabOptions {
    /// A free-form label: the browser tab group's title, and a handle for closing several tabs at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Hosts or origins the tab may load; None for no allowlist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_origins: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    /// Keep the page focused between calls, for apps that pause while hidden.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_visible: bool,
    /// Never close the tab as idle: it stays until an agent closes it or the user does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_open: bool,
    /// The connected browser to open the tab in (an id or name `status` lists); the first connected one by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<String>,
    /// Open this one tab in a new background window. Not kept with the tab: popups and later tabs don't inherit it
    /// (later tabs with the same `group` follow it into that window instead).
    #[serde(skip)]
    pub new_window: bool,
    /// Open this one tab in the window another tab is in (its numeric or chosen id, as given). Not kept with the tab.
    #[serde(skip)]
    pub window_of: Option<String>,
}

impl TabOptions {
    /// The options for opening a tab, from a tool's arguments (navigate and tabs new share them).
    pub fn from_args(args: &Value) -> anyhow::Result<Self> {
        let text = |key: &str| -> anyhow::Result<Option<String>> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(text)) => Ok(Some(text.trim().to_string()).filter(|t| !t.is_empty())),
                Some(other) => anyhow::bail!("{key} must be a string, not {other}"),
            }
        };
        let flag = |key: &str| -> anyhow::Result<bool> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(false),
                Some(Value::Bool(value)) => Ok(*value),
                Some(other) => anyhow::bail!("{key} must be true or false, not {other}"),
            }
        };
        let allowed_origins = match args.get("allowedOrigins") {
            None | Some(Value::Null) => None,
            Some(Value::Array(items)) => Some(
                items
                    .iter()
                    .map(|v| v.as_str().map(str::to_string).ok_or_else(|| anyhow::anyhow!("allowedOrigins must be an array of strings")))
                    .collect::<anyhow::Result<Vec<_>>>()?,
            ),
            Some(_) => anyhow::bail!("allowedOrigins must be an array of strings"),
        };
        Ok(Self {
            group: text("group")?,
            allowed_origins,
            read_only: flag("readOnly")?,
            keep_visible: flag("keepVisible")?,
            keep_open: flag("keepOpen")?,
            browser: text("browser")?,
            new_window: flag("newWindow")?,
            window_of: match args.get("windowOf") {
                None | Some(Value::Null) => None,
                Some(Value::Number(number)) => Some(number.to_string()),
                Some(Value::String(text)) => Some(text.trim().to_string()).filter(|t| !t.is_empty()),
                Some(other) => anyhow::bail!("windowOf must be a tab id (a number or a chosen id like `work-mail`), not {other}"),
            },
        })
    }

    /// The option arguments `from_args` reads that the call gave, to refuse them where they don't apply.
    pub fn given(args: &Value) -> Vec<&'static str> {
        ["group", "allowedOrigins", "readOnly", "keepVisible", "keepOpen", "browser", "newWindow", "windowOf"]
            .into_iter()
            .filter(|key| args.get(*key).is_some_and(|v| !v.is_null()))
            .collect()
    }

    /// The JSON schema properties of the options for opening a tab.
    pub fn schema() -> serde_json::Map<String, Value> {
        let Value::Object(map) = serde_json::json!({
            "group": { "type": "string", "description": "When opening a tab: a label for it (and the popups it opens), e.g. the task's name. It is the tab group's title in the browser, and `tabs` can list or close a whole group at once. A new tab with a label opens in the window where that label's tabs are, also after the user moves them." },
            "allowedOrigins": { "type": "array", "items": { "type": "string" }, "description": "When opening a tab: hosts or origins it may load (example.com, *.example.com, https://app.example.com, http://localhost:3000). Navigations elsewhere are refused or sent back to about:blank; private and loopback addresses need an exact entry. Popups inherit it. It limits top-level navigations, not iframes or the requests a page makes." },
            "readOnly": { "type": "boolean", "description": "When opening a tab: only read it (snapshots, screenshots, page state); input and later navigation commands are refused, but `eval` and `webmcp` still run page JavaScript that can read, change and navigate the page, so it is not a data boundary." },
            "keepVisible": { "type": "boolean", "description": "When opening a tab: keep it focused to the page between calls, for apps that pause while hidden. Pages can notice." },
            "keepOpen": { "type": "boolean", "description": "When opening a tab: never close it as idle; it stays open until an agent closes it or the user does. Off by default." },
            "browser": { "type": "string", "description": "When opening a tab: which connected browser, by the id or name `status` lists. Defaults to the first connected one." },
            "newWindow": { "type": "boolean", "description": "When opening a tab: open it in a new background window, when the user asks for a task in a new window. Give it a `group`: later tabs with that group open there too." },
            "windowOf": { "type": ["integer", "string"], "description": "When opening a tab: open it in the window this tab (one of yours or a lent one, by id) is in. Use it when the user names the window to continue in." },
        }) else {
            unreachable!()
        };
        map
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TabInfo {
    pub tab: TabId,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub lent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "id")]
    pub chosen: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opener: Option<TabId>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "lastUsed")]
    pub last_used: Option<String>,
    #[serde(default)]
    pub busy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<HandoffInfo>,
    #[serde(flatten)]
    pub options: TabOptions,
}

impl TabInfo {
    /// A minimal `TabInfo` for tests and synthetic single-tab fixtures.
    pub fn simple(tab: TabId) -> Self {
        Self { tab, ..Self::default() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoffInfo {
    pub message: String,
    #[serde(rename = "startedAt")]
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoffResult {
    /// "continued", "cancelled", "closed" or "timeout".
    pub outcome: String,
    pub note: Option<String>,
}

/// An MCP outputSchema for a tool's JSON object result. Kept loose on purpose: it tells agents what comes back, while
/// results may carry more keys than it lists.
pub fn output_schema(properties: Value, required: &[&str]) -> Value {
    let mut schema = serde_json::json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = serde_json::json!(required);
    }
    schema
}

/// Where `value` breaks `schema`, for the subset output schemas use (`type`, `properties`, `required`, `items`), or
/// None when it conforms. Clients that validate structured content against the output schema reject such results.
pub fn schema_mismatch(schema: &Value, value: &Value) -> Option<String> {
    mismatch_at(schema, value, "")
}

fn mismatch_at(schema: &Value, value: &Value, path: &str) -> Option<String> {
    if let Some(expected) = schema.get("type") {
        let types: Vec<&str> = match expected {
            Value::String(t) => vec![t.as_str()],
            Value::Array(ts) => ts.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let matches = |t: &str| match t {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            "null" => value.is_null(),
            _ => true,
        };
        if !types.is_empty() && !types.iter().any(|t| matches(t)) {
            return Some(format!("{} must be {}, got {value}", if path.is_empty() { "the result" } else { path }, types.join(" or ")));
        }
    }
    if let Value::Object(object) = value {
        for key in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                return Some(format!("{path}/{key} is required but missing"));
            }
        }
        if let Some(Value::Object(properties)) = schema.get("properties") {
            for (key, inner) in object {
                if let Some(problem) = properties.get(key).and_then(|s| mismatch_at(s, inner, &format!("{path}/{key}"))) {
                    return Some(problem);
                }
            }
        }
    }
    if let (Value::Array(items), Some(item_schema)) = (value, schema.get("items")) {
        for (i, item) in items.iter().enumerate() {
            if let Some(problem) = mismatch_at(item_schema, item, &format!("{path}/{i}")) {
                return Some(problem);
            }
        }
    }
    None
}

/// Why an action is refused on a tab opened with `readOnly`.
pub fn read_only_refusal(command: &str) -> String {
    format!(
        "browse blocked {command}: this tab is read-only. Read-only tabs can take snapshots and screenshots, read page information and subscribe to events. Open a tab without readOnly to interact with pages."
    )
}

/// What the harness host (relay) offers tools: tab registry, per-tab drivers, per-tab state, and user handoff.
#[async_trait]
pub trait Browser: Send + Sync {
    async fn open_tab(&self, url: Option<&str>, options: &TabOptions) -> anyhow::Result<TabInfo>;
    async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>>;
    async fn close_tab(&self, tab: TabId) -> anyhow::Result<()>;
    async fn tab_driver(&self, tab: TabId) -> anyhow::Result<Arc<dyn TabDriver>>;
    async fn state(&self, tab: TabId) -> anyhow::Result<Arc<TabState>>;
    async fn handoff(&self, tab: TabId, message: &str) -> anyhow::Result<HandoffResult>;
    /// Bring the tab and its window to the front. Browsers that can't return an error.
    async fn bring_to_front(&self, _tab: TabId) -> anyhow::Result<()> {
        anyhow::bail!("This browser doesn't support bringing a tab to the front")
    }
    async fn human_input(&self, _tab: TabId) -> bool {
        true
    }
    async fn connected_locally(&self, _tab: TabId) -> bool {
        false
    }
    /// Whether the user turned on the Labs feature `lab` (like "pdf") for the browser the tab is in. Off by default.
    async fn lab_enabled(&self, _tab: TabId, _lab: &str) -> bool {
        false
    }
    async fn read_only(&self, tab: TabId) -> bool;
    /// Whether agent input on `tab` should be refused right now (for example, while a handoff waits on the user).
    async fn check_input(&self, _tab: TabId, _action: &str) -> Result<(), String> {
        Ok(())
    }
    /// Whether an inner tool call a script host (`execute`) is about to make may act on `tab` under the
    /// relay's lease enforcement: the relay checks the same lease here that it checks for a dispatched call,
    /// so a script cannot reach a tab its caller does not hold. Browsers without leases (tests, the CLI) allow.
    async fn check_lease(&self, _tool: &str, _tab: TabId) -> anyhow::Result<()> {
        Ok(())
    }
    /// The resolver for `vault://` refs; None when none is configured and secret fills must fail closed.
    fn secret_resolver(&self) -> Option<Arc<dyn secrets::SecretResolver>> {
        None
    }
    /// Why no resolver is available, when the host knows: a misconfigured environment (for example the
    /// capability flag on with no mint URL) that stopped the resolver from being installed. The fill
    /// refusal names it instead of claiming nothing was configured.
    fn secret_resolver_error(&self) -> Option<String> {
        None
    }
    /// Whether a secret bound to `origins` may be filled into `frame_url` in this tab. The relay checks the tab's
    /// allowlist (https, explicit, no private hosts) and the ref's own origins; a browser that cannot check refuses.
    async fn check_secret_target(&self, _tab: TabId, _frame_url: &str, _origins: &[String]) -> anyhow::Result<()> {
        anyhow::bail!("This browser cannot verify where a secret would be filled, so no secret was filled")
    }
    fn set_busy(&self, _tab: TabId, _key: &str, _busy: bool) {}
    fn resolve_tab(&self, value: &Value) -> anyhow::Result<TabId> {
        tab_arg(value)
    }
}

/// Per-tab state tools keep between calls (snapshot refs, network capture, execute state, ...), keyed by type.
#[derive(Default)]
pub struct TabState(Mutex<HashMap<TypeId, Box<dyn Any + Send>>>);

impl TabState {
    pub async fn get_or_insert<T: Clone + Send + 'static>(&self, make: impl FnOnce() -> T) -> T {
        let mut map = self.0.lock().await;
        let key = TypeId::of::<T>();
        if let Some(value) = map.get(&key).and_then(|v| v.downcast_ref::<T>()) {
            return value.clone();
        }
        let value = make();
        map.insert(key, Box::new(value.clone()));
        value
    }
}

#[derive(Clone)]
pub struct ToolContext {
    pub browser: Arc<dyn Browser>,
    pub file_roots: Vec<std::path::PathBuf>,
}

impl ToolContext {
    pub async fn state(&self, tab: TabId) -> anyhow::Result<Arc<TabState>> {
        self.browser.state(tab).await
    }

    /// Refuses input actions on a read-only tab (unless `allow_read_only`) or while a handoff waits on the user.
    pub async fn check_input(&self, tab: TabId, action: &str, allow_read_only: bool) -> anyhow::Result<()> {
        if !allow_read_only && self.browser.read_only(tab).await {
            anyhow::bail!("{}", read_only_refusal(action));
        }
        self.browser.check_input(tab, action).await.map_err(anyhow::Error::msg)
    }
}

pub const MISSING_TAB: &str = "Pass `tab`: the id navigate (or tabs new) returned, or a chosen id like `work-mail`. To open a tab, call navigate with a url; tabs lists the tabs you can use.";

pub fn require_tab(args: &Value) -> anyhow::Result<TabId> {
    match args.get("tab") {
        None | Some(Value::Null) => anyhow::bail!(MISSING_TAB),
        Some(value) => tab_arg(value),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabArg {
    Id(TabId),
    Chosen(String),
}

pub fn tab_argument(value: &Value) -> anyhow::Result<TabArg> {
    match value {
        Value::Number(_) => match value.as_i64() {
            Some(tab) if tab >= 0 => Ok(TabArg::Id(tab)),
            _ => Err(invalid_tab_id(value)),
        },
        Value::String(text) => {
            if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
                let tab = text.parse::<TabId>().map_err(|_| anyhow::anyhow!("tab id {text} is too large; browse's tab ids are 64-bit integers"))?;
                return Ok(TabArg::Id(tab));
            }
            let chosen = text.trim();
            if chosen.is_empty() {
                return Err(invalid_tab_id(value));
            }
            if chosen != text && chosen.bytes().all(|byte| byte.is_ascii_digit()) {
                anyhow::bail!("tab id {text:?} has spaces around it; pass the digits only");
            }
            if !valid_chosen_id(chosen) {
                anyhow::bail!(
                    "tab must be a numeric tab id (from navigate or tabs) or a chosen id like `work-mail` (lowercase letters, digits and dashes, starting with a letter), not {text:?}"
                );
            }
            Ok(TabArg::Chosen(chosen.to_string()))
        }
        other => Err(invalid_tab_id(other)),
    }
}

fn invalid_tab_id(value: &Value) -> anyhow::Error {
    anyhow::anyhow!("tab must be a numeric tab id (from navigate or tabs) or a chosen id like `work-mail`, not {value}")
}

pub fn tab_arg(value: &Value) -> anyhow::Result<TabId> {
    match tab_argument(value)? {
        TabArg::Id(tab) => Ok(tab),
        TabArg::Chosen(chosen) => {
            anyhow::bail!("`{chosen}` is a chosen tab id, and only the relay can resolve it to a tab; pass the numeric id navigate or tabs returned")
        }
    }
}

pub fn valid_chosen_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    let Some(first) = bytes.first() else { return false };
    bytes.len() <= 64 && first.is_ascii_lowercase() && bytes[1..].iter().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

pub fn tab_schema() -> Value {
    serde_json::json!({
        "type": ["integer", "string"],
        "description": "Tab id (a number or digit string) from navigate or tabs, or a chosen id like `work-mail`."
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Content {
    Text {
        text: String,
    },
    Image {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolOutput {
    pub content: Vec<Content>,
    #[serde(rename = "isError", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_error: bool,
    /// MCP `structuredContent`: the result as an object, for tools that declare an `outputSchema`.
    #[serde(rename = "structuredContent", default, skip_serializing_if = "Option::is_none")]
    pub structured_content: Option<Value>,
}

impl ToolOutput {
    pub fn text(text: impl Into<String>) -> Self {
        Self { content: vec![Content::Text { text: text.into() }], is_error: false, structured_content: None }
    }
    pub fn error(text: impl Into<String>) -> Self {
        Self { content: vec![Content::Text { text: text.into() }], is_error: true, structured_content: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
    /// MCP `outputSchema`: a tool with one returns `structuredContent` matching it on every successful call.
    #[serde(rename = "outputSchema", default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    async fn call(&self, ctx: ToolContext, args: Value) -> anyhow::Result<ToolOutput>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub name: String,
    pub arguments: Value,
}

pub const CLIENT_HEADER: &str = "OpenCode-Browser-Client";
/// The tools an MCP client asked for (`browse mcp --tools plain|execute|all`); OPENCODE_BROWSER_TOOLS on the relay wins.
pub const TOOLS_HEADER: &str = "OpenCode-Browser-Tools";
pub const CALL_HEADER: &str = "OpenCode-Browser-Call";
/// The OpenCode session that made a tool call, from the MCP request's `_meta` (see [SESSION_META_KEY]). Sent only on
/// tool calls, never on `tools/list`; the relay validates it again and never logs it.
pub const SESSION_HEADER: &str = "OpenCode-Browser-Session";
/// The per-request `_meta` key carrying the OpenCode session id on MCP requests.
pub const SESSION_META_KEY: &str = "ai.opencode/sessionID";

/// Whether `value` is a session id either side may trust: `[A-Za-z0-9._:-]{1,256}` and nothing else (no spaces,
/// controls, slashes or non-ASCII). Absent or invalid ids are ignored, never an error.
pub fn valid_session_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

/// `value` as a session id, when it is one; None (absent/invalid) means the caller has no session.
pub fn claimed_session_id(value: Option<&str>) -> Option<String> {
    value.filter(|value| valid_session_id(value)).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn schema_mismatch_finds_wrong_types_and_missing_keys() {
        let schema = output_schema(
            json!({ "clicked": { "type": "string" }, "urlChanged": { "type": "object" }, "filled": { "type": "array", "items": { "type": "object" } } }),
            &["filled"],
        );
        assert_eq!(schema_mismatch(&schema, &json!({ "filled": [{}], "clicked": "a", "extra": 1 })), None);
        assert_eq!(schema_mismatch(&schema, &json!({ "filled": [], "clicked": { "x": 1 } })).as_deref(), Some(r#"/clicked must be string, got {"x":1}"#));
        assert_eq!(schema_mismatch(&schema, &json!({ "filled": [], "urlChanged": true })).as_deref(), Some("/urlChanged must be object, got true"));
        assert_eq!(schema_mismatch(&schema, &json!({ "clicked": "a" })).as_deref(), Some("/filled is required but missing"));
        assert_eq!(schema_mismatch(&schema, &json!({ "filled": [1] })).as_deref(), Some("/filled/0 must be object, got 1"));
        assert_eq!(schema_mismatch(&json!({ "type": "integer" }), &json!(1.5)).as_deref(), Some("the result must be integer, got 1.5"));
    }

    #[test]
    fn session_ids_match_the_opencode_shape_only() {
        for good in ["ses_abc123", "550e8400-e29b-41d4-a716-446655440000", "a.b:c-d_e", "x", &"a".repeat(256)] {
            assert!(valid_session_id(good), "{good:?}");
            assert_eq!(claimed_session_id(Some(good)).as_deref(), Some(good));
        }
        for bad in
            ["", " has space", "trailing ", "bad/slash", "bad+plus", "bad\r\nX: 1", "bad\ttab", "bad\nline", "bad\u{1}ctl", "snowman-☃", &"a".repeat(257)]
        {
            assert!(!valid_session_id(bad), "{bad:?} must not be a session id");
            assert_eq!(claimed_session_id(Some(bad)), None, "{bad:?}");
        }
        assert_eq!(claimed_session_id(None), None);
    }

    #[test]
    fn a_digit_only_string_is_the_number_it_spells() {
        assert_eq!(tab_argument(&json!("633559866")).unwrap(), TabArg::Id(633559866));
        assert_eq!(tab_argument(&json!(633559866)).unwrap(), TabArg::Id(633559866));
        assert_eq!(tab_arg(&json!("633559866")).unwrap(), 633559866);
        assert_eq!(tab_argument(&json!("007")).unwrap(), TabArg::Id(7));
    }

    #[test]
    fn a_chosen_id_stays_a_chosen_id() {
        assert_eq!(tab_argument(&json!("work-mail")).unwrap(), TabArg::Chosen("work-mail".into()));
        assert_eq!(tab_argument(&json!("  work-mail  ")).unwrap(), TabArg::Chosen("work-mail".into()));
        assert_eq!(tab_argument(&json!("b2")).unwrap(), TabArg::Chosen("b2".into()));
        assert!(tab_arg(&json!("work-mail")).is_err(), "only the relay resolves chosen ids");
    }

    #[test]
    fn secret_refs_are_strict() {
        use crate::secrets::SecretRef;

        for raw in [
            "",
            "   ",
            "vault://",
            "vault:///team/app",
            "vault://team/app/",
            "vault://../pii/x",
            "vault://kv/./x",
            "vault://kv//data//x",
            r"vault://kv\data\x",
            "VAULT://kv/x",
            "vault://kv/x?y=1",
            "vault://kv/x#../y",
            "vault://kv/%2e%2e/pii",
            "vault://kv/x y",
            "vault://kv/x\ninjected",
            "https://kv/x",
        ] {
            assert!(SecretRef::parse(raw).is_err(), "{raw:?} must be refused");
        }
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        assert_eq!(reference.path(), "team/app/password");
        assert_eq!(reference.to_string(), "vault://team/app/password");
        assert!(SecretRef::parse(&format!("vault://{}", "a".repeat(257))).is_err());
    }

    #[test]
    fn secret_values_never_print_plaintext() {
        use crate::secrets::{ResolvedSecret, SecretValue};

        let value = SecretValue::new("CANARY-p@ss w0rd").unwrap();
        assert_eq!(value.expose(), "CANARY-p@ss w0rd");
        assert_eq!(value.chars(), 16);
        assert!(!format!("{value:?}").contains("CANARY"));
        assert!(!format!("{value}").contains("CANARY"));
        assert!(format!("{value:?}").contains("hidden: 16 characters"));
        assert!(SecretValue::new("").is_err(), "an empty resolver value must fail closed");

        let resolved = ResolvedSecret::new(value, vec!["https://app.example".into()]).unwrap();
        assert!(!format!("{resolved:?}").contains("CANARY"));
        let value = SecretValue::new("x").unwrap();
        assert!(ResolvedSecret::new(value, Vec::new()).is_err(), "a ref without origins must fail closed");
    }

    #[test]
    fn registered_secrets_are_scrubbed_at_every_length_and_encoding() {
        use crate::secrets::SecretRegistry;
        use serde_json::json;

        let registry = SecretRegistry::new();
        registry.register("4821");
        registry.register("p@ss w0rd");
        assert_eq!(registry.redact_text("code 4821 and 4821 again"), "code [redacted] and [redacted] again");
        assert_eq!(registry.redact_text("p@ss w0rd"), "[redacted]");
        // A page echoes the value URL-encoded, or JSON escapes it inside a tool result.
        assert_eq!(registry.redact_text("q=p%40ss%20w0rd"), "q=[redacted]");
        assert_eq!(registry.redact_text(r#"{"note":"p@ss w0rd"}"#), r#"{"note":"[redacted]"}"#);
        registry.register("say \"hi\"");
        assert_eq!(registry.redact_text(r#"{"note":"say \"hi\""}"#), r#"{"note":"[redacted]"}"#);
        let mut value = json!({ "value": "p@ss w0rd", "pin": 4821, "nested": ["4821"] });
        registry.redact_value(&mut value);
        assert_eq!(value, json!({ "value": "[redacted]", "pin": "[redacted]", "nested": ["[redacted]"] }));

        let mut escaped = json!({ "value": "p@ss w0rd" });
        registry.redact_value(&mut escaped);
        let text = serde_json::to_string(&escaped).unwrap();
        assert!(!text.contains("p@ss"));
    }

    #[test]
    fn password_targets_remember_dedupe_and_forget() {
        use crate::secrets::{PasswordTarget, SecretRegistry};

        let registry = SecretRegistry::new();
        assert!(registry.password_targets().is_empty());
        let target = PasswordTarget { frame: "main".to_string(), generation: 1, selector: Some("#pw".to_string()), snapshot_ref: None };
        registry.remember_password_target(target.clone());
        registry.remember_password_target(target.clone());
        assert_eq!(registry.password_targets(), vec![target.clone()], "remembered once, deduplicated");
        let other = PasswordTarget { generation: 2, ..target.clone() };
        registry.remember_password_target(other);
        registry.forget_password_target(&target);
        assert_eq!(registry.password_targets().len(), 1, "forget removes only the gone element");
    }

    #[tokio::test]
    async fn resolver_capability_context_defaults_fail_closed() {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicUsize, Ordering};

        use async_trait::async_trait;

        use crate::secrets::{ResolvedSecret, SecretRef, SecretResolveContext, SecretResolver, SecretValue};

        struct Plain {
            calls: AtomicUsize,
            seen: Mutex<Vec<(String, Option<String>)>>,
        }

        #[async_trait]
        impl SecretResolver for Plain {
            async fn resolve(&self, reference: &SecretRef) -> anyhow::Result<ResolvedSecret> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.seen.lock().unwrap().push((reference.path().to_string(), None));
                ResolvedSecret::new(SecretValue::new("test-value")?, vec!["https://app.example".into()])
            }
            async fn resolve_in_context(&self, reference: &SecretRef, frame_origin: Option<&str>) -> anyhow::Result<ResolvedSecret> {
                self.seen.lock().unwrap().push((reference.path().to_string(), frame_origin.map(str::to_string)));
                self.resolve(reference).await
            }
        }

        let plain = Plain { calls: AtomicUsize::new(0), seen: Mutex::new(Vec::new()) };
        assert!(!plain.supports_capability_context(), "capability support is opt-in");
        let reference = SecretRef::parse("vault://team/app/password").unwrap();
        let context = SecretResolveContext { tab: "7".into(), field_hash: "0123456789abcdef".into() };

        let refused = plain.resolve_with_context(&reference, Some("https://app.example"), Some(&context)).await.unwrap_err();
        assert!(!format!("{refused:#}").contains("test-value"), "{refused:#}");
        assert_eq!(plain.calls.load(Ordering::SeqCst), 0, "a dropped capability context must never resolve");
        assert!(plain.seen.lock().unwrap().is_empty());

        let resolved = plain.resolve_with_context(&reference, Some("https://app.example"), None).await.unwrap();
        assert_eq!(resolved.value().expose(), "test-value");
        assert_eq!(plain.calls.load(Ordering::SeqCst), 1, "no context keeps the legacy delegation");
    }

    #[test]
    fn invalid_tab_ids_are_refused() {
        for value in [
            json!(""),
            json!("   "),
            json!("12a"),
            json!("-5"),
            json!("+5"),
            json!(" 12 "),
            json!("1.5"),
            json!("99999999999999999999"),
            json!(1.5),
            json!(-5),
            json!(true),
            json!({}),
            json!([]),
        ] {
            assert!(tab_argument(&value).is_err(), "{value} must not be a tab id");
        }
        assert!(tab_argument(&json!("99999999999999999999")).unwrap_err().to_string().contains("too large"));
    }
}
