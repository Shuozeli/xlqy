use super::*;

/// `m_CombItem.GetHead()`: earliest-inserted craft item, not lowest slot.
pub(super) fn source_comb_item(player: &PlayerState) -> Option<&xlqy3_shared::models::ItemSlot> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index].as_ref()
}

pub(super) fn source_comb_item_mut(player: &mut PlayerState) -> Option<&mut xlqy3_shared::models::ItemSlot> {
    let index = player.inventory.first_craft_index()?;
    player.inventory.craft[index].as_mut()
}

pub(super) fn source_comb_item_definition<'a>(
    player: &PlayerState,
    items: Option<&'a crate::items::ItemCatalogue>,
) -> Result<Option<&'a crate::items::ItemDefinition>> {
    let Some(item) = source_comb_item(player) else {
        return Ok(None);
    };
    let items =
        items.ok_or_else(|| anyhow!("combination item host requires the source item catalogue"))?;
    Ok(Some(items.definition(&item.name).ok_or_else(|| {
        anyhow!(
            "combination item '{}' is absent from the source catalogue",
            item.name
        )
    })?))
}

pub(super) fn source_pet_exp_threshold(item: &xlqy3_shared::models::ItemSlot) -> Result<i64> {
    let level = i64::from(item.pet_level);
    level
        .checked_mul(level)
        .and_then(|value| value.checked_mul(level))
        .and_then(|value| value.checked_mul(i64::from(item.item_class) + 1))
        .context("pet experience threshold overflow")
}

pub(super) fn source_pet_item_kind(item: &xlqy3_shared::models::ItemSlot) -> bool {
    item.kind == 8
}

pub(super) fn source_relive_pet_item(
    item: &mut xlqy3_shared::models::ItemSlot,
    percent: i32,
    items: &crate::items::ItemCatalogue,
) -> Result<bool> {
    if !source_pet_item_kind(item) || item.pet_life != 0 {
        return Ok(false);
    }
    let definition = items.definition(&item.name).ok_or_else(|| {
        anyhow!(
            "pet item '{}' is absent from the source catalogue",
            item.name
        )
    })?;
    let life_max = crate::crafting::source_pet_life_max(item, definition, items.pet_mount_rules());
    let life = i64::from(life_max)
        .checked_mul(i64::from(percent))
        .context("pet revival life overflow")?
        / 100;
    item.pet_life = i32::try_from(life).context("pet revival life outside source integer")?;
    Ok(true)
}

/// Reconstruct the instance fields changed by `TMainForm::LoadItemData` after
/// an item-script mutation. Static combat fields continue to come from the
/// catalogue at use time; kind and source-derived maximum wear are durable.
pub(crate) fn reload_source_comb_item(
    item: &mut xlqy3_shared::models::ItemSlot,
    definition: &crate::items::ItemDefinition,
) -> Result<()> {
    item.kind = definition.kind.source_id;

    // `KsItem::InitItemData` clears class/quality for food and later kinds,
    // then clears Wu Xing/appearance for gems and later kinds.
    if item.kind >= 11 {
        item.item_class = 0;
        item.quality = 0;
    }
    if item.kind >= crate::items::SOURCE_STACKABLE_KIND_MIN {
        item.wu_xing = xlqy3_shared::wu_xing::WuXing::None;
        item.appearance_flags = 0;
    }

    let score = item
        .item_class
        .checked_mul(5)
        .and_then(|value| value.checked_add(item.quality))
        .context("source combination item class/quality overflow")?;
    let base_wear = definition.stats.durability_max;
    let class_wear = score
        .checked_mul(base_wear)
        .context("source combination item wear overflow")?
        / 10;
    let mut wear_max = base_wear
        .checked_add(class_wear)
        .context("source combination item wear overflow")?;
    if item.bound {
        wear_max = wear_max
            .checked_add(wear_max / 10)
            .context("source bound-item wear overflow")?;
    }
    item.wear_max = wear_max;
    Ok(())
}

