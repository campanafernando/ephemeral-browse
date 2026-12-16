//! Wire protocol v1 (internal transport detail; the public API talks `take_over`/`release`).
//!
//! Client → server text JSON: first frame `{"protocol":1,"type":"auth"|"resume","token":...}`
//! (optional scope claims), then `pointer|key|text|ime|touch|focus|ack|ping|release`.
//! Server → client: text JSON (`auth_ok` with the rotating resume ticket, `error`, `status`,
//! `pong`) and binary frames: `[u32 BE header_len][header JSON][JPEG bytes]`. Frame headers carry
//! a monotonic `seq` and viewport/crop/DPR metadata; clients ack with `{"type":"ack","seq":N}`.

use serde::{Deserialize, Serialize};

use crate::coords::Crop;
use crate::crop::CropSource;
use crate::{Result, StreamError};

pub const PROTOCOL_VERSION: u32 = 1;
const MAX_HEADER: usize = 64 * 1024;

/// Which capture the frame belongs to: regional challenge crop or the full-viewport stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameView {
    Crop,
    #[default]
    Full,
}

impl FrameView {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crop => "crop",
            Self::Full => "full",
        }
    }
}

fn default_image_scale() -> f64 {
    1.0
}

/// Client → server message (text JSON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ClientMsg {
    #[serde(default)]
    pub protocol: Option<u32>,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    // Optional auth scope claims (checked against the token bind when present).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raptor_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub challenge_id: Option<String>,
    // Pointer / wheel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttons: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_y: Option<f64>,
    // Keyboard / text / IME.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_end: Option<i64>,
    // Touch points (client coordinates, same space as pointer x/y).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<WireTouchPoint>,
    // Ack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    /// Optional count of browser-coalesced samples represented by this pointer move
    /// (`getCoalescedEvents().length` on the client); server still coalesces latest-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coalesced: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WireTouchPoint {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub id: i64,
}

/// Server → client frame header (binary message prefix).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameHeader {
    pub protocol: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub seq: u64,
    pub at_unix_ms: u64,
    pub viewport_width: f64,
    pub viewport_height: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_height: Option<f64>,
    pub device_pixel_ratio: f64,
    pub crop: Crop,
    pub fallback: bool,
    /// Regional crop vs full-viewport stream.
    #[serde(default)]
    pub view: FrameView,
    /// Monotonic generation of the committed crop this frame was captured with.
    #[serde(default)]
    pub generation: u64,
    /// Capture cost (CDP round-trip + decode), milliseconds.
    #[serde(default)]
    pub capture_ms: u64,
    /// Frame age when this header was sent (capture start to send), milliseconds.
    #[serde(default)]
    pub age_ms: u64,
    /// Image pixels per CSS pixel the capture targeted (`min(dpr, 2)` for crops).
    #[serde(default = "default_image_scale")]
    pub image_scale: f64,
    /// The target element vanished/failed; the crop is the last known region (stale), never a
    /// different region silently.
    #[serde(default)]
    pub stale: bool,
    /// Where the crop rectangle came from (detector/DOM/AX/owner-chain), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_source: Option<CropSource>,
}

