//! `player_log.fbs` frames. Page and append frames are built here directly
//! (like `S2cPong`), so they never pass through the legacy `S2cMsg` model.

use super::{PlayerEventLog, PlayerLogCategory, PlayerLogEntry};
use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

/// Entries in one live append frame; older unseen ones are paged instead.
pub const APPEND_MAX: usize = 50;

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    before_seq: u64,
    limit: u16,
    category: PlayerLogCategory,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let request = p::C2sPlayerLogRequest::create(
        b,
        &p::C2sPlayerLogRequestArgs {
            before_seq,
            limit,
            category: p::PlayerLogCategory(category as u8),
        },
    );
    (p::AnyC2s::C2sPlayerLogRequest, request.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let request = wrapper
        .msg_as_c2s_player_log_request()
        .ok_or_else(|| anyhow!("missing C2sPlayerLogRequest"))?;
    Ok(C2sMsg::PlayerLogRequest {
        before_seq: request.before_seq(),
        limit: request.limit(),
        category: PlayerLogCategory::from_u8(request.category().0),
    })
}

fn entry<'a>(
    b: &mut FlatBufferBuilder<'a>,
    entry: &PlayerLogEntry,
) -> WIPOffset<p::PlayerLogEntry<'a>> {
    let text = b.create_string(&entry.text());
    let mut string = |value: &str| (!value.is_empty()).then(|| b.create_string(value));
    let subject = string(&entry.subject);
    let subject_id = string(&entry.subject_id);
    let counterpart = string(&entry.counterpart);
    let place = string(&entry.place);
    p::PlayerLogEntry::create(
        b,
        &p::PlayerLogEntryArgs {
            seq: entry.seq,
            at_unix_ms: entry.at,
            category: p::PlayerLogCategory(entry.cat as u8),
            kind: p::PlayerLogKind(entry.kind as u8),
            text: Some(text),
            subject,
            subject_id,
            counterpart,
            place,
            quantity: entry.quantity,
            amount: entry.amount,
            gold_delta: entry.gold_delta,
            before: entry.before,
            after: entry.after,
        },
    )
}