pub(super) fn source_wu_xing(value: i64) -> Result<xlqy3_shared::wu_xing::WuXing> {
    let value = u8::try_from(value).context("source item Wu Xing outside u8")?;
    anyhow::ensure!(value <= 5, "source item Wu Xing outside 0..=5");
    Ok(xlqy3_shared::wu_xing::WuXing::from_u8(value + 1))
}

pub(super) fn turn_source_wu_xing(value: xlqy3_shared::wu_xing::WuXing) -> xlqy3_shared::wu_xing::WuXing {
    use xlqy3_shared::wu_xing::WuXing;
    match value {
        WuXing::Metal => WuXing::Fire,
        WuXing::Wood => WuXing::Metal,
        WuXing::Water => WuXing::Earth,
        WuXing::Fire => WuXing::Water,
        WuXing::Earth => WuXing::Wood,
        WuXing::Unspecified | WuXing::None => WuXing::None,
    }
}

/// Selected deployment `Usr/GameServer/GameServer.inc` profession sections
/// consumed by `TMainForm::ResetSpcPoint`. The Windows character field uses
/// zero-based 释家/儒家/道家 values; the shared semantic enum deliberately does
/// not, so keep that translation explicit here.
pub(super) fn source_profession_base_stats(
    profession: xlqy3_shared::models::Profession,
) -> (i32, i32, i32, i32) {
    use xlqy3_shared::models::Profession;

    match profession {
        Profession::None | Profession::Buddhist => (30, 20, 30, 10),
        Profession::Scholar => (10, 10, 10, 30),
        Profession::Taoist => (10, 15, 20, 20),
    }
}

pub(super) fn source_profession_value(profession: xlqy3_shared::models::Profession) -> i64 {
    use xlqy3_shared::models::Profession;

    match profession {
        Profession::None | Profession::Buddhist => 0,
        Profession::Scholar => 1,
        Profession::Taoist => 2,
    }
}

pub(super) fn profession_from_source(value: i64) -> Result<xlqy3_shared::models::Profession> {
    use xlqy3_shared::models::Profession;

    match value {
        0 => Ok(Profession::Buddhist),
        1 => Ok(Profession::Scholar),
        2 => Ok(Profession::Taoist),
        _ => bail!("SetProfession source value outside 0..=2"),
    }
}

pub(super) fn source_reset_primary_points(player: &mut PlayerState, kind: i64) -> bool {
    let (strength, celerity, body, soul) = source_profession_base_stats(player.profession);
    let before = (
        player.base_pts,
        player.strength,
        player.celerity,
        player.body,
        player.soul,
    );

    match kind {
        0 => {
            player.strength = strength;
            player.celerity = celerity;
            player.body = body;
            player.soul = soul;
            player.base_pts =
                i32::from(player.level).wrapping_mul(5 + i32::from(player.asc_class as u8));
        }
        1 => {
            player.base_pts = player
                .base_pts
                .wrapping_add(player.strength.wrapping_sub(strength));
            player.strength = strength;
        }
        2 => {
            player.base_pts = player
                .base_pts
                .wrapping_add(player.celerity.wrapping_sub(celerity));
            player.celerity = celerity;
        }
        3 => {
            player.base_pts = player.base_pts.wrapping_add(player.body.wrapping_sub(body));
            player.body = body;
        }
        4 => {
            player.base_pts = player.base_pts.wrapping_add(player.soul.wrapping_sub(soul));
            player.soul = soul;
        }
        // The selected corpus contains only 0..=4. The original switch still
        // publishes SendSpcState for another value.
        _ => {}
    }

    before
        != (
            player.base_pts,
            player.strength,
            player.celerity,
            player.body,
            player.soul,
        )
}

/// The free, non-refundable rank every school and 生活 skill keeps
/// (docs/new-character-starter-pack.md, user decision 2026-11-20).
pub(super) const FREE_SKILL_RANK: u8 = 1;

