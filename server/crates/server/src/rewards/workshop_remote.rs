//! Remote unified Workshop (`工坊`) actions dispatched from `WelfareAction::OpenAmbassador`
//! with `workshop:<op>:<args>` keys (zero legacy NPC dialogue, works on BOTH equipped
//! AND bagged equipment/pets/mounts from anywhere in the world).

use xlqy3_shared::encode::encode_s2c;
use xlqy3_shared::equipment_progression::InlayStat;
use xlqy3_shared::models::{CraftOperation, PlayerState, S2cMsg};
use xlqy3_shared::welfare::{codec::status_frame, WelfareResult};

use crate::equipment_lines::{self, UpgradeContext};
use crate::equipment_progression::inlay;
use crate::pet_mount::{progression, spring, TargetSlot};
use crate::world::World;

use super::session::{status_for, Outcome};

fn parse_slot(kind: &str, idx_str: &str) -> Option<TargetSlot> {
    let idx: usize = idx_str.parse().ok()?;
    match kind {
        "equip" => Some(TargetSlot::Equip(idx)),
        "bag" => Some(TargetSlot::Bag(idx)),
        _ => None,
    }
}

fn system_chat(text: &str) -> Vec<u8> {
    encode_s2c(&S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text: text.to_owned(),
    })
}

/// Atomically stage `slot`'s item into an isolated `craft[0]` slot, invoke `f`,
/// and put the (potentially mutated) item back into `slot` while preserving any
/// previously placed `player.inventory.craft` contents untouched.
fn with_staged_slot<T>(
    player: &mut PlayerState,
    slot: TargetSlot,
    f: impl FnOnce(&mut PlayerState) -> T,
) -> Option<T> {
    let item = slot.slot_mut(player)?.take()?;
    let craft_len = player.inventory.craft.len().max(1);
    let saved_craft = std::mem::replace(&mut player.inventory.craft, vec![None; craft_len].into());
    player.inventory.craft[0] = Some(item);
    let out = f(player);
    let returned = player.inventory.craft[0].take();
    player.inventory.craft = saved_craft;
    if let Some(target_slot) = slot.slot_mut(player) {
        *target_slot = returned;
    }
    Some(out)
}

