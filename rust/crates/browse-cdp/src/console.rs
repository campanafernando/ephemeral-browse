//! CDP console capture (`Runtime.enable` + `Log.enable` + child target tracking + isolated world filter).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use browse_core::{CloseReason, ConsoleEntry, ConsoleEvent, DriverResult, Subscription};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc};

use crate::wire::{Cdp, CdpEvent, StreamStats, map_cdp_error};

/// Entries the bounded console queue holds for a slow consumer (RA-STREAM-05). Console is a diagnostic stream (the
/// capture consumer keeps only the newest 1000 truncated entries), so the policy is drop-not-block: `Entry` events
/// stop one slot short of full, reserving the last slot for the terminal `Closed` event, and every drop is counted
/// in [`StreamStats::console_dropped`] instead of growing memory behind a consumer that stopped reading.
pub(crate) const CONSOLE_QUEUE_CAPACITY: usize = 256;
/// Slots normal entries may not use, so the terminal `Closed` event fits behind a full entry backlog.
const CONSOLE_TERMINAL_RESERVE: usize = 1;

#[derive(Default)]
struct Tracker {
    isolated: HashSet<(Option<String>, i64)>,
    children: HashMap<String, String>,
}

impl Tracker {
    fn observe(&mut self, event: &CdpEvent) -> Option<String> {
        let params = &event.params;
        match event.method.as_str() {
            "Runtime.executionContextCreated" => {
                let context = params.get("context")?;
                let id = context.get("id").and_then(Value::as_i64)?;
                if context.pointer("/auxData/isDefault") == Some(&Value::Bool(false)) {
                    self.isolated.insert((event.session_id.clone(), id));
                }
            }
            "Runtime.executionContextDestroyed" => {
                let id = params.get("executionContextId").and_then(Value::as_i64)?;
                self.isolated.remove(&(event.session_id.clone(), id));
            }
            "Runtime.executionContextsCleared" => {
                self.isolated.retain(|(session, _)| *session != event.session_id);
            }
            "Target.attachedToTarget" => {
                let session = params.get("sessionId").and_then(Value::as_str)?.to_string();
                let kind = params.pointer("/targetInfo/type").and_then(Value::as_str).unwrap_or("").to_string();
                if !matches!(kind.as_str(), "iframe" | "worker" | "shared_worker" | "service_worker") {
                    return None;
                }
                return self.children.insert(session.clone(), kind).is_none().then_some(session);
            }
            "Target.detachedFromTarget" => {
                let session = params.get("sessionId").and_then(Value::as_str)?.to_string();
                self.children.remove(&session);
                self.isolated.retain(|(other, _)| other.as_deref() != Some(session.as_str()));
            }
            _ => {}
        }
        None
    }

    fn isolated(&self, event: &CdpEvent) -> bool {
        let context = match event.method.as_str() {
            "Runtime.consoleAPICalled" => event.params.get("executionContextId"),
            "Runtime.exceptionThrown" => event.params.pointer("/exceptionDetails/executionContextId"),
            _ => None,
        };
        context.and_then(Value::as_i64).is_some_and(|id| self.isolated.contains(&(event.session_id.clone(), id)))
    }
}

