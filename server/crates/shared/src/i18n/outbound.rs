//! The per-recipient translation hook at the send boundary (design §3.2).
//!
//! Every outbound buffer of a session passes through [`localize_frame`]
//! with that session's locale. Chinese sessions get the buffer back
//! untouched (the same allocation, byte for byte), so their wire traffic is
//! exactly what it was before i18n. English sessions get server system chat
//! (`S2cChat` on the system channel) and the Chinese `reason` text of result
//! and rejection frames ([`REASON_FRAMES`]) translated, and dialogue nodes,
//! quest log snapshots and quest results ([`DISPLAY_FRAMES`], Phase 2)
//! localized by [`super::dialogue`], and the 日志 / 福利 / 挂机 /
//! equipment panels ([`super::panels::PANEL_FRAMES`]) localized by
//! [`super::panels`]; every other frame is copied through
//! unchanged. World broadcasts are therefore localized per
//! recipient without the game logic knowing about locales.
//!
//! A `reason` that is an English code (`insufficient-gold`, ...) is left as
//! it is: clients map codes to their own wording. Only reasons with Chinese
//! text are looked up, and a reason without a translation stays Chinese.

use crate::encode::{decode_s2c, encode_s2c};
use crate::models::S2cMsg;
use crate::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

use super::Locale;

/// Result/rejection frames whose `reason` may carry Chinese display text.
/// Each is re-encoded from its decoded model, which round-trips losslessly
/// (`reason_frames_round_trip_byte_for_byte` in the tests).
pub const REASON_FRAMES: &[AnyS2c] = &[
    AnyS2c::S2cActionResult,
    AnyS2c::S2cAssistantControlResult,
    AnyS2c::S2cShopResult,
    AnyS2c::S2cVendingResult,
    AnyS2c::S2cTradeState,
    AnyS2c::S2cCraftResult,
    AnyS2c::S2cKick,
    AnyS2c::S2cGuildCommandResult,
    AnyS2c::S2cMarryResult,
    AnyS2c::S2cAscendResult,
    AnyS2c::S2cCreateCharResult,
    AnyS2c::S2cSelectCharFail,
];

/// Frames with dialogue, quest log or quest result display text (Phase 2,
/// [`super::dialogue`]). Each is re-encoded from its decoded model only
/// when a text changed (`display_frames_round_trip_byte_for_byte`).
pub const DISPLAY_FRAMES: &[AnyS2c] = &[
    AnyS2c::S2cDialogueNode,
    AnyS2c::S2cTaskSnapshot,
    AnyS2c::S2cQuestResult,
    // Buff icon hints (`status_effects[].hint`); frames without Chinese are
    // skipped by the raw-byte pre-check before any decoding.
    AnyS2c::S2cStateUpdate,
];

fn localize_display_frame(locale: Locale, frame: &[u8]) -> Option<Vec<u8>> {
    // Cheap pre-check on the raw bytes: no CJK anywhere, nothing to do.
    if !super::text::contains_cjk(&String::from_utf8_lossy(frame)) {
        return None;
    }
    let mut msg = decode_s2c(frame).ok()?;
    super::dialogue::localize_message(locale, &mut msg).then(|| encode_s2c(&msg))
}

/// Localize one outbound buffer (one or more size-prefixed frames).
pub fn localize_frame(locale: Locale, bytes: Vec<u8>) -> Vec<u8> {
    if locale.catalog().is_none() {
        return bytes;
    }
    let Some(frames) = split_frames(&bytes) else {
        // Not a whole number of frames: never rewrite what we cannot parse.
        return bytes;
    };
    let mut changed = false;
    let mut out = Vec::with_capacity(bytes.len());
    for frame in frames {
        match localize_one(locale, frame) {
            Some(localized) => {
                out.extend_from_slice(&localized);
                changed = true;
            }
            None => out.extend_from_slice(frame),
        }
    }
    if changed {
        out
    } else {
        bytes
    }
}

fn split_frames(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut frames = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let prefix = bytes.get(cursor..cursor + 4)?;
        let len = u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]) as usize;
        let end = cursor.checked_add(4 + len)?;
        frames.push(bytes.get(cursor..end)?);
        cursor = end;
    }
    Some(frames)
}

fn localize_one(locale: Locale, frame: &[u8]) -> Option<Vec<u8>> {
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(frame).ok()?;
    let kind = wrapper.msg_type();
    if REASON_FRAMES.contains(&kind) {
        return localize_reason(locale, frame);
    }
    if DISPLAY_FRAMES.contains(&kind) {
        return localize_display_frame(locale, frame);
    }
    if super::panels::PANEL_FRAMES.contains(&kind) {
        return super::panels::localize_panel_frame(locale, kind, frame);
    }
    if kind != AnyS2c::S2cChat {
        return None;
    }
    let chat = wrapper.msg_as_s2c_chat()?;
    if chat.channel().0 != crate::chat_channel::SYSTEM {
        return None;
    }
    let text = super::localize_system_text(locale, chat.text().unwrap_or(""))?;
    if chat.item_receipt() {
        return Some(encode_s2c(&S2cMsg::ItemReceived { text }));
    }
    if let Ok(S2cMsg::SystemLine { kind, .. }) = crate::encode::decode_s2c(frame) {
        return Some(encode_s2c(&S2cMsg::SystemLine { kind, text }));
    }
    Some(encode_s2c(&S2cMsg::Chat {
        channel: chat.channel().0,
        from: chat.from().unwrap_or("").to_owned(),
        to: chat.to().unwrap_or("").to_owned(),
        text,
    }))
}

/// The `reason` of a [`REASON_FRAMES`] model.
pub fn reason_of(msg: &mut S2cMsg) -> Option<&mut String> {
    match msg {
        S2cMsg::ActionResult { reason, .. }
        | S2cMsg::AssistantControlResult { reason, .. }
        | S2cMsg::ShopResult { reason, .. }
        | S2cMsg::VendingResult { reason, .. }
        | S2cMsg::TradeState { reason, .. }
        | S2cMsg::CraftResult { reason, .. }
        | S2cMsg::Kick { reason }
        | S2cMsg::GuildCommandResult { reason, .. }
        | S2cMsg::MarryResult { reason, .. }
        | S2cMsg::AscendResult { reason, .. }
        | S2cMsg::CreateCharResult { reason, .. }
        | S2cMsg::DeleteCharResult { reason, .. }
        | S2cMsg::SelectCharFail { reason, .. } => Some(reason),
        _ => None,
    }
}

fn localize_reason(locale: Locale, frame: &[u8]) -> Option<Vec<u8>> {
    // Cheap pre-check on the raw bytes: no CJK anywhere, nothing to do.
    let raw = String::from_utf8_lossy(frame);
    if !super::text::contains_cjk(&raw) {
        return None;
    }
    let mut msg = decode_s2c(frame).ok()?;
    let reason = reason_of(&mut msg)?;
    if !super::text::contains_cjk(reason) {
        return None;
    }
    *reason = super::localize_system_text(locale, reason)?;
    Some(encode_s2c(&msg))
}