/// Dispatch one `workshop:<cmd>` remote action without opening any legacy NPC dialogue.
pub(crate) fn handle(
    player: &mut PlayerState,
    world: &mut World,
    cmd: &str,
    today: i32,
) -> Outcome {
    let parts: Vec<&str> = cmd.split(':').collect();
    let (ok, changed, message) = match parts.as_slice() {
        ["enhance", slot_kind, idx_str, seen @ ..] => {
            if let Some(slot) = parse_slot(slot_kind, idx_str) {
                if still_as_seen(player, slot, seen) {
                    run_enhance(player, world, slot, today)
                } else {
                    (false, false, xlqy3_shared::tr!("这一格的东西或星级已经变了，这次没有强化").to_owned())
                }
            } else {
                (false, false, xlqy3_shared::tr!("无效的装备或宠物栏位").to_owned())
            }
        }
        ["inlay", slot_kind, idx_str, stat_str] => {
            if let (Some(slot), Ok(stat_code)) = (parse_slot(slot_kind, idx_str), stat_str.parse::<usize>()) {
                if let Some(&stat) = InlayStat::ALL.get(stat_code) {
                    run_inlay(player, world, slot, stat, today)
                } else {
                    (false, false, xlqy3_shared::tr!("无效的宝石属性").to_owned())
                }
            } else {
                (false, false, xlqy3_shared::tr!("无效的镶嵌参数").to_owned())
            }
        }
        ["upgrade", slot_kind, idx_str] => {
            if let Some(slot) = parse_slot(slot_kind, idx_str) {
                run_upgrade(player, world, slot, today)
            } else {
                (false, false, xlqy3_shared::tr!("无效的升级栏位").to_owned())
            }
        }
        ["pet_aptitude", slot_kind, idx_str] => {
            if let Some(slot) = parse_slot(slot_kind, idx_str) {
                if let Some(rules) = world.data.items.pet_mount_rules() {
                    match progression::raise_on(player, rules, progression::Line::PetAptitude, slot, today) {
                        Ok(msg) => (true, true, msg),
                        Err(err) => (false, false, err),
                    }
                } else {
                    (false, false, xlqy3_shared::tr!("宠物资质系统未开启").to_owned())
                }
            } else {
                (false, false, xlqy3_shared::tr!("无效的宠物栏位").to_owned())
            }
        }
        ["pet_spring", exchange_id, slot_kind, idx_str] => {
            if let Some(slot) = parse_slot(slot_kind, idx_str) {
                if let Some(rules) = world.data.items.pet_mount_rules() {
                    match spring::exchange_on(player, &rules.spring, exchange_id, slot, today) {
                        Ok(done) => (true, true, done.text),
                        Err(err) => (false, false, err),
                    }
                } else {
                    (false, false, xlqy3_shared::tr!("宠物灵泉系统未开启").to_owned())
                }
            } else {
                (false, false, xlqy3_shared::tr!("无效的宠物栏位").to_owned())
            }
        }
        ["pet_sublimate", _, _] => {
            (false, false, crate::crafting::sublimation_removed().to_owned())
        }
        ["pet_revive", slot_kind, idx_str] => {
            if let Some(slot) = parse_slot(slot_kind, idx_str) {
                run_pet_revive(player, world, slot, today)
            } else {
                (false, false, xlqy3_shared::tr!("无效的宠物栏位").to_owned())
            }
        }
        ["mount_tier", slot_kind, idx_str] => {
            if let Some(slot) = parse_slot(slot_kind, idx_str) {
                if let Some(rules) = world.data.items.pet_mount_rules() {
                    match progression::raise_on(player, rules, progression::Line::MountTier, slot, today) {
                        Ok(msg) => (true, true, msg),
                        Err(err) => (false, false, err),
                    }
                } else {
                    (false, false, xlqy3_shared::tr!("坐骑升阶系统未开启").to_owned())
                }
            } else {
                (false, false, xlqy3_shared::tr!("无效的坐骑栏位").to_owned())
            }
        }
        ["sort_bag"] => run_sort_bag(player),
        _ => (false, false, xlqy3_shared::tr!("不支持的工坊操作").to_owned()),
    };

    if changed {
        crate::equipment::recalculate_player(player, &world.data.items, today);
        crate::effects::clamp_player_resources(player, &world.data.skills);
        world.sync_owned_pet(player);
    }

    let mut status = status_for(player, world);
    status.result = if ok {
        WelfareResult::Claimed
    } else {
        WelfareResult::Unavailable
    };
    status.message = message.clone();
    let mut frames = vec![status_frame(&status)];
    if !message.is_empty() {
        frames.push(system_chat(&message));
    }
    Outcome {
        frames,
        granted: changed,
        tower: None,
    }
}

/// `<star>:<name>` of the piece the player saw when the order went out. An
/// order that arrives after the star or the piece changed must not count:
/// it could take a finished piece below its goal. Clients before 3.0.4 send
/// neither.
fn still_as_seen(player: &PlayerState, slot: TargetSlot, seen: &[&str]) -> bool {
    let [star, name @ ..] = seen else {
        return true;
    };
    let Some(item) = slot.item_ref(player) else {
        // Empty: `run_enhance` says so.
        return true;
    };
    star.parse() == Ok(item.enchant) && name.join(":") == item.name
}

