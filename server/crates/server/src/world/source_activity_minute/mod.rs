//! Selected `Task\自动运行\每分钟脚本.txt` treasure-cave activity procedures.
//!
//! The Windows server's `OnTimerEvent` runs the minute script every 60 uptime
//! seconds. Its `QiXingDong`, `SLHJ`, `HuaYu2` and `NewShen` procedures are the
//! only source of the activity bosses whose death scripts grant 神器碎片,
//! 70级神器碎片, 试炼石 and the treasure keys:
//!
//! * `QiXingDong` (13:00/20:00): `LoadNpc("七星洞二层")`, then 九幽魔君 ×2 and
//!   双斧魔将 ×2, guarded by the global `$七星洞活动`;
//! * `SLHJ` (12:00/20:00): 远古神兽 ×1 and 守护兽 ×2 in 试炼幻境, guarded by
//!   `$试炼`;
//! * `HuaYu2` (20:00): `LoadNpc("花雨洞二层")` plus the sixteen-row boss list,
//!   guarded by `$神器活动`; 22:00 `FreeNpc` closes it;
//! * `NewShen` (13:00): when no 骷髅战将 is listed, `FreeNpc` and the
//!   eight-row 骷髅战将 list; 14:00 `FreeNpc` closes it.
//!
//! The guards are integer text in the process-wide `GmScript->m_VarList`, the
//! same table death scripts use. `CheckTime` is inclusive at both minute
//! endpoints, so every procedure keeps the source early `Return` order.

use super::{source_time_between, World};
use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
use crate::task_ir::TaskWorldAction;
use chrono::NaiveTime;

mod always_open;
mod daily_events;
mod events;
mod maze;
#[cfg(test)]
mod tests;

pub(super) const QI_XING_MAP: &str = "七星洞二层";
pub(super) const TRIAL_MAP: &str = "试炼幻境";
pub(super) const HUA_YU_MAP: &str = "花雨洞二层";

const QI_XING_VAR: &str = "七星洞活动";
const TRIAL_VAR: &str = "试炼";
const ARTIFACT_VAR: &str = "神器活动";

/// `QiXingDong` `AddMapNpc` rows after `LoadNpc("七星洞二层")`.
pub(super) const QI_XING_BOSSES: &[(&str, u32)] = &[("九幽魔君", 2), ("双斧魔将", 2)];

/// `SLHJ` `AddMapNpc` rows.
pub(super) const TRIAL_BOSSES: &[(&str, u32)] = &[("远古神兽", 1), ("守护兽", 2)];

/// `HuaYu2` 20:00 `AddMapNpc` rows after `LoadNpc("花雨洞二层")`.
pub(super) const HUA_YU_EVENING_BOSSES: &[(&str, u32)] = &[
    ("幽冥鬼狐", 3),
    ("怒斩金将", 3),
    ("万年树妖", 2),
    ("血刀魔卫", 1),
    ("血狼魔王", 1),
    ("九尾冥狐", 1),
    ("罗刹鬼", 1),
    ("幽冥象魔", 2),
    ("巨斧熊魔", 2),
    ("荆刺猪王", 3),
    ("大力羊魔", 3),
    ("铁翼寒鹰", 4),
    ("异域修罗", 1),
    ("冥界夜叉", 2),
    ("赤角仙", 1),
    ("幽冥鬼王", 1),
];

/// `NewShen` 13:00 `AddMapNpc` rows after `FreeNpc("花雨洞二层")`.
pub(super) const HUA_YU_NOON_BOSSES: &[(&str, u32)] = &[
    ("幽冥鬼狐", 3),
    ("怒斩金将", 3),
    ("万年树妖", 1),
    ("异域修罗", 1),
    ("冥界夜叉", 2),
    ("幽冥鹰王", 20),
    ("骷髅战将", 100),
    ("赤角仙", 1),
];

/// Rows of the timed events that are mobs, not bosses (花雨洞 noon fillers).
const HUA_YU_MOBS: [&str; 2] = ["骷髅战将", "幽冥鹰王"];

