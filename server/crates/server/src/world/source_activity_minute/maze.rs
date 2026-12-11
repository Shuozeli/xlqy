//! `Task\自动运行\每分钟脚本.txt` `MiGong` / `mgsg`: the Sunday 黄鹤楼地宫.
//!
//! `Main` calls `MiGong` after `GongCheng` when `DayOfWeek($week)` is above 6
//! (Sunday) and `CheckTime("9:55","16:07")`. The procedure:
//!
//! * 9:55-16:00: while the global `$迷宫走法` is 0, `Random($r,3)` picks the
//!   route of the day (1 天缘日, 2 地福日, 3 人和日) and announces it. Every
//!   maze trap (`Trap\华中\江陵府\<room>\*.txt` -> `Task\活动\迷宫活动.txt`
//!   `mgcs`) branches on this value; at 0 every door falls through;
//! * 9:59-10:00 one-minute warning (returns), 10:00-10:01 opening broadcast;
//! * 10:00-10:05 `LoadMap` of the 18 maze floors guarded by `$加载地图` (the
//!   remake keeps every source map resident, so only the flag is kept), then
//!   the first `mgsg` wave guarded by `$迷宫刷怪`;
//! * 12:00-12:05 and 14:00-14:05: the second and third `mgsg` waves;
//! * 15:57-15:58 / 15:59-16:00 closing broadcasts;
//! * 16:00-16:05: `$迷宫排名`, `$迷宫出怪`, `$迷宫刷怪`, `$迷宫走法` reset.
//!
//! `mgsg` places 红衣鬼魅 at the same five fixed points of each of the
//! sixteen 八卦 rooms (80 per wave) and announces it. All flags live in the
//! process-wide `GmScript->m_VarList`, the table the task VM loads for every
//! server script, so the trap router reads the route set here.

use super::{between, message, World};
use crate::death_scripts::{SourceSpawnIntent, SourceSpawnLocation};
use crate::task_ir::TaskWorldAction;
use chrono::Datelike;
use rand::Rng;

#[cfg(test)]
mod tests;

pub(super) const ROUTE_VAR: &str = "迷宫走法";
pub(super) const WAVE_VAR: &str = "迷宫刷怪";
pub(super) const MAPS_LOADED_VAR: &str = "加载地图";
const RANKING_VAR: &str = "迷宫排名";
const BOSS_VAR: &str = "迷宫出怪";

pub(super) const WAVE_NPC: &str = "红衣鬼魅";

/// `mgsg` room order (天乾 .. 天离, then 地兑 .. 地巽).
pub(super) const WAVE_ROOMS: [&str; 16] = [
    "天乾", "天坤", "天震", "天巽", "天兑", "天艮", "天坎", "天离", "地兑", "地艮", "地坎", "地离",
    "地乾", "地坤", "地震", "地巽",
];

/// `mgsg` `AddMapNpcPos` coordinates, identical in every room.
pub(super) const WAVE_POINTS: [(u16, u16); 5] = [
    (1648, 758),
    (2095, 768),
    (1671, 1028),
    (2099, 1023),
    (1886, 888),
];

const ROUTE_ANNOUNCEMENTS: [&str; 3] = [
    xlqy3_shared::tr!("今天是天缘日！"),
    xlqy3_shared::tr!("今天是地福日！"),
    xlqy3_shared::tr!("今天是人和日！"),
];

impl World {
    /// `Main`'s Sunday gate plus `MiGong`.
    pub(crate) fn run_source_maze_minute(&mut self, now: chrono::DateTime<chrono::Local>) {
        self.run_source_maze_minute_with(now, &mut rand::thread_rng());
    }

    pub(super) fn run_source_maze_minute_with(
        &mut self,
        now: chrono::DateTime<chrono::Local>,
        rng: &mut impl Rng,
    ) {
        if now.weekday().number_from_monday() <= 6 {
            return;
        }
        let time = now.time();
        if !between(time, (9, 55), (16, 7)) {
            return;
        }

        if between(time, (9, 55), (16, 0)) && self.source_script_var(ROUTE_VAR) == 0 {
            let route = rng.gen_range(1..=3);
            self.set_source_script_var(ROUTE_VAR, route);
            self.publish_task_world_actions(vec![message(
                ROUTE_ANNOUNCEMENTS[usize::try_from(route - 1).expect("route is 1..=3")],
            )]);
        }
        if between(time, (9, 59), (10, 0)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "黄鹤楼地宫活动还有1分钟就开始啦！"
            ))]);
            return;
        }
        if between(time, (10, 0), (10, 1)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "黄鹤楼地宫活动开始！快去杭州城找詹天师参加活动吧！"
            ))]);
        }
        if between(time, (10, 0), (10, 5)) {
            if self.source_script_var(MAPS_LOADED_VAR) == 0 {
                self.set_source_script_var(MAPS_LOADED_VAR, 1);
            }
            self.run_source_maze_wave(0, 1);
            return;
        }
        if between(time, (12, 0), (12, 5)) {
            self.run_source_maze_wave(1, 2);
            return;
        }
        if between(time, (14, 0), (14, 5)) {
            self.run_source_maze_wave(2, 3);
            return;
        }
        if between(time, (15, 57), (15, 58)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "黄鹤楼地宫活动还有1分钟就结束啦！"
            ))]);
            return;
        }
        if between(time, (15, 59), (16, 0)) {
            self.publish_task_world_actions(vec![message(xlqy3_shared::tr!(
                "今天的黄鹤楼地宫活动已经结束！"
            ))]);
            return;
        }
        if between(time, (16, 0), (16, 5)) {
            for name in [RANKING_VAR, BOSS_VAR, WAVE_VAR, ROUTE_VAR] {
                if self.source_script_var(name) != 0 {
                    self.set_source_script_var(name, 0);
                }
            }
        }
    }

    /// `If($迷宫刷怪 == expected) Call mgsg; Let $迷宫刷怪 = next`.
    fn run_source_maze_wave(&mut self, expected: i32, next: i32) {
        if self.source_script_var(WAVE_VAR) != expected {
            return;
        }
        let mut actions = Vec::with_capacity(WAVE_ROOMS.len() * WAVE_POINTS.len() + 1);
        for room in WAVE_ROOMS {
            actions.extend(WAVE_POINTS.iter().map(|&(x, y)| {
                TaskWorldAction::Spawn(SourceSpawnIntent {
                    npc_name: WAVE_NPC.into(),
                    count: 1,
                    location: SourceSpawnLocation::FixedMap {
                        map_id: room.into(),
                        x,
                        y,
                    },
                })
            }));
        }
        actions.push(message(xlqy3_shared::tr!("黄鹤楼地宫出现大量红衣鬼魅！")));
        self.publish_task_world_actions(actions);
        self.set_source_script_var(WAVE_VAR, next);
    }
}
