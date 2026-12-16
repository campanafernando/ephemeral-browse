//! Protocol-agnostic page interaction for browse: frames and out-of-process iframes, browse's isolated world per
//! frame with Playwright's InjectedScript, snapshot refs, actionability, human-like input, navigation, dialogs,
//! uploads, emulation, challenge detection and WebMCP.
//!
//! Programs strictly against `browse_core::TabDriver` and `browse_core::Browser`, with no direct protocol
//! dependencies.

mod actions;
mod aftermath;
pub mod challenge;
mod emulate;
mod eval;
pub(crate) mod hitl;
pub mod human;
pub mod input;
mod navigation;
pub mod page;
mod rowse;
mod schemas;
mod scripts;
pub(crate) mod secret;
mod settle;
pub mod snapshot;
pub mod state;
pub mod target;
mod tools;
mod upload;
mod webmcp;

pub use page::{Element, TabPage};
pub use rowse::rowse_tools;
pub use tools::tools;

use std::sync::Arc;
use std::time::Duration;

use browse_core::{TabId, ToolContext};

/// For other crates (screenshots with ref labels, element screenshots): the tab page and an element for a snapshot
/// ref (of the tab's latest snapshot) or selector, resolved exactly as the page tools resolve it.
pub async fn resolve_element(
    ctx: &ToolContext,
    tab: TabId,
    reference: Option<&str>,
    selector: Option<&str>,
    timeout: Duration,
) -> anyhow::Result<(Arc<TabPage>, Element, String)> {
    let tab_state = state::tab(ctx, tab).await?;
    let page = tab_state.page(ctx).await?;
    let spec = match (reference, selector) {
        (Some(r), _) => target::Spec::Ref(r.to_string()),
        (None, Some(s)) => target::Spec::Selector(s.to_string()),
        (None, None) => anyhow::bail!("pass a ref or a selector"),
    };
    let resolved = target::resolve(&page, &tab_state, &spec, target::ResolveOptions { timeout, act: false }).await?;
    Ok((page, resolved.element, resolved.label))
}

/// B10 capture guard for other crates' capture tools (screenshot, recording start, HAR export): refuses before
/// any capture while a password field `fill_secret` filled on this tab is visible in plain text. A tab with no
/// remembered password field is untouched (the page is not even attached).
pub async fn refuse_if_password_revealed(ctx: &ToolContext, tab: TabId) -> anyhow::Result<()> {
    let has_targets = match browse_core::secrets::tab_registry(ctx, tab).await {
        Ok(registry) => !registry.password_targets().is_empty(),
        Err(_) => false,
    };
    let has_sensitive = match state::tab(ctx, tab).await {
        Ok(tab_state) => tab_state.sensitive_window.lock().map(|slot| slot.is_some()).unwrap_or(true),
        Err(_) => false,
    };
    if !has_targets && !has_sensitive {
        return Ok(());
    }
    let run = async {
        let tab_state = state::tab(ctx, tab).await?;
        let page = tab_state.page(ctx).await?;
        let result = secret::refuse_if_password_revealed(ctx, &page, &tab_state).await;
        page.release().await;
        result
    };
    // A tab/page that can no longer be read cannot prove the field is masked: fail closed, generically.
    run.await.map_err(|error| {
        if error.to_string().contains("TOTP code filled") {
            anyhow::anyhow!("{}", secret::SENSITIVE_FILL_REFUSAL)
        } else {
            anyhow::anyhow!("{}", secret::REVEALED_PASSWORD_REFUSAL)
        }
    })
}

/// Clear the B10 TOTP sensitive window (submit/navigation hook); no-op when none is active.
pub async fn clear_sensitive_fill(ctx: &ToolContext, tab: TabId) -> anyhow::Result<()> {
    let tab_state = state::tab(ctx, tab).await?;
    secret::clear_sensitive_fill_window(&tab_state);
    Ok(())
}

/// B9/G02 guard for caller-script tools outside this crate (query): refuses before any caller function runs
/// while a secret filled on this tab is registered. Caller script in either world can transform the filled
/// value (btoa, split/join) past the exact-form redactor, so scrubbing the result cannot make the read safe.
pub async fn refuse_if_secret_registered(ctx: &ToolContext, tab: TabId, tool: &str) -> anyhow::Result<()> {
    if secret::registry_non_empty(ctx, tab).await {
        anyhow::bail!(
            "{tool} is refused on a tab where fill_secret filled a secret: {tool} script could transform the filled value past redaction. Use a tab without a filled secret for {tool}."
        );
    }
    Ok(())
}

/// The refs of the tab's latest compact snapshot: id, role and accessible name.
pub async fn snapshot_refs(ctx: &ToolContext, tab: TabId) -> anyhow::Result<Vec<(String, String, Option<String>)>> {
    let tab_state = state::tab(ctx, tab).await?;
    let refs = tab_state.refs.lock().unwrap();
    let mut list: Vec<(String, String, Option<String>)> = refs.selectors.iter().map(|(id, t)| (id.clone(), t.role.clone(), t.name.clone())).collect();
    list.sort_by_key(|(id, _, _)| id.trim_start_matches('e').parse::<u64>().unwrap_or(0));
    Ok(list)
}
