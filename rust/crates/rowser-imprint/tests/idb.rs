//! P2-04: explicit partial capture for IndexedDB.

use rowser_imprint::{CaptureInfo, ImprintEnvelope, ImprintSnapshot, IndexedDbCapture};
use serde_json::json;

#[test]
fn default_capture_is_explicit_partial_without_indexed_db() {
    let idb = IndexedDbCapture::default();
    assert!(!idb.included);
    assert!(idb.explicit_partial);
    assert_eq!(idb.reason.as_deref(), Some("not_implemented"));
    idb.validate().unwrap();

    let capture = CaptureInfo::default();
    assert_eq!(capture, CaptureInfo::partial_without_indexed_db());
    assert!(capture.is_partial());
    capture.validate().unwrap();
}

#[test]
fn complete_capture_is_not_partial_and_validates() {
    let capture = CaptureInfo::complete();
    assert!(capture.indexed_db.included);
    assert!(!capture.indexed_db.explicit_partial);
    assert!(!capture.is_partial());
    capture.validate().unwrap();
}

#[test]
fn inconsistent_included_explicit_partial_is_refused() {
    for (included, explicit_partial) in [(true, true), (false, false)] {
        let idb = IndexedDbCapture { included, reason: None, explicit_partial };
        let error = idb.validate().unwrap_err().to_string();
        assert!(error.contains("inconsistent"), "{error}");
        let capture = CaptureInfo { indexed_db: idb, ..CaptureInfo::default() };
        assert!(capture.validate().is_err());
    }
}

#[test]
fn capture_serializes_indexed_db_verdict() {
    let value = serde_json::to_value(CaptureInfo::default()).unwrap();
    assert_eq!(value["indexedDB"], json!({ "included": false, "reason": "not_implemented", "explicit_partial": true }));
    assert_eq!(value["localStorage"], json!(true));
}

#[test]
fn legacy_json_without_capture_defaults_to_partial() {
    let snapshot: ImprintSnapshot = serde_json::from_value(json!({
        "version": 1, "origins": [], "cookies": [], "local_storage": [], "session_storage": []
    }))
    .unwrap();
    assert_eq!(snapshot.capture, CaptureInfo::partial_without_indexed_db());
    assert!(snapshot.capture.is_partial());

    // Envelope legacy path is covered end-to-end in envelope.rs; here the same default applies
    // to a capture object that omits indexedDB by failing closed instead.
    assert!(
        serde_json::from_value::<CaptureInfo>(json!({
            "cookies": true, "localStorage": true, "sessionStorage": true
        }))
        .is_err()
    );
    let _ = ImprintEnvelope {
        version: 1,
        imprint_id: "imp-x".into(),
        name: None,
        created_at: "t".into(),
        origins: vec![],
        entries: 0,
        bytes: 0,
        sha256: String::new(),
        aad: String::new(),
        metadata_sha256: None,
        ciphertext: String::new(),
        nonce: String::new(),
        capture: CaptureInfo::default(),
    };
}
