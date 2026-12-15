//! Cooperative cancellation token with parent -> child propagation.
//!
//! `tokio-util` is not in this workspace lockfile, so the token is built on
//! `AtomicBool` + `Notify` (no new dependency, no spawned watcher task, no
//! lock). A child is cancelled when itself **or any ancestor** is cancelled;
//! cancelling a child never touches its parent or siblings.
//!
//! Chain for a Hunt: hunt token -> raptor token (`child_token` at spawn) ->
//! task token (`child_token` per submit). Cancelling the hunt therefore
//! cancels every in-flight task; cancelling one task leaves the raptor usable.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

struct Inner {
    cancelled: AtomicBool,
    notify: Notify,
    parent: Option<Box<CancellationToken>>,
}

/// Cloneable cancellation handle. `cancel` is idempotent and wakes every
/// current and future [`CancellationToken::cancelled`] waiter.
#[derive(Clone)]
pub struct CancellationToken {
    inner: Arc<Inner>,
}

impl CancellationToken {
    /// A fresh, uncancelled root token.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                cancelled: AtomicBool::new(false),
                notify: Notify::new(),
                parent: None,
            }),
        }
    }

    /// A token cancelled whenever this token (or an ancestor of it) is.
    #[must_use]
    pub fn child_token(&self) -> Self {
        Self {
            inner: Arc::new(Inner {
                cancelled: AtomicBool::new(false),
                notify: Notify::new(),
                parent: Some(Box::new(self.clone())),
            }),
        }
    }

    /// True once this token or any ancestor has been cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::SeqCst)
            || self
                .inner
                .parent
                .as_deref()
                .is_some_and(CancellationToken::is_cancelled)
    }

    /// Cancel this token (descendants observe it; ancestors do not).
    pub fn cancel(&self) {
        if !self.inner.cancelled.swap(true, Ordering::SeqCst) {
            self.inner.notify.notify_waiters();
        }
    }

    /// Resolves when this token or any ancestor is cancelled. Returns
    /// immediately if already cancelled. Executors select on this future.
    pub async fn cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            // Register before re-checking, so a cancel racing the check
            // still wakes this waiter instead of being missed.
            let notified = self.inner.notify.notified();
            tokio::pin!(notified);
            let _ = notified.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            match self.inner.parent.as_deref() {
                Some(parent) => {
                    let parent_cancelled = parent.cancelled_boxed();
                    tokio::select! {
                        biased;
                        _ = parent_cancelled => return,
                        _ = &mut notified => {}
                    }
                }
                None => {
                    notified.await;
                }
            }
        }
    }

    fn cancelled_boxed(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(self.cancelled())
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for CancellationToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CancellationToken")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::CancellationToken;

    #[tokio::test]
    async fn parent_cancels_child_and_grandchild() {
        let parent = CancellationToken::new();
        let child = parent.child_token();
        let grandchild = child.child_token();
        parent.cancel();
        assert!(child.is_cancelled());
        assert!(grandchild.is_cancelled());
        tokio::time::timeout(Duration::from_secs(5), grandchild.cancelled())
            .await
            .expect("cancelled future resolves");
    }

    #[tokio::test]
    async fn child_cancel_does_not_cancel_parent_or_sibling() {
        let parent = CancellationToken::new();
        let child = parent.child_token();
        let sibling = parent.child_token();
        child.cancel();
        assert!(child.is_cancelled());
        assert!(!parent.is_cancelled());
        assert!(!sibling.is_cancelled());
        let pending = tokio::time::timeout(Duration::from_millis(50), sibling.cancelled());
        assert!(pending.await.is_err(), "sibling stays uncancelled");
    }

    #[tokio::test]
    async fn cancel_wakes_waiter() {
        let token = CancellationToken::new();
        let waiter = token.clone();
        let handle = tokio::spawn(async move {
            waiter.cancelled().await;
        });
        token.cancel();
        tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("waiter finishes")
            .expect("waiter task ok");
    }
}
