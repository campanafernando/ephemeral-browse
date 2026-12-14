//! Flare (phase 4 prototype): per-Raptor human-in-the-loop pause plus single-use HMAC tokens.
//!
//! Contract:
//! - **Token** ([`token`]): `flr1.<payload-base64url>.<mac-base64url>`, HMAC-SHA256 over a canonical payload that
//!   binds `(raptor_id, tab_id, origin, exp_unix, jti)`. Short, configurable TTL; verification rejects a bad
//!   signature, a wrong bind field, an expired token, a replayed `jti` and malformed input. Tokens and keys are
//!   never logged; the key is zeroized on drop and the token buffer is zeroized when its owner drops.
//! - **Pause** ([`pause`]): one Tokio actor per Raptor. `request_flare` pauses only the Raptor that asked; its
//!   siblings in the same Hunt keep running. The human decision (`resume`/`cancel`) or the pause timeout resolves
//!   to [`FlareOutcome`] and the ephemeral tunnel is closed by RAII on every path (resolve, timeout, resolver drop,
//!   handle drop, shutdown).
//!
//! No browser, network or OpenBao dependency: this crate is the tested contract. The stream/WebRTC/QUIC transport
//! and the relay/MCP wiring are deferred; see the phase 4 report.

pub mod pause;
pub mod token;

pub use pause::{
    DEFAULT_PAUSE_TIMEOUT, DEFAULT_QUEUE, EventLog, FlareAwait, FlareEvent, FlareEventKind,
    FlareOutcome, FlareRequest, FlareResolver, RaptorConfig, RaptorHandle, RaptorMonitor,
    RaptorState, TunnelHandle,
};
pub use token::{
    DEFAULT_TOKEN_TTL, FlareBind, FlareError, FlareExpect, FlareIssuer, FlareKey, FlareVerifier,
    IssuedFlare, MAX_TOKEN_TTL, TOKEN_PREFIX, unix_now,
};
