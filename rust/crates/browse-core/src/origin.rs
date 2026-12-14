//! The one origin normalizer shared by `browse-page`, `browse-capture` and `browse-relay`.
//!
//! Url-based (`scheme://[userinfo@]host[:port]`; a scheme's default port is dropped by the parser).
//! Callers whose historical string-split semantics differed pick their flags in [`OriginOptions`]; each
//! caller's pinned equivalence table lives with the caller and must keep passing unchanged. The parser
//! lowercases scheme and host itself, so `lowercase` only governs kept userinfo (and is a no-op for
//! canonical browser URLs).

use url::Url;

/// Which URL schemes may name an origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OriginScheme {
    /// Any scheme with a host.
    #[default]
    Any,
    /// `http` and `https` only (the resolver's bare-origin answers).
    HttpHttps,
    /// `https` only (secret pair binding).
    HttpsOnly,
}

/// What happens to `user[:password]@` in the authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Userinfo {
    /// Drop it: the origin names only scheme/host/port.
    #[default]
    Drop,
    /// Keep it verbatim (page frame origins, capture same-origin checks).
    Keep,
    /// Refuse the URL outright (relay pair binding, resolver answers).
    Reject,
}

/// Per-caller switches preserving each historical parser's semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OriginOptions {
    pub scheme: OriginScheme,
    pub userinfo: Userinfo,
    /// Lowercase the whole result (kept userinfo included).
    pub lowercase: bool,
    /// Refuse anything past the authority: query, fragment, or a path deeper than `/`.
    pub bare: bool,
}

/// The normalized origin of `url` under `opts`, or `None` when the URL does not parse, names no host,
/// or a flag refuses it.
pub fn origin_of(url: &str, opts: OriginOptions) -> Option<String> {
    // A literal empty authority (`scheme:///x`) has no origin: refuse it before the Url parser rescues a
    // host from the path (historical split-parser semantics, pinned by the callers' equivalence tables).
    if let Some((_, rest)) = url.split_once("://")
        && rest.split(['/', '?', '#']).next().unwrap_or("").is_empty()
    {
        return None;
    }
    let url = Url::parse(url).ok()?;
    if opts.scheme == OriginScheme::HttpHttps && !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if opts.scheme == OriginScheme::HttpsOnly && url.scheme() != "https" {
        return None;
    }
    if opts.userinfo == Userinfo::Reject && (!url.username().is_empty() || url.password().is_some()) {
        return None;
    }
    if opts.bare && (url.query().is_some() || url.fragment().is_some() || (url.path() != "/" && !url.path().is_empty())) {
        return None;
    }
    let host = url.host_str()?;
    if host.is_empty() {
        return None;
    }
    let mut out = format!("{}://", url.scheme());
    if opts.userinfo == Userinfo::Keep && !url.username().is_empty() {
        out.push_str(url.username());
        if let Some(password) = url.password() {
            out.push(':');
            out.push_str(password);
        }
        out.push('@');
    }
    out.push_str(host);
    if let Some(port) = url.port() {
        out.push_str(&format!(":{port}"));
    }
    Some(if opts.lowercase { out.to_ascii_lowercase() } else { out })
}
