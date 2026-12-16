//! Rowser native human control: `take_over`/`release` of a Raptor session for CAPTCHA/2FA/HITL.
//!
//! The human surface is the Raptor's own surface: the same tab, the same CDP input pipeline and the
//! same per-Raptor pause (Flare) state machine live here, in the engine — not in an external
//! forwarder. Transport (loopback WebSocket JPEG frames) is an internal detail of the lease; the
//! public API speaks only of taking over and releasing a session, with single-use HMAC capability
//! tokens, rotating resume tickets, metadata-only audit and versioned (`protocol: 1`) status events.
//!
//! Modules: [`state`] leases + audit, [`token`] capability tokens, [`coords`] crop/viewport mapping
//! and drag interpolation, [`inject`] CDP input injection, [`protocol`] wire v1, [`server`]
//! loopback transport + frame hub, [`gate`] agent-side pause gate, [`notify`] operator webhooks,
//! [`error`] generic failures.

#![deny(unsafe_code)]

pub mod auth;
pub mod coords;
pub mod crop;
pub mod error;
pub mod gate;
pub mod inject;
pub mod notify;
pub mod protocol;
pub mod server;
pub mod state;
pub mod token;

pub use auth::{
    AuthFlow, ChallengeKind, FactorClass, FactorError, FactorOutcome, FactorProvider, FactorRequest, FactorScope, FlowState, HandoffReason,
    ProviderAvailability, ProviderKind, RelayKind, Selection, Step, StepState, SuccessEvidence, clamp_sensitive_ttl_ms, select_factor, sensitive_window_active,
    static_policy, validate_evidence, validate_outcome,
};
pub use error::{Result, StreamError};
pub use gate::GatedTab;
pub use inject::{InputInjector, TabInjector, TouchPoint};
pub use notify::{HandoffEvent, HandoffNotifier, WebhookNotifier};
pub use protocol::{ClientMsg, FrameHeader, PROTOCOL_VERSION, contract_json};
pub use server::{AllowAllFrames, CapturedFrame, CropCaptureConfig, FrameData, FrameGate, FrameHub, RegisteredSession, StreamMetrics, StreamServer};
pub use state::{AuditRecord, HumanControl, HumanControlConfig, LeaseScope, LeaseState, LeaseView, StatusEvent, TakeOver};
pub use token::{IssuedToken, StreamKey, TokenBind, TokenExpect, TokenKind, TokenService};

// Re-exported driver input types used across the injector/server surface.
pub use browse_core::KeyEvent;