fn run_enhance(
    player: &mut PlayerState,
    world: &mut World,
    slot: TargetSlot,
    today: i32,
) -> (bool, bool, String) {
    let mut next = player.clone();
    let mut rng = rand::thread_rng();
    let res = with_staged_slot(&mut next, slot, |p| {
        world
            .data
            .crafting
            .enhance_source_equipment(p, &world.data.items, today, &mut rng)
    });
    match res {
        None => (false, false, xlqy3_shared::tr!("所选栏位为空").to_owned()),
        Some(Err(err)) => (false, false, format!("{err}")),
        Some(Ok(outcome)) => {
            if !outcome.changed {
                let msg = outcome
                    .messages
                    .first()
                    .cloned()
                    .unwrap_or_else(|| xlqy3_shared::tr!("当前物品无法强化").to_owned());
                return (false, false, msg);
            }
            let succeeded = outcome.success == Some(true);
            let summary = outcome.messages.join(" ");
            let stars = (outcome.star_before, outcome.star_after);
            crate::player_log::upgrade(&mut next, &outcome.item_name, succeeded, stars, outcome.gold_spent);
            if let Some(text) = outcome.audit_detail {
                world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::AuditLog {
                    category: "装备强化".into(),
                    actor: next.name.clone(),
                    text,
                }]);
            }
            *player = next;
            (succeeded, true, summary)
        }
    }
}

fn run_inlay(
    player: &mut PlayerState,
    world: &World,
    slot: TargetSlot,
    stat: InlayStat,
    today: i32,
) -> (bool, bool, String) {
    let mut next = player.clone();
    let ctx = inlay::InlayContext {
        rules: &world.data.equipment_inlay,
        today,
    };
    let res = with_staged_slot(&mut next, slot, |p| inlay::apply(ctx, p, stat));
    match res {
        None => (false, false, xlqy3_shared::tr!("所选栏位为空").to_owned()),
        Some(Ok(applied)) => {
            *player = next;
            (true, true, applied.message)
        }
        Some(Err((_, msg))) => (false, false, msg),
    }
}

fn run_upgrade(
    player: &mut PlayerState,
    world: &World,
    slot: TargetSlot,
    today: i32,
) -> (bool, bool, String) {
    let mut next = player.clone();
    let ctx = UpgradeContext {
        items: &world.data.items,
        crafting: &world.data.crafting,
        lines: &world.data.equipment_lines,
        today,
    };
    let res = with_staged_slot(&mut next, slot, |p| {
        let plan = equipment_lines::upgrade_plan(ctx, p).map_err(|r| r.message)?;
        equipment_lines::apply_upgrade(ctx, p, &plan).map_err(|e| format!("{e}"))?;
        let names = (&*plan.current.name, &*plan.target.name, &*plan.target.template_id);
        crate::player_log::tier_up(p, names, (plan.current.tier, plan.target.tier), plan.gold);
        Ok::<String, String>(xlqy3_shared::tr!(
            "升级成功！「{}」已进阶为「{}」（{}级）",
            plan.current.name,
            plan.target.name,
            plan.target.tier
        ))
    });
    match res {
        None => (false, false, xlqy3_shared::tr!("所选栏位为空").to_owned()),
        Some(Ok(msg)) => {
            *player = next;
            (true, true, msg)
        }
        Some(Err(err)) => (false, false, err),
    }
}

fn run_pet_revive(
    player: &mut PlayerState,
    world: &World,
    slot: TargetSlot,
    today: i32,
) -> (bool, bool, String) {
    let mut next = player.clone();
    let mut rng = rand::thread_rng();
    let res = with_staged_slot(&mut next, slot, |p| {
        crate::crafting::execute(
            CraftOperation::RevivePet as u8,
            "",
            p,
            &world.data.crafting,
            &world.data.items,
            today,
            &mut rng,
        )
    });
    match res {
        None => (false, false, xlqy3_shared::tr!("所选宠物栏位为空").to_owned()),
        Some(outcome) if outcome.ok => {
            let msg = xlqy3_shared::tr!("宠物「{}」已复活并恢复满血", outcome.output);
            *player = next;
            (true, true, msg)
        }
        Some(outcome) => {
            let msg = match outcome.reason.as_str() {
                "pet-required" => xlqy3_shared::tr!("只有宠物才能执行此操作").to_owned(),
                _ => xlqy3_shared::tr!("宠物操作未满足条件（{}）", outcome.reason),
            };
            (false, false, msg)
        }
    }
}

