//! Spawn-driven daily procedures of `Task\自动运行\每分钟脚本.txt`.
//!
//! Each method ports one `Proc` of the minute script (line numbers are the
//! shipped `每分钟脚本.txt`). `CheckTime` is inclusive at both endpoints,
//! `GetMapNpc` sets 1 when any NPC with that display name is still listed on
//! the map (hidden, i.e. dead-but-unreaped, entries included), and the `$`
//! guards live in the process-wide variable table shared with death and task
//! scripts.
//!
//! * `ChuXie` (1365-1391): 20:00-20:14 万邪岭 邪灵瘟王 ×1, 邪战将 ×4,
//!   幽冥守将 ×4, 幽冥暗杀者 ×10 under `$除邪`; 20:15-20:20 re-arms it.
//! * `ChuCao` (1266-1276): 16:00-17:00 refill 50 未锄草的田地 in 杭州城.
//! * `FangHuo`/`J`/`K` (1200-1261): 14:00-14:59 50 可疑的放火人 under
//!   `$元宵`; 15:00-15:10 settlement — every 放火人 and 天兵 gone gives each
//!   accepted connection a bound 护国礼包, otherwise a failure broadcast.
//! * `GuaiRen` (1164-1192): 15:00-16:00 refill 50 杭州城怪人; 16:01-16:10
//!   clears `$怪物数量`, `$全民奖励`, `$妖王数目` (the 元旦 death/click
//!   script counters behind the 元旦贺礼 `GiveItemToAll`).
//! * `SongLi` (1149-1159): 17:00-18:00 refill 50 杭州城居民.
//! * `JinZhu`/`cjjz`/`cjls`/`jzls` (1038-1102): 08:00-11:30 alternating
//!   300 小金猪 / 300 灵鼠 waves on the hour and half hour, 12:00 removal.
//! * `NianShou`/`nssg`/`nssg1` (1108-1132): 50 年兽 at 16:00 and 16:30,
//!   removed at 17:00.
//! * `WuXing` (989-1033): 12:00-12:14 / 20:00-20:14 五行山山洞三 五行妖王 ×1,
//!   涅火刀将 ×4, 幂海幻女 ×2 under `$五行`; the "经验双倍" line is only a
//!   broadcast in the source (no multiplier is set anywhere).
//! * `KaoYan` (958-983): 20:00-20:10 300 青牛 under `$青牛刷怪`; 22:00-22:10
//!   removes them.
//! * `WuDuChongWang`/`DWFG` (147-204): 11:00-11:55 / 19:00-19:55 each of
//!   仙霞岭, 天目山, 天台山 without a listed 五毒虫王 gets 5 more while the
//!   shared `$端午放怪` batch counter is below 5; 11:55-12:00 / 19:55-20:00
//!   reset it.
//! * `WuYi` (126-132): 17:00-18:00 荒废的农田 in 杭州城.
//!
//! Deliberate deviations from original bugs:
//!
//! * `WuYi` adds 50 fields and broadcasts every minute with no guard (up to
//!   3050 fields per evening). It is ported as a refill like `ChuCao`/`SongLi`:
//!   50 fields and the broadcast only when none is listed.
//! * `JinZhu` re-runs `cjjz` (delete + 300 new 小金猪 + 50 chests) every
//!   minute in 11:31-11:59; that branch is dropped, so 11:30 is the last wave.
//! * `Main` gates `JinZhu` with `CheckTime("08:00","12:00")` and `NianShou`
//!   with `CheckTime("16:00","17:00")`, so their 12:00-12:01 / 17:00-17:01
//!   removal branches could fire only on a tick landing exactly on 12:00:00 /
//!   17:00:00. The removals run for their whole one-minute window here.
//! * `csdbx` (50 财神的宝箱 per wave) is not spawned. The chest's talk script
//!   `RunTask("\task\活动\财神宝箱.txt")` targets a script that exists only
//!   under the unshipped `Task\活动\删除\` folder, so clicking a chest would
//!   congratulate the player and grant nothing.

use super::{at, between, message, spawns, World};
use crate::task_ir::TaskWorldAction;
use chrono::NaiveTime;

#[cfg(test)]
mod tests;

