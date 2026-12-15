//! Input injection: the human's pointer/keyboard/touch stream, faithfully forwarded to the tab
//! through the same CDP input pipeline the agent uses (`browse-core::TabDriver` + `protocol_send`
//! for touch/IME, which the semantic driver has no method for).

use std::sync::Arc;

use async_trait::async_trait;
use browse_core::{KeyEvent, Modifiers, MouseButton, PointerEvent, TabDriver};
use serde_json::json;

use crate::{Result, StreamError};

/// One touch point in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchPoint {
    pub x: f64,
    pub y: f64,
    pub id: i64,
}

/// Where human input goes. Coordinates reaching an injector are already page CSS pixels.
#[async_trait]
pub trait InputInjector: Send + Sync {
    async fn pointer(&self, event: PointerEvent) -> Result<()>;
    async fn key(&self, event: KeyEvent) -> Result<()>;
    async fn insert_text(&self, text: &str) -> Result<()>;
    /// IME composition update (`Input.imeSetComposition`).
    async fn ime_composition(
        &self,
        text: &str,
        selection_start: i64,
        selection_end: i64,
    ) -> Result<()>;
    /// Touch phase: `touchStart|touchMove|touchEnd|touchCancel`.
    async fn touch(&self, phase: &str, points: &[TouchPoint]) -> Result<()>;
    /// Bring the tab forward / take focus for the human session.
    async fn focus(&self) -> Result<()>;
}

/// Injector over a real tab driver.
pub struct TabInjector {
    pub tab: Arc<dyn TabDriver>,
}

impl TabInjector {
    pub fn new(tab: Arc<dyn TabDriver>) -> Self {
        Self { tab }
    }
}

fn map_err<T>(result: browse_core::DriverResult<T>) -> Result<T> {
    result.map_err(|_| StreamError::Internal)
}

#[async_trait]
impl InputInjector for TabInjector {
    async fn pointer(&self, event: PointerEvent) -> Result<()> {
        map_err(self.tab.pointer(event).await)
    }

    async fn key(&self, event: KeyEvent) -> Result<()> {
        map_err(self.tab.key(event).await)
    }

    async fn insert_text(&self, text: &str) -> Result<()> {
        map_err(self.tab.insert_text(text).await)
    }

    async fn ime_composition(
        &self,
        text: &str,
        selection_start: i64,
        selection_end: i64,
    ) -> Result<()> {
        match self
            .tab
            .protocol_send(
                "Input.imeSetComposition",
                json!({ "text": text, "selectionStart": selection_start, "selectionEnd": selection_end }),
            )
            .await
        {
            Ok(_) => Ok(()),
            // Drivers without raw protocol still get the text, best effort.
            Err(_) => map_err(self.tab.insert_text(text).await),
        }
    }

    async fn touch(&self, phase: &str, points: &[TouchPoint]) -> Result<()> {
        let kind = match phase {
            "down" | "touchStart" => "touchStart",
            "move" | "touchMove" => "touchMove",
            "up" | "touchEnd" => "touchEnd",
            "cancel" | "touchCancel" => "touchCancel",
            _ => return Err(StreamError::BadRequest),
        };
        let pts: Vec<serde_json::Value> = points
            .iter()
            .map(|p| json!({ "x": p.x, "y": p.y, "id": p.id }))
            .collect();
        match self
            .tab
            .protocol_send(
                "Input.dispatchTouchEvent",
                json!({ "type": kind, "touchPoints": pts }),
            )
            .await
        {
            Ok(_) => Ok(()),
            Err(_) => {
                // Fall back to the mouse pipeline for a single point so a drag still lands.
                if points.len() == 1 {
                    let p = points[0];
                    let event = match kind {
                        "touchStart" => PointerEvent::Down {
                            x: p.x,
                            y: p.y,
                            button: MouseButton::Left,
                            click_count: 1,
                            modifiers: Modifiers::NONE,
                        },
                        "touchMove" => PointerEvent::Move {
                            x: p.x,
                            y: p.y,
                            modifiers: Modifiers::NONE,
                        },
                        _ => PointerEvent::Up {
                            x: p.x,
                            y: p.y,
                            button: MouseButton::Left,
                            click_count: 1,
                            modifiers: Modifiers::NONE,
                        },
                    };
                    map_err(self.tab.pointer(event).await)
                } else {
                    Err(StreamError::Internal)
                }
            }
        }
    }

    async fn focus(&self) -> Result<()> {
        let _ = self.tab.protocol_send("Page.bringToFront", json!({})).await;
        Ok(())
    }
}

/// Parse CDP modifier bits (1 alt, 2 ctrl, 4 meta, 8 shift) from the wire.
pub fn modifiers_from_bits(bits: u64) -> Modifiers {
    let mut m = Modifiers::NONE;
    if bits & 1 != 0 {
        m.insert(Modifiers::ALT);
    }
    if bits & 2 != 0 {
        m.insert(Modifiers::CONTROL);
    }
    if bits & 4 != 0 {
        m.insert(Modifiers::META);
    }
    if bits & 8 != 0 {
        m.insert(Modifiers::SHIFT);
    }
    m
}

/// Mouse button bit (CDP `buttons` bitmask) → semantic button.
pub fn button_from_bit(bit: u64) -> MouseButton {
    match bit {
        1 => MouseButton::Left,
        2 => MouseButton::Right,
        4 => MouseButton::Middle,
        8 => MouseButton::Back,
        16 => MouseButton::Forward,
        _ => MouseButton::Left,
    }
}
