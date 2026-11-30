//! `afk.fbs` ⇄ `xlqy_core::afk`: 挂机 requests out, complete status frames
//! in. The status frame is outside `S2cKind` (`decode_s2c` reports it as
//! `Other`), so clients without a 挂机 view ignore it.

use xlqy_core::afk::{
    AfkCommission, AfkItemAmount, AfkOfflineReport, AfkRate, AfkRequest, AfkStatus,
};

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is a 挂机 status frame.
pub fn is_afk_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cAfkStatus.0
}

/// Size-prefixed `C2sWrapper { C2sAfkRequest }`.
pub fn encode_afk_request(request: AfkRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(48);
    let body = p::C2sAfkRequest::create(
        &mut b,
        &p::C2sAfkRequestArgs {
            action: p::AfkAction(request.action.wire_value()),
            offline_enabled: request.offline_enabled,
            // The deprecated 任务挂机 task-group slots stay unset.
            ..Default::default()
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sAfkRequest,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

fn rate(value: Option<p::AfkRate<'_>>) -> AfkRate {
    let Some(value) = value else {
        return AfkRate::default();
    };
    AfkRate {
        numen_per_hour: value.numen_per_hour(),
        gold_per_hour: value.gold_per_hour(),
        items: value
            .items()
            .map(|items| {
                items
                    .iter()
                    .map(|item| AfkItemAmount {
                        name: text(item.name()),
                        amount: item.milli_per_hour(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        sample_days: value.sample_days(),
    }
}

fn report(value: p::AfkOfflineReport<'_>) -> AfkOfflineReport {
    AfkOfflineReport {
        at_unix_ms: value.at_unix_ms(),
        offline_secs: value.offline_secs(),
        settled_secs: value.settled_secs(),
        free_secs: value.free_secs(),
        extra_secs: value.extra_secs(),
        numen: value.numen(),
        gold: value.gold(),
        items: value
            .items()
            .map(|items| {
                items
                    .iter()
                    .map(|item| AfkItemAmount {
                        name: text(item.name()),
                        amount: item.count(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn commission(value: p::AfkCommission<'_>) -> AfkCommission {
    AfkCommission {
        kind: value.kind(),
        target: text(value.target()),
        map: text(value.map()),
        required: value.required(),
        progress: value.progress(),
        accepted: value.accepted(),
        completed: value.completed(),
        reward: text(value.reward()),
    }
}

/// Decode a size-prefixed `S2cAfkStatus`; `None` for anything else or a
/// frame that fails verification.
pub fn decode_afk_frame(frame: &[u8]) -> Option<AfkStatus> {
    let w = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let s = w.msg_as_s2c_afk_status()?;
    Some(AfkStatus {
        result: s.result().0,
        message: text(s.message()),
        // The deprecated 任务挂机 slots (quest_*) are not read.
        cycle_done_today: s.cycle_done_today(),
        cycle_max: s.cycle_max(),
        commission_day: s.commission_day(),
        commissions: s
            .commissions()
            .map(|rows| rows.iter().map(commission).collect())
            .unwrap_or_default(),
        offline_enabled: s.offline_enabled(),
        offline_rate: rate(s.offline_rate()),
        offline_free_left_secs: s.offline_free_left_secs(),
        offline_extra_available_secs: s.offline_extra_available_secs(),
        offline_percent: s.offline_percent(),
        last_report: s.last_report().map(report),
    })
}

#[cfg(test)]
mod tests;