pub(super) const HANG_ZHOU: &str = "杭州城";
pub(super) const WAN_XIE_MAP: &str = "万邪岭";
pub(super) const WU_XING_MAP: &str = "五行山山洞三";
/// `DWFG` visits the maps in this order.
pub(super) const WU_DU_MAPS: [&str; 3] = ["仙霞岭", "天目山", "天台山"];

const CHU_XIE_VAR: &str = "除邪";
const WU_XING_VAR: &str = "五行";
const KAO_YAN_VAR: &str = "青牛刷怪";
const FANG_HUO_VAR: &str = "元宵";
const WU_DU_VAR: &str = "端午放怪";
/// `GuaiRen` 16:01-16:10 clears these 元旦 counters in this order.
pub(super) const GUAI_REN_COUNTERS: [&str; 3] = [
    xlqy3_shared::tr!("怪物数量"),
    xlqy3_shared::tr!("全民奖励"),
    xlqy3_shared::tr!("妖王数目"),
];

/// `ChuXie` `AddMapNpc` rows.
pub(super) const CHU_XIE_ROWS: &[(&str, u32)] = &[
    ("邪灵瘟王", 1),
    ("邪战将", 4),
    ("幽冥守将", 4),
    ("幽冥暗杀者", 10),
];

/// `WuXing` `AddMapNpc` rows (both windows).
pub(super) const WU_XING_ROWS: &[(&str, u32)] =
    &[("五行妖王", 1), ("涅火刀将", 4), ("幂海幻女", 2)];

/// `K` checks these in order; the first one still listed names the failure.
pub(super) const FANG_HUO_SETTLEMENT: &[(&str, &str)] = &[
    (
        "可疑的放火人",
        "活动结束，因为未赶走所有可疑的放火人，无法获得全服奖励！",
    ),
    (
        "天兵十夫长",
        "活动结束，因为未杀死所有天兵十夫长，无法获得全服奖励！",
    ),
    (
        "天兵百夫长",
        "活动结束，因为未杀死所有天兵百夫长，无法获得全服奖励！",
    ),
    (
        "天兵千夫长",
        "活动结束，因为未杀死所有天兵千夫长，无法获得全服奖励！",
    ),
    (
        "天庭大将",
        "活动结束，因为未杀死所有天庭大将，无法获得全服奖励！",
    ),
];
pub(super) const FANG_HUO_SUCCESS: &str =
    "活动结束，所有的天兵天将已经退去，每人获得护国礼包一份！";
pub(super) const FANG_HUO_REWARD: &str = "护国礼包";

/// `JinZhu` waves kept from the source schedule: (hour, minute, NPC, text).
pub(super) const JIN_ZHU_WAVES: &[(u32, u32, &str, &str)] = &[
    (8, 0, "小金猪", "小金猪出现在杭州城外！"),
    (8, 30, "灵鼠", "灵鼠出现在杭州城外！"),
    (9, 0, "小金猪", "小金猪出现在杭州城外！"),
    (9, 30, "灵鼠", "灵鼠出现在杭州城外！"),
    (10, 0, "小金猪", "小金猪出现在杭州城外！"),
    (10, 30, "灵鼠", "灵鼠出现在杭州城外！"),
    (11, 0, "小金猪", "小金猪出现在杭州城外！"),
    (11, 30, "灵鼠", "灵鼠出现在杭州城外！"),
];

fn delete(map_id: &str, npc_name: &str) -> TaskWorldAction {
    TaskWorldAction::DeleteNpcs {
        map_id: map_id.into(),
        npc_name: npc_name.into(),
    }
}

/// `CheckTime("H:MM","H:MM+1")` for the source one-minute trigger windows.
fn minute_window(time: NaiveTime, hour: u32, minute: u32) -> bool {
    let (end_hour, end_minute) = if minute == 59 {
        (hour + 1, 0)
    } else {
        (hour, minute + 1)
    };
    between(time, at(hour, minute), at(end_hour, end_minute))
}

impl World {
    /// `ChuXie`: first in `Main`, before `QiXingDong`.
    pub(in crate::world) fn run_source_chu_xie_minute(&mut self, time: NaiveTime) {
        if between(time, at(20, 0), at(20, 14)) {
            if self.source_script_var(CHU_XIE_VAR) == 0 {
                self.set_source_script_var(CHU_XIE_VAR, 1);
                let mut actions = spawns(WAN_XIE_MAP, CHU_XIE_ROWS);
                actions.push(message(xlqy3_shared::tr!("邪灵瘟王惊现万邪岭！")));
                actions.push(message(xlqy3_shared::tr!(
                    "20点至22点的万邪岭除邪活动开始了！"
                )));
                self.publish_task_world_actions(actions);
            }
            return;
        }
        if between(time, at(20, 15), at(20, 20)) && self.source_script_var(CHU_XIE_VAR) == 1 {
            self.set_source_script_var(CHU_XIE_VAR, 0);
        }
    }