fn equip_slot_rpg_order(kind: u8) -> u8 {
    // Source equip kinds: 0 Head, 1 Body(Neck), 2 Ring, 3 Wrist, 4 Robe, 5 Foot, 6 Weapon
    // RPG semantic display order: 武器 → 头盔 → 项链 → 衣服 → 护腕 → 戒指 → 靴子
    match kind {
        6 => 0, // 武器
        0 => 1, // 头盔
        1 => 2, // 项链
        4 => 3, // 衣服
        3 => 4, // 护腕
        2 => 5, // 戒指
        5 => 6, // 靴子
        _ => 7,
    }
}

fn material_tier_rank(name: &str) -> u8 {
    if name.contains("灵砂") {
        6
    } else if name.contains("五级") || name.contains("补天") {
        5
    } else if name.contains("四级") || name.contains("仙玉") {
        4
    } else if name.contains("三级") || name.contains("钨金") {
        3
    } else if name.contains("二级") || name.contains("玄铁") {
        2
    } else if name.contains("一级") || name.contains("粗石") {
        1
    } else {
        0
    }
}

fn rpg_sort_key(item: &xlqy3_shared::models::ItemSlot) -> (u8, u8, u8, u8, u8, String) {
    let n = item.name.as_str();
    // 0: Equipment (kind 0..=6): tier desc -> RPG slot order -> stars desc
    if item.kind <= 6 {
        return (
            0,
            255u8.saturating_sub(item.item_class.clamp(0, 255) as u8),
            equip_slot_rpg_order(item.kind),
            255u8.saturating_sub(item.enchant),
            255u8.saturating_sub(item.quality.clamp(0, 255) as u8),
            item.name.clone(),
        );
    }
    // 5: Pets (kind 8) & Mounts (kind 7)
    if item.kind == 7 || item.kind == 8 {
        let sub = if item.kind == 8 { 0 } else { 1 };
        return (
            5,
            sub,
            255u8.saturating_sub(item.item_class.clamp(0, 255) as u8),
            255u8.saturating_sub(item.enchant),
            255u8.saturating_sub(item.pet_aptitude.max(item.mount_tier)),
            item.name.clone(),
        );
    }
    // 1: Scrolls & tokens
    if n.contains("卷轴")
        || n.contains("天兽令")
        || n.contains("公聊令牌")
        || n.contains("钥匙")
    {
        return (1, 0, 0, 0, 0, item.name.clone());
    }
    // 2: Potions & pills
    if n.contains("丹")
        || n.contains("药")
        || n.contains("酒")
        || n.contains("灵泉露")
        || n.contains("散")
    {
        return (2, 0, 0, 0, 0, item.name.clone());
    }
    // 3: Gems, charms & pet/mount stones
    if n.contains("宝石")
        || n.contains("强化")
        || n.contains("符")
        || n.contains("兽魂石")
        || n.contains("坐骑灵羽")
        || n.contains("修器包")
    {
        return (3, 0, 0, 0, 0, item.name.clone());
    }
    // 4: Gathering / crafting materials (tier 5 -> 1 desc)
    let tier = material_tier_rank(n);
    if tier > 0
        || n.contains("矿")
        || n.contains("草")
        || n.contains("木")
        || n.contains("皮")
        || n.contains("骨")
        || n.contains("丝")
    {
        return (4, 255u8.saturating_sub(tier), 0, 0, 0, item.name.clone());
    }
    // 6: Quest & misc
    (6, 0, 0, 0, 0, item.name.clone())
}