/// Offers one event to the bounded queue without ever blocking the CDP reader task. Returns `false` only when the
/// consumer is gone (closed receiver), which ends the producer task. A drop on a full queue is counted, not silent;
/// `Entry` events also yield the terminal reserve slot to `Closed`.
fn emit(tx: &mpsc::Sender<ConsoleEvent>, stats: &StreamStats, event: ConsoleEvent) -> bool {
    let terminal = matches!(event, ConsoleEvent::Closed(_));
    if !terminal && tx.capacity() <= CONSOLE_TERMINAL_RESERVE {
        stats.console_dropped.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    match tx.try_send(event) {
        Ok(()) => true,
        Err(mpsc::error::TrySendError::Full(_)) => {
            stats.console_dropped.fetch_add(1, Ordering::Relaxed);
            true
        }
        Err(mpsc::error::TrySendError::Closed(_)) => false,
    }
}

/// `wait_for_debugger` keeps new child targets paused while a network capture needs to enable itself in them first.
pub(crate) async fn start(cdp: Arc<dyn Cdp>, wait_for_debugger: bool, stats: Arc<StreamStats>) -> DriverResult<Subscription<ConsoleEvent>> {
    let mut events = cdp.events();
    let mut tracker = Tracker::default();
    enable(cdp.as_ref(), None).await?;
    let _ = cdp.send("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": wait_for_debugger, "flatten": true }), None).await;
    let mut children = drain_replays(&mut events, &mut tracker);
    while let Some(child) = children.pop() {
        let _ = enable(cdp.as_ref(), Some(&child)).await;
        children.extend(drain_replays(&mut events, &mut tracker));
    }
    let tracker = Arc::new(Mutex::new(tracker));
    let (tx, rx) = mpsc::channel::<ConsoleEvent>(CONSOLE_QUEUE_CAPACITY);
    let task_tracker = tracker.clone();
    let task_cdp = cdp.clone();
    let task = tokio::spawn(async move {
        let reason = loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break CloseReason::Closed,
            };
            if let Some(reason) = close_reason(&event) {
                break reason;
            }
            let (new_child, isolated, target) = {
                let mut tracker = task_tracker.lock().unwrap();
                let new_child = tracker.observe(&event);
                let target = event.session_id.as_ref().and_then(|session| tracker.children.get(session).cloned());
                (new_child, tracker.isolated(&event), target)
            };
            if let Some(child) = new_child {
                let cdp = task_cdp.clone();
                tokio::spawn(async move {
                    let _ = enable(cdp.as_ref(), Some(&child)).await;
                });
                continue;
            }
            if isolated {
                continue;
            }
            if let Some(mut entry) = message_for(&event.method, &event.params) {
                entry.target = target;
                if !emit(&tx, &stats, ConsoleEvent::Entry(entry)) {
                    return;
                }
            }
        };
        let _ = emit(&tx, &stats, ConsoleEvent::Closed(reason));
    });
    let cleanup = Box::new(move || {
        Box::pin(async move {
            let children: Vec<String> = tracker.lock().unwrap().children.keys().cloned().collect();
            for session in std::iter::once(None).chain(children.into_iter().map(Some)) {
                let _ = cdp.send("Runtime.disable", json!({}), session.as_deref()).await;
                let _ = cdp.send("Log.disable", json!({}), session.as_deref()).await;
            }
        }) as std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
    });
    Ok(Subscription::bounded(rx, Some(task.abort_handle()), Some(cleanup)))
}

async fn enable(cdp: &dyn Cdp, session: Option<&str>) -> DriverResult<()> {
    cdp.send("Runtime.enable", json!({}), session).await.map_err(map_cdp_error)?;
    let _ = cdp.send("Log.enable", json!({}), session).await;
    Ok(())
}