    /// `ChuCao`, `FangHuo`, `GuaiRen`, `SongLi`, `JinZhu`, `NianShou`,
    /// `WuXing`, `KaoYan`: the `Main` calls between `QiXingDong` and the
    /// Sunday `HouYi`/`GongCheng` block, in source order.
    /// Test fixture: the group as one call (production dispatches each
    /// procedure through the event calendar, `events.rs`).
    #[cfg(test)]
    pub(in crate::world) fn run_source_town_activity_minute(&mut self, time: NaiveTime) {
        self.run_source_refill(
            time,
            (16, 0),
            (17, 0),
            "未锄草的田地",
            "杭州城外有未锄草的田地，大家带上寻宝锄快去帮忙锄草吧！",
        );
        self.run_source_fang_huo_minute(time);
        self.run_source_guai_ren_minute(time);
        self.run_source_refill(
            time,
            (17, 0),
            (18, 0),
            "杭州城居民",
            "杭州城外来了很多居民，快找天女要圣诞节礼盒送给他！",
        );
        self.run_source_jin_zhu_minute(time);
        self.run_source_nian_shou_minute(time);
        self.run_source_wu_xing_minute(time);
        if between(time, at(20, 0), at(22, 30)) {
            self.run_source_kao_yan_minute(time);
        }
    }

    /// `WuDuChongWang` and `WuYi`: the last two `Main` calls.
    /// Test fixture: the group as one call (production dispatches each
    /// procedure through the event calendar, `events.rs`).
    #[cfg(test)]
    pub(in crate::world) fn run_source_trailing_activity_minute(&mut self, time: NaiveTime) {
        self.run_source_wu_du_minute(time);
        // WuYi, refilled instead of the source's unguarded per-minute add.
        self.run_source_refill(
            time,
            (17, 0),
            (18, 0),
            "荒废的农田",
            "农田保卫战现在开始了,大量的农田等着你来保护！",
        );
    }

    /// `ChuCao` alone (event calendar dispatch).
    pub(super) fn run_source_chu_cao_minute(&mut self, time: NaiveTime) {
        self.run_source_refill(
            time,
            (16, 0),
            (17, 0),
            "未锄草的田地",
            xlqy3_shared::tr!("杭州城外有未锄草的田地，大家带上寻宝锄快去帮忙锄草吧！"),
        );
    }

    /// `SongLi` alone (event calendar dispatch).
    pub(super) fn run_source_song_li_minute(&mut self, time: NaiveTime) {
        self.run_source_refill(
            time,
            (17, 0),
            (18, 0),
            "杭州城居民",
            xlqy3_shared::tr!("杭州城外来了很多居民，快找天女要圣诞节礼盒送给他！"),
        );
    }

    /// `WuYi` alone (event calendar dispatch), refilled like `ChuCao`.
    pub(super) fn run_source_wu_yi_minute(&mut self, time: NaiveTime) {
        self.run_source_refill(
            time,
            (17, 0),
            (18, 0),
            "荒废的农田",
            xlqy3_shared::tr!("农田保卫战现在开始了,大量的农田等着你来保护！"),
        );
    }

    /// The `ChuCao`/`SongLi`/`GuaiRen` shape: inside the window, when
    /// `GetMapNpc("杭州城", name)` is 0, broadcast and add 50.
    fn run_source_refill(
        &mut self,
        time: NaiveTime,
        start: (u32, u32),
        end: (u32, u32),
        npc_name: &str,
        text: &str,
    ) {
        if between(time, start, end) && !self.source_map_lists_npc(HANG_ZHOU, npc_name) {
            let mut actions = vec![message(text)];
            actions.extend(spawns(HANG_ZHOU, &[(npc_name, 50)]));
            self.publish_task_world_actions(actions);
        }
    }

