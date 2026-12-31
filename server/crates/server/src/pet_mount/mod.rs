//! Pet and mount progression (docs/pet-mount-progression.md; design §8,
//! decisions 17–20).
//!
//! * [`spring`]: the timed 灵泉 buff on a pet item — while it lasts the
//!   equipped live pet heals a flat amount every few seconds — and the
//!   灵兽使者 exchanges on the 活动大使 that extend it.
//! * [`divine_regen`]: every summoned live 神兽 regains a fixed amount of
//!   life each second (owner request 2026-11-26).
//! * [`progression`]: 宠物资质 (percentage stat bonus) and 坐骑升阶 (flat stat
//!   bonus). 坐骑升级 60→90 uses the equipment line mechanism
//!   (`equipment_lines`), with the mount lines declared here.
//! * [`trials`]: the 灵兽谷 (pet) and 御风台 (mount) trial dungeons on the
//!   private instance system of `dungeon`.
//!
//! The rules come from versioned declarations validated at startup
//! ([`declaration`]); [`install`] publishes them process-wide because item
//! stat derivation (`equipment::EffectiveItemStats::from_source`) has no
//! world access.
pub(crate) mod declaration;
pub(crate) mod divine_regen;
pub(crate) mod progression;
pub(crate) mod spring;
pub(crate) mod trials;

#[cfg(test)]
mod divine_regen_tests;
#[cfg(test)]
mod progression_tests;
#[cfg(test)]
mod spring_tests;
#[cfg(test)]
pub(crate) mod trials_tests;

#[cfg(test)]
use std::sync::OnceLock;

pub(crate) use declaration::{
    ExchangeCost, FloorsDecl, Grade, PetMountRules, SpringRules, TrialCatalogue, TrialDecl,
    MOUNT_UPGRADE_FROM_TIERS,
};
use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::welfare::RewardGrant;

/// Source item kinds (`KmItem.h`).
pub(crate) const MOUNT_KIND: u8 = 7;
pub(crate) const PET_KIND: u8 = 8;
/// Equipment slots of the mount and the pet.
pub(crate) const MOUNT_SLOT: usize = 8;
pub(crate) const PET_SLOT: usize = 9;

/// Whether a boss dropped this mount: 一键回收 may not take it, unbound and
/// untouched as it is.
pub(crate) fn is_boss_mount(item: &ItemSlot) -> bool {
    item.kind == MOUNT_KIND && !item.innate_affixes.is_empty()
}

/// Where a targeted pet, mount, or equipment item sits in the player's inventory.
/// Supports upgrading both equipped AND bagged pets/mounts directly from the unified Workshop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetSlot {
    Equip(usize),
    Bag(usize),
}

impl TargetSlot {
    pub(crate) fn item_ref<'a>(self, player: &'a PlayerState) -> Option<&'a ItemSlot> {
        match self {
            Self::Equip(idx) => player.inventory.equip.get(idx).and_then(Option::as_ref),
            Self::Bag(idx) => player.inventory.bag.get(idx).and_then(Option::as_ref),
        }
    }

    pub(crate) fn item_mut<'a>(self, player: &'a mut PlayerState) -> Option<&'a mut ItemSlot> {
        match self {
            Self::Equip(idx) => player.inventory.equip.get_mut(idx).and_then(Option::as_mut),
            Self::Bag(idx) => player.inventory.bag.get_mut(idx).and_then(Option::as_mut),
        }
    }

    pub(crate) fn slot_mut<'a>(self, player: &'a mut PlayerState) -> Option<&'a mut Option<ItemSlot>> {
        match self {
            Self::Equip(idx) => player.inventory.equip.get_mut(idx),
            Self::Bag(idx) => player.inventory.bag.get_mut(idx),
        }
    }
}

/// Item frames carry the declared heal beside a pet's 灵泉 expiry (the
/// shared crate encodes item frames; start-up publishes it with the rules,
/// which it attaches to the item catalogue).
pub(crate) fn publish_spring_display(rules: &PetMountRules) {
    xlqy3_shared::pet_mount::install_spring_display(xlqy3_shared::pet_mount::SpringDisplay {
        heal: rules.spring.heal,
        interval_secs: rules.spring.interval_secs,
    });
}

/// The production declaration, loaded once for unit tests (what a test
/// item catalogue without attached rules answers).
#[cfg(test)]
pub(crate) fn test_rules_shared() -> &'static PetMountRules {
    static RULES: OnceLock<PetMountRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let rules = test_rules();
        publish_spring_display(&rules);
        rules
    })
}

#[cfg(test)]
pub(crate) fn test_rules() -> PetMountRules {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = test_items();
    PetMountRules::load(&data, items).expect("production pet/mount progression")
}

#[cfg(test)]
pub(crate) fn test_items() -> &'static crate::items::ItemCatalogue {
    static ITEMS: OnceLock<crate::items::ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::items::ItemCatalogue::load(&data).expect("items")
    })
}

