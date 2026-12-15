//! Per-tab domain allowlists (cli/src/auth/domain-policy.ts). With a list, agent navigations to other hosts are
//! refused, and agent tabs that end up elsewhere anyway are sent back to about:blank (or a fresh popup closed).
//! Private and loopback addresses need a pattern naming that exact host, even when a wildcard would match.

use std::net::{IpAddr, Ipv4Addr};

use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginRule {
    pub pattern: String,
    pub scheme: Option<String>,
    pub host: String,
    pub wildcard: bool,
    pub port: Option<u16>,
}

const MAX_PATTERNS: usize = 100;

fn unbracket(host: &str) -> &str {
    host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host)
}

pub fn parse_origin_pattern(raw: &str) -> Result<OriginRule, String> {
    let pattern = raw.trim();
    let quoted = serde_json::to_string(raw).unwrap_or_default();
    if pattern.is_empty() {
        return Err("Empty origin pattern".into());
    }
    if pattern == "*" || pattern == "*.*" {
        return Err(format!("Origin pattern {quoted} allows every site; leave the allowlist unset instead"));
    }
    let (scheme, rest) = match pattern.find("://") {
        Some(index) if pattern[..index].chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) && index > 0 => {
            (Some(pattern[..index].to_lowercase()), &pattern[index + 3..])
        }
        _ => (None, pattern),
    };
    if let Some(scheme) = &scheme
        && scheme != "http"
        && scheme != "https"
    {
        return Err(format!("Origin pattern {quoted}: only http and https origins can be allowed"));
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.contains(['/', '?', '#']) {
        return Err(format!("Origin pattern {quoted} must be a host or origin, without a path"));
    }
    let wildcard = rest.starts_with("*.");
    let rest = if wildcard { &rest[2..] } else { rest };
    if rest.contains('*') {
        return Err(format!("Origin pattern {quoted}: a wildcard is only allowed as a leading \"*.\""));
    }
    let parsed = Url::parse(&format!("{}://{rest}", scheme.as_deref().unwrap_or("http")))
        .map_err(|_| format!("Origin pattern {quoted} is not a valid host or origin"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.path() != "/" || parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(format!("Origin pattern {quoted} must be a host or origin"));
    }
    let host = unbracket(parsed.host_str().unwrap_or("")).to_lowercase();
    if host.is_empty() {
        return Err(format!("Origin pattern {quoted} must be a host or origin"));
    }
    if wildcard && host.parse::<IpAddr>().is_ok() {
        return Err(format!("Origin pattern {quoted}: wildcards don't apply to IP addresses"));
    }
    if wildcard && !host.contains('.') {
        return Err(format!("Origin pattern {quoted}: \"*.\" needs a domain with a dot, like *.example.com"));
    }
    let port = parsed.port().or(match scheme.as_deref() {
        Some("https") => Some(443),
        Some(_) => Some(80),
        None => None,
    });
    Ok(OriginRule { pattern: pattern.to_string(), scheme: scheme.map(|s| format!("{s}:")), host, wildcard, port })
}

pub fn parse_origin_patterns(raw: &[String]) -> Result<Vec<OriginRule>, String> {
    if raw.len() > MAX_PATTERNS {
        return Err(format!("At most {MAX_PATTERNS} origin patterns are allowed"));
    }
    raw.iter().map(|p| parse_origin_pattern(p)).collect()
}

/// Normalized pattern strings for storage and display.
pub fn normalize_origin_patterns(raw: &[String]) -> Result<Vec<String>, String> {
    let entries: Vec<String> = raw.iter().flat_map(|entry| entry.split(',')).map(str::trim).filter(|e| !e.is_empty()).map(String::from).collect();
    let mut out: Vec<String> = Vec::new();
    for rule in parse_origin_patterns(&entries)? {
        let pattern = rule.pattern.to_lowercase();
        if !out.contains(&pattern) {
            out.push(pattern);
        }
    }
    Ok(out)
}

fn private_v4(ip: Ipv4Addr) -> bool {
    const RANGES: [([u8; 4], u32); 14] = [
        ([0, 0, 0, 0], 8),
        ([10, 0, 0, 0], 8),
        ([100, 64, 0, 0], 10),
        ([127, 0, 0, 0], 8),
        ([169, 254, 0, 0], 16),
        ([172, 16, 0, 0], 12),
        ([192, 0, 0, 0], 24),
        ([192, 0, 2, 0], 24),
        ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15),
        ([198, 51, 100, 0], 24),
        ([203, 0, 113, 0], 24),
        ([224, 0, 0, 0], 4),
        ([240, 0, 0, 0], 4),
    ];
    let value = u32::from(ip);
    RANGES.iter().any(|(base, bits)| {
        let mask = if *bits == 0 { 0 } else { u32::MAX << (32 - bits) };
        value & mask == u32::from(Ipv4Addr::from(*base)) & mask
    })
}