    pub(super) fn run_source_fang_huo_minute(&mut self, time: NaiveTime) {
        // J
        if between(time, at(14, 0), at(14, 59)) && self.source_script_var(FANG_HUO_VAR) == 0 {
            self.set_source_script_var(FANG_HUO_VAR, 1);
            let mut actions = vec![message(xlqy3_shared::tr!(
                "杭州城来了大量可疑的放火人，快带上天女送的天眼灵符辨别!"
            ))];
            actions.extend(spawns(HANG_ZHOU, &[("可疑的放火人", 50)]));
            self.publish_task_world_actions(actions);
        }
        // K
        if between(time, at(15, 0), at(15, 10)) && self.source_script_var(FANG_HUO_VAR) == 1 {
            self.set_source_script_var(FANG_HUO_VAR, 0);
            if let Some((_, failure)) = FANG_HUO_SETTLEMENT
                .iter()
                .find(|(npc_name, _)| self.source_map_lists_npc(HANG_ZHOU, npc_name))
            {
                self.publish_task_world_actions(vec![message(failure)]);
                return;
            }
            self.publish_task_world_actions(vec![message(FANG_HUO_SUCCESS)]);
            tracing::info!(
                category = "元宵活动",
                detail = "全服在线玩家每人获得护国礼包一份！",
                "source minute-script log"
            );
            self.give_source_item_to_all(FANG_HUO_REWARD, 1, true);
        }
    }

    pub(super) fn run_source_guai_ren_minute(&mut self, time: NaiveTime) {
        if between(time, at(15, 0), at(16, 0)) {
            if !self.source_map_lists_npc(HANG_ZHOU, "杭州城怪人") {
                let mut actions = vec![message(xlqy3_shared::tr!(
                    "杭州城出现大批乔装的鬼王兵团，大家快去找啊！"
                ))];
                actions.extend(spawns(HANG_ZHOU, &[("杭州城怪人", 50)]));
                self.publish_task_world_actions(actions);
            }
            return;
        }
        if between(time, at(16, 1), at(16, 10)) {
            for name in GUAI_REN_COUNTERS {
                if self.source_script_var(name) != 0 {
                    self.set_source_script_var(name, 0);
                }
            }
        }
    }

    pub(super) fn run_source_jin_zhu_minute(&mut self, time: NaiveTime) {
        if between(time, at(8, 0), at(12, 0)) {
            for (hour, minute, npc_name, text) in JIN_ZHU_WAVES {
                if minute_window(time, *hour, *minute) {
                    let mut actions = vec![delete(HANG_ZHOU, npc_name)];
                    actions.extend(spawns(HANG_ZHOU, &[(npc_name, 300)]));
                    actions.push(message(text));
                    self.publish_task_world_actions(actions);
                }
            }
        }
        // jzls, run for its whole minute (see the module notes).
        if minute_window(time, 12, 0) {
            self.publish_task_world_actions(vec![
                delete(HANG_ZHOU, "灵鼠"),
                delete(HANG_ZHOU, "小金猪"),
            ]);
        }
    }

    pub(super) fn run_source_nian_shou_minute(&mut self, time: NaiveTime) {
        if between(time, at(16, 0), at(17, 0)) {
            for minute in [0, 30] {
                if minute_window(time, 16, minute) {
                    let mut actions = vec![delete(HANG_ZHOU, "年兽")];
                    actions.extend(spawns(HANG_ZHOU, &[("年兽", 50)]));
                    actions.push(message(xlqy3_shared::tr!("年兽出现在杭州城外！")));
                    self.publish_task_world_actions(actions);
                }
            }
        }
        // nssg1, run for its whole minute (see the module notes).
        if minute_window(time, 17, 0) {
            self.publish_task_world_actions(vec![delete(HANG_ZHOU, "年兽")]);
        }
    }

    pub(super) fn run_source_wu_xing_minute(&mut self, time: NaiveTime) {
        for hour in [12, 20] {
            if between(time, at(hour, 0), at(hour, 14)) {
                if self.source_script_var(WU_XING_VAR) == 0 {
                    self.set_source_script_var(WU_XING_VAR, 1);
                    let mut actions = spawns(WU_XING_MAP, WU_XING_ROWS);
                    actions.push(message(xlqy3_shared::tr!("五行妖王惊现五行山山洞三层！")));
                    actions.push(message(&xlqy3_shared::tr!(
                        "{hour}点至{}点的五行山山洞三层经验双倍时间开始了！",
                        hour + 1
                    )));
                    self.publish_task_world_actions(actions);
                }
                return;
            }
            if between(time, at(hour, 15), at(hour, 20)) {
                if self.source_script_var(WU_XING_VAR) == 1 {
                    self.set_source_script_var(WU_XING_VAR, 0);
                }
                return;
            }
        }
    }

