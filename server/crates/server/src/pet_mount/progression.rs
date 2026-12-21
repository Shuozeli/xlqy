//! 宠物资质 and 坐骑升阶 (design §8.3, decision 18).
//!
//! Both act on the *equipped* pet (slot 10) or mount (slot 9), cost one
//! material (兽魂石 / 坐骑灵羽) per step from the declaration, and always
//! succeed. 资质 raises every pet stat by a percentage; 升阶 adds flat stats
//! to the mount item. Mount speed is untouched (the cap stays 10). The
//! values sit on the item, so they survive 坐骑升级 and trading rules alike.
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::pet_mount::PROGRESSION_MAX_LEVEL;

use super::{PetMountRules, TargetSlot, MOUNT_KIND, MOUNT_SLOT, PET_KIND, PET_SLOT};

/// Ledger sources of the spends: `pet_aptitude:<level>`, `mount_tier:<tier>`.
pub(crate) const SOURCE_APTITUDE: &str = "pet_aptitude";
pub(crate) const SOURCE_MOUNT_TIER: &str = "mount_tier";

/// Which line to raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Line {
    PetAptitude,
    MountTier,
}

/// The next step of a line for the equipped item: (next level, material,
/// count). `Err` explains why there is none.
pub(crate) fn next_step(
    player: &PlayerState,
    rules: &PetMountRules,
    line: Line,
) -> Result<(u8, String, u16), String> {
    let slot = match line {
        Line::PetAptitude => TargetSlot::Equip(PET_SLOT),
        Line::MountTier => TargetSlot::Equip(MOUNT_SLOT),
    };
    next_step_on(player, rules, line, slot)
}

/// The next step of a line for an arbitrary target slot (equipped OR bag).
pub(crate) fn next_step_on(
    player: &PlayerState,
    rules: &PetMountRules,
    line: Line,
    slot: TargetSlot,
) -> Result<(u8, String, u16), String> {
    match line {
        Line::PetAptitude => {
            let missing = if matches!(slot, TargetSlot::Equip(_)) {
                xlqy3_shared::tr!("请先装备要提升资质的宠物")
            } else {
                xlqy3_shared::tr!("请先选择要提升资质的宠物")
            };
            let pet = slot
                .item_ref(player)
                .filter(|pet| pet.kind == PET_KIND)
                .ok_or(missing)?;
            if pet.pet_aptitude >= PROGRESSION_MAX_LEVEL {
                return Err(xlqy3_shared::tr!(fmt "宠物资质已达到最高{PROGRESSION_MAX_LEVEL}级"));
            }
            let level = &rules.pet_aptitude.levels[usize::from(pet.pet_aptitude)];
            Ok((
                level.level,
                rules.pet_aptitude.material.clone(),
                level.count,
            ))
        }
        Line::MountTier => {
            let missing = if matches!(slot, TargetSlot::Equip(_)) {
                xlqy3_shared::tr!("请先装备要升阶的坐骑")
            } else {
                xlqy3_shared::tr!("请先选择要升阶的坐骑")
            };
            let mount = slot
                .item_ref(player)
                .filter(|mount| mount.kind == MOUNT_KIND)
                .ok_or(missing)?;
            if mount.mount_tier >= PROGRESSION_MAX_LEVEL {
                return Err(xlqy3_shared::tr!(fmt "坐骑已达到最高{PROGRESSION_MAX_LEVEL}阶"));
            }
            let level = &rules.mount_tier.levels[usize::from(mount.mount_tier)];
            Ok((level.tier, rules.mount_tier.material.clone(), level.count))
        }
    }
}

/// Raise `line` one step on the equipped pet/mount.
pub(crate) fn raise(
    player: &mut PlayerState,
    rules: &PetMountRules,
    line: Line,
    today: i32,
) -> Result<String, String> {
    let slot = match line {
        Line::PetAptitude => TargetSlot::Equip(PET_SLOT),
        Line::MountTier => TargetSlot::Equip(MOUNT_SLOT),
    };
    raise_on(player, rules, line, slot, today)
}