/// Loopback, private, link-local, CGNAT, documentation, multicast and reserved addresses.
pub fn is_private_address(address: &str) -> bool {
    let bare = unbracket(address).split('%').next().unwrap_or("").to_lowercase();
    match bare.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => private_v4(ip),
        Ok(IpAddr::V6(ip)) => {
            if ip.is_unspecified() || ip.is_loopback() {
                return true;
            }
            if let Some(v4) = ip.to_ipv4_mapped() {
                return private_v4(v4);
            }
            let segments = ip.segments();
            if segments[..6] == [0, 0, 0, 0, 0, 0] {
                return private_v4(Ipv4Addr::new((segments[6] >> 8) as u8, segments[6] as u8, (segments[7] >> 8) as u8, segments[7] as u8));
            }
            let first = segments[0];
            (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 || (first & 0xff00) == 0xff00 || (segments[0] == 0x64 && segments[1] == 0xff9b)
        }
        Err(_) => false,
    }
}

fn is_localhost_name(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host == "localhost.localdomain"
}

pub fn is_private_host(host: &str) -> bool {
    let bare = unbracket(host).to_lowercase();
    is_localhost_name(&bare) || (bare.parse::<IpAddr>().is_ok() && is_private_address(&bare))
}

fn rule_matches(rule: &OriginRule, url: &Url, host: &str, https_only_without_scheme: bool) -> bool {
    if rule.scheme.as_deref().is_some_and(|s| s != format!("{}:", url.scheme())) {
        return false;
    }
    if rule.scheme.is_none() && https_only_without_scheme && url.scheme() != "https" && !is_private_host(host) {
        return false;
    }
    if rule.port.is_some_and(|port| Some(port) != url.port_or_known_default()) {
        return false;
    }
    if rule.wildcard { host == rule.host || host.ends_with(&format!(".{}", rule.host)) } else { host == rule.host }
}

