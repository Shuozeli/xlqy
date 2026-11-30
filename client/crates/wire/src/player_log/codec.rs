use xlqy_core::player_log::{LogCategory, LogEntry, LogPage, LogRequest};

use crate::proto::wrapper::xlqy3::proto as p;

/// A decoded 日志 frame. These frames are outside `S2cKind`: `decode_s2c`
/// reports them as `Other`, so clients without a 日志 view ignore them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogFrame {
    Page(LogPage),
    /// New entries, oldest first.
    Append(Vec<LogEntry>),
}

/// Whether an `S2cKind::Other` discriminant is a 日志 frame.
pub fn is_player_log_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cPlayerLogPage.0 || kind == p::AnyS2c::S2cPlayerLogAppend.0
}

/// Size-prefixed `C2sWrapper { C2sPlayerLogRequest }`.
pub fn encode_player_log_request(request: LogRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(48);
    let body = p::C2sPlayerLogRequest::create(
        &mut b,
        &p::C2sPlayerLogRequestArgs {
            before_seq: request.before_seq,
            limit: request.limit,
            category: p::PlayerLogCategory(request.category.wire_value()),
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sPlayerLogRequest,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

type Entries<'a> = flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::PlayerLogEntry<'a>>>;

fn entries(values: Option<Entries<'_>>) -> Vec<LogEntry> {
    values.map_or_else(Vec::new, |values| {
        values
            .iter()
            .map(|value| LogEntry {
                seq: value.seq(),
                at_unix_ms: value.at_unix_ms(),
                category: LogCategory::from_wire(value.category().0),
                kind: value.kind().0,
                text: value.text().unwrap_or_default().to_owned(),
                subject: value.subject().unwrap_or_default().to_owned(),
                quantity: value.quantity(),
            })
            .collect()
    })
}

/// Decode a size-prefixed `S2cPlayerLogPage` / `S2cPlayerLogAppend` frame;
/// `None` for anything else or a frame that fails verification.
pub fn decode_player_log_frame(frame: &[u8]) -> Option<LogFrame> {
    let w = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    if let Some(page) = w.msg_as_s2c_player_log_page() {
        return Some(LogFrame::Page(LogPage {
            entries: entries(page.entries()),
            request_before_seq: page.request_before_seq(),
            category: LogCategory::from_wire(page.category().0),
            next_before_seq: page.next_before_seq(),
            throttled: page.throttled(),
        }));
    }
    let append = w.msg_as_s2c_player_log_append()?;
    Some(LogFrame::Append(entries(append.entries())))
}
