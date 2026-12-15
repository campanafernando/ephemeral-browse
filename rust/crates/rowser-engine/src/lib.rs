//! The engine boundary for Rowser's control plane.
//!
//! The control plane (relay, Raptor supervisor, tools) needs a Raptor and its tabs, not a
//! particular browser protocol. This crate names that boundary as [`Engine`]:
//!
//! - [`CdpEngine`] is the current path: one isolated headless Chromium Raptor over CDP,
//!   adapted from the protocol-agnostic [`browse_core`] contracts implemented by
//!   `browse-cdp`.
//! - [`ContentEngine`] is Rowser's own embedded content engine: it drives a separate host
//!   program over the closed JSON protocol in [`content_host`] ([`HostBackend`]). The host is a
//!   deployment artifact (the `cxx`/CEF scaffold in `engine/` today); when none is configured the
//!   selection fails closed with a clear [`EngineError::Unavailable`], and this crate links no
//!   `cxx`, so phases 1-5 are never coupled to it.
//!
//! [`EngineConfig`] selects between them, and its default is [`EngineKind::Cdp`], so the
//! current behavior is what runs unless something explicitly asks for the content engine.
//! Rolling a selection back is [`EngineConfig::rollback`], which also drops the content host.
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
pub mod content_host;
pub mod engine;

pub use ax::{AxNode, AxOptions, AxSnapshot, MAX_AX_BYTES, MAX_AX_NAME_CHARS, MAX_AX_NODES};
pub use cdp::CdpEngine;
pub use content::{ContentBackend, ContentEngine};
pub use content_host::{
    CONTENT_HOST_NOT_CONFIGURED, DEFAULT_REQUEST_TIMEOUT, HOST_PROTOCOL_VERSION, HostBackend, HostConfig, HostError, HostFrame, HostOp, HostRequest, HostResult,
};
pub use engine::{
    Action, ActionOutcome, CaptureSeam, Engine, EngineAvailability, EngineConfig, EngineError, EngineKind, EngineResult, Navigation, RaptorSettings,
    ReadOutcome, ReadQuery, Tab, TabSession, TabSummary, launch,
};
