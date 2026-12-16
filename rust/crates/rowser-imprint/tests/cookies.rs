//! P2-02: golden jar — CHIPS preservation, expiry drop, origin filter.

use rowser_imprint::{drop_expired_cookies, is_cookie_expired, normalize_cookie, normalize_cookies};
use serde_json::{Value, json};

const NOW: i64 = 1_800_000_000;

fn golden_jar() -> Vec<Value> {
    serde_json::from_str(include_str!("fixtures/cookies.json")).unwrap()
}

fn names(cookies: &[Value]) -> Vec<&str> {
    cookies.iter().map(|cookie| cookie["name"].as_str().unwrap()).collect()
}

#[test]
fn golden_jar_preserves_chips_and_drops_expired_and_other_origin() {
    let jar = golden_jar();
    let origins = vec!["https://app.example.com".to_string()];
    let kept = normalize_cookies(&jar, &origins, NOW);
    assert_eq!(names(&kept), ["sid", "chips_id", "sess", "legacy_neg"]);

    let chips = kept.iter().find(|cookie| cookie["name"] == "chips_id").unwrap();
    assert_eq!(chips["partitionKey"], json!({ "topLevelSite": "https://top.example.org", "hasCrossSiteAncestor": true }));
    assert_eq!(chips["sameParty"], json!(true));
    assert_eq!(chips["sourceScheme"], "Secure");
    assert_eq!(chips["sourcePort"], json!(443));
    assert_eq!(chips["sourceType"], "Storage");
    assert_eq!(chips["priority"], "Medium");
    assert_eq!(chips["sameSite"], "None");

    // Expired and other-origin cookies are gone, the session + legacy -1 cookies stay.
    assert!(!names(&kept).contains(&"old"));
    assert!(!names(&kept).contains(&"other"));
}

#[test]
fn empty_origins_keeps_all_domains_but_still_drops_expired() {
    let kept = normalize_cookies(&golden_jar(), &[], NOW);
    assert_eq!(names(&kept), ["sid", "chips_id", "sess", "other", "legacy_neg"]);
}

#[test]
fn expiry_boundary_follows_expires_gt_zero_and_lte_now() {
    let at_now = json!({ "name": "a", "value": "1", "expires": NOW });
    let after_now = json!({ "name": "b", "value": "1", "expires": NOW + 1 });
    let zero = json!({ "name": "c", "value": "1", "expires": 0 });
    let negative = json!({ "name": "d", "value": "1", "expires": -1 });
    let absent = json!({ "name": "e", "value": "1" });
    assert!(is_cookie_expired(&at_now, NOW));
    assert!(!is_cookie_expired(&after_now, NOW));
    assert!(!is_cookie_expired(&zero, NOW));
    assert!(!is_cookie_expired(&negative, NOW));
    assert!(!is_cookie_expired(&absent, NOW));
    let kept = drop_expired_cookies(vec![at_now, after_now, zero, negative, absent], NOW);
    assert_eq!(names(&kept), ["b", "c", "d", "e"]);
}

#[test]
fn nameless_cookies_are_dropped_and_missing_value_defaults_empty() {
    assert!(normalize_cookie(&json!({ "value": "x" })).is_none());
    assert!(normalize_cookie(&json!({ "name": "", "value": "x" })).is_none());
    let cookie = normalize_cookie(&json!({ "name": "n" })).unwrap();
    assert_eq!(cookie["value"], "");
    assert_eq!(cookie["httpOnly"], json!(false));
    assert_eq!(cookie["secure"], json!(false));
    // A non-object partitionKey is not invented into a CHIPS cookie.
    let cookie = normalize_cookie(&json!({ "name": "n", "partitionKey": "nope" })).unwrap();
    assert!(cookie.get("partitionKey").is_none());
}
