//! Agent-side gate: while a human holds a lease, semantic agent writes to that tab are refused
//! (`DriverError::Refused("paused_for_human")`); reads still flow. Siblings are unaffected because
//! the gate is per lease. The human path injects through the ungated tab, never through this gate.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use browse_core::{
    Arg, CallOptions, CaptureDriver, DragOutcome, DriverResult, Emulation, Eval, FileChooser,
    FileChooserArm, Frame, FrameId, Image, KeyEvent, Modifiers, NavigationId, NetQuiet,
    NetQuietDisarm, PageEvent, PdfOptions, PointerEvent, PointerStep, Realm, Receiver, RemoteRef,
    Screenshot, TabDriver, Viewport, World,
};
use serde_json::Value;
use tokio::sync::broadcast;

use crate::HumanControl;

/// Wraps a tab driver; writes check the lease named `challenge_id` on every call.
pub struct GatedTab {
    inner: Arc<dyn TabDriver>,
    control: Arc<HumanControl>,
    challenge_id: String,
}

impl GatedTab {
    pub fn new(
        inner: Arc<dyn TabDriver>,
        control: Arc<HumanControl>,
        challenge_id: &str,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner,
            control,
            challenge_id: challenge_id.to_string(),
        })
    }

    fn check(&self) -> DriverResult<()> {
        self.control
            .ensure_agent_allowed(&self.challenge_id)
            .map_err(|_| browse_core::DriverError::Refused("paused_for_human".to_string()))
    }
}

// The trait surface is large; delegate reads verbatim and gate the writes, mirroring
// `browse_core::GuardedTabDriver` (raw `protocol_send` stays with the trusted agent plane,
// exactly as the relay's guard delegates it).
#[async_trait]
impl TabDriver for GatedTab {
    fn events(&self) -> broadcast::Receiver<PageEvent> {
        self.inner.events()
    }
    fn capture(&self) -> &dyn CaptureDriver {
        self.inner.capture()
    }
    fn prepare_file_chooser_interception(&self) -> FileChooserArm {
        self.inner.prepare_file_chooser_interception()
    }

    async fn frames(&self) -> DriverResult<Vec<Frame>> {
        self.inner.frames().await
    }
    async fn evaluate(&self, realm: &Realm, expression: &str, opts: CallOptions) -> Eval {
        self.inner.evaluate(realm, expression, opts).await
    }
    async fn call(&self, on: &Receiver, function: &str, args: &[Arg], opts: CallOptions) -> Eval {
        self.inner.call(on, function, args, opts).await
    }
    async fn release(&self, refs: Vec<RemoteRef>) {
        self.inner.release(refs).await
    }
    async fn adopt(&self, node: &RemoteRef, world: World) -> DriverResult<RemoteRef> {
        self.inner.adopt(node, world).await
    }
    async fn frame_element(&self, frame: &FrameId) -> DriverResult<RemoteRef> {
        self.inner.frame_element(frame).await
    }
    async fn content_frame(&self, node: &RemoteRef) -> DriverResult<Option<FrameId>> {
        self.inner.content_frame(node).await
    }
    async fn viewport(&self) -> DriverResult<Viewport> {
        self.inner.viewport().await
    }
    async fn screenshot(&self, shot: Screenshot) -> DriverResult<Image> {
        self.inner.screenshot(shot).await
    }
    async fn interrupt(&self, frame: Option<&FrameId>) -> DriverResult<()> {
        self.inner.interrupt(frame).await
    }
    async fn print_pdf(&self, options: PdfOptions) -> DriverResult<Vec<u8>> {
        self.inner.print_pdf(options).await
    }
    async fn network_quiet(
        &self,
        quiet: Duration,
        max: Duration,
        disarm: NetQuietDisarm,
    ) -> DriverResult<NetQuiet> {
        self.inner.network_quiet(quiet, max, disarm).await
    }
    async fn disarm_file_chooser_interception(&self, arm: FileChooserArm) {
        self.inner.disarm_file_chooser_interception(arm).await
    }
    async fn protocol_send(&self, method: &str, params: Value) -> DriverResult<Value> {
        self.inner.protocol_send(method, params).await
    }

    async fn navigate(
        &self,
        url: &str,
        referrer: Option<&str>,
    ) -> DriverResult<Option<NavigationId>> {
        self.check()?;
        self.inner.navigate(url, referrer).await
    }
    async fn reload(&self, bypass_cache: bool) -> DriverResult<()> {
        self.check()?;
        self.inner.reload(bypass_cache).await
    }
    async fn traverse_history(&self, delta: i32) -> DriverResult<bool> {
        self.check()?;
        self.inner.traverse_history(delta).await
    }
    async fn set_files(&self, input: &RemoteRef, paths: &[PathBuf]) -> DriverResult<()> {
        self.check()?;
        self.inner.set_files(input, paths).await
    }
    async fn arm_file_chooser_interception(&self, arm: FileChooserArm) -> DriverResult<()> {
        self.check()?;
        self.inner.arm_file_chooser_interception(arm).await
    }
    async fn take_file_chooser(&self, timeout: Duration) -> DriverResult<Option<FileChooser>> {
        self.check()?;
        self.inner.take_file_chooser(timeout).await
    }
    async fn pointer(&self, event: PointerEvent) -> DriverResult<()> {
        self.check()?;
        self.inner.pointer(event).await
    }
    async fn key(&self, event: KeyEvent) -> DriverResult<()> {
        self.check()?;
        self.inner.key(event).await
    }
    async fn insert_text(&self, text: &str) -> DriverResult<()> {
        self.check()?;
        self.inner.insert_text(text).await
    }
    async fn drag(
        &self,
        from: (f64, f64),
        to: (f64, f64),
        steps: &[PointerStep],
        modifiers: Modifiers,
    ) -> DriverResult<DragOutcome> {
        self.check()?;
        self.inner.drag(from, to, steps, modifiers).await
    }
    async fn answer_dialog(&self, accept: bool, text: Option<&str>) -> DriverResult<()> {
        self.check()?;
        self.inner.answer_dialog(accept, text).await
    }
    async fn emulate(&self, change: Emulation) -> DriverResult<()> {
        self.check()?;
        self.inner.emulate(change).await
    }
}
