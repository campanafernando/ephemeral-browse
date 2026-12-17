//! The browse relay: the extension's WebSocket (pairing, CDP through chrome.debugger, tab groups, handoffs), the agent
//! tabs (each addressed by its id) and the local tool API the MCP proxy and CLI call.
//!
//! The binary runs `serve(ServeOptions::default(), tools)` with every crate's tools (this crate's from `tools()`).

pub mod client;
pub mod domain;
pub mod firefox;
pub mod guardrails;
pub mod http_resolver;
pub mod human_control;
pub mod log;
pub mod origins;
pub mod pairing;
pub mod paths;
pub mod port;
pub mod protocol;
pub mod registry;
pub mod rowse;
pub mod secrets;
pub mod settings;
pub mod surface;
pub mod vault_resolver;

mod browser;
mod cdp;
mod demonstrate;
mod drivers;
mod extension;
mod handoff_card;
mod handshake;
mod host;
mod link;
mod observe;
mod presentation;
mod relay;
mod serve;
mod tabs;
mod tools;
mod ui;
mod watchdog;

pub use browser::RelayBrowser;
pub use relay::{AutoUpdateStatus, InstalledBrowsers, Relay};
pub use rowse::{BrowserProfile, profile, rowse_enabled, rowse_tools, set_profile_override};
pub use serve::{RelayHandle, ServeOptions, call_tool, clear_secret_resolver, serve, serve_until, set_secret_resolver, start};
pub use tools::tools;
pub use vault_resolver::{OpenBaoBinding, OpenBaoSecretResolver};

#[cfg(test)]
mod tests;