fn run_sort_bag(player: &mut PlayerState) -> (bool, bool, String) {
    let bag_len = player.inventory.bag.len();
    let mut items: Vec<xlqy3_shared::models::ItemSlot> = player
        .inventory
        .bag
        .iter()
        .filter_map(Clone::clone)
        .collect();
    if items.is_empty() {
        return (true, false, xlqy3_shared::tr!("背包为空，无需排序").to_owned());
    }
    items.sort_by_key(rpg_sort_key);
    let mut next_bag = vec![None; bag_len];
    for (idx, item) in items.into_iter().enumerate() {
        if idx < next_bag.len() {
            next_bag[idx] = Some(item);
        }
    }
    player.inventory.bag = next_bag.into();
    (true, true, xlqy3_shared::tr!("背包已按装备/卷轴/丹药/宝石/材料/宠骑完成排序").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet_mount::{MOUNT_SLOT, PET_SLOT};

    #[test]
    fn enhancement_check_never_detaches_shared_pages() {
        let mut player = PlayerState::default();
        player.inventory.bag[1] = Some(xlqy3_shared::models::ItemSlot {
            name: "剑".into(),
            enchant: 2,
            ..Default::default()
        });
        let baseline = player.inventory.clone();
        assert!(still_as_seen(&player, TargetSlot::Bag(1), &["2", "剑"]));
        assert!(!still_as_seen(&player, TargetSlot::Bag(1), &["1", "剑"]));
        assert!(still_as_seen(&player, TargetSlot::Equip(0), &["2", "剑"]));
        assert!(player.inventory.bag.is_same(&baseline.bag));
        assert!(player.inventory.equip.is_same(&baseline.equip));
    }

    #[test]
    fn remote_workshop_upgrades_bagged_pet_and_bagged_mount_without_touching_equipped() {
        let mut world = crate::pet_mount::trials_tests::world();
        let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut loaded_items = crate::items::ItemCatalogue::load(&data_dir).expect("items");
        let rules = crate::pet_mount::PetMountRules::load(&data_dir, &loaded_items).expect("rules");
        loaded_items.attach_pet_mount_rules(std::sync::Arc::new(rules));
        let loaded_crafting =
            crate::crafting::CraftingCatalogue::load(&data_dir, &loaded_items).expect("crafting");
        let gd = std::sync::Arc::get_mut(&mut world.data).expect("unique GameData");
        gd.items = loaded_items;
        gd.crafting = loaded_crafting;
        let data = std::sync::Arc::clone(&world.data);
        let items = &data.items;
        let today = 20_776;

        let mut player = PlayerState::default();
        player.name = "工坊实测".into();
        player.level = 80;
        player.gold = 5_000_000;
        player.numen = 50_000;

        // Equip one pet & one mount, and put a DIFFERENT pet & mount in the bag.
        let mut eq_pet = items.new_source_slot("雪刃虎", 1).expect("equipped pet");
        eq_pet.item_class = 2;
        eq_pet.pet_level = 30;
        let mut bag_pet = items.new_source_slot("雪刃虎", 1).expect("bag pet");
        bag_pet.item_class = 2;
        bag_pet.pet_level = 30;
        bag_pet.pet_name = "背包小宠".into();

        let eq_mount = items.new_source_slot("灵风", 1).expect("equipped mount");
        let bag_mount = items.new_source_slot("耀仙", 1).expect("bag mount");

        player.inventory.equip[PET_SLOT] = Some(eq_pet);
        player.inventory.equip[MOUNT_SLOT] = Some(eq_mount);
        player.inventory.bag[2] = Some(bag_pet);
        player.inventory.bag[3] = Some(bag_mount);
        player.inventory.bag[4] = Some(items.new_source_slot("兽魂石", 5).expect("兽魂石"));
        player.inventory.bag[5] = Some(items.new_source_slot("灵泉露", 2).expect("灵泉露"));
        player.inventory.bag[6] = Some(items.new_source_slot("坐骑灵羽", 10).expect("坐骑灵羽"));
        player.inventory.bag[7] = Some(items.new_source_slot("强化宝石", 10).expect("强化宝石"));

        // 1. Raise BAGGED pet aptitude (bag:2) -> equipped pet stays at 0, bagged pet becomes 1!
        let out_apt = handle(&mut player, &mut world, "pet_aptitude:bag:2", today);
        assert!(out_apt.granted, "bagged pet aptitude should succeed");
        assert_eq!(player.inventory.equip[PET_SLOT].as_ref().unwrap().pet_aptitude, 0);
        assert_eq!(player.inventory.bag[2].as_ref().unwrap().pet_aptitude, 1);

        // 2. Inject 灵泉 into BAGGED pet (bag:2) -> equipped pet remains 0, bagged pet gets 7 days!
        let out_spr = handle(&mut player, &mut world, "pet_spring:dew:bag:2", today);
        assert!(out_spr.granted, "bagged pet spring should succeed");
        assert_eq!(player.inventory.equip[PET_SLOT].as_ref().unwrap().pet_spring_expires_day, 0);
        assert_eq!(player.inventory.bag[2].as_ref().unwrap().pet_spring_expires_day, today + 7);

        // 3. Raise BAGGED mount tier (bag:3) -> equipped mount stays at 0, bagged mount becomes 1!
        let out_mt = handle(&mut player, &mut world, "mount_tier:bag:3", today);
        assert!(out_mt.granted, "bagged mount tier should succeed");
        assert_eq!(player.inventory.equip[MOUNT_SLOT].as_ref().unwrap().mount_tier, 0);
        assert_eq!(player.inventory.bag[3].as_ref().unwrap().mount_tier, 1);

        // 4. Enhance BAGGED pet (bag:2) -> runs authentic EnhanceSpcItem and preserves slot!
        let out_enh = handle(&mut player, &mut world, "enhance:bag:2", today);
        assert!(out_enh.granted, "bagged pet star enhance should attempt & consume gem");
        assert!(player.inventory.bag[2].is_some(), "bagged pet must be returned to bag[2]");
        assert_eq!(player.inventory.equip[PET_SLOT].as_ref().unwrap().enchant, 0);
    }

    #[test]
    fn remote_workshop_sort_bag_orders_by_rpg_semantics() {
        let mut world = crate::pet_mount::trials_tests::world();
        let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = crate::items::ItemCatalogue::load(&data_dir).expect("items");
        let mut player = PlayerState::default();

        // Scatter items across high slots in scrambled order:
        // slot 35: 一级矿藏 (mat T1), slot 20: 强化宝石 (gem), slot 12: 土地卷轴 (scroll),
        // slot 30: 五级矿藏 (mat T5), slot 28: 仙器头盔 (kind 0, class 3), slot 5: 神器武器 (kind 6, class 4),
        // slot 18: 宠物 雪刃虎 (kind 8)
        let mut mat1 = xlqy3_shared::models::ItemSlot::default();
        mat1.name = "一级矿藏".into();
        mat1.kind = 10;
        let mut mat5 = xlqy3_shared::models::ItemSlot::default();
        mat5.name = "五级矿藏".into();
        mat5.kind = 10;
        let mut gem = items.new_source_slot("强化宝石", 3).expect("强化宝石");
        gem.kind = 10;
        let mut scroll = xlqy3_shared::models::ItemSlot::default();
        scroll.name = "土地卷轴".into();
        scroll.kind = 10;
        let mut helm = xlqy3_shared::models::ItemSlot::default();
        helm.name = "仙玄冠".into();
        helm.kind = 0;
        helm.item_class = 3;
        let mut weapon = xlqy3_shared::models::ItemSlot::default();
        weapon.name = "太古神剑".into();
        weapon.kind = 6;
        weapon.item_class = 4;
        weapon.enchant = 7;
        let pet = items.new_source_slot("雪刃虎", 1).expect("雪刃虎");

        player.inventory.bag[35] = Some(mat1);
        player.inventory.bag[20] = Some(gem);
        player.inventory.bag[12] = Some(scroll);
        player.inventory.bag[30] = Some(mat5);
        player.inventory.bag[28] = Some(helm);
        player.inventory.bag[5] = Some(weapon);
        player.inventory.bag[18] = Some(pet);

        let out = handle(&mut player, &mut world, "sort_bag", 20_776);
        assert!(out.granted);
        let names: Vec<String> = player
            .inventory
            .bag
            .iter()
            .take(7)
            .map(|s| s.as_ref().expect("contiguous").name.clone())
            .collect();
        assert_eq!(
            names,
            vec!["太古神剑", "仙玄冠", "土地卷轴", "强化宝石", "五级矿藏", "一级矿藏", "雪刃虎"]
        );
        assert!(player.inventory.bag.iter().skip(7).all(Option::is_none));
    }
}

#[cfg(test)]
#[path = "workshop_remote_enhance_tests.rs"]
mod enhance_tests;
