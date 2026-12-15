//! Tunnel lifecycle: RAII close on every pause path, deadline metadata and the supervisor TTL reaper.

use std::sync::Arc;
use std::time::Duration;

use rowser_flare::{FlareIssuer, FlareKey, FlareOutcome, RaptorConfig, RaptorHandle, TunnelRegistry};
use tokio::time::Instant;

const ORIGIN: &str = "https://example.com";
const TOKEN_TTL: Duration = Duration::from_secs(300);

fn issuer() -> Arc<FlareIssuer> {
    Arc::new(FlareIssuer::new(Arc::new(FlareKey::generate()), TOKEN_TTL).expect("valid ttl"))
}

fn config(id: &str, issuer: &Arc<FlareIssuer>) -> RaptorConfig {
    RaptorConfig::new(id, format!("tab-{id}"), Arc::clone(issuer)).with_pause_timeout(Duration::from_secs(5))
}

#[tokio::test(start_paused = true)]
async fn resolve_closes_the_tunnel() {
    let a = RaptorHandle::spawn(config("a", &issuer()));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    assert!(!request.tunnel.is_closed());
    assert_eq!(request.tunnel.origin(), ORIGIN);

    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    assert!(request.tunnel.is_closed());
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn timeout_closes_the_tunnel() {
    let issuer = issuer();
    let a = RaptorHandle::spawn(config("a", &issuer).with_pause_timeout(Duration::from_millis(50)));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    assert!(!request.tunnel.is_closed());

    tokio::time::advance(Duration::from_millis(51)).await;
    assert_eq!(wait.outcome().await, FlareOutcome::Timeout);
    assert!(request.tunnel.is_closed());
    assert!(request.tunnel.is_expired());
    assert_eq!(request.tunnel.remaining(), Duration::ZERO);
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn dropping_the_resolver_closes_the_tunnel() {
    let a = RaptorHandle::spawn(config("a", &issuer()));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    drop(request.resolver);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(request.tunnel.is_closed());
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn dropping_the_raptor_handle_closes_the_tunnel() {
    let a = RaptorHandle::spawn(config("a", &issuer()));
    let monitor = a.monitor();
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    drop(a);
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(request.tunnel.is_closed());
    for _ in 0..10_000 {
        if monitor.is_exited() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(monitor.is_exited());
}

#[tokio::test(start_paused = true)]
async fn actor_shutdown_closes_the_tunnel() {
    let a = RaptorHandle::spawn(config("a", &issuer()));
    let monitor = a.monitor();
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    a.shutdown().await.expect("shutdown");
    assert_eq!(wait.outcome().await, FlareOutcome::Cancelled);
    assert!(request.tunnel.is_closed());
    assert!(monitor.is_exited());
}

#[tokio::test(start_paused = true)]
async fn a_handle_clone_is_a_view_and_does_not_close_the_tunnel() {
    let a = RaptorHandle::spawn(config("a", &issuer()));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    let view = request.tunnel.clone();
    drop(request.tunnel);
    assert!(!view.is_closed(), "dropping one handle must not close the shared tunnel");

    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    assert!(view.is_closed());
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn deadline_tracks_the_pause_timeout() {
    let a = RaptorHandle::spawn(config("a", &issuer()).with_pause_timeout(Duration::from_secs(5)));
    let (request, _wait) = a.request_flare(ORIGIN).await.expect("flare request");
    let remaining = request.tunnel.remaining();
    assert!(remaining <= Duration::from_secs(5) && remaining > Duration::from_secs(4), "remaining {remaining:?}");
    tokio::time::advance(Duration::from_secs(3)).await;
    let remaining = request.tunnel.remaining();
    assert!(remaining <= Duration::from_secs(2) && remaining > Duration::from_secs(1), "remaining {remaining:?}");
    assert!(!request.tunnel.is_expired());
    request.resolver.cancel().expect("cancel");
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn registry_reaps_expired_tunnels_and_reports_them() {
    let registry = Arc::new(TunnelRegistry::new());
    let tunnel = TunnelRegistry::register(&registry, ORIGIN, Duration::from_millis(10));
    let handle = tunnel.handle();
    assert_eq!(registry.live(), 1);
    assert!(!handle.is_closed());

    assert!(registry.reap_expired(Instant::now()).is_empty(), "not expired yet");
    assert_eq!(registry.live(), 1);
    assert!(!handle.is_closed());

    tokio::time::advance(Duration::from_millis(11)).await;
    assert!(handle.is_expired());
    let reaped = registry.reap_expired(Instant::now());
    assert_eq!(reaped.len(), 1);
    assert!(reaped[0].is_closed());
    assert_eq!(reaped[0].origin(), ORIGIN);
    assert!(handle.is_closed());
    assert_eq!(registry.live(), 0);

    // The original owner is now a no-op on drop: the id was already reaped.
    drop(tunnel);
    assert_eq!(registry.live(), 0);
}

#[tokio::test(start_paused = true)]
async fn dropping_the_owner_removes_it_from_the_registry() {
    let registry = Arc::new(TunnelRegistry::new());
    let tunnel = TunnelRegistry::register(&registry, ORIGIN, Duration::from_secs(60));
    let handle = tunnel.handle();
    assert_eq!(registry.live(), 1);
    drop(tunnel);
    assert_eq!(registry.live(), 0);
    assert!(handle.is_closed());
}

#[tokio::test(start_paused = true)]
async fn actor_registers_and_deregisters_its_tunnel() {
    let registry = Arc::new(TunnelRegistry::new());
    let a = RaptorHandle::spawn(config("a", &issuer()).with_tunnel_registry(Arc::clone(&registry)));
    let (request, wait) = a.request_flare(ORIGIN).await.expect("flare request");
    assert_eq!(registry.live(), 1);
    request.resolver.resume().expect("resume");
    assert_eq!(wait.outcome().await, FlareOutcome::Resumed);
    assert_eq!(registry.live(), 0);
    a.shutdown().await.expect("shutdown");
}

#[tokio::test(start_paused = true)]
async fn debug_output_is_metadata_only() {
    let registry = Arc::new(TunnelRegistry::new());
    let tunnel = TunnelRegistry::register(&registry, ORIGIN, Duration::from_secs(30));
    let handle = tunnel.handle();
    let debug = format!("{handle:?}");
    assert!(debug.contains("TunnelHandle"));
    assert!(debug.contains(ORIGIN));
    assert!(debug.contains("closed: false"));
    assert!(!debug.contains("flr1."));
    assert!(!debug.contains("token"));
    assert_eq!(format!("{registry:?}"), "TunnelRegistry { live: 1 }");
}