/// Raise `line` one step on `slot` (equipped OR bag): take the material and
/// bump the item. All or nothing; returns the player-facing result text or refusal.
pub(crate) fn raise_on(
    player: &mut PlayerState,
    rules: &PetMountRules,
    line: Line,
    slot: TargetSlot,
    today: i32,
) -> Result<String, String> {
    let (level, material, count) = next_step_on(player, rules, line, slot)?;
    let mut next = player.clone();
    if !super::take_bag_items(&mut next, &material, u32::from(count), today) {
        return Err(xlqy3_shared::tr!(fmt "{material}不足{count}个"));
    }
    let (source, text) = match line {
        Line::PetAptitude => {
            let pet = slot.item_mut(&mut next).expect("checked pet");
            pet.pet_aptitude = level;
            let pet_name = if pet.pet_name.is_empty() {
                pet.name.clone()
            } else {
                pet.pet_name.clone()
            };
            (
                format!("{SOURCE_APTITUDE}:{level}"),
                xlqy3_shared::tr!(
                    "宠物「{}」资质提升到{level}级，宠物属性+{}%",
                    pet_name,
                    rules.aptitude_bonus_pct(level)
                ),
            )
        }
        Line::MountTier => {
            let mount = slot.item_mut(&mut next).expect("checked mount");
            mount.mount_tier = level;
            let mount_name = mount.name.clone();
            let bonus = rules.mount_tier_bonus(level).expect("declared tier");
            let mut text = xlqy3_shared::tr!(
                "坐骑「{}」升到{level}阶：生命+{}，攻击+{}，防御+{}，命中+{}，闪避+{}",
                mount_name, bonus.life, bonus.attack, bonus.defend, bonus.accuracy, bonus.dodge
            );
            if level == rules.mount_tier.visual_effect_tier {
                text.push_str(xlqy3_shared::tr!("，坐骑获得满阶光效标记"));
            }
            (format!("{SOURCE_MOUNT_TIER}:{level}"), text)
        }
    };
    super::ledger_spend(
        &mut next,
        source,
        today,
        0,
        vec![(material, u32::from(count))],
    );
    *player = next;
    Ok(text)
}

/// One-line status of the equipped pet for the 灵兽使者 page.
pub(crate) fn pet_status(player: &PlayerState, rules: &PetMountRules, today: i32) -> String {
    match player
        .inventory
        .equip
        .get(PET_SLOT)
        .and_then(Option::as_ref)
        .filter(|pet| pet.kind == PET_KIND)
    {
        Some(pet) => xlqy3_shared::tr!(
            "宠物{}：{}，资质{}级（属性+{}%）",
            if pet.pet_name.is_empty() {
                &pet.name
            } else {
                &pet.pet_name
            },
            if super::spring::active(pet, today) {
                xlqy3_shared::tr!(
                    "灵泉有效期至 {}",
                    super::spring::date_text(pet.pet_spring_expires_day)
                )
            } else {
                xlqy3_shared::tr!("未注入灵泉").to_owned()
            },
            pet.pet_aptitude,
            rules.aptitude_bonus_pct(pet.pet_aptitude)
        ),
        None => xlqy3_shared::tr!("未装备宠物").into(),
    }
}

/// One-line status of the equipped mount for the 灵兽使者 page.
pub(crate) fn mount_status(player: &PlayerState) -> String {
    match player
        .inventory
        .equip
        .get(MOUNT_SLOT)
        .and_then(Option::as_ref)
        .filter(|mount| mount.kind == MOUNT_KIND)
    {
        Some(mount) => xlqy3_shared::tr!("坐骑{}：{}阶", mount.name, mount.mount_tier),
        None => xlqy3_shared::tr!("未装备坐骑").into(),
    }
}