/// The fight points of a whole reset: level + 5 per 飞升.
pub(crate) fn source_fight_point_total(player: &PlayerState) -> i32 {
    i32::from(player.level).wrapping_add(i32::from(player.asc_class as u8).wrapping_mul(5))
}

pub(super) fn source_reset_fight_points(
    player: &mut PlayerState,
    catalogue: Option<&crate::skills::SkillCatalogue>,
    kind: i32,
) -> Result<bool> {
    if kind == 0 {
        player.fight_pts = source_fight_point_total(player);
    }

    let mut published_skill = false;
    for skill in &mut player.skills {
        let catalogue = catalogue
            .ok_or_else(|| anyhow!("ResetFightPoint requires the source skill catalogue"))?;
        let (function, skill_kind) = catalogue
            .source_classification(skill)
            .ok_or_else(|| anyhow!("ResetFightPoint cannot classify skill '{}'", skill.name))?;
        if function == 19 || function == 20 || (kind != 0 && kind != skill_kind) {
            continue;
        }
        published_skill = true;
        // Remake divergence (user decision 2026-11-20): the free rank 1 every
        // character holds is never refundable. A reset leaves each skill at
        // rank 1 and a per-school reset refunds only the ranks above it; the
        // whole reset's source total (level + class × 5) already treats
        // rank 1 as unspent. The source cleared to rank 0 and refunded
        // every rank.
        if kind != 0 {
            player.fight_pts = player
                .fight_pts
                .wrapping_add(i32::from(skill.level.saturating_sub(FREE_SKILL_RANK)));
        }
        skill.level = FREE_SKILL_RANK;
    }

    crate::effects::clear_fight_reset_effect_arrays(player);
    Ok(published_skill)
}

pub(crate) fn source_task_context(script: &IrScript) -> Option<String> {
    if script.runtime != "server" {
        return None;
    }
    script
        .instructions
        .iter()
        .find(|instruction| instruction.host_name == "GetTaskLog")
        .and_then(|instruction| argument_task_log_name(instruction, 0).ok())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .or_else(|| source_script_name(script))
}

pub(crate) fn source_script_name(script: &IrScript) -> Option<String> {
    if script.runtime != "server" {
        return None;
    }
    script
        .virtual_path
        .rsplit(['\\', '/'])
        .next()
        .and_then(|name| {
            name.strip_suffix(".txt")
                .or_else(|| name.strip_suffix(".TXT"))
        })
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// 满级经验转元神 (design decision 3; 2026-11-23 decision 29): at the stage
/// cap a script AddExp changes no EXP, so the client derives no 你得到了N经验
/// line (source RecvSpcExp) and the reward would pass silently. Positive
/// awards there are announced with the converted amount and the remainder.
pub(super) fn capped_exp_award(player: &PlayerState, value: i32) -> bool {
    value > 0 && player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class)
}

/// The SYSTEM line for a [`capped_exp_award`], after the conversion.
pub(super) fn capped_exp_line(player: &PlayerState, value: i32) -> String {
    xlqy3_shared::tr!(
        "等级已达上限，{}经验转为元神储备（{}/{}）",
        value,
        player.welfare.cap_exp_remainder,
        xlqy3_shared::welfare::EXP_PER_NUMEN
    )
}

pub(super) fn source_reward_logging(script: &IrScript) -> bool {
    script.runtime == "server" && !script.virtual_path.replace('/', "\\").contains("\\物品\\")
}

pub(super) fn source_actor_party<'a>(
    online: &'a crate::world::SourceConnectionSnapshot,
    actor_name: &str,
) -> Option<&'a crate::party::SourcePartySnapshot> {
    online
        .parties
        .iter()
        .find(|party| party.members.iter().any(|name| name == actor_name))
}

