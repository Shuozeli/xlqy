//! `afk.fbs` frames. The status frame is built directly (like the 福利 and
//! 日志 frames), so it never passes through the legacy `S2cMsg` model.

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

use super::daily::{self, DailyTasksView};
use super::state::{CommissionKind, HourlyRate, OfflineReport};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum AfkAction {
    #[default]
    Status = 0,
    /// Removed with 任务挂机 (2026-11-23): still decoded so that an old
    /// client gets a typed `Rejected` status instead of a dropped frame.
    SetQuestConfig = 1,
    /// Removed with 任务挂机 (2026-11-23); refused like `SetQuestConfig`.
    StartQuest = 2,
    /// Removed with 任务挂机 (2026-11-23); refused like `SetQuestConfig`.
    StopQuest = 3,
    SetOffline = 4,
    /// 每日任务: pick today's task `index`.
    ChooseDaily = 5,
    /// 每日任务: give up the unfinished task `index` (its progress is lost).
    DropDaily = 6,
    /// 每日任务: hand in the materials of task `index` from the bag.
    DeliverDaily = 7,
    /// Take 自选奖励 `option` of a finished task (`index` 0 = 杀怪, 1 = 材料).
    PickDailyReward = 8,
    /// 材料收购: hand in one portion of today's material `index`; `option` 1
    /// takes the pet-material reward instead.
    SellMaterial = 9,
}

impl AfkAction {
    /// Unknown wire values are not actions (the decoder rejects them).
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Status),
            1 => Some(Self::SetQuestConfig),
            2 => Some(Self::StartQuest),
            3 => Some(Self::StopQuest),
            4 => Some(Self::SetOffline),
            5 => Some(Self::ChooseDaily),
            6 => Some(Self::DropDaily),
            7 => Some(Self::DeliverDaily),
            8 => Some(Self::PickDailyReward),
            9 => Some(Self::SellMaterial),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum AfkResult {
    #[default]
    None = 0,
    Ok = 1,
    Rejected = 2,
}

impl AfkResult {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Ok,
            2 => Self::Rejected,
            _ => Self::None,
        }
    }
}

/// One 每日委托 row of the status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommissionView {
    pub kind: CommissionKind,
    pub target: String,
    pub map: String,
    pub required: u16,
    pub progress: u16,
    pub accepted: bool,
    pub completed: bool,
    pub reward: String,
}

/// One complete `S2cAfkStatus`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AfkStatus {
    pub result: AfkResult,
    pub message: String,
    /// Manual 循环任务 handed in today and the daily cap (the original
    /// 钟步庭/钟步修 loop; shown by the 活动 hub).
    pub cycle_done_today: u8,
    pub cycle_max: u8,
    pub commission_day: i32,
    pub commissions: Vec<CommissionView>,
    pub offline_enabled: bool,
    pub offline_rate: HourlyRate,
    pub offline_free_left_secs: u32,
    pub offline_extra_available_secs: u32,
    pub offline_percent: u8,
    pub last_report: Option<OfflineReport>,
    /// 每日任务 v2 and 材料收购 (`None` from a server without them).
    pub daily: Option<DailyTasksView>,
}

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    request: &AfkRequest,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let body = p::C2sAfkRequest::create(
        b,
        &p::C2sAfkRequestArgs {
            action: p::AfkAction(request.action as u8),
            offline_enabled: request.offline_enabled,
            index: request.index,
            option: request.option,
            revision: request.revision,
            ..Default::default()
        },
    );
    (p::AnyC2s::C2sAfkRequest, body.as_union_value())
}

/// `C2sAfkRequest` fields. The deprecated 任务挂机 task-group slots
/// (`quest_cycle`, `quest_side`, `quest_commissions`) are neither written
/// nor read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AfkRequest {
    pub action: AfkAction,
    pub offline_enabled: bool,
    /// 每日任务 commands: see [`AfkAction`]. `revision` is the
    /// `DailyTasksView::revision` the command was made for.
    pub index: u8,
    pub option: u8,
    pub revision: u32,
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let request = wrapper
        .msg_as_c2s_afk_request()
        .ok_or_else(|| anyhow!("missing C2sAfkRequest"))?;
    let action = AfkAction::from_u8(request.action().0)
        .ok_or_else(|| anyhow!("unknown afk action {}", request.action().0))?;
    Ok(C2sMsg::AfkRequest {
        request: AfkRequest {
            action,
            offline_enabled: request.offline_enabled(),
            index: request.index(),
            option: request.option(),
            revision: request.revision(),
        },
    })
}

fn item_counts<'a>(
    b: &mut FlatBufferBuilder<'a>,
    items: &[(String, u32)],
) -> WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::AfkItemCount<'a>>>> {
    let rows: Vec<_> = items
        .iter()
        .map(|(name, count)| {
            let name = b.create_string(name);
            p::AfkItemCount::create(
                b,
                &p::AfkItemCountArgs {
                    name: Some(name),
                    count: *count,
                },
            )
        })
        .collect();
    b.create_vector(&rows)
}