/// Monsters a timed event spawns (directly or by a revealed/clicked NPC)
/// outside the boss tables: 金猪/灵鼠, 年兽, 青牛 and its 牛精, 五毒虫王,
/// 放火 天兵, 怪人 reveals, 攻城, 黄鹤楼地宫 鬼魅.
const EVENT_MOBS: [&str; 22] = [
    "小金猪",
    "灵鼠",
    "年兽",
    "青牛",
    "石牛精",
    "铁牛精",
    "铜牛精",
    "银牛精",
    "金牛精",
    "五毒虫王",
    "天兵十夫长",
    "天兵百夫长",
    "天兵千夫长",
    "天庭大将",
    "鬼王近卫",
    "异域修罗分身",
    "鬼兵头目",
    "鬼兵精锐",
    "幽冥鬼王分身",
    "鬼王援兵",
    maze::WAVE_NPC,
    "深渊鬼魅",
];

/// 活跃度 class of a killed NPC (rewards core, design §3.3): a world boss of
/// 七星洞, 试炼, 花雨洞, 五行 or 万邪岭, or any other timed-event monster.
pub(crate) fn welfare_kill_class(npc_name: &str) -> Option<crate::rewards::KillClass> {
    use crate::rewards::KillClass;
    let in_rows = |rows: &[(&str, u32)]| rows.iter().any(|(name, _)| *name == npc_name);
    let boss = in_rows(QI_XING_BOSSES)
        || in_rows(TRIAL_BOSSES)
        || ((in_rows(HUA_YU_EVENING_BOSSES) || in_rows(HUA_YU_NOON_BOSSES))
            && !HUA_YU_MOBS.contains(&npc_name))
        || npc_name == daily_events::WU_XING_ROWS[0].0
        || npc_name == daily_events::CHU_XIE_ROWS[0].0;
    if boss {
        return Some(KillClass::Boss);
    }
    let event = in_rows(daily_events::WU_XING_ROWS)
        || in_rows(daily_events::CHU_XIE_ROWS)
        || in_rows(HUA_YU_NOON_BOSSES)
        || EVENT_MOBS.contains(&npc_name);
    event.then_some(KillClass::Event)
}

fn at(hour: u32, minute: u32) -> (u32, u32) {
    (hour, minute)
}

fn between(time: NaiveTime, start: (u32, u32), end: (u32, u32)) -> bool {
    source_time_between(time, start.0, start.1, end.0, end.1)
}

fn message(text: &str) -> TaskWorldAction {
    TaskWorldAction::WorldMessage { text: text.into() }
}

fn spawns(map_id: &str, rows: &[(&str, u32)]) -> Vec<TaskWorldAction> {
    rows.iter()
        .map(|(npc_name, count)| {
            TaskWorldAction::Spawn(SourceSpawnIntent {
                npc_name: (*npc_name).into(),
                count: *count,
                location: SourceSpawnLocation::RandomMap {
                    map_id: map_id.into(),
                },
            })
        })
        .collect()
}

fn reset(map_id: &str, reload: bool) -> TaskWorldAction {
    TaskWorldAction::ResetMapNpcs {
        query: map_id.into(),
        reload,
    }
}

