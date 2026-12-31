//! Input-method (IME) and paste support for the egui text fields.
//!
//! The source client toggled the Windows IME per edit box (`GmOpenIME` /
//! `GmCloseIME`): it was open for the character name (CharSelect.cpp:35-41),
//! the input box (InputBox.cpp:118,130), chat, vending ads and leave-word
//! boxes (GameMain.cpp:4371-4394), and closed on the login screen
//! (GameLogin.cpp:135).
//!
//! Native builds get composition from winit: `bevy_egui` enables
//! `Window::set_ime_allowed` while egui reports `PlatformOutput::ime` and turns
//! `Ime` messages into `egui::Event::Ime`. The web build has no such path: a
//! `<canvas>` is not editable, so the browser never starts a composition and
//! winit's web backend ignores `set_ime_allowed`. The wasm-only [`web`] agent
//! therefore focuses a transparent `<input>` at egui's caret while a text field
//! is focused and forwards its composition, insertion and paste events.

use bevy::prelude::*;
use bevy_egui::egui;

#[cfg(target_arch = "wasm32")]
mod web;

pub struct ImePlugin;

impl Plugin for ImePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        web::build(app);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = app;
    }
}

/// Source `GmCloseIME`: the current pass accepts direct key input only.
///
/// Clearing the request keeps winit's native IME disallowed and leaves the
/// browser keyboard focus on the canvas.
pub fn close_for_pass(context: &egui::Context) {
    context.output_mut(|output| output.ime = None);
}

/// Source `GmOpenIME` for a custom (non-`TextEdit`) edit box at `caret`.
pub fn open_for_pass(context: &egui::Context, field: egui::Rect, caret: egui::Rect) {
    context.output_mut(|output| {
        output.ime = Some(egui::output::IMEOutput {
            rect: field,
            cursor_rect: caret,
            should_interrupt_composition: false,
        });
    });
}

#[cfg(any(target_arch = "wasm32", test))]
/// One message from the browser text agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentMessage {
    /// `compositionupdate`: the uncommitted candidate text.
    Preedit(String),
    /// `compositionend`: the chosen characters.
    Commit(String),
    /// A non-composing `input` (for example a direct `insertText`).
    Text(String),
    /// `paste` with the clipboard's `text/plain`.
    Paste(String),
    /// A Ctrl/Cmd + letter chord (select all, undo, ...) captured with the
    /// modifier flags of its own `keydown`. Forwarding the chord to the canvas
    /// loses them: Bevy tracks modifiers as their end-of-frame state, so a
    /// chord pressed and released within one frame reached egui as a plain
    /// letter (Cmd+A typed `a` instead of selecting the memo).
    Shortcut {
        key: egui::Key,
        modifiers: egui::Modifiers,
    },
}

#[cfg(any(target_arch = "wasm32", test))]
impl AgentMessage {
    /// Decode the agent's `[kind, text]` pair; unknown kinds fail closed.
    pub fn decode(kind: &str, text: String) -> Option<Self> {
        match kind {
            "preedit" => Some(Self::Preedit(text)),
            "commit" => Some(Self::Commit(text)),
            "text" => Some(Self::Text(text)),
            "paste" => Some(Self::Paste(text)),
            "shortcut" => Self::decode_shortcut(&text),
            _ => None,
        }
    }

    /// `ctrl meta shift alt mac` as five `0`/`1` flags, `:`, then the DOM
    /// `KeyboardEvent.key` of one Latin letter. Anything else fails closed.
    fn decode_shortcut(text: &str) -> Option<Self> {
        let (flags, key) = text.split_once(':')?;
        let flags: Vec<bool> = flags
            .chars()
            .map(|flag| match flag {
                '0' => Some(false),
                '1' => Some(true),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let [ctrl, meta, shift, alt, mac] = flags[..] else {
            return None;
        };
        let mut letters = key.chars();
        let letter = letters.next().filter(char::is_ascii_alphabetic)?;
        if letters.next().is_some() || !(ctrl || meta) {
            return None;
        }
        let key = egui::Key::from_name(&letter.to_ascii_uppercase().to_string())?;
        // Same mapping as bevy_egui's `ModifierKeysState::to_egui_modifiers`:
        // Cmd is the command key on macOS, Ctrl everywhere else.
        let modifiers = egui::Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: mac && meta,
            command: if mac { meta } else { ctrl },
        };
        Some(Self::Shortcut { key, modifiers })
    }

    /// Every egui event the message produces: a shortcut is a press and a
    /// release, so egui never sees the letter as held down.
    pub fn into_egui_events(self) -> Vec<egui::Event> {
        match self {
            Self::Shortcut { key, modifiers } => [true, false]
                .into_iter()
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                })
                .collect(),
            message => message.into_egui().into_iter().collect(),
        }
    }

    pub fn into_egui(self) -> Option<egui::Event> {
        Some(match self {
            Self::Preedit(text) => egui::Event::Ime(egui::ImeEvent::Preedit {
                text,
                active_range_chars: None,
            }),
            Self::Commit(text) => egui::Event::Ime(egui::ImeEvent::Commit(text)),
            Self::Text(text) if text.is_empty() => return None,
            Self::Text(text) => egui::Event::Text(text),
            Self::Paste(text) if text.is_empty() => return None,
            Self::Paste(text) => egui::Event::Paste(text),
            Self::Shortcut { .. } => return None,
        })
    }
}

/// Text an event appends to a custom edit box (typed, committed or pasted).
pub fn inserted_text(event: &egui::Event) -> Option<&str> {
    match event {
        egui::Event::Text(text)
        | egui::Event::Paste(text)
        | egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
            Some(text.as_str()).filter(|text| !text.is_empty())
        }
        _ => None,
    }
}

#[cfg(any(target_arch = "wasm32", test))]
/// Where the browser agent sits, in CSS pixels relative to the canvas:
/// `[x, y, width, height]` of egui's caret, or `None` when IME is closed.
pub fn agent_rect(ime: Option<&egui::output::IMEOutput>, zoom_factor: f32) -> Option<[f32; 4]> {
    let caret = ime?.cursor_rect;
    let scale = if zoom_factor.is_finite() && zoom_factor > 0.0 {
        zoom_factor
    } else {
        1.0
    };
    Some([
        caret.min.x * scale,
        caret.min.y * scale,
        (caret.width() * scale).max(1.0),
        (caret.height() * scale).max(1.0),
    ])
}

#[cfg(test)]
mod tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod window_tests;