/// Size-prefixed `S2cWrapper { S2cAfkStatus }`.
pub fn status_frame(status: &AfkStatus) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(1024);
    let commissions: Vec<_> = status
        .commissions
        .iter()
        .map(|row| {
            let target = b.create_string(&row.target);
            let map = b.create_string(&row.map);
            let reward = b.create_string(&row.reward);
            p::AfkCommission::create(
                &mut b,
                &p::AfkCommissionArgs {
                    kind: row.kind.code(),
                    target: Some(target),
                    map: Some(map),
                    required: row.required,
                    progress: row.progress,
                    accepted: row.accepted,
                    completed: row.completed,
                    reward: Some(reward),
                },
            )
        })
        .collect();
    let commissions = b.create_vector(&commissions);
    let rate_items: Vec<_> = status
        .offline_rate
        .items
        .iter()
        .map(|(name, milli)| {
            let name = b.create_string(name);
            p::AfkItemRate::create(
                &mut b,
                &p::AfkItemRateArgs {
                    name: Some(name),
                    milli_per_hour: *milli,
                },
            )
        })
        .collect();
    let rate_items = b.create_vector(&rate_items);
    let rate = p::AfkRate::create(
        &mut b,
        &p::AfkRateArgs {
            numen_per_hour: status.offline_rate.numen,
            gold_per_hour: status.offline_rate.gold,
            items: Some(rate_items),
            sample_days: status.offline_rate.sample_days,
        },
    );
    let report = status.last_report.as_ref().map(|report| {
        let items = item_counts(&mut b, &report.items);
        p::AfkOfflineReport::create(
            &mut b,
            &p::AfkOfflineReportArgs {
                at_unix_ms: report.at_unix_ms,
                offline_secs: report.offline_secs,
                settled_secs: report.settled_secs,
                free_secs: report.free_secs,
                extra_secs: report.extra_secs,
                numen: report.numen,
                gold: report.gold,
                items: Some(items),
            },
        )
    });
    let daily = status.daily.as_ref().map(|view| daily::encode(&mut b, view));
    let message = b.create_string(&status.message);
    let body = p::S2cAfkStatus::create(
        &mut b,
        &p::S2cAfkStatusArgs {
            result: p::AfkResult(status.result as u8),
            message: Some(message),
            // The deprecated 任务挂机 slots stay unset: an older client reads
            // "not running", no task and an empty log.
            cycle_done_today: status.cycle_done_today,
            cycle_max: status.cycle_max,
            commission_day: status.commission_day,
            commissions: Some(commissions),
            offline_enabled: status.offline_enabled,
            offline_rate: Some(rate),
            offline_free_left_secs: status.offline_free_left_secs,
            offline_extra_available_secs: status.offline_extra_available_secs,
            offline_percent: status.offline_percent,
            last_report: report,
            daily,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAfkStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Decode a size-prefixed `S2cAfkStatus` (tests and tools; clients use their
/// own wire crate). `None` for any other or unverifiable frame.
pub fn decode_status_frame(frame: &[u8]) -> Option<AfkStatus> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let status = wrapper.msg_as_s2c_afk_status()?;
    let text = |value: Option<&str>| value.unwrap_or_default().to_owned();
    let rate = status.offline_rate();
    Some(AfkStatus {
        result: AfkResult::from_u8(status.result().0),
        message: text(status.message()),
        cycle_done_today: status.cycle_done_today(),
        cycle_max: status.cycle_max(),
        commission_day: status.commission_day(),
        commissions: status
            .commissions()
            .map(|rows| {
                rows.iter()
                    .map(|row| CommissionView {
                        kind: CommissionKind::from_code(row.kind()),
                        target: text(row.target()),
                        map: text(row.map()),
                        required: row.required(),
                        progress: row.progress(),
                        accepted: row.accepted(),
                        completed: row.completed(),
                        reward: text(row.reward()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        offline_enabled: status.offline_enabled(),
        offline_rate: HourlyRate {
            numen: rate.map_or(0, |rate| rate.numen_per_hour()),
            gold: rate.map_or(0, |rate| rate.gold_per_hour()),
            items: rate
                .and_then(|rate| rate.items())
                .map(|rows| {
                    rows.iter()
                        .map(|row| (text(row.name()), row.milli_per_hour()))
                        .collect()
                })
                .unwrap_or_default(),
            sample_days: rate.map_or(0, |rate| rate.sample_days()),
        },
        offline_free_left_secs: status.offline_free_left_secs(),
        offline_extra_available_secs: status.offline_extra_available_secs(),
        offline_percent: status.offline_percent(),
        last_report: status.last_report().map(|report| OfflineReport {
            at_unix_ms: report.at_unix_ms(),
            offline_secs: report.offline_secs(),
            settled_secs: report.settled_secs(),
            free_secs: report.free_secs(),
            extra_secs: report.extra_secs(),
            numen: report.numen(),
            gold: report.gold(),
            items: report
                .items()
                .map(|rows| {
                    rows.iter()
                        .map(|row| (text(row.name()), row.count()))
                        .collect()
                })
                .unwrap_or_default(),
        }),
        daily: status.daily().map(daily::decode),
    })
}