impl World {
    fn source_script_var(&self, name: &str) -> i32 {
        self.source_death_scripts
            .source_variables()
            .get(name)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0)
    }

    fn set_source_script_var(&mut self, name: &str, value: i32) {
        self.source_death_scripts
            .source_variables_mut()
            .insert(name.into(), value.to_string());
    }

    /// Source `GetMapNpc`: one when any listed NPC has this display name.
    fn source_map_lists_npc(&self, map_id: &str, npc_name: &str) -> bool {
        self.maps
            .get(map_id)
            .is_some_and(|map| map.npcs.iter().any(|npc| npc.template.name == npc_name))
    }

    pub(in crate::world) fn run_source_qixingdong_minute(&mut self, time: NaiveTime) {
        // Main calls QiXingDong before GongCheng; the caller keeps that order.
        for (hour, activity) in [
            (12, xlqy3_shared::tr!("今天13点的七星洞二层活动")),
            (19, xlqy3_shared::tr!("今天20点的七星洞二层活动")),
        ] {
            let start = hour + 1;
            let end = start + if hour == 12 { 1 } else { 2 };
            if between(time, at(hour, 59), at(start, 0)) {
                self.publish_task_world_actions(vec![message(&xlqy3_shared::tr!(
                    fmt "{activity}还有1分钟就要开始了！"
                ))]);
                return;
            }
            if between(time, at(start, 0), at(start, 5)) {
                if self.source_script_var(QI_XING_VAR) == 0 {
                    let mut actions = vec![reset(QI_XING_MAP, true)];
                    self.set_source_script_var(QI_XING_VAR, 1);
                    actions.extend(spawns(QI_XING_MAP, QI_XING_BOSSES));
                    actions.push(message(&xlqy3_shared::tr!(fmt "{activity}已经开始了！")));
                    self.publish_task_world_actions(actions);
                }
                return;
            }
            if between(time, at(end - 1, 59), at(end, 0)) {
                self.publish_task_world_actions(vec![message(&xlqy3_shared::tr!(
                    fmt "{activity}还有1分钟就要结束了！"
                ))]);
                return;
            }
            if between(time, at(end, 0), at(end, 5)) {
                if self.source_script_var(QI_XING_VAR) == 1 {
                    self.set_source_script_var(QI_XING_VAR, 0);
                    self.publish_task_world_actions(vec![message(&xlqy3_shared::tr!(
                        fmt "{activity}已经结束了！"
                    ))]);
                }
                return;
            }
        }
    }

    pub(super) fn run_source_trial_minute(&mut self, time: NaiveTime) {
        for (hour, announcement) in [
            (
                20,
                xlqy3_shared::tr!("20点至21点的试炼幻境经验双倍时间开始了！"),
            ),
            (
                12,
                xlqy3_shared::tr!("12点至13点的试炼幻境经验双倍时间开始了！"),
            ),
        ] {
            if between(time, at(hour, 0), at(hour, 5)) {
                if self.source_script_var(TRIAL_VAR) == 0 {
                    self.set_source_script_var(TRIAL_VAR, 1);
                    let mut actions = spawns(TRIAL_MAP, TRIAL_BOSSES);
                    actions.push(message(xlqy3_shared::tr!("远古神兽惊现试炼幻境！")));
                    actions.push(message(announcement));
                    self.publish_task_world_actions(actions);
                }
                return;
            }
            if between(time, at(hour, 10), at(hour, 15)) {
                if self.source_script_var(TRIAL_VAR) == 1 {
                    self.set_source_script_var(TRIAL_VAR, 0);
                }
                return;
            }
        }
    }

    pub(super) fn run_source_hua_yu_evening_minute(&mut self, time: NaiveTime) {
        if between(time, at(19, 59), at(20, 0)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "今天20点的神器活动还有1分钟就要开始了！"
            ))]);
            return;
        }
        if between(time, at(20, 0), at(20, 10)) {
            if self.source_script_var(ARTIFACT_VAR) == 0 {
                self.set_source_script_var(ARTIFACT_VAR, 1);
                let mut actions = vec![reset(HUA_YU_MAP, true)];
                actions.extend(spawns(HUA_YU_MAP, HUA_YU_EVENING_BOSSES));
                actions.push(message(xlqy3_shared::tr!("今天20点的神器活动已经开始了！")));
                self.publish_task_world_actions(actions);
            }
            return;
        }
        if between(time, at(21, 59), at(22, 0)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "今天20点的神器活动还有1分钟就要结束了！"
            ))]);
            return;
        }
        if between(time, at(22, 0), at(22, 10)) && self.source_script_var(ARTIFACT_VAR) == 1 {
            self.set_source_script_var(ARTIFACT_VAR, 0);
            self.publish_task_world_actions(vec![
                reset(HUA_YU_MAP, false),
                message(xlqy3_shared::tr!("今天20点的神器活动已经结束了！")),
            ]);
        }
    }

    pub(super) fn run_source_hua_yu_noon_minute(&mut self, time: NaiveTime) {
        if between(time, at(12, 59), at(13, 0)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "今天13点的神器活动还有1分钟就要开始了！"
            ))]);
            return;
        }
        if between(time, at(13, 0), at(13, 5)) {
            if !self.source_map_lists_npc(HUA_YU_MAP, "骷髅战将") {
                let mut actions = vec![reset(HUA_YU_MAP, false)];
                actions.extend(spawns(HUA_YU_MAP, HUA_YU_NOON_BOSSES));
                actions.push(message(xlqy3_shared::tr!("今天13点的神器活动已经开始了！")));
                self.publish_task_world_actions(actions);
            }
            return;
        }
        if between(time, at(13, 59), at(14, 0)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "今天13点的神器活动还有1分钟就要结束了！"
            ))]);
            return;
        }
        if between(time, at(14, 0), at(14, 5)) && self.source_map_lists_npc(HUA_YU_MAP, "骷髅战将")
        {
            self.publish_task_world_actions(vec![
                reset(HUA_YU_MAP, false),
                message(xlqy3_shared::tr!("今天13点的神器活动已经结束了！")),
            ]);
        }
    }
}
