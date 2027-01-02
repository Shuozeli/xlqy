//! Lightweight WASM <-> DOM bridge for the 3.0.8 external 「聊天 + 系统」
//! side panel (`client/web/side_chat.js`).
//!
//! Pushes dirty-checked snapshots of `xlqy_core::chat_window` to
//! `window.xlqySideChat` and drains tab-delimited DOM interactions into
//! `UiEventQueue` without any dynamic parser in production.

use bevy::prelude::*;
use xlqy_core::chat_window::side_panel::{project_side_chat, SideChatAction};
use xlqy_core::chat_window::unread_marks;

use crate::game_ui::semantics::UiEventQueue;

#[derive(Default)]
pub(crate) struct SideChatBridgeState {
    last_signature: String,
}

fn unescape_field(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_action_line(line: &str) -> Option<SideChatAction> {
    let mut parts = line.split('\t');
    match parts.next()? {
        "set_tab" => Some(SideChatAction::SetTab { tab: unescape_field(parts.next()?) }),
        "set_channel" => Some(SideChatAction::SetChannel { channel: unescape_field(parts.next()?) }),
        "set_target" => Some(SideChatAction::SetTarget { target: unescape_field(parts.next()?) }),
        "set_draft" => Some(SideChatAction::SetDraft { text: unescape_field(parts.next()?) }),
        "submit" => Some(SideChatAction::Submit { text: unescape_field(parts.next()?) }),
        "focus" => Some(SideChatAction::Focus { focused: parts.next()? == "1" }),
        "place" => Some(SideChatAction::Place {
            map: unescape_field(parts.next()?),
            x: parts.next()?.parse().ok()?,
            y: parts.next()?.parse().ok()?,
        }),
        "mention" => Some(SideChatAction::Mention { name: unescape_field(parts.next()?) }),
        "insert_my_place" => Some(SideChatAction::InsertMyPlace),
        "system_short" => Some(SideChatAction::SystemShort),
        "system_preset" => Some(SideChatAction::SystemPreset { preset: unescape_field(parts.next()?) }),
        "system_kind" => Some(SideChatAction::SystemKind { kind: unescape_field(parts.next()?) }),
        "system_clear" => Some(SideChatAction::SystemClear),
        _ => None,
    }
}

/// Drain any queued DOM interactions from `window.xlqySideChat` into `UiEventQueue`.
pub(crate) fn poll_actions(mut queue: ResMut<UiEventQueue>, model: Res<crate::ui::UiRes>) {
    // Use actual visibility: touch mode, window width and world state also gate the panel.
    let open = side_open();
    if open != model.0.chat_window.side_open() {
        queue.0.push(xlqy_core::UiEvent::SideChatOpen(open));
    }
    let raw = drain_dom_actions();
    if raw.is_empty() {
        return;
    }
    for line in raw.lines() {
        if let Some(action) = parse_action_line(line) {
            for event in action.into_ui_events() {
                queue.0.push(event);
            }
        }
    }
}

fn offline_wire_state(locale: &str) -> String {
    format!("H\t0\toverview\tnear\t\t0\t0\tall\nD\t0\t\nL\t{locale}\t0\n")
}

fn append_locale_meta(mut wire: String, locale: &str, system_cleared: u64) -> String {
    use std::fmt::Write as _;
    let _ = writeln!(wire, "L\t{locale}\t{system_cleared}");
    wire
}

/// Push a fresh snapshot to `window.xlqySideChat` whenever chat/system state changes.
pub(crate) fn push_state(
    model: Res<crate::ui::UiRes>,
    mut bridge: Local<SideChatBridgeState>,
) {
    let locale = xlqy_core::i18n::ui_locale().code();
    let world_guard = super::inbox::FBS_WORLD
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let Some(world) = world_guard.as_ref() else {
        let offline_sig = format!("offline|{locale}");
        if bridge.last_signature != offline_sig {
            bridge.last_signature = offline_sig;
            push_dom_state(&offline_wire_state(locale));
        }
        return;
    };
    let in_world = !world.char.name.is_empty();
    let last_serial = world.chat_log.last().map_or(0, |line| line.serial);
    let sys = &model.0.chat_window.system_box;
    let unread = unread_marks(&model.0, world);
    let system_cleared = sys.cleared();
    let signature = format!(
        "{}|{}|{}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{}",
        locale,
        in_world,
        last_serial,
        model.0.chat_window.tab,
        model.0.chat_channel,
        model.0.chat_target,
        sys.hidden_mask(),
        system_cleared,
        unread,
        model.0.chat_window.inserted(),
        model.0.chat_draft,
        model.0.chat_window.search,
        model.0.chat_window.partner,
        model.0.chat_channel_enabled,
        world.chat_log.len(),
    );
    if bridge.last_signature == signature {
        return;
    }
    bridge.last_signature = signature;
    let snap = project_side_chat(&model.0, world, in_world);
    let wire = append_locale_meta(snap.to_wire_lines(), locale, system_cleared);
    push_dom_state(&wire);
}

#[cfg(target_arch = "wasm32")]
fn push_dom_state(json: &str) {
    use wasm_bindgen::prelude::wasm_bindgen;
    #[wasm_bindgen(inline_js = r#"
        export function xlqy_side_chat_push(json) {
            if (window.xlqySideChat && typeof window.xlqySideChat.pushState === 'function') {
                window.xlqySideChat.pushState(json);
            }
        }
    "#)]
    extern "C" {
        fn xlqy_side_chat_push(json: &str);
    }
    xlqy_side_chat_push(json);
}

#[cfg(not(target_arch = "wasm32"))]
fn push_dom_state(_json: &str) {}

#[cfg(not(target_arch = "wasm32"))]
fn side_open() -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
fn side_open() -> bool {
    use wasm_bindgen::prelude::wasm_bindgen;
    #[wasm_bindgen(inline_js = r#"
        export function xlqy_side_chat_open() {
            const panel = window.xlqySideChat;
            return !!(panel && typeof panel.isOpen === 'function' && panel.isOpen());
        }
    "#)]
    extern "C" {
        fn xlqy_side_chat_open() -> bool;
    }
    xlqy_side_chat_open()
}

#[cfg(target_arch = "wasm32")]
fn drain_dom_actions() -> String {
    use wasm_bindgen::prelude::wasm_bindgen;
    #[wasm_bindgen(inline_js = r#"
        export function xlqy_side_chat_drain() {
            if (window.xlqySideChat && typeof window.xlqySideChat.drainActions === 'function') {
                return window.xlqySideChat.drainActions() || '';
            }
            return '';
        }
    "#)]
    extern "C" {
        fn xlqy_side_chat_drain() -> String;
    }
    xlqy_side_chat_drain()
}

#[cfg(not(target_arch = "wasm32"))]
fn drain_dom_actions() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_helpers_include_active_locale_and_system_cleared_watermark() {
        assert!(offline_wire_state("en").ends_with("\nL\ten\t0\n"));
        assert!(offline_wire_state("zh").ends_with("\nL\tzh\t0\n"));

        let wire = append_locale_meta("H\t1\toverview\tnear\t\t0\t0\n".into(), "en", 42);
        assert!(wire.ends_with("L\ten\t42\n"));
    }

    #[test]
    fn parses_escaped_action_lines_into_side_chat_actions() {
        assert_eq!(
            parse_action_line("submit\thello\\tworld\\n!"),
            Some(SideChatAction::Submit {
                text: "hello\tworld\n!".into()
            })
        );
        assert_eq!(
            parse_action_line("place\tHangzhou\t1280\t640"),
            Some(SideChatAction::Place {
                map: "Hangzhou".into(),
                x: 1280,
                y: 640
            })
        );
        assert_eq!(
            parse_action_line("system_preset\timportant"),
            Some(SideChatAction::SystemPreset {
                preset: "important".into()
            })
        );
        assert_eq!(
            parse_action_line("system_clear"),
            Some(SideChatAction::SystemClear)
        );
        assert_eq!(parse_action_line("unknown\t1"), None);
    }
}
