//! The engine boundary for Rowser's control plane.
//!
//! The control plane (relay, Raptor supervisor, tools) needs a Raptor and its tabs, not a
//! particular browser protocol. This crate names that boundary as [`Engine`]:
//!
//! - [`CdpEngine`] is the current path: one isolated headless Chromium Raptor over CDP,
//!   adapted from the protocol-agnostic [`browse_core`] contracts implemented by
//!   `browse-cdp`.
//! - [`ContentEngine`] is the seam for Rowser's own embedded content engine. This build
//!   links no FFI (no `cxx`, no bridge), so selecting it fails closed with a clear
//!   [`EngineError::Unavailable`]; `p6-05b-content-engine` fills the [`ContentBackend`]
//!   seam once `p6-04`'s scaffold exists.
//!
//! [`EngineConfig`] selects between them, and its default is [`EngineKind::Cdp`], so the
//! current behavior is what runs unless something explicitly asks for the content engine.
//! Rolling a selection back is [`EngineConfig::rollback`].
//!
//! The boundary is deliberately closed: requests and answers are typed enums/structs
//! ([`Action`], [`ReadQuery`], [`ReadOutcome`], [`Navigation`], [`AxSnapshot`]), errors are
//! one typed [`EngineError`], and no type carries a secret. The AX snapshot never reads a
//! node's `value`, so what was typed into a field cannot leak through it.

#![deny(unsafe_code)]

pub mod ax;
pub mod cdp;
pub mod conformance;
pub mod content;
pub mod engine;

pub use ax::{AxNode, AxOptions, AxSnapshot, MAX_AX_BYTES, MAX_AX_NAME_CHARS, MAX_AX_NODES};
pub use cdp::CdpEngine;
pub use content::{CONTENT_BRIDGE_NOT_LINKED, ContentBackend, ContentEngine};
pub use engine::{
    Action, ActionOutcome, CaptureSeam, Engine, EngineAvailability, EngineConfig, EngineError, EngineKind, EngineResult, Navigation, RaptorSettings,
    ReadOutcome, ReadQuery, Tab, TabSession, TabSummary, launch,
};
