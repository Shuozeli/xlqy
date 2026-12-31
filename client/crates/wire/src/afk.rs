//! `afk.fbs` ⇄ `xlqy_core::afk`: 挂机 requests out, complete status frames
//! in. The status frame is outside `S2cKind` (`decode_s2c` reports it as
//! `Other`), so clients without a 挂机 view ignore it.

use xlqy_core::afk::{
    AfkCommission, AfkItemAmount, AfkOfflineReport, AfkRate, AfkRequest, AfkStatus, DailyTask,
    DailyTasks, MaterialPurchase, MaterialSource,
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
            index: request.index,
            option: request.option,
            revision: request.revision,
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

type Strings<'a> = flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>;

fn texts(value: Option<Strings<'_>>) -> Vec<String> {
    value.map(|rows| rows.iter().map(str::to_owned).collect()).unwrap_or_default()
}

type Sources<'a> =
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::AfkMaterialSource<'a>>>;

fn sources(value: Option<Sources<'_>>) -> Vec<MaterialSource> {
    value
        .map(|rows| {
            rows.iter()
                .map(|row| MaterialSource { map: text(row.map()), from: texts(row.from()) })
                .collect()
        })
        .unwrap_or_default()
}

/// `AfkDailyTask.kind` of a hand-in.
const DAILY_DELIVER: u8 = 2;

fn daily_task(value: p::AfkDailyTask<'_>) -> DailyTask {
    DailyTask {
        deliver: value.kind() == DAILY_DELIVER,
        target: text(value.target()),
        map: text(value.map()),
        required: value.required(),
        chosen: value.chosen(),
        progress: value.progress(),
        completed: value.completed(),
        skill: text(value.skill()),
        sources: sources(value.sources()),
    }
}

fn purchase(value: p::AfkMaterialPurchase<'_>) -> MaterialPurchase {
    MaterialPurchase {
        material: text(value.material()),
        skill: text(value.skill()),
        rank: value.rank(),
        count: value.count(),
        sources: sources(value.sources()),
        reward: text(value.reward()),
        pet_reward: text(value.pet_reward()),
    }
}

fn daily(value: p::AfkDailyTasks<'_>) -> DailyTasks {
    DailyTasks {
        revision: value.revision(),
        tasks: value
            .tasks()
            .map(|rows| rows.iter().map(daily_task).collect())
            .unwrap_or_default(),
        picks: value.picks(),
        reward: text(value.reward()),
        points: value.points(),
        kill_picks: value.kill_picks(),
        deliver_picks: value.deliver_picks(),
        kill_choices: texts(value.kill_choices()),
        deliver_choices: texts(value.deliver_choices()),
        purchases_left: value.purchases_left(),
        finished_days: value.finished_days(),
        trade_days: value.trade_days(),
        purchases: value
            .purchases()
            .map(|rows| rows.iter().map(purchase).collect())
            .unwrap_or_default(),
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
        daily: s.daily().map(daily),
    })
}

#[cfg(test)]
mod tests;