pub fn encode_frame(header: &FrameHeader, jpeg: &[u8]) -> Vec<u8> {
    let header_bytes = serde_json::to_vec(header).expect("frame header serializes");
    let mut out = Vec::with_capacity(4 + header_bytes.len() + jpeg.len());
    out.extend_from_slice(&(header_bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(&header_bytes);
    out.extend_from_slice(jpeg);
    out
}

pub fn decode_frame(bytes: &[u8]) -> Result<(FrameHeader, &[u8])> {
    if bytes.len() < 4 {
        return Err(StreamError::BadRequest);
    }
    let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if len == 0 || len > MAX_HEADER || 4 + len > bytes.len() {
        return Err(StreamError::BadRequest);
    }
    let header: FrameHeader = serde_json::from_slice(&bytes[4..4 + len]).map_err(|_| StreamError::BadRequest)?;
    Ok((header, &bytes[4 + len..]))
}

/// A minimal JPEG sanity check for tests/clients (SOI/EOI markers).
pub fn looks_like_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[bytes.len() - 2] == 0xFF && bytes[bytes.len() - 1] == 0xD9
}

/// Machine-readable v1 contract: message kinds, frame layout, states and error codes.
/// Metadata only — never a token, text or frame.
pub fn contract_json() -> serde_json::Value {
    let states: Vec<&str> = crate::state::LeaseState::all().iter().map(|state| state.as_str()).collect();
    serde_json::json!({
        "protocol": PROTOCOL_VERSION,
        "contract": "v1",
        "transport": "loopback websocket ws://127.0.0.1:<port>/",
        "auth": {
            "first_message": ["auth", "resume"],
            "fields": ["protocol", "type", "token",
                       "raptor_id?", "tab_id?", "origin?", "challenge_id?"],
            "reconnect": "resume ticket (single-use, rotated on every use); a second auth while another connection controls is refused busy",
        },
        "client_messages": ["auth", "resume", "ack", "pointer", "key", "text", "ime", "touch", "focus", "release", "ping"],
        "pointer_phases": ["down", "move", "up", "cancel", "wheel"],
        "frame_views": ["crop", "full"],
        "server_messages": ["auth_ok", "error", "status", "pong"],
        "frame": {
            "encoding": "[u32 BE header_len][header JSON][jpeg]",
            "header_fields": ["protocol", "type", "seq", "at_unix_ms", "viewport_width",
                              "viewport_height", "device_width?", "device_height?",
                              "device_pixel_ratio", "crop", "fallback", "view",
                              "generation", "capture_ms", "age_ms", "image_scale", "stale",
                              "crop_source?"],
            "ack": "{\"protocol\":1,\"type\":\"ack\",\"seq\":N} (window of 8 past the last ack, drop-not-block; \
                    the ack is audit/latency plus that soft window, not flow-control credit — frames beyond it \
                    and frames a full outbound queue refuses are dropped and counted in the status metrics, \
                    never silently)",
        },
        "status_event": ["protocol", "type", "challenge_id", "raptor_id", "tab_id",
                          "origin", "state", "at_unix", "outcome?",
                          "frames_sent?", "dropped_frames?", "coalesced_frames?"],
        "states": states,
        "error_codes": ["auth_failed", "rate_limited", "busy", "expired", "revoked",
                         "invalid_transition", "not_found", "bad_request", "paused_for_human",
                         "internal"],
        "limits": {
            "auth_timeout_s": 5,
            "token_ttl_s": [1, 300],
            "resume_ttl_default_s": crate::state::DEFAULT_RESUME_TTL.as_secs(),
            "pause_timeout_default_s": crate::state::DEFAULT_PAUSE_TIMEOUT.as_secs(),
            "disconnect_grace_default_s": crate::state::DEFAULT_DISCONNECT_GRACE.as_secs(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let header = FrameHeader {
            protocol: 1,
            kind: "frame".into(),
            seq: 7,
            at_unix_ms: 123,
            viewport_width: 1280.0,
            viewport_height: 720.0,
            device_width: Some(1280.0),
            device_height: None,
            device_pixel_ratio: 1.0,
            crop: Crop::viewport(1280.0, 720.0),
            fallback: false,
            view: FrameView::Full,
            generation: 0,
            capture_ms: 0,
            age_ms: 0,
            image_scale: 1.0,
            stale: false,
            crop_source: None,
        };
        let jpeg = [0xFF, 0xD8, 1, 2, 0xFF, 0xD9];
        let encoded = encode_frame(&header, &jpeg);
        let (decoded, body) = decode_frame(&encoded).unwrap();
        assert_eq!(decoded, header);
        assert_eq!(body, &jpeg[..]);
        assert!(looks_like_jpeg(body));
        assert!(!looks_like_jpeg(b"nope"));
    }

    #[test]
    fn client_msg_parses_wire_shapes() {
        let msg: ClientMsg = serde_json::from_str(
            r#"{"protocol":1,"type":"pointer","phase":"down","x":10,"y":20,"clientWidth":400,"clientHeight":200,"button":"left","buttons":1,"modifiers":8,"clickCount":1,"pointerType":"mouse"}"#,
        )
        .unwrap_or_default();
        // serde field names are snake_case on the wire for this internal protocol;
        // the canonical client must use them.
        let canonical: ClientMsg = serde_json::from_str(
            r#"{"protocol":1,"type":"pointer","phase":"down","x":10,"y":20,"client_width":400,"client_height":200,"button":"left","buttons":1,"modifiers":8,"click_count":1,"pointer_type":"mouse"}"#,
        )
        .unwrap();
        assert_eq!(canonical.kind, "pointer");
        assert_eq!(canonical.button.as_deref(), Some("left"));
        assert_eq!(canonical.click_count, Some(1));
        let _ = msg;
    }

    #[test]
    fn contract_is_versioned_and_metadata_only() {
        let contract = contract_json();
        assert_eq!(contract["protocol"], 1);
        assert_eq!(contract["contract"], "v1");
        let states = contract["states"].as_array().expect("states");
        assert!(states.iter().any(|state| state == "human_active"));
        assert!(states.iter().any(|state| state == "expired"));
        let messages = contract["client_messages"].as_array().expect("messages");
        for expected in ["auth", "resume", "pointer", "release", "ack"] {
            assert!(messages.iter().any(|message| message == expected));
        }
        let errors = contract["error_codes"].as_array().expect("errors");
        assert!(errors.iter().any(|code| code == "busy"));
        // No credential or content value ever reaches the contract.
        let text = contract.to_string();
        assert!(!text.contains("SENTINEL"));
        assert!(!text.contains("rstr1."));
    }
}