fn drain_replays(events: &mut broadcast::Receiver<CdpEvent>, tracker: &mut Tracker) -> Vec<String> {
    let mut children = Vec::new();
    loop {
        match events.try_recv() {
            Ok(event) => children.extend(tracker.observe(&event)),
            Err(broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => return children,
        }
    }
}

fn close_reason(event: &CdpEvent) -> Option<CloseReason> {
    if event.session_id.is_some() {
        return None;
    }
    match event.method.as_str() {
        "Inspector.detached" => Some(CloseReason::Detached(event.params.get("reason").and_then(Value::as_str).unwrap_or("detached").to_string())),
        "Inspector.targetCrashed" | "Target.targetCrashed" => Some(CloseReason::Crashed),
        crate::wire::DEBUGGER_REATTACHED => Some(CloseReason::Reattached),
        _ => None,
    }
}

fn describe(arg: &Value) -> String {
    if let Some(value) = arg.get("value") {
        return match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
    }
    for key in ["unserializableValue", "description", "type"] {
        if let Some(text) = arg.get(key).and_then(Value::as_str) {
            return text.to_string();
        }
    }
    String::new()
}

fn message_for(method: &str, params: &Value) -> Option<ConsoleEntry> {
    let url_of = |value: Option<&Value>| value.and_then(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string);
    match method {
        "Runtime.consoleAPICalled" => {
            let kind = params.get("type").and_then(Value::as_str).unwrap_or("log").to_string();
            let text = params.get("args").and_then(Value::as_array).map(|args| args.iter().map(describe).collect::<Vec<_>>().join(" ")).unwrap_or_default();
            let frame = params.pointer("/stackTrace/callFrames/0");
            let url = url_of(frame.and_then(|f| f.get("url")));
            let line = frame.and_then(|f| f.get("lineNumber")).and_then(Value::as_i64).map(|n| n + 1);
            Some(ConsoleEntry { kind, text, source: None, target: None, url, line })
        }
        "Runtime.exceptionThrown" => {
            let details = params.get("exceptionDetails")?;
            let text = details
                .pointer("/exception/description")
                .and_then(Value::as_str)
                .or_else(|| details.get("text").and_then(Value::as_str))
                .unwrap_or("Uncaught error")
                .to_string();
            let url = url_of(details.get("url"));
            let line = details.get("lineNumber").and_then(Value::as_i64).map(|n| n + 1);
            Some(ConsoleEntry { kind: "pageerror".into(), text, source: None, target: None, url, line })
        }
        "Log.entryAdded" => {
            let entry = params.get("entry")?;
            let level = entry.get("level").and_then(Value::as_str).unwrap_or("info");
            if level == "verbose" {
                return None;
            }
            Some(ConsoleEntry {
                kind: level.to_string(),
                text: entry.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
                source: entry.get("source").and_then(Value::as_str).map(str::to_string),
                target: None,
                url: url_of(entry.get("url")),
                line: entry.get("lineNumber").and_then(Value::as_i64).map(|n| n + 1),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use async_trait::async_trait;

    use super::*;
    use crate::wire::CdpError;

    fn entry(text: &str) -> ConsoleEvent {
        ConsoleEvent::Entry(ConsoleEntry { kind: "log".into(), text: text.to_string(), source: None, target: None, url: None, line: None })
    }

    /// RA-STREAM-05: 10k entries behind a consumer that never reads must not grow the queue past its bound, must
    /// count every drop, and must let later events flow once the consumer drains.
    #[test]
    fn emit_drops_when_full_counts_and_later_events_flow() {
        let stats = StreamStats::default();
        let (tx, mut rx) = mpsc::channel::<ConsoleEvent>(CONSOLE_QUEUE_CAPACITY);
        for i in 0..10_000 {
            assert!(emit(&tx, &stats, entry(&format!("msg-{i}"))), "a full queue drops, never ends the producer");
        }
        // Entries stop one slot short of full (the reserve for `Closed`); everything past that is a counted drop.
        let accepted = CONSOLE_QUEUE_CAPACITY - CONSOLE_TERMINAL_RESERVE;
        assert_eq!(stats.snapshot().console_dropped, 10_000 - accepted as u64);
        // The terminal event still fits behind the backlog (in its reserve slot).
        assert!(emit(&tx, &stats, ConsoleEvent::Closed(CloseReason::Closed)));
        // Drain the backlog and the terminal event, then a later entry flows again. (In production `Closed` is
        // emitted last, when the producer is ending anyway.)
        let first = rx.try_recv().expect("the first queued entry");
        assert!(matches!(first, ConsoleEvent::Entry(ref e) if e.text == "msg-0"));
        let mut saw_closed = false;
        while let Ok(event) = rx.try_recv() {
            if matches!(event, ConsoleEvent::Closed(_)) {
                saw_closed = true;
                break;
            }
        }
        assert!(saw_closed, "the terminal event arrived behind the full backlog");
        assert!(emit(&tx, &stats, entry("after-backpressure")));
        let after = rx.try_recv().expect("the post-drain entry");
        assert!(matches!(after, ConsoleEvent::Entry(ref e) if e.text == "after-backpressure"), "events after the backlog drains must flow");
    }

    struct FakeCdp {
        events: broadcast::Sender<CdpEvent>,
    }

    #[async_trait]
    impl Cdp for FakeCdp {
        async fn send(&self, _: &str, _: Value, _: Option<&str>) -> Result<Value, CdpError> {
            Ok(json!({}))
        }
        fn events(&self) -> broadcast::Receiver<CdpEvent> {
            self.events.subscribe()
        }
    }

    fn console_call(text: &str) -> CdpEvent {
        CdpEvent {
            method: "Runtime.consoleAPICalled".into(),
            params: json!({ "type": "log", "args": [{ "type": "string", "value": text }], "executionContextId": 1 }),
            session_id: None,
        }
    }

    /// End to end over `start`: a noisy page behind a slow capture consumer drops (counted) entries instead of
    /// queueing them without bound, and entries published after the drain still arrive.
    #[tokio::test]
    async fn noisy_page_behind_a_slow_consumer_drops_counted_entries_and_later_ones_flow() {
        assert_eq!(CONSOLE_QUEUE_CAPACITY, 256);
        let cdp = Arc::new(FakeCdp { events: broadcast::channel(4096).0 });
        let stats = Arc::new(StreamStats::default());
        let mut sub = start(cdp.clone() as Arc<dyn Cdp>, false, stats.clone()).await.expect("console capture starts");
        for i in 0..600 {
            let _ = cdp.events.send(console_call(&format!("flood-{i}")));
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while stats.snapshot().console_dropped == 0 {
            assert!(tokio::time::Instant::now() < deadline, "the flood never filled the bounded queue");
            tokio::task::yield_now().await;
        }
        // Free a few slots, publish the marker, then read until it arrives.
        for _ in 0..20 {
            let _ = sub.try_recv();
        }
        let _ = cdp.events.send(console_call("after-backpressure"));
        let mut seen_after = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while !seen_after {
            match tokio::time::timeout(Duration::from_millis(250), sub.recv()).await {
                Ok(Some(ConsoleEvent::Entry(e))) if e.text == "after-backpressure" => seen_after = true,
                Ok(Some(_)) => {}
                other => panic!("the post-drain entry never arrived: {other:?}"),
            }
            assert!(tokio::time::Instant::now() < deadline, "the post-drain entry never arrived");
        }
        assert!(stats.snapshot().console_dropped > 0, "drops are counted: {:?}", stats.snapshot());
        sub.stop().await;
    }
}