/// Selected server `TMainForm::GetTeamMember`: exactly two roster entries,
/// then find the first non-actor name in the actor's current map player list.
pub(super) fn source_server_team_member<'a>(
    online: &'a crate::world::SourceConnectionSnapshot,
    actor_name: &str,
    actor_map: &str,
) -> Option<&'a crate::world::SourceOnlinePlayerSnapshot> {
    if actor_map.is_empty() {
        return None;
    }
    source_actor_party(online, actor_name)
        .filter(|party| party.members.len() == 2)
        .and_then(|party| {
            party
                .members
                .iter()
                .find(|name| name.as_str() != actor_name)
        })
        .and_then(|member_name| {
            online
                .player_list
                .players
                .iter()
                .find(|candidate| candidate.name == *member_name && candidate.map == actor_map)
        })
}

/// Selected client `KmTeam::GetTeamMember`: exactly two roster entries, then
/// look up the other name in the connection's retained `GpMap->m_MpcList`.
pub(super) fn source_client_team_member<'a>(
    online: &'a crate::world::SourceConnectionSnapshot,
    actor_name: &str,
) -> Result<Option<&'a crate::world::SourceClientPlayerSnapshot>> {
    let Some(member_name) = source_actor_party(online, actor_name)
        .filter(|party| party.members.len() == 2)
        .and_then(|party| {
            party
                .members
                .iter()
                .find(|name| name.as_str() != actor_name)
        })
    else {
        return Ok(None);
    };
    let client_players = online.client_players.as_ref().ok_or_else(|| {
        anyhow!("client teammate query requires the retained nearby-player snapshot")
    })?;
    Ok(client_players
        .iter()
        .find(|candidate| candidate.name == *member_name))
}

// Exact paths queried by the source-reachable FindFile calls in the selected
// talk2.big overlay. Their authoritative entries are map4/map/五行山/五行山东.obj
// (SHA-256 efe67e3e2c782af81700a0b447fb543836f0babb9b870e36935ee1a5de037433)
// and map3/map/华中/江陵府.obj
// (SHA-256 2b1754dbd7a172558179bd06ccf5f5f928204d951ae31c7eb4264807d88e3a3b).
// Unknown paths remain absent instead of gaining a general-purpose server
// filesystem probe.
pub(super) const SELECTED_CLIENT_FIND_FILE_PATHS: [&str; 2] = [
    "\\Map\\\u{4e94}\u{884c}\u{5c71}\\\u{4e94}\u{884c}\u{5c71}\u{4e1c}.obj",
    "\\map\\\u{534e}\u{4e2d}\\\u{6c5f}\u{9675}\u{5e9c}.obj",
];

pub(super) fn selected_client_file_exists(path: &str) -> bool {
    let normalized = path.replace('/', "\\");
    SELECTED_CLIENT_FIND_FILE_PATHS
        .iter()
        .any(|candidate| normalized.eq_ignore_ascii_case(candidate))
}


