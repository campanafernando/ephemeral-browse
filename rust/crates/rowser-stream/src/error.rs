//! Generic errors: the display text never carries a token, typed text, secret or frame data.

/// Failure of a human-control request. `code` is a stable, non-sensitive string for callers/tests;
/// `Display` is deliberately generic so no bind field, token or input text can leak through an error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StreamError {
    #[error("human control request refused")]
    AuthFailed,
    #[error("human control request refused")]
    RateLimited,
    #[error("human control request refused")]
    Busy,
    #[error("human control request refused")]
    Expired,
    #[error("human control request refused")]
    Revoked,
    #[error("human control request refused")]
    InvalidTransition,
    #[error("human control request refused")]
    NotFound,
    #[error("human control request refused")]
    BadRequest,
    #[error("human control request refused")]
    PausedForHuman,
    /// The stream capture gate refused a frame (for example a revealed filled password, B10).
    /// The display text is generic: the gate's reason never carries a field value or page text.
    #[error("stream capture refused")]
    CaptureRefused,
    #[error("human control request refused")]
    Internal,
}

impl StreamError {
    /// Stable machine code (static strings only; never a value from the request).
    pub fn code(&self) -> &'static str {
        match self {
            Self::AuthFailed => "auth_failed",
            Self::RateLimited => "rate_limited",
            Self::Busy => "busy",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::InvalidTransition => "invalid_transition",
            Self::NotFound => "not_found",
            Self::BadRequest => "bad_request",
            Self::PausedForHuman => "paused_for_human",
            Self::CaptureRefused => "capture_refused",
            Self::Internal => "internal",
        }
    }
}

pub type Result<T> = std::result::Result<T, StreamError>;
