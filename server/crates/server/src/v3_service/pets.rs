use super::*;
use crate::items::ItemCatalogue;
use crate::pet_mount::{MOUNT_KIND, PET_KIND};

/// What a mythic pet does for its owner, in words.
fn passive_note(name: &str, cfg: &xlqy3_shared::v3::config::PetsGachaConfig) -> String {
    let Some(p) = active_mythic_passive(name, cfg) else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    if p.boss_damage_pct > 0 {
        parts.push(xlqy3_shared::tr!("Boss伤害+{}%", p.boss_damage_pct));
    }
    if p.guaranteed_crit_every_n_hits > 0 {
        parts.push(xlqy3_shared::tr!(
            "每{}击必暴",
            p.guaranteed_crit_every_n_hits
        ));
    }
    if p.lifesteal_pct > 0 {
        parts.push(xlqy3_shared::tr!("吸血+{}%", p.lifesteal_pct));
    }
    if p.damage_reduce_pct > 0 {
        parts.push(xlqy3_shared::tr!("减伤+{}%", p.damage_reduce_pct));
    }
    if p.wuxing_atk_pct > 0 {
        parts.push(xlqy3_shared::tr!("五行攻+{}%", p.wuxing_atk_pct));
    }
    if p.cleave_proc_chance > 0.0 {
        let chance = (p.cleave_proc_chance * 100.0).round() as i32;
        parts.push(xlqy3_shared::tr!(
            "{}%溅射{}%伤害",
            chance,
            p.cleave_damage_pct
        ));
    }
    if p.cheat_death_heal_pct > 0 {
        parts.push(xlqy3_shared::tr!(
            "致命伤害时回复{}%气血并无敌{}秒（间隔{}秒）",
            p.cheat_death_heal_pct,
            p.cheat_death_invuln_secs,
            p.cheat_death_cd_secs
        ));
    }
    if p.cooldown_reduce_pct > 0 {
        parts.push(xlqy3_shared::tr!("技能冷却-{}%", p.cooldown_reduce_pct));
    }
    if p.mp_regen_pct_per_sec > 0 {
        parts.push(xlqy3_shared::tr!("每秒回蓝{}%", p.mp_regen_pct_per_sec));
    }
    if p.move_speed_pct > 0 {
        parts.push(xlqy3_shared::tr!("移速+{}%", p.move_speed_pct));
    }
    if p.kill_money_bonus_pct > 0 {
        parts.push(xlqy3_shared::tr!("刷怪钱+{}%", p.kill_money_bonus_pct));
    }
    if p.recycle_money_bonus_pct > 0 {
        parts.push(xlqy3_shared::tr!("回收钱+{}%", p.recycle_money_bonus_pct));
    }
    if p.equip_drop_bonus_pct > 0 {
        parts.push(xlqy3_shared::tr!("爆率+{}%", p.equip_drop_bonus_pct));
    }
    if p.all_stats_pct > 0 {
        parts.push(xlqy3_shared::tr!("全属性+{}%", p.all_stats_pct));
    }
    if p.pity_step_speedup_pct > 0 {
        parts.push(xlqy3_shared::tr!("保底加速+{}%", p.pity_step_speedup_pct));
    }
    if parts.is_empty() {
        return String::new();
    }
    xlqy3_shared::tr!("（神兽被动：{}）", parts.join(" · "))
}

pub(super) fn refusal(code: &str) -> &'static str {
    match code {
        "level-requirement" => xlqy3_shared::tr!("等级不足，还不能使用"),
        "sex-requirement" | "profession-requirement" => {
            xlqy3_shared::tr!("性别或门派不符，不能使用")
        }
        "strength-requirement"
        | "celerity-requirement"
        | "body-requirement"
        | "soul-requirement" => xlqy3_shared::tr!("属性点不足，还不能使用"),
        "mount-change-while-mounted" => xlqy3_shared::tr!("请下坐骑后再更换坐骑"),
        "formal-wear-requires-stand" => xlqy3_shared::tr!("只有在站立状态下才能穿礼服"),
        "invalid-source-item" => xlqy3_shared::tr!("物品数据无效"),
        "invalid-inventory-geometry" => xlqy3_shared::tr!("物品栏数据异常"),
        _ => xlqy3_shared::tr!("现在不能更换"),
    }
}

impl V3RuntimeService {
    /// 出战 of a pet or mount that is still in 3.0's own bag, because the
    /// ordinary one had no room (`hand_over`): it takes a place there and is
    /// put on by the ordinary rules, so what was worn before goes back into
    /// that place whole.
    pub fn handle_summon_v3_pet(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        item_uid: u64,
        name_hint: &str,
    ) -> (V3StateWire, bool) {
        self.ensure_player_record(player);
        let done = self.summon(player, catalogue, now_ms, item_uid, name_hint);
        let changed = done.is_ok();
        let (Ok(message) | Err(message)) = done;
        let _ = self.sync_player_titles(player, now_ms);
        (
            self.build_wire_summary(player, now_ms, changed, message),
            changed,
        )
    }

    fn summon(
        &mut self,
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        now_ms: u64,
        item_uid: u64,
        name_hint: &str,
    ) -> Result<String, String> {
        let rec = self.ensure_player_record(player);
        let position = rec.bag.item_bag.iter().position(|stack| {
            if item_uid > 0 {
                stack.item_uid == item_uid
            } else {
                !name_hint.is_empty() && stack.name == name_hint
            }
        });
        let position = position.ok_or(xlqy3_shared::tr!("背包中未找到该伙伴"))?;
        let stack = &rec.bag.item_bag[position];
        let name = stack.name.clone();
        let slot = hand_over::ordinary_slot(catalogue, stack, 1)
            .filter(|slot| matches!(slot.kind, PET_KIND | MOUNT_KIND))
            .ok_or_else(|| xlqy3_shared::tr!(fmt "「{name}」不是可出战宠物或坐骑"))?;
        let is_pet = slot.kind == PET_KIND;
        let mut next = player.clone();
        let added = hand_over::into_ordinary_bag(&mut next.inventory, catalogue, slot)?;
        let today = crate::inventory::source_local_day_at(now_ms);
        crate::equipment::equip_from_bag(&mut next, catalogue, added.slot, today)
            .map_err(|error| refusal(error.0))?;
        *player = next;
        rec.bag.item_bag[position].quantity -= 1;
        rec.bag.item_bag.retain(|stack| stack.quantity > 0);
        let rec = rec.clone();
        self.unsaved.record(&rec);
        Ok(if is_pet {
            let note = passive_note(&name, &v3_config::current().pets_gacha);
            xlqy3_shared::tr!(fmt "已召唤【{name}】出战！{note}")
        } else {
            xlqy3_shared::tr!(fmt "已乘骑坐骑【{name}】！")
        })
    }
}