impl TaskIrHost for PlayerTaskHost<'_> {
    fn actor_without_teammates(&self) -> bool {
        // Without the authoritative roster GetTeamNum already fails closed.
        self.online_players.is_some_and(|online| {
            source_actor_party(online, &self.player.name).map_or(true, |party| {
                party
                    .members
                    .iter()
                    .all(|member| member == &self.player.name)
            })
        })
    }

    fn found(&self, asks: &IrInstruction, variables: &SourceVarList) -> Option<carried::Found> {
        let (name, minimum, _) = source_get_item_arguments(asks, variables).ok()?;
        let today = crate::inventory::source_local_day();
        carried::Found::of(self.player, &name, minimum, today)
    }

    fn tell(&mut self, line: String) {
        self.effects.system_messages.push(line);
    }

    fn invoke(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
            "OpenShop"
            | "OpenStore"
            | "OpenTopTen"
            | "Shop"
            | "ShowItemShop"
            | "Store"
            | "ShowTopTen"
            | "ShowEquip"
            | "ShowHelp"
            | "SetGroupName"
            | "CdKey"
            | "FindFile"
            | "ShowQuestion"
            | "GetLevel"
            | "GetAccountKind"
            | "GetMember"
            | "GetSex"
            | "GetProfession"
            | "SetProfession"
            | "GetClassLevel"
            | "GetClassType"
            | "ClassType"
            | "ClassUpgrade"
            | "GetMarry"
            | "GetMenpai"
            | "GetFlower"
            | "GetMaster"
            | "GetPrentice"
            | "SetFlower"
            | "ClearFlower"
            | "SetTeamFlower"
            | "GetPartner"
            | "GetFavor"
            | "GetFlagTime"
            | "GetHonor"
            | "AddHonor"
            | "GetMapPk"
            | "GetPlayerNum" => self.invoke_ui_player(instruction, variables),
            "GetTeamNum"
            | "GetTeamSex"
            | "GetTeamLevel"
            | "GetTeamProfession"
            | "GetTeamPartner"
            | "GetTeamClassLevel"
            | "GetTeamFavor"
            | "GetTeamFame"
            | "GetFriendFavor"
            | "GetTeamFriendFavor"
            | "GetTeamItem"
            | "GiveTeamItem"
            | "GiveTeamTaskItem"
            | "TakeTeamItem"
            | "GetTeamTaskVar"
            | "GetTeamTaskLog"
            | "GetTeamKillNum"
            | "SetTeamVar"
            | "AddTeamLog"
            | "SetTeamLog"
            | "DeleTeamTaskLog"
            | "AddTeamExp"
            | "GiveTeamGold"
            | "AddTeamFame"
            | "AddExpToTeam" => self.invoke_team(instruction, variables),
            "SetPartnerBody"
            | "AddPartnerFavor"
            | "MakePartner"
            | "FreePartner"
            | "MakeMarry"
            | "FreeMarry"
            | "WeddingMsg"
            | "BecomeMaster"
            | "ReleaseMaster"
            | "KickMaster"
            | "KickPrentice"
            | "SetTeamExp" => self.invoke_relationships(instruction, variables),
            "FreeNpc"
            | "LoadNpc"
            | "SetMapPk"
            | "GotoTeamHead"
            | "GotoPlayer"
            | "BothFly"
            | "RandomTransmit"
            | "RandomRecall"
            | "RecallPlayer"
            | "GotoRedPlayer"
            | "RecallRedPlayer"
            | "RecallTeamMember"
            | "RandomSpcPos"
            | "LoadMap"
            | "Stand"
            | "SaveReturnMap"
            | "ReturnCity"
            | "ReturnBack"
            | "SaveFixedMap"
            | "GotoFixedMap"
            | "GotoNpc" => self.invoke_travel_recall(instruction, variables),
            "GetNpcNum"
            | "CheckNpcPos"
            | "GetNpc"
            | "GetMapNpc"
            | "SpcInTrap"
            | "NpcAttack"
            | "HideNpc"
            | "RandomNpcPos"
            | "GetBodyChange"
            | "ChangeBody"
            | "SetBody"
            | "RevertBody"
            | "GetItemNum"
            | "GetCombItemNum"
            | "GetPetFaith"
            | "GetPetLevel"
            | "CmpPetLevel"
            | "GetCombItemKind"
            | "GetItemName"
            | "GetItemClass"
            | "GetItemQuality"
            | "GetItemMaster"
            | "GetItemStar"
            | "GetItemAppe"
            | "AddNpc"
            | "Summon"
            | "AddPosNpc"
            | "AddMapNpc"
            | "AddMapNpcPos"
            | "DeleteNpc"
            | "DelMapNpc"
            | "SetItemName"
            | "AddItemClass"
            | "AddPetFaith"
            | "SetPetFaith"
            | "AddPetExp"
            | "SetPetLevel"
            | "RelivePet"
            | "SetItemClass"
            | "SetItemQuality"
            | "SetItemMaster"
            | "AddItemAppe"
            | "SetItemWuXing"
            | "RandItemWuXing"
            | "TurnItemWuXing"
            | "SetItemDate"
            | "AddItemDate"
            | "SetItemFlag" => self.invoke_npc_pet(instruction, variables),
            "GetGold"
            | "GetFame"
            | "GetNumen"
            | "GetPoint"
            | "AddPoint"
            | "GetQuestPoint"
            | "AddQuestPoint"
            | "GetLivePoint"
            | "GetSpcTime"
            | "SetSpcTime"
            | "GetItem"
            | "GetSkill"
            | "GetSkillLevel"
            | "GetTaskLog"
            | "GetTaskVar"
            | "SetTaskStr"
            | "FindPlayer"
            | "RenamePlayer"
            | "GetSpcGroup"
            | "CheckGroupName"
            | "BuyItemAward"
            | "CreateGroup"
            | "GetDelName"
            | "RestorePlayer"
            | "GetTaskValue"
            | "SetTaskValue"
            | "AddTaskValue"
            | "DelTaskValue"
            | "SetTaskVar"
            | "CountTaskVar"
            | "AddTaskVar"
            | "CountTempVar"
            | "SetTaskLog"
            | "DeleTaskLog"
            | "DelTaskLog"
            | "ClearTaskLog"
            | "AddTaskLog"
            | "DelTaskVar"
            | "GetKillNum"
            | "SetKillNpc"
            | "SetKillNum"
            | "DelKillNpc"
            | "ResetKillNum" => self.invoke_vars_logs(instruction, variables),
            "DropItem"
            | "GiveItem"
            | "GiveItemToAll"
            | "AddItemToGroup"
            | "BuyItemForMap"
            | "AddManageTime"
            | "GiveAwardItem"
            | "GiveTaskItem"
            | "AddEquipItem"
            | "CheckItem"
            | "RepairItem"
            | "OpenEquipmentUpgrade"
            | ouyezi_enhance::PROMPT_HOST
            | "EnhanceItem"
            | "UseItem"
            | eight_immortals::WHICH_WEEK
            | eight_immortals::BEGIN
            | eight_immortals::HAND_IN
            | eight_immortals::GIVE_RING
            | eight_immortals::REPLACE
            | eight_immortals::EVER_DONE
            | crate::daily_limits::ASK
            | crate::daily_limits::CLAIM
            | quest_pieces::REPLACE
            | couple_rewards::PAY_ONCE
            | couple_rewards::HAD_RING
            | couple_consent::ASK
            | couple_consent::GIVE
            | couple_consent::BOTH_AGREE
            | masters::PAY
            | divorce::WARN
            | two_person_quests::TELL
            | two_person_quests::TELL_WHO
            | soul_exp::FIND_SOUL
            | soul_exp::TAKE_SOUL
            | "TakeItem" => self.invoke_items_rewards(instruction, variables),
            "GiveGold"
            | "AddGold"
            | "TakeGold"
            | "AddExp"
            | "AddNumen"
            | "AddFame"
            | "AddFavor"
            | "AddLife"
            | "AddThew"
            | "AddMana"
            | "GetRecover"
            | "AddRecover"
            | "ReliveSpc"
            | "AddLiveExp"
            | "ResetLivePoint"
            | "ResetPoint"
            | "ResetFightPoint"
            | "UpdateState"
            | "SetFlagTime"
            | "AddFlagTime"
            | "AddSkill"
            | "Random"
            | "CompString"
            | "CompPlace"
            | "GetCurrTime"
            | "GetPassTime"
            | "CompTime"
            | "CheckTime"
            | "CheckDate"
            | "CompDateTime"
            | "DayOfWeek"
            | "OnlineTime"
            | "SendTaskVar"
            | "SendMsgToSpc"
            | "SendMsgToWorld"
            | "SendCommand"
            | "SendMsgToMap"
            | "MsgLog"
            | "Sleep"
            | "AddEffect"
            | "AddEffectToMap"
            | "SendCommandToMap"
            | "AddFirework"
            | "FadeIn"
            | "FadeOut" => self.invoke_stats_system(instruction, variables),
            other => bail!(
                "unimplemented authoritative task host {other} at source line {}",
                instruction.source_line
            ),
        }
    }
}
