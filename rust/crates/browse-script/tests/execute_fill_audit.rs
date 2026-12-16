//! P5 residual (G2-c): a fill made by a script inside `execute` reports its audit fact into the
//! dispatch's task-local sink, so the relay can emit one closed `VaultAuditRecord` line per inner
//! fill. No Chrome: the stub tools record the facts a real fill would.

use std::sync::Arc;

use async_trait::async_trait;
use browse_core::secrets::{FILL_AUDIT, FillAuditSink, VaultAuditReason, begin_fill_audit, finish_fill_audit, refuse_fill_audit};
use browse_core::{Browser, Content, HandoffResult, TabDriver, TabId, TabInfo, TabOptions, TabState, Tool, ToolContext, ToolOutput, ToolSpec};
use serde_json::{Value, json};

struct FakeBrowser;

#[async_trait]
impl Browser for FakeBrowser {
    async fn open_tab(&self, _url: Option<&str>, _options: &TabOptions) -> anyhow::Result<TabInfo> {
        anyhow::bail!("not in tests")
    }
    async fn tabs(&self) -> anyhow::Result<Vec<TabInfo>> {
        Ok(Vec::new())
    }
    async fn close_tab(&self, _tab: TabId) -> anyhow::Result<()> {
        Ok(())
    }
    async fn tab_driver(&self, _tab: TabId) -> anyhow::Result<Arc<dyn TabDriver>> {
        anyhow::bail!("not in tests")
    }
    async fn state(&self, _tab: TabId) -> anyhow::Result<Arc<TabState>> {
        Ok(Arc::new(TabState::default()))
    }
    async fn handoff(&self, _tab: TabId, _message: &str) -> anyhow::Result<HandoffResult> {
        anyhow::bail!("not in tests")
    }
    async fn read_only(&self, _tab: TabId) -> bool {
        false
    }
}

const INNER_JTI_HASH: &str = "fedcba9876543210";

/// A stub fill that records what a real fill records: a tab, a jti hash on success.
struct StubFill;

#[async_trait]
impl Tool for StubFill {
    fn spec(&self) -> ToolSpec {
        ToolSpec { name: "fill_secret".into(), description: "stub".into(), input_schema: json!({ "type": "object", "properties": {} }), output_schema: None }
    }
    async fn call(&self, _ctx: ToolContext, _args: Value) -> anyhow::Result<ToolOutput> {
        let token = begin_fill_audit(Some(42));
        finish_fill_audit(token, Some(INNER_JTI_HASH));
        Ok(ToolOutput { content: vec![Content::Text { text: "[hidden: 3 characters]".into() }], is_error: false, structured_content: None })
    }
}

/// A stub TOTP fill refused at its own point, with the closed reason recorded there.
struct StubRefuse;

#[async_trait]
impl Tool for StubRefuse {
    fn spec(&self) -> ToolSpec {
        ToolSpec { name: "vault_totp".into(), description: "stub".into(), input_schema: json!({ "type": "object", "properties": {} }), output_schema: None }
    }
    async fn call(&self, _ctx: ToolContext, _args: Value) -> anyhow::Result<ToolOutput> {
        let token = begin_fill_audit(Some(43));
        refuse_fill_audit(token, VaultAuditReason::RegistryUnavailable);
        Ok(ToolOutput::error("the fill was refused"))
    }
}

#[tokio::test]
async fn execute_inner_fills_report_one_fact_each_into_the_dispatch_sink() {
    let tools: Vec<Arc<dyn Tool>> = vec![Arc::new(StubFill), Arc::new(StubRefuse)];
    let execute = browse_script::tools(&tools).into_iter().find(|tool| tool.spec().name == "execute").expect("execute is registered");
    let ctx = ToolContext { browser: Arc::new(FakeBrowser), file_roots: Vec::new() };
    let sink = FillAuditSink::new();
    let output = FILL_AUDIT
        .scope(sink.clone(), execute.call(ctx, json!({ "code": "await browse.fill_secret({}); try { await browse.vault_totp({}); } catch (error) {}" })))
        .await
        .unwrap();
    assert!(!output.is_error, "{output:?}");
    let facts = sink.take();
    assert_eq!(facts.len(), 2, "one fact per inner fill");
    assert_eq!(facts[0].tab, Some(42));
    assert_eq!(facts[0].jti_hash.as_deref(), Some(INNER_JTI_HASH));
    assert!(facts[0].reason.is_none());
    assert_eq!(facts[1].tab, Some(43));
    assert_eq!(facts[1].reason, Some(VaultAuditReason::RegistryUnavailable));
    assert!(facts[1].jti_hash.is_none());
}
