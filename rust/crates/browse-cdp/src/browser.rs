//! Browser-level headless Chromium driver for Rowser Raptors (phase 1 integration).
//!
//! A Raptor is one isolated headless Chromium process driven over the browser-level DevTools WebSocket; its
//! targets are attached as flat CDP sessions and wrapped in `CdpTabDriver`, so every existing tab tool works
//! on a Raptor tab. This file starts as the integration seam; the engine lane implements it.

use std::path::PathBuf;
use std::sync::Arc;

use browse_core::BrowserDriver;

/// Per-Raptor network/identity isolation (Flank). All fields are optional; defaults are the host profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlankConfig {
    /// `http://host:port`, `https://host:port` or `socks5://host:port` for the browser's `--proxy-server`.
    pub proxy: Option<String>,
    /// Chrome `--proxy-bypass-list` (semicolon separated).
    pub proxy_bypass: Option<String>,
    /// IANA timezone id (`America/Sao_Paulo`) applied with `Emulation.setTimezoneOverride`.
    pub timezone: Option<String>,
    /// Locale (`pt-BR`) applied with `Emulation.setLocaleOverride` and `--lang`.
    pub locale: Option<String>,
    /// Viewport `(width, height)` applied with `Emulation.setDeviceMetricsOverride`.
    pub viewport: Option<(u32, u32)>,
    /// User-Agent applied with `Emulation.setUserAgentOverride`.
    pub user_agent: Option<String>,
    /// Optional explicit Chromium/Chrome executable; otherwise `OPENCODE_BROWSER_CHROME`, then common paths.
    pub executable: Option<PathBuf>,
}

/// Launch a fresh isolated headless Chromium process for one Raptor and return its browser driver.
pub async fn launch_raptor(_flank: FlankConfig) -> anyhow::Result<Arc<dyn BrowserDriver>> {
    anyhow::bail!("rowser raptor driver is not implemented yet")
}