/// Apply 宠物资质 / 坐骑升阶 to an item's derived stats. Called last by
/// `EffectiveItemStats::from_source`, so the bonus sits on top of every
/// source rule (level growth, class, binding, stars).
pub(crate) fn apply_item_bonus(
    rules: Option<&PetMountRules>,
    item: &ItemSlot,
    stats: &mut crate::equipment::EffectiveItemStats,
) {
    let Some(rules) = rules else {
        return;
    };
    if item.kind == PET_KIND && item.pet_aptitude > 0 {
        let pct = i64::from(rules.aptitude_bonus_pct(item.pet_aptitude));
        let raise = |value: &mut i32| {
            let raised = i64::from(*value) * (100 + pct) / 100;
            *value = raised.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        };
        raise(&mut stats.life);
        raise(&mut stats.accuracy);
        raise(&mut stats.dodge);
        for index in 0..stats.attack.len() {
            raise(&mut stats.attack[index]);
            raise(&mut stats.defend[index]);
        }
    }
    if item.kind == MOUNT_KIND {
        // Life is added by `mount_tier_life` instead: the source counts an
        // item's life only with its 增加生命 bit, and 升阶 life is unconditional.
        if let Some(bonus) = rules.mount_tier_bonus(item.mount_tier) {
            stats.accuracy = stats.accuracy.saturating_add(bonus.accuracy);
            stats.dodge = stats.dodge.saturating_add(bonus.dodge);
            for index in 0..=1 {
                stats.attack[index] = stats.attack[index].saturating_add(bonus.attack);
                stats.defend[index] = stats.defend[index].saturating_add(bonus.defend);
            }
        }
    }
}

/// 坐骑升阶 maximum-life bonus of a worn mount (added unconditionally by
/// `equipment::recalculate_player`).
pub(crate) fn mount_tier_life(rules: Option<&PetMountRules>, item: &ItemSlot) -> i32 {
    if item.kind != MOUNT_KIND {
        return 0;
    }
    rules
        .and_then(|rules| rules.mount_tier_bonus(item.mount_tier))
        .map_or(0, |bonus| bonus.life)
}

/// Whether a mount has reached the declared 10-阶 visual effect tier (the
/// effect itself is a later client task; clients derive it from
/// `mount_tier`).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn mount_has_tier_effect(rules: Option<&PetMountRules>, item: &ItemSlot) -> bool {
    item.kind == MOUNT_KIND
        && rules.is_some_and(|rules| item.mount_tier >= rules.mount_tier.visual_effect_tier)
}

/// Validate the durable pet/mount values of a save (fail closed): the daily
/// trial record and every item's 灵泉 expiry / 资质 / 阶.
pub(crate) fn validate_save(player: &PlayerState) -> anyhow::Result<()> {
    use anyhow::Context;
    player
        .trials
        .validate()
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("player '{}' has invalid trial progress", player.name))?;
    let inventory = &player.inventory;
    for item in inventory
        .equip
        .iter()
        .chain(&inventory.bag)
        .chain(&inventory.quick)
        .chain(&inventory.craft)
        .chain(&inventory.sale)
        .chain(&inventory.store)
        .chain(&inventory.trade)
        .flatten()
        .chain(inventory.cursor.iter())
        .chain(inventory.pending_pick_items.iter())
    {
        xlqy3_shared::pet_mount::validate_item(item)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("player '{}' has an invalid item", player.name))?;
    }
    Ok(())
}

/// Usable (unexpired) backpack quantity of `name`.
pub(crate) fn bag_count(player: &PlayerState, name: &str, today: i32) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name && !crate::inventory::is_expired(item, today))
        .map(|item| u32::from(item.quantity))
        .sum()
}

/// Take `count` of `name` from the backpack across stacks (source order).
/// All or nothing: returns false and changes nothing when short.
pub(crate) fn take_bag_items(player: &mut PlayerState, name: &str, count: u32, today: i32) -> bool {
    if bag_count(player, name, today) < count {
        return false;
    }
    player.inventory.normalize_source_item_order();
    let mut remaining = count;
    for index in player.inventory.source_ordered_bag_indices() {
        if remaining == 0 {
            break;
        }
        let Some(item) = player.inventory.bag[index].as_ref() else {
            continue;
        };
        if item.name != name || crate::inventory::is_expired(item, today) {
            continue;
        }
        let take = remaining.min(u32::from(item.quantity)) as u16;
        crate::crafting::consume_bag_at(&mut player.inventory, index, take);
        remaining -= u32::from(take);
    }
    true
}

/// Queue a reward-ledger row for a material spend (negative currency, the
/// items listed are the ones consumed), like 锻造神器's `forge_artifact`.
pub(crate) fn ledger_spend(
    player: &mut PlayerState,
    source: String,
    day: i32,
    numen: i64,
    items: Vec<(String, u32)>,
) {
    player.welfare.pending_grants.push(RewardGrant {
        source,
        day,
        numen: -numen,
        items,
        ..RewardGrant::default()
    });
}