fn finish(
    mut b: FlatBufferBuilder<'_>,
    msg_type: p::AnyS2c,
    msg: WIPOffset<UnionWIPOffset>,
) -> Vec<u8> {
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type,
            msg: Some(msg),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Size-prefixed `S2cPlayerLogPage` answering one request.
pub fn page_frame(
    log: &PlayerEventLog,
    before_seq: u64,
    limit: u16,
    category: PlayerLogCategory,
) -> Vec<u8> {
    let page = log.page(before_seq, usize::from(limit), category);
    let owned: Vec<PlayerLogEntry> = page.entries.into_iter().cloned().collect();
    page_frame_from_entries(
        &owned,
        before_seq,
        category,
        page.next_before_seq,
        u32::try_from(log.len()).unwrap_or(u32::MAX),
    )
}

/// Size-prefixed `S2cPlayerLogPage` from an already-queried slice of entries
/// (newest first).
pub fn page_frame_from_entries(
    entries: &[PlayerLogEntry],
    before_seq: u64,
    category: PlayerLogCategory,
    next_before_seq: u64,
    retained: u32,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(256 + entries.len() * 96);
    let encoded: Vec<_> = entries.iter().map(|value| entry(&mut b, value)).collect();
    let encoded = b.create_vector(&encoded);
    let page = p::S2cPlayerLogPage::create(
        &mut b,
        &p::S2cPlayerLogPageArgs {
            entries: Some(encoded),
            request_before_seq: before_seq,
            category: p::PlayerLogCategory(category as u8),
            next_before_seq,
            retained,
            throttled: false,
        },
    );
    finish(b, p::AnyS2c::S2cPlayerLogPage, page.as_union_value())
}

/// Empty page for a request over the per-connection budget.
pub fn throttled_frame(before_seq: u64, category: PlayerLogCategory) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(64);
    let page = p::S2cPlayerLogPage::create(
        &mut b,
        &p::S2cPlayerLogPageArgs {
            request_before_seq: before_seq,
            category: p::PlayerLogCategory(category as u8),
            throttled: true,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cPlayerLogPage, page.as_union_value())
}

/// Size-prefixed `S2cPlayerLogAppend` of the newest [`APPEND_MAX`] entries
/// after `pushed_seq`, oldest first; `None` when nothing is new.
pub fn append_frame(log: &PlayerEventLog, pushed_seq: u64) -> Option<Vec<u8>> {
    let mut fresh: Vec<PlayerLogEntry> = log
        .since(pushed_seq)
        .rev()
        .take(APPEND_MAX)
        .cloned()
        .collect();
    fresh.reverse();
    append_frame_from_entries(&fresh)
}

/// Size-prefixed `S2cPlayerLogAppend` from a slice of newly committed entries
/// (oldest first); caps at the newest [`APPEND_MAX`] entries.
pub fn append_frame_from_entries(entries: &[PlayerLogEntry]) -> Option<Vec<u8>> {
    if entries.is_empty() {
        return None;
    }
    let slice = if entries.len() > APPEND_MAX {
        &entries[entries.len() - APPEND_MAX..]
    } else {
        entries
    };
    let mut b = FlatBufferBuilder::with_capacity(128 + slice.len() * 96);
    let encoded: Vec<_> = slice.iter().map(|value| entry(&mut b, value)).collect();
    let encoded = b.create_vector(&encoded);
    let append = p::S2cPlayerLogAppend::create(
        &mut b,
        &p::S2cPlayerLogAppendArgs {
            entries: Some(encoded),
        },
    );
    Some(finish(
        b,
        p::AnyS2c::S2cPlayerLogAppend,
        append.as_union_value(),
    ))
}

/// A page or append frame with each entry's display `text` passed through
/// `localize` (the English send boundary, `i18n::panels`). Every other field
/// is copied as it was; `None` when the frame is neither kind or no text
/// changed (the frame is then sent as it was).
pub fn relabel_frame(frame: &[u8], localize: &dyn Fn(&str) -> Option<String>) -> Option<Vec<u8>> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let (entries, page) = match wrapper.msg_type() {
        p::AnyS2c::S2cPlayerLogPage => {
            let page = wrapper.msg_as_s2c_player_log_page()?;
            (page.entries(), Some(page))
        }
        p::AnyS2c::S2cPlayerLogAppend => (wrapper.msg_as_s2c_player_log_append()?.entries(), None),
        _ => return None,
    };
    let entries: Vec<p::PlayerLogEntry<'_>> = entries.map(|values| values.iter().collect()).unwrap_or_default();
    let texts: Vec<Option<String>> = entries
        .iter()
        .map(|value| localize(value.text().unwrap_or_default()))
        .collect();
    if texts.iter().all(Option::is_none) {
        return None;
    }
    let mut b = FlatBufferBuilder::with_capacity(frame.len() + 256);
    let rebuilt: Vec<_> = entries
        .iter()
        .zip(&texts)
        .map(|(value, text)| {
            let text = text.as_deref().or(value.text()).map(|text| b.create_string(text));
            let mut string = |value: Option<&str>| value.map(|value| b.create_string(value));
            let subject = string(value.subject());
            let subject_id = string(value.subject_id());
            let counterpart = string(value.counterpart());
            let place = string(value.place());
            p::PlayerLogEntry::create(
                &mut b,
                &p::PlayerLogEntryArgs {
                    seq: value.seq(),
                    at_unix_ms: value.at_unix_ms(),
                    category: value.category(),
                    kind: value.kind(),
                    text,
                    subject,
                    subject_id,
                    counterpart,
                    place,
                    quantity: value.quantity(),
                    amount: value.amount(),
                    gold_delta: value.gold_delta(),
                    before: value.before(),
                    after: value.after(),
                },
            )
        })
        .collect();
    let rebuilt = b.create_vector(&rebuilt);
    Some(match page {
        Some(page) => {
            let body = p::S2cPlayerLogPage::create(
                &mut b,
                &p::S2cPlayerLogPageArgs {
                    entries: Some(rebuilt),
                    request_before_seq: page.request_before_seq(),
                    category: page.category(),
                    next_before_seq: page.next_before_seq(),
                    retained: page.retained(),
                    throttled: page.throttled(),
                },
            );
            finish(b, p::AnyS2c::S2cPlayerLogPage, body.as_union_value())
        }
        None => {
            let body = p::S2cPlayerLogAppend::create(
                &mut b,
                &p::S2cPlayerLogAppendArgs {
                    entries: Some(rebuilt),
                },
            );
            finish(b, p::AnyS2c::S2cPlayerLogAppend, body.as_union_value())
        }
    })
}