    pub(super) fn run_source_kao_yan_minute(&mut self, time: NaiveTime) {
        if between(time, at(20, 0), at(20, 10)) {
            if self.source_script_var(KAO_YAN_VAR) == 1 {
                return;
            }
            self.set_source_script_var(KAO_YAN_VAR, 1);
            let mut actions = vec![message(xlqy3_shared::tr!(
                "神魔大考验已经开始了，请大家到杭州城附近寻找青牛接受考验！"
            ))];
            actions.extend(spawns(HANG_ZHOU, &[("青牛", 300)]));
            self.publish_task_world_actions(actions);
            return;
        }
        if between(time, at(22, 0), at(22, 10)) {
            if self.source_script_var(KAO_YAN_VAR) == 0 {
                return;
            }
            self.set_source_script_var(KAO_YAN_VAR, 0);
            self.publish_task_world_actions(vec![
                message(xlqy3_shared::tr!(
                    "神魔大考验已经结束了，没有杀完牛精的玩家在结束后杀死仍能获得奖励！"
                )),
                delete(HANG_ZHOU, "青牛"),
            ]);
        }
    }

    pub(super) fn run_source_wu_du_minute(&mut self, time: NaiveTime) {
        for (start, reset_end) in [(11, 12), (19, 20)] {
            if between(time, at(start, 0), at(start, 55)) {
                self.run_source_wu_du_batches();
                return;
            }
            if between(time, at(start, 55), at(reset_end, 0)) {
                if self.source_script_var(WU_DU_VAR) != 0 {
                    self.set_source_script_var(WU_DU_VAR, 0);
                }
                return;
            }
        }
    }

    /// `DWFG`: one shared batch counter across the three maps.
    fn run_source_wu_du_batches(&mut self) {
        for map_id in WU_DU_MAPS {
            if self.source_map_lists_npc(map_id, "五毒虫王") {
                continue;
            }
            let batches = self.source_script_var(WU_DU_VAR);
            if batches >= 5 {
                continue;
            }
            self.set_source_script_var(WU_DU_VAR, batches + 1);
            let mut actions = spawns(map_id, &[("五毒虫王", 5)]);
            actions.push(message(
                &xlqy3_shared::tr!(fmt "五毒虫王正在{map_id}残害人畜！"),
            ));
            self.publish_task_world_actions(actions);
        }
    }

    /// `TMainForm::GiveItemToAll` from a player-less script: every admitted
    /// link's character receives the item through its own authenticated
    /// session, the same delivery death-script `GiveItemToAll` uses for
    /// non-killer recipients. Returns the number of recipients queued.
    pub(super) fn give_source_item_to_all(
        &mut self,
        name: &str,
        quantity: u16,
        bound: bool,
    ) -> usize {
        if self.data.items.definition(name).is_none() {
            tracing::warn!(item = %name, "source GiveItemToAll references an unknown item");
            return 0;
        }
        let item = crate::death_scripts::SourceScriptItem {
            name: name.into(),
            quantity,
            bound,
            ib_flag: 0,
            expires_after_days: 0,
        };
        let recipients = self.source_connection_snapshot().players;
        let mut sent = 0;
        for player in recipients {
            let Some(sender) = self.mailboxes.combat.address(&player.name) else {
                continue;
            };
            let reward = crate::world::CombatReward {
                target_player: player.name.clone(),
                map_id: player.map.clone(),
                npc_name: String::new(),
                pet_exp_calls: Vec::new(),
                exp: 0,
                numen: 0,
                favor: 0,
                honor: 0,
                kill_credit: false,
                fetch_on_kill: false,
                script_operations: vec![crate::death_scripts::SourcePlayerOperation::GiveItem(
                    item.clone(),
                )],
                script_messages: Vec::new(),
                message: String::new(),
            };
            if sender
                .send(crate::world::CombatSessionEvent::Reward(reward))
                .is_ok()
            {
                sent += 1;
            }
        }
        sent
    }
}