pub fn explicitly_allows_host(rules: &[OriginRule], raw: &str) -> bool {
    let Ok(url) = Url::parse(raw) else { return false };
    let host = unbracket(url.host_str().unwrap_or("")).to_lowercase();
    rules.iter().any(|rule| !rule.wildcard && rule_matches(rule, &url, &host, false))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlDecision {
    Allowed { host: Option<String>, explicit: bool },
    Refused(String),
}

impl UrlDecision {
    pub fn allowed(&self) -> bool {
        matches!(self, UrlDecision::Allowed { .. })
    }
}

/// Checks a URL by its spelling, without DNS.
pub fn check_url(raw: &str, rules: &[OriginRule], https_only_without_scheme: bool) -> UrlDecision {
    let Ok(url) = Url::parse(raw) else {
        return UrlDecision::Refused(format!("{} is not a valid URL", serde_json::to_string(&raw.chars().take(200).collect::<String>()).unwrap_or_default()));
    };
    if matches!(url.scheme(), "about" | "data" | "blob") {
        return UrlDecision::Allowed { host: None, explicit: false };
    }
    if url.scheme() != "http" && url.scheme() != "https" {
        return UrlDecision::Refused(format!("{}: URLs are not allowed for this tab", url.scheme()));
    }
    let host = unbracket(url.host_str().unwrap_or("")).to_lowercase();
    let display = match url.port() {
        Some(port) => format!("{}:{port}", url.host_str().unwrap_or("")),
        None => url.host_str().unwrap_or("").to_string(),
    };
    let matching: Vec<&OriginRule> = rules.iter().filter(|rule| rule_matches(rule, &url, &host, https_only_without_scheme)).collect();
    if matching.is_empty() {
        let names = rules.iter().map(|r| r.pattern.as_str()).collect::<Vec<_>>().join(", ");
        return UrlDecision::Refused(format!("{display} is not in the allowed origins ({})", if names.is_empty() { "none" } else { &names }));
    }
    let explicit = matching.iter().any(|rule| !rule.wildcard);
    if is_private_host(&host) && !explicit {
        return UrlDecision::Refused(format!("{display} is a private, loopback or local address; allow it by naming that exact host"));
    }
    UrlDecision::Allowed { host: Some(host), explicit }
}

/// A non-public address the host resolves to, if any (also None when DNS fails).
pub async fn resolves_to_private_address(host: &str) -> Option<String> {
    let bare = unbracket(host);
    if bare.parse::<IpAddr>().is_ok() || is_localhost_name(bare) {
        return is_private_host(bare).then(|| bare.to_string());
    }
    let lookup = tokio::net::lookup_host((bare, 80));
    let addresses = tokio::time::timeout(std::time::Duration::from_secs(2), lookup).await.ok()?.ok()?;
    addresses.map(|a| a.ip().to_string()).find(|ip| is_private_address(ip))
}

/// Whether a secret may be filled into the element's frame: the frame URL must be https, explicitly allowed by the
/// tab's parsed allowlist (a wildcard-only match, a private host without an exact rule, http, and about:/data:/blob:/
/// javascript: all refuse), and — when `origins` is non-empty — its origin must be one the resolver bound to the ref.
/// An empty `origins` is the pre-resolve tab check and skips only the pair half. Fails closed on no or unparseable
/// patterns: unlike navigation, there is no fail-open here.
pub fn check_secret_target_patterns(frame_url: &str, patterns: Option<&[String]>, origins: &[String]) -> Result<(), String> {
    let Some(patterns) = patterns.filter(|patterns| !patterns.is_empty()) else {
        return Err("this tab has no allowed origins, so no secret can be filled into it; open it with allowedOrigins naming the exact https origin".into());
    };
    let rules = parse_origin_patterns(patterns)?;
    check_secret_target(frame_url, &rules, origins)
}

pub fn check_secret_target(frame_url: &str, rules: &[OriginRule], origins: &[String]) -> Result<(), String> {
    if rules.is_empty() {
        return Err("this tab has no allowed origins, so no secret can be filled into it; open it with allowedOrigins naming the exact https origin".into());
    }
    let url = Url::parse(frame_url)
        .map_err(|_| format!("{} is not a valid URL", serde_json::to_string(&frame_url.chars().take(200).collect::<String>()).unwrap_or_default()))?;
    if url.scheme() != "https" {
        return Err(format!("secrets are filled only into https frames, not {}:", url.scheme()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("secrets are not filled into a URL with user info".into());
    }
    let host = unbracket(url.host_str().unwrap_or("")).to_lowercase();
    if host.is_empty() {
        return Err("secrets are not filled into a frame without a host".into());
    }
    match check_url(frame_url, rules, true) {
        UrlDecision::Allowed { explicit: true, .. } => {}
        UrlDecision::Allowed { .. } => {
            return Err(format!("{host} is only matched by a wildcard allowed origin; name that exact https host to fill a secret into it"));
        }
        UrlDecision::Refused(reason) => return Err(reason),
    }
    if !origins.is_empty() {
        let frame_origin = origin_of(frame_url);
        let bound = origins.iter().any(|origin| origin_of(origin) == frame_origin);
        if !bound {
            return Err(format!("{host} is not an origin this secret is bound to; refusing to fill it there"));
        }
    }
    Ok(())
}

/// The normalized origin (`https://host[:port]`) of a resolver-bound origin string, or None when it is not an https
/// origin without user info. Shared core normalizer (ORIGIN-DUP), this caller's flags pinned by
/// `origin_of_matches_pinned_table`.
fn origin_of(raw: &str) -> Option<String> {
    browse_core::origin::origin_of(
        raw,
        browse_core::origin::OriginOptions {
            scheme: browse_core::origin::OriginScheme::HttpsOnly,
            userinfo: browse_core::origin::Userinfo::Reject,
            ..Default::default()
        },
    )
}

/// The full check for an agent navigation: spelling, then DNS for names an explicit pattern doesn't cover.
pub async fn check_navigation_url(raw: &str, rules: &[OriginRule]) -> UrlDecision {
    let decision = check_url(raw, rules, false);
    let UrlDecision::Allowed { host: Some(host), explicit: false } = &decision else { return decision };
    if let Some(address) = resolves_to_private_address(host).await {
        return UrlDecision::Refused(format!("{host} resolves to the private address {address}; allow it by naming that exact host"));
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(patterns: &[&str]) -> Vec<OriginRule> {
        parse_origin_patterns(&patterns.iter().map(|p| p.to_string()).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn origin_of_matches_pinned_table() {
        // Equivalence pin (ORIGIN-DUP): https-only, userinfo refused, default port dropped (Url origin).
        let cases: &[(&str, Option<&str>)] = &[
            ("https://App.EXAMPLE:443/login", Some("https://app.example")),
            ("https://app.example:8443/", Some("https://app.example:8443")),
            ("https://app.example./", Some("https://app.example.")),
            ("http://app.example/", None),
            ("https://user@app.example/", None),
            ("app.example", None),
        ];
        for (url, expected) in cases {
            assert_eq!(origin_of(url).as_deref(), *expected, "{url:?}");
        }
    }

    #[test]
    fn patterns() {
        let rule = parse_origin_pattern("https://*.Example.com").unwrap();
        assert_eq!(rule.host, "example.com");
        assert!(rule.wildcard);
        assert_eq!(rule.port, Some(443));
        assert!(parse_origin_pattern("*").is_err());
        assert!(parse_origin_pattern("ftp://x.com").is_err());
        assert!(parse_origin_pattern("example.com/path").is_err());
        assert!(parse_origin_pattern("*.10.0.0.1").is_err());
        assert_eq!(normalize_origin_patterns(&["A.com, b.com".into(), "a.com".into()]).unwrap(), vec!["a.com", "b.com"]);
    }

    #[test]
    fn checks() {
        let list = rules(&["example.com", "*.github.com", "http://localhost:3000"]);
        assert!(check_url("https://example.com/x", &list, false).allowed());
        assert!(check_url("https://api.github.com", &list, false).allowed());
        assert!(!check_url("https://evil.com", &list, false).allowed());
        assert!(check_url("http://localhost:3000/", &list, false).allowed());
        assert!(!check_url("http://localhost:3001/", &list, false).allowed());
        assert!(check_url("about:blank", &list, false).allowed());
        assert!(!check_url("file:///etc/passwd", &list, false).allowed());
        assert!(!check_url("http://example.com", &list, true).allowed());
        let wide = rules(&["*.internal.com"]);
        assert!(check_url("https://a.internal.com", &wide, false).allowed());
    }

    #[test]
    fn secret_targets_need_explicit_https() {
        let list = rules(&["example.com", "https://app.example", "*.github.com", "http://localhost:3000"]);
        // https + an exact (non-wildcard) rule: a schemeless host rule and a scheme rule both count.
        assert!(check_secret_target("https://example.com/login", &list, &[]).is_ok());
        assert!(check_secret_target("https://app.example:443/login", &list, &[]).is_ok());
        assert!(check_secret_target("https://APP.EXAMPLE/login", &list, &[]).is_ok(), "the url crate lowercases the host");
        // http refuses even with an exact http rule; a non-default port refuses against the 443 rule.
        assert!(check_secret_target("http://localhost:3000/", &list, &[]).is_err());
        assert!(check_secret_target("http://app.example/", &list, &[]).is_err());
        assert!(check_secret_target("https://app.example:8443/", &list, &[]).is_err());
        // Wildcard-only matches are not explicit.
        assert!(check_secret_target("https://api.github.com/", &list, &[]).is_err());
        assert!(check_secret_target("https://github.com/", &list, &[]).is_err());
        // Non-https schemes a navigation tolerates refuse here.
        for url in ["about:blank", "about:srcdoc", "data:text/html,<p>x</p>", "blob:https://app.example/id", "javascript:alert(1)", "file:///etc/passwd"] {
            assert!(check_secret_target(url, &list, &[]).is_err(), "{url} must refuse");
        }
        // User info and a trailing-dot host never spell the allowed host.
        assert!(check_secret_target("https://user@app.example/", &list, &[]).is_err());
        assert!(check_secret_target("https://app.example@evil.example/", &list, &[]).is_err());
        assert!(check_secret_target("https://app.example./", &list, &[]).is_err(), "pinned: a trailing dot is a different spelling and refuses");
        // T-RES-05 fragment trick: the fragment is not part of the origin -- `evil.example#@app.example` is an
        // evil.example frame (its `@app.example` rides in the fragment), so it refuses on the tab allowlist and
        // on the pair binding alike. An allowed host *with* a fragment is still that host's origin (the fragment
        // never reaches a server and cannot change the origin the url crate reports).
        assert!(check_secret_target("https://evil.example#@app.example/", &list, &[]).is_err(), "fragment trick: the host is evil.example, not app.example");
        assert!(
            check_secret_target("https://evil.example/login#@app.example", &list, &["https://app.example".to_string()]).is_err(),
            "fragment trick: pair binding uses the real origin, not the fragment"
        );
        assert!(
            check_secret_target("https://app.example/login#@evil.example/", &list, &[]).is_ok(),
            "pinned: a fragment on the allowed host does not change its origin"
        );
        assert!(check_secret_target("https://evil.example/", &list, &[]).is_err());
        assert!(check_secret_target("not a url", &list, &[]).is_err());
    }

    #[test]
    fn secret_targets_fail_closed_without_an_allowlist() {
        assert!(check_secret_target("https://app.example/", &[], &[]).is_err(), "no parsed rules refuse (never the fail-open navigation helper)");
        assert!(check_secret_target_patterns("https://app.example/", None, &[]).is_err());
        assert!(check_secret_target_patterns("https://app.example/", Some(&[]), &[]).is_err());
        assert!(
            check_secret_target_patterns("https://app.example/", Some(&["https://app.example/x".to_string()]), &[]).is_err(),
            "an unparseable pattern refuses, naming no secret"
        );
        assert!(check_secret_target_patterns("https://app.example/", Some(&["https://app.example".to_string()]), &[]).is_ok());
    }

    #[test]
    fn secret_targets_bind_the_resolver_origins() {
        let list = rules(&["https://app.example", "https://forms.example"]);
        let origins = &["https://app.example".to_string()];
        assert!(check_secret_target("https://app.example/login", &list, origins).is_ok());
        assert!(check_secret_target("https://app.example:443/login", &list, origins).is_ok(), "the default port is the same origin");
        // Both origins are tab-allowed, but this ref is bound to app.example only (T-RES-12).
        let error = check_secret_target("https://forms.example/login", &list, origins).unwrap_err();
        assert!(error.contains("not an origin this secret is bound to"), "{error}");
        // A bound http or malformed origin matches nothing.
        assert!(check_secret_target("https://app.example/", &list, &["http://app.example".to_string()]).is_err());
        assert!(check_secret_target("https://app.example/", &list, &["app.example".to_string()]).is_err());
        assert!(check_secret_target("https://app.example/", &list, &["https://user@app.example".to_string()]).is_err());
        // Several bound origins: any of them may receive it.
        let both = &["https://forms.example".to_string(), "https://app.example".to_string()];
        assert!(check_secret_target("https://forms.example/", &list, both).is_ok());
    }

    #[test]
    fn secret_targets_keep_the_private_host_reading() {
        // Pinned reading: a private host over https needs its exact non-wildcard rule, as navigation does; a
        // wildcard never suffices for it.
        let exact = rules(&["https://127.0.0.1:8443"]);
        assert!(check_secret_target("https://127.0.0.1:8443/", &exact, &[]).is_ok());
        let wide = rules(&["*.example.com"]);
        assert!(check_secret_target("https://127.0.0.1/", &wide, &[]).is_err());
        assert!(check_secret_target("https://a.example.com/", &wide, &[]).is_err(), "wildcard-only refuses even for a public host");
    }

    #[test]
    fn private_addresses() {
        assert!(is_private_address("127.0.0.1"));
        assert!(is_private_address("10.1.2.3"));
        assert!(is_private_address("[::1]"));
        assert!(is_private_address("::ffff:192.168.1.1"));
        assert!(is_private_address("fd00::1"));
        assert!(!is_private_address("8.8.8.8"));
        assert!(!is_private_address("2606:4700::1111"));
    }
}
