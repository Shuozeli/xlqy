//! Authoritative Windows-compatible equipment transactions and stat rebuilds.
//!
//! `GetSpcState` starts from zero on every pass. This module keeps the same
//! boundary: item-instance modifiers are derived into local accumulators and
//! assigned once, so reconnects, repeated recalculation, and swaps cannot
//! compound equipment bonuses.

use std::fmt;

use xlqy3_shared::{
    models::{Gender, ItemContainer, ItemSlot, PlayerState},
    v3::{perks::Perks, pets_gacha::active_mythic_passive},
    wu_xing::WuXing,
};

use crate::{
    inventory::{is_expired, source_profession, ItemChange},
    items::{ItemCatalogue, ItemDefinition, ItemStats, SOURCE_EQUIPMENT_KIND_MAX},
};

pub const SOURCE_EQUIPMENT_SLOTS: usize = 10;
const SOURCE_SLOT_KINDS: [u8; SOURCE_EQUIPMENT_SLOTS] = [0, 1, 2, 2, 3, 4, 5, 6, 7, 8];
const SOURCE_ASCENSION_REQUIREMENT_FLOORS: [i32; 6] = [60, 70, 80, 90, 120, 150];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquipmentError(pub &'static str);

impl fmt::Display for EquipmentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for EquipmentError {}

type EquipmentResult<T> = Result<T, EquipmentError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EffectiveItemStats {
    pub(crate) attack: [i32; 6],
    pub(crate) defend: [i32; 6],
    pub(crate) accuracy: i32,
    pub(crate) dodge: i32,
    pub(crate) life: i32,
    pub(crate) thew: i32,
    pub(crate) mana: i32,
    pub(crate) luck: i32,
    pub(crate) restore: [i32; 4],
    pub(crate) fetch: [i32; 4],
    pub(crate) enhance: [i32; 4],
    pub(crate) wear_max: i32,
    pub(crate) gem_max: i32,
}

impl EffectiveItemStats {
    /// `pet_mount`: the 宠物资质 / 坐骑升阶 rules
    /// (`ItemCatalogue::pet_mount_rules`); none: no progression bonus.
    pub(crate) fn from_source(
        item: &ItemSlot,
        definition: &ItemDefinition,
        pet_mount: Option<&crate::pet_mount::PetMountRules>,
    ) -> Self {
        let ItemStats {
            attack,
            defend,
            accuracy,
            dodge,
            life,
            thew,
            mana,
            luck,
            restore,
            fetch,
            enhance,
            durability_max,
            gem_max,
            ..
        } = definition.stats;
        let mut result = Self {
            attack,
            defend,
            accuracy,
            dodge,
            life,
            thew,
            mana,
            luck,
            restore,
            fetch,
            enhance,
            wear_max: durability_max,
            gem_max,
        };

        // KsItem::InitItemData applies pet growth before class, binding, and
        // strengthening. Every operation intentionally uses the value as it
        // exists at that point, preserving source integer truncation.
        if item.kind == 8 {
            let level = i32::from(item.pet_level);
            result.life += level * result.life * 10 / 100;
            result.accuracy += level * result.accuracy * 5 / 100;
            result.dodge += level * result.dodge * 5 / 100;
            for index in 0..=1 {
                result.attack[index] += level * result.attack[index] * 3 / 100;
                result.defend[index] += level * result.defend[index] * 10 / 100;
            }
        }

        let item_class = if item.kind >= 11 { 0 } else { item.item_class };
        let quality = if item.kind >= 11 { 0 } else { item.quality };
        let score = item_class * 5 + quality;
        if score != 0 {
            result.life += score * result.life / 10;
            result.accuracy += score * result.accuracy / 10;
            result.dodge += score * result.dodge / 10;
            result.wear_max += score * result.wear_max / 10;
            for index in 0..=1 {
                result.attack[index] += score * result.attack[index] / 10;
                result.defend[index] += score * result.defend[index] / 10;
            }
        }

        if item.bound {
            result.life += result.life / 10;
            result.accuracy += result.accuracy / 10;
            result.dodge += result.dodge / 10;
            result.wear_max += result.wear_max / 10;
            for index in 0..=1 {
                result.attack[index] += result.attack[index] / 10;
                result.defend[index] += result.defend[index] / 10;
            }
        }

        if item_class != 0 {
            result.gem_max = item_class * 2 + 1;
            result.life += result.life * item_class / 5;
            result.thew += result.thew * item_class / 5;
            result.mana += result.mana * item_class / 5;
            for value in &mut result.enhance {
                *value += *value * item_class / 5;
            }
            for index in 2..=4 {
                result.attack[index] += result.attack[index] * item_class / 5;
                result.defend[index] += result.defend[index] * item_class / 5;
            }
        }

        if item.enchant > 0 {
            // The selected C++ build uses float `pow(1.15f, star)` followed by
            // compound assignment to int, which truncates toward zero.
            let multiplier = 1.15_f32.powi(i32::from(item.enchant));
            for index in 0..=4 {
                result.attack[index] = (result.attack[index] as f32 * multiplier) as i32;
                result.defend[index] = (result.defend[index] as f32 * multiplier) as i32;
            }
            result.life = (result.life as f32 * multiplier) as i32;
            result.thew = (result.thew as f32 * multiplier) as i32;
            result.mana = (result.mana as f32 * multiplier) as i32;
            result.accuracy = (result.accuracy as f32 * multiplier) as i32;
            result.dodge = (result.dodge as f32 * multiplier) as i32;
            for value in &mut result.enhance {
                *value = (*value as f32 * multiplier) as i32;
            }
        }
        // Remake progression (宠物资质, 坐骑升阶) on top of every source rule.
        crate::pet_mount::apply_item_bonus(pet_mount, item, &mut result);
        result
    }
}

/// Source `ITEM_WEAPON` kind (`KmItem.h`).
pub const SOURCE_ITEM_WEAPON: u8 = 6;

/// Result of one source `SubWeaponWear` call.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WeaponWearOutcome {
    /// One durability point was lost (`NM_SPC_EQUIP_ITEM` was sent).
    pub durability_changed: bool,
    /// Durability reached zero (`SendSpcState`): the weapon contributes no
    /// stats until repaired, which `recalculate_player` applies.
    pub broke: bool,
}

/// Source `SubWeaponWear` (GameMain.cpp:13903), called with the hit's life
/// value from `NpcBeAttackBySpc` and `SpcBeAttackByMpc`. Each equipped weapon
/// accumulates `m_Hurt`; once it reaches the item's `伤害` (`m_HurtMax`) the
/// accumulator resets and one durability point is lost if any remains.
pub fn sub_weapon_wear(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    life: i32,
) -> WeaponWearOutcome {
    let mut outcome = WeaponWearOutcome::default();
    for item in player.inventory.equip.iter_mut().flatten() {
        if item.kind != SOURCE_ITEM_WEAPON {
            continue;
        }
        let hurt_max = catalogue
            .definition(&item.name)
            .map_or(0, |definition| definition.stats.hurt_max);
        item.hurt = item.hurt.saturating_add(life);
        if item.hurt >= hurt_max {
            item.hurt = 0;
            if item.wear > 0 {
                item.wear -= 1;
                outcome.durability_changed = true;
                outcome.broke = item.wear == 0;
                break;
            }
        }
    }
    outcome
}

/// Source `ITEM_ADORN` / `ITEM_RING` kinds (`KmItem.h`).
const SOURCE_ITEM_ADORN: u8 = 1;
const SOURCE_ITEM_RING: u8 = 2;

/// Source `SubEquipWear` (GameMain.cpp:13868), called with the clamped hit
/// life when an NPC (4909) or a player (4995) hits this player. Armour pieces
/// (kinds below the weapon, except adornments and rings) accumulate `m_Hurt`;
/// the first one to reach its `伤害` limit loses one durability point and moves
/// to the tail of the list, so the next wear starts at the following piece.
/// `natural` is the source `NuitHurt` flag of the ten-online-minute tick
/// (GameMain.cpp:12268): each piece also adds its `单位伤害` (`m_NuitHurt`).
pub fn sub_equip_wear(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    life: i32,
    natural: bool,
) -> WeaponWearOutcome {
    let mut outcome = WeaponWearOutcome::default();
    let slots = player.inventory.equip.len();
    if slots == 0 {
        return outcome;
    }
    let start = usize::from(player.equip_wear_cursor) % slots;
    for offset in 0..slots {
        let index = (start + offset) % slots;
        let Some(item) = player.inventory.equip[index].as_mut() else {
            continue;
        };
        if item.kind >= SOURCE_ITEM_WEAPON
            || item.kind == SOURCE_ITEM_ADORN
            || item.kind == SOURCE_ITEM_RING
        {
            continue;
        }
        let (hurt_max, unit_hurt) = catalogue
            .definition(&item.name)
            .map_or((0, 0), |definition| {
                (definition.stats.hurt_max, definition.stats.unit_hurt)
            });
        item.hurt = item.hurt.saturating_add(life);
        if natural {
            item.hurt = item.hurt.saturating_add(unit_hurt);
        }
        if item.hurt >= hurt_max {
            item.hurt = 0;
            if item.wear > 0 {
                item.wear -= 1;
                outcome.durability_changed = true;
                outcome.broke = item.wear == 0;
                player.equip_wear_cursor = u8::try_from((index + 1) % slots).unwrap_or(0);
                break;
            }
        }
    }
    outcome
}

pub fn expected_kind(equip_slot: u8) -> Option<u8> {
    SOURCE_SLOT_KINDS.get(usize::from(equip_slot)).copied()
}

pub(crate) fn default_slot_for_kind(kind: u8) -> Option<u8> {
    match kind {
        0..=2 => Some(kind),
        3..=SOURCE_EQUIPMENT_KIND_MAX => Some(kind + 1),
        _ => None,
    }
}

/// The level an item requires to equip. **XLQY2 rule (owner, 2026-12-07):
/// enhancement stars never raise it**: whatever an item's stars, the
/// requirement is the item's own level (the template level; a pet's level
/// less faith above 150). The original (`SpcCanEquipItem`,
/// `KmItem::CanEquip`) added two levels per star; this game does not, for
/// equipment and pets alike. Every level requirement the server checks or
/// shows goes through here.
pub(crate) fn equip_level_requirement(definition: &ItemDefinition, item: &ItemSlot) -> i32 {
    if definition.kind.source_id == 8 {
        crate::pets::source_item_level(item)
    } else {
        definition.requirements.level
    }
}

fn effective_requirement_level(player: &PlayerState) -> i32 {
    let mut level = i32::from(player.level);
    let ascension = player.asc_class as usize;
    if ascension > 0 {
        level = level.max(SOURCE_ASCENSION_REQUIREMENT_FLOORS[ascension - 1]);
    }
    level
}

pub fn validate_equippable(
    player: &PlayerState,
    catalogue: &ItemCatalogue,
    item: &ItemSlot,
    equip_slot: u8,
    today: i32,
) -> EquipmentResult<()> {
    let Some(kind) = expected_kind(equip_slot) else {
        return Err(EquipmentError("invalid-equipment-slot"));
    };
    let definition = catalogue
        .validate_slot(item)
        .map_err(|_| EquipmentError("invalid-source-item"))?;
    if item.quantity != 1 || definition.kind.source_id > SOURCE_EQUIPMENT_KIND_MAX {
        return Err(EquipmentError("equipment-must-be-single"));
    }
    if definition.kind.source_id != kind {
        return Err(EquipmentError("wrong-equipment-slot"));
    }
    if definition.requirements.gender != 0
        && definition.requirements.gender
            != match player.gender {
                Gender::Male => 1,
                Gender::Female => 2,
            }
    {
        return Err(EquipmentError("sex-requirement"));
    }
    if definition.requirements.profession != 0
        && definition.requirements.profession != source_profession(player.profession)
    {
        return Err(EquipmentError("profession-requirement"));
    }
    if equip_level_requirement(definition, item) > effective_requirement_level(player) {
        return Err(EquipmentError("level-requirement"));
    }
    // Source `KmItem::GetHint` compares the requirement with `GpSpc->m_Soul`
    // etc., and the server fills those from `m_Soul + m_Enhance[3]`
    // (GameMain.cpp:6008-6011, enhancements floored at 0 at 5339-5342), so
    // the requirement is met by base plus current equipment enhancement —
    // the same totals the status window shows.
    let attribute = |base: i32, index: usize| {
        base.saturating_add(player.equipment_enhance[index].max(0))
    };
    if definition.requirements.strength > attribute(player.strength, 0) {
        return Err(EquipmentError("strength-requirement"));
    }
    if definition.requirements.celerity > attribute(player.celerity, 1) {
        return Err(EquipmentError("celerity-requirement"));
    }
    if definition.requirements.body > attribute(player.body, 2) {
        return Err(EquipmentError("body-requirement"));
    }
    if definition.requirements.soul > attribute(player.soul, 3) {
        return Err(EquipmentError("soul-requirement"));
    }
    if item.wear_max > 0 && item.wear == 0 {
        return Err(EquipmentError("broken"));
    }
    if item.kind == 8 && item.pet_life == 0 {
        return Err(EquipmentError("dead-pet"));
    }
    if is_expired(item, today) {
        return Err(EquipmentError("equip-expired"));
    }
    Ok(())
}

fn valid_equipment<'a>(
    player: &'a PlayerState,
    catalogue: &'a ItemCatalogue,
) -> impl Iterator<Item = (usize, &'a ItemSlot, &'a ItemDefinition)> + 'a {
    player
        .inventory
        .equip
        .iter()
        .enumerate()
        .filter_map(move |(slot, item)| {
            let item = item.as_ref()?;
            if item.quantity != 1 || expected_kind(slot as u8) != Some(item.kind) {
                return None;
            }
            let definition = catalogue.validate_slot(item).ok()?;
            (definition.kind.source_id == item.kind).then_some((slot, item, definition))
        })
}

/// Whether `cloth_appearance` holds a transformed body (`ChangeBody`/`SetBody`, high byte 1..=6).
pub fn is_body_transformed(cloth_appearance: u16) -> bool {
    (1..=6).contains(&(cloth_appearance >> 8))
}

/// Clear a transformed body (high byte 1..=6) and rebuild clothes, weapon,
/// and mount appearances from equipped slots 5/7/8. Leaves the player
/// dismounted at base speed, matching the source `RevertBody` opcode.
/// Returns `true` when the player was transformed and reverted.
pub fn revert_body_transform(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    today: i32,
) -> bool {
    if !is_body_transformed(player.cloth_appearance) {
        return false;
    }
    player.cloth_appearance = 0;
    let mount_id = valid_equipment(player, catalogue)
        .find(|(slot, _, _)| *slot == 8)
        .and_then(|(_, _, definition)| u8::try_from(definition.equip_id).ok())
        .unwrap_or(0);
    player.mount_id = mount_id;
    player.mount_active = false;
    crate::effects::set_own_speed(player, crate::mounts::SOURCE_BASE_SPEED);
    recalculate_player(player, catalogue, today);
    true
}

/// Rebuild the source `m_Cloth`/`m_Weapon` projection from authoritative
/// equipment. `ChangeBody` owns the high-byte transformed body until
/// `RevertBody`, but it still clears the weapon layer immediately.
///
/// Clothes can carry a high byte of their own (the wedding outfits, body 8).
/// That body goes when the clothes go, so only a body of a transformation
/// (1-6) is kept here.
pub fn project_source_equipment_appearance(player: &mut PlayerState, catalogue: &ItemCatalogue) {
    if (1..=6).contains(&(player.cloth_appearance >> 8)) {
        player.weapon_appearance = 0;
        project_source_equipment_classes(player, catalogue);
        return;
    }

    let mut cloth = 0_u16;
    let mut weapon = 0_u16;
    for (slot, _, definition) in valid_equipment(player, catalogue) {
        let Ok(appearance) = u16::try_from(definition.equip_id) else {
            continue;
        };
        match slot {
            5 => cloth = appearance,
            7 => weapon = appearance,
            _ => {}
        }
    }
    player.cloth_appearance = cloth;
    player.weapon_appearance = weapon;
    project_source_equipment_classes(player, catalogue);
}

/// Source `m_ClothClass`/`m_WeaponClass` (GameServer GameMain.cpp:7998-8007)
/// as the client shows them (blade2 KmNpc.cpp:2013-2064): the slot-5/slot-7
/// item class 1 法 .. 4 神, hidden for a transformed body (high byte 1-6), the
/// wedding outfit (8), a missing clothes/weapon id, or a class without art.
fn project_source_equipment_classes(player: &mut PlayerState, catalogue: &ItemCatalogue) {
    let mut classes = [0_u8; 2];
    for (slot, item, _) in valid_equipment(player, catalogue) {
        let class = u8::try_from(item.item_class)
            .ok()
            .filter(|class| (1..=4).contains(class))
            .unwrap_or(0);
        match slot {
            5 => classes[0] = class,
            7 => classes[1] = class,
            _ => {}
        }
    }
    let body = player.cloth_appearance >> 8;
    let hidden = (1..=6).contains(&body) || body == 8;
    player.cloth_class = if hidden || player.cloth_appearance & 0xff == 0 {
        0
    } else {
        classes[0]
    };
    player.weapon_class = if hidden || player.weapon_appearance & 0xff == 0 {
        0
    } else {
        classes[1]
    };
}

fn item_effects_active(item: &ItemSlot, today: i32) -> bool {
    !(item.kind == 8 && item.pet_life == 0)
        && !(item.wear_max > 0 && item.wear == 0)
        && !is_expired(item, today)
}

fn source_sub_wu_xing(item: WuXing, target: WuXing) -> bool {
    !matches!(item, WuXing::Unspecified | WuXing::None) && item.conquers() == target
}

fn source_add_wu_xing(item: WuXing, target: WuXing) -> bool {
    !matches!(item, WuXing::Unspecified | WuXing::None) && item.generates() == target
}

fn turned_wu_relation_state(player: &PlayerState) -> [bool; 2] {
    [
        player.effects.timers[crate::effects::TIMER_TURN_ATTACK_WU] > 0,
        player.effects.timers[crate::effects::TIMER_TURN_DEFEND_WU] > 0,
    ]
}

/// The source rebuilds `GetSpcState` when a 反转五行 state starts
/// (`SendSpcState`, GameMain.cpp:2402) and ends (12051-12060). Recompute the
/// totals when the turned states differ from the ones they were built under.
pub(crate) fn refresh_turned_wu_relation(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    today: i32,
) -> bool {
    if turned_wu_relation_state(player) == player.source_turned_wu_relation {
        return false;
    }
    recalculate_player(player, catalogue, today);
    true
}

/// Rebuild the selected server's equipment/base-stat portion of
/// `GetSpcState`. Skill and transient-effect additions remain in `effects`.
pub fn recalculate_player(player: &mut PlayerState, catalogue: &ItemCatalogue, today: i32) {
    project_source_equipment_appearance(player, catalogue);
    let mut attack = [0_i32; 6];
    let mut defend = [0_i32; 6];
    let mut accuracy = 0_i32;
    let mut dodge = 0_i32;
    let mut life_max = 0_i32;
    let mut thew_max = 0_i32;
    let mut mana_max = 0_i32;
    let dander_max = 0_i32;
    let mut luck = 0_i32;
    let mut enhance = [0_i32; 4];
    let mut restore = [0_i32; 3];
    let mut fetch = [0_i32; 3];
    let mut attack_element = WuXing::None;
    let mut defend_element = WuXing::None;
    // 洗练 lines of worn equipment and mounts (equipment progression v2).
    let mut refine = crate::equipment_progression::refine::RefineBonus::default();

    for (_, item, definition) in valid_equipment(player, catalogue) {
        if !item_effects_active(item, today) {
            continue;
        }
        if item.kind != 8 {
            refine.add(&item.refine_lines);
        }
        let stats = EffectiveItemStats::from_source(item, definition, catalogue.pet_mount_rules());
        if item.kind == 6 {
            attack_element = item.wu_xing;
        } else if item.kind == 4 {
            defend_element = item.wu_xing;
        }
        if item.kind != 8 {
            let inlay = crate::equipment_progression::inlay::item_bonuses(item);
            attack[0] += stats.attack[0];
            attack[1] += stats.attack[1];
            defend[0] += stats.defend[0];
            defend[1] += stats.defend[1];
            for index in 0..4 {
                if item.appearance_flags & (1 << (index + 12)) != 0 {
                    attack[index + 2] += stats.attack[index + 2];
                }
                if item.appearance_flags & (1 << (index + 16)) != 0 {
                    defend[index + 2] += stats.defend[index + 2];
                }
            }
            for index in 0..3 {
                attack[index + 2] += inlay.elem_attack[index];
                defend[index + 2] += inlay.elem_defend[index];
            }
            accuracy += stats.accuracy;
            dodge += stats.dodge;
            if item.appearance_flags & (1 << 20) != 0 {
                life_max += stats.life;
            }
            life_max += inlay.life;
            // 坐骑升阶 (remake progression) life needs no 增加生命 bit.
            life_max += crate::pet_mount::mount_tier_life(catalogue.pet_mount_rules(), item);
            if item.appearance_flags & (1 << 21) != 0 {
                thew_max += stats.thew;
            }
            thew_max += inlay.thew;
            if item.appearance_flags & (1 << 22) != 0 {
                mana_max += stats.mana;
            }
            mana_max += inlay.mana;
            for index in 0..4 {
                enhance[index] += inlay.enhance[index];
            }
            for index in 0..3 {
                restore[index] += inlay.restore[index];
                fetch[index] += inlay.fetch[index];
            }
        }
        for index in 0..4 {
            if item.appearance_flags & (1 << index) != 0 {
                enhance[index] += stats.enhance[index];
            }
            if index < 3 && item.appearance_flags & (1 << (index + 4)) != 0 {
                restore[index] += stats.restore[index];
            }
            if index < 3 && item.appearance_flags & (1 << (index + 8)) != 0 {
                fetch[index] += stats.fetch[index];
            }
        }
        luck += stats.luck;
    }

    // The source takes these four 5% checkpoints once, then applies one fixed
    // addition/subtraction for every equipped element relation. Its second
    // pass intentionally does not re-check expiry.
    // `GetSpcState` applies 反转五行 to m_AttackWuXing/m_DefendWuXing before
    // this pass (GameMain.cpp:5243-5246). The stored elements stay unturned:
    // `effects::effective_player_stats` turns them for the damage path.
    let turned = turned_wu_relation_state(player);
    player.source_turned_wu_relation = turned;
    let relation_attack_element = if turned[0] {
        crate::effects::source_turn(attack_element)
    } else {
        attack_element
    };
    let relation_defend_element = if turned[1] {
        crate::effects::source_turn(defend_element)
    } else {
        defend_element
    };
    let relation_attack = [attack[0] / 20, attack[1] / 20];
    let relation_defend = [defend[0] / 20, defend[1] / 20];
    for (_, item, _) in valid_equipment(player, catalogue) {
        if (item.kind == 8 && item.pet_life == 0) || (item.wear_max > 0 && item.wear == 0) {
            continue;
        }
        for index in 0..=1 {
            if source_sub_wu_xing(item.wu_xing, relation_attack_element) {
                attack[index] -= relation_attack[index];
            } else if source_add_wu_xing(item.wu_xing, relation_attack_element) {
                attack[index] += relation_attack[index];
            }
            if source_sub_wu_xing(item.wu_xing, relation_defend_element) {
                defend[index] -= relation_defend[index];
            } else if source_add_wu_xing(item.wu_xing, relation_defend_element) {
                defend[index] += relation_defend[index];
            }
        }
    }

    let mut totals = xlqy3_shared::formulas::SourceEquipmentTotals {
        attack,
        defend,
        accuracy,
        dodge,
        life_max,
        thew_max,
        mana_max,
        dander_max,
        luck,
        enhance,
        restore,
        fetch,
        attack_element,
        defend_element,
    };
    // The character contribution is shared with `formulas::add_exp`, which
    // reuses this cached equipment aggregate on level-up.
    xlqy3_shared::formulas::apply_source_character_stats(player, &totals);
    if !refine.is_empty() {
        // Percent 洗练 lines scale the finished character values above.
        refine.apply(&mut totals, player);
        xlqy3_shared::formulas::apply_source_character_stats(player, &totals);
    }
    player.equipment_totals = totals;
    player.perks = worn_perks(player, catalogue, today);
    let speed = crate::mounts::own_speed(player, mount_bonus(player, catalogue), today);
    crate::effects::set_own_speed(player, speed);
}

/// The speed the worn mount adds; the mount catalogue checks at start that
/// both catalogues agree on it.
fn mount_bonus(player: &PlayerState, catalogue: &ItemCatalogue) -> i8 {
    let slot = player.inventory.equip.get(usize::from(MOUNT_SLOT));
    let mount = slot.and_then(Option::as_ref);
    mount
        .filter(|item| item.kind == 7 && item.quantity == 1)
        .and_then(|item| catalogue.definition(&item.name))
        .and_then(|definition| i8::try_from(definition.stats.speed).ok())
        .unwrap_or(0)
}

/// The 3.0 attributes and 24 h enchantments of everything worn that works,
/// and the passive of a mythic pet that is alive.
fn worn_perks(player: &PlayerState, catalogue: &ItemCatalogue, today: i32) -> Perks {
    let rules = &crate::v3_config::current().equipment_rules;
    let mut perks = Perks::default();
    let passives = &crate::v3_config::current().pets_gacha;
    for (slot, item, _) in valid_equipment(player, catalogue) {
        if !item_effects_active(item, today) {
            continue;
        }
        perks.wear(item, rules);
        if slot == crate::pet_mount::PET_SLOT {
            if let Some(passive) = active_mythic_passive(&item.name, passives) {
                perks.pet(passive);
            }
        }
    }
    perks.cap(&rules.perk_caps);
    perks
}

fn take_item(
    player: &mut PlayerState,
    container: ItemContainer,
    slot: u16,
) -> EquipmentResult<ItemSlot> {
    let slots = match container {
        ItemContainer::Bag => &mut player.inventory.bag,
        ItemContainer::Equip => &mut player.inventory.equip,
        // Combined.cpp OnMouseDown takes GpEquip's pick item from any list,
        // so worn equipment swaps directly with the 生活技能 box.
        ItemContainer::Craft => &mut player.inventory.craft,
        ItemContainer::Quick => return Err(EquipmentError("quick-equipment-swap-forbidden")),
        ItemContainer::Cursor
        | ItemContainer::Sale
        | ItemContainer::Store
        | ItemContainer::Trade => return Err(EquipmentError("craft-equipment-swap-forbidden")),
        ItemContainer::Unspecified => return Err(EquipmentError("invalid-container")),
    };
    slots
        .get_mut(usize::from(slot))
        .ok_or(EquipmentError("invalid-source-slot"))?
        .take()
        .ok_or(EquipmentError("empty-source-slot"))
}

fn destination_mut(
    player: &mut PlayerState,
    container: ItemContainer,
    slot: u16,
) -> EquipmentResult<&mut Option<ItemSlot>> {
    let slots = match container {
        ItemContainer::Bag => &mut player.inventory.bag,
        ItemContainer::Equip => &mut player.inventory.equip,
        // Combined.cpp OnMouseDown takes GpEquip's pick item from any list,
        // so worn equipment swaps directly with the 生活技能 box.
        ItemContainer::Craft => &mut player.inventory.craft,
        ItemContainer::Quick => return Err(EquipmentError("quick-equipment-swap-forbidden")),
        ItemContainer::Cursor
        | ItemContainer::Sale
        | ItemContainer::Store
        | ItemContainer::Trade => return Err(EquipmentError("craft-equipment-swap-forbidden")),
        ItemContainer::Unspecified => return Err(EquipmentError("invalid-container")),
    };
    slots
        .get_mut(usize::from(slot))
        .ok_or(EquipmentError("invalid-destination-slot"))
}

/// Atomic bag/equipment or equipment/equipment swap. At least one endpoint
/// must be equipment; ordinary bag/quick movement stays in `inventory`.
pub fn move_item(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    from_container: ItemContainer,
    from_slot: u16,
    to_container: ItemContainer,
    to_slot: u16,
    today: i32,
) -> EquipmentResult<ItemChange> {
    if !player.inventory.has_source_geometry() {
        return Err(EquipmentError("invalid-inventory-geometry"));
    }
    if from_container != ItemContainer::Equip && to_container != ItemContainer::Equip {
        return Err(EquipmentError("equipment-operation-required"));
    }
    if from_container == to_container && from_slot == to_slot {
        let item = player
            .inventory
            .equip
            .get(usize::from(from_slot))
            .and_then(Option::as_ref)
            .ok_or(EquipmentError("empty-source-slot"))?;
        validate_equippable(
            player,
            catalogue,
            item,
            u8::try_from(from_slot).map_err(|_| EquipmentError("invalid-equipment-slot"))?,
            today,
        )?;
        return Ok(ItemChange {
            name: item.name.clone(),
            quantity: item.quantity,
        });
    }

    // KmEquip::OnEquipClick / AutoEquipItem (Equip.cpp:215-219, 698-702):
    // while riding, equipment slot 8 can be neither emptied nor replaced.
    let touches_mount_slot = (from_container == ItemContainer::Equip
        && from_slot == u16::from(MOUNT_SLOT))
        || (to_container == ItemContainer::Equip && to_slot == u16::from(MOUNT_SLOT));
    if touches_mount_slot && player.is_mounted() {
        return Err(EquipmentError("mount-change-while-mounted"));
    }

    let mut next = player.clone();
    next.inventory.normalize_source_item_order();
    let moving = take_item(&mut next, from_container, from_slot)?;
    next.inventory
        .note_source_item_removed(moving.source_instance_id);
    catalogue
        .validate_slot(&moving)
        .map_err(|_| EquipmentError("invalid-source-item"))?;
    if to_container == ItemContainer::Equip {
        validate_equippable(
            &next,
            catalogue,
            &moving,
            u8::try_from(to_slot).map_err(|_| EquipmentError("invalid-equipment-slot"))?,
            today,
        )?;
        require_stand_for_formal_wear(player, catalogue, &moving)?;
    }
    let swapped = destination_mut(&mut next, to_container, to_slot)?.replace(moving.clone());
    if let Some(swapped) = swapped.as_ref() {
        next.inventory
            .note_source_item_removed(swapped.source_instance_id);
        catalogue
            .validate_slot(swapped)
            .map_err(|_| EquipmentError("invalid-source-item"))?;
        if from_container == ItemContainer::Equip {
            validate_equippable(
                &next,
                catalogue,
                swapped,
                u8::try_from(from_slot).map_err(|_| EquipmentError("invalid-equipment-slot"))?,
                today,
            )?;
            require_stand_for_formal_wear(player, catalogue, swapped)?;
        }
    }
    next.inventory
        .note_source_item_appended(to_container, moving.source_instance_id);
    *destination_mut(&mut next, from_container, from_slot)? = swapped;
    let swapped_source_instance_id = destination_mut(&mut next, from_container, from_slot)?
        .as_ref()
        .map(|item| item.source_instance_id);
    if let Some(source_instance_id) = swapped_source_instance_id {
        next.inventory
            .note_source_item_appended(from_container, source_instance_id);
    }
    recalculate_player(&mut next, catalogue, today);
    *player = next;
    Ok(ItemChange {
        name: moving.name,
        quantity: moving.quantity,
    })
}

/// Equipment slot 8, the 坐骑/宠物 slot (`m_EquipIndex == 8`).
pub const MOUNT_SLOT: u8 = 8;

/// Source `m_Equip` above which an outfit is a 礼服 (Equip.cpp:224, 704).
pub const FORMAL_WEAR_EQUIP_ID: i32 = 2048;

/// `m_Equip > 2048 && (m_State != NPC_STAND || m_Mount > 255)`:
/// `只有在站立状态下才能穿礼服` (Equip.cpp:224-229, 704-708).
fn require_stand_for_formal_wear(
    player: &PlayerState,
    catalogue: &ItemCatalogue,
    item: &ItemSlot,
) -> EquipmentResult<()> {
    let formal = catalogue
        .validate_slot(item)
        .is_ok_and(|definition| definition.equip_id > FORMAL_WEAR_EQUIP_ID);
    let standing = matches!(
        player.entity_state,
        xlqy3_shared::models::EntityState::Unspecified | xlqy3_shared::models::EntityState::Stand
    );
    if formal && (!standing || player.is_mounted()) {
        return Err(EquipmentError("formal-wear-requires-stand"));
    }
    Ok(())
}

pub fn equip_from_bag(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    bag_slot: u16,
    today: i32,
) -> EquipmentResult<ItemChange> {
    let item = player
        .inventory
        .bag
        .get(usize::from(bag_slot))
        .and_then(Option::as_ref)
        .ok_or(EquipmentError("empty-source-slot"))?;
    // A player wears two rings: a second ring fills an empty 戒指2 instead of
    // swapping out the worn 戒指1 (players expect both slots to be used).
    let mut equip_slot =
        default_slot_for_kind(item.kind).ok_or(EquipmentError("item-not-equipment"))?;
    if item.kind == 2
        && player.inventory.equip.get(2).is_some_and(Option::is_some)
        && player.inventory.equip.get(3).is_some_and(Option::is_none)
    {
        equip_slot = 3;
    }
    move_item(
        player,
        catalogue,
        ItemContainer::Bag,
        bag_slot,
        ItemContainer::Equip,
        u16::from(equip_slot),
        today,
    )
}

pub fn unequip_to_bag(
    player: &mut PlayerState,
    catalogue: &ItemCatalogue,
    equip_slot: u8,
    today: i32,
) -> EquipmentResult<ItemChange> {
    let bag_slot = player
        .inventory
        .bag
        .iter()
        .position(Option::is_none)
        .ok_or(EquipmentError("inventory-full"))? as u16;
    move_item(
        player,
        catalogue,
        ItemContainer::Equip,
        u16::from(equip_slot),
        ItemContainer::Bag,
        bag_slot,
        today,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use xlqy3_shared::models::{AscClass, Profession};

    fn source_data() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn catalogue() -> ItemCatalogue {
        ItemCatalogue::load(&source_data()).expect("source items")
    }

    fn armour_definitions(catalogue: &ItemCatalogue) -> Vec<String> {
        catalogue
            .definitions()
            .filter(|definition| {
                let kind = definition.kind.source_id;
                kind < SOURCE_ITEM_WEAPON && kind != 1 && kind != 2
            })
            .map(|definition| definition.name.clone())
            .take(2)
            .collect()
    }

    #[test]
    fn enhancement_stars_never_raise_the_level_requirement() {
        // Arrange: XLQY2 rule (owner, 2026-12-07): a 10-star item needs only
        // its own level; the original asked for two more levels per star.
        let catalogue = catalogue();
        let definition = catalogue
            .definitions()
            .find(|d| {
                let r = &d.requirements;
                d.kind.source_id < 8
                    && r.level >= 10
                    && (r.gender, r.profession, r.numen) == (0, 0, 0)
                    && (r.strength, r.celerity, r.body, r.soul) == (0, 0, 0, 0)
            })
            .expect("an equipment template with only a level requirement");
        let slot = default_slot_for_kind(definition.kind.source_id).expect("equipment slot");
        let mut item = catalogue.new_slot(&definition.name, 1).expect("item");
        item.enchant = 10;
        let level = u8::try_from(definition.requirements.level).expect("level fits u8");
        let at_level = PlayerState { level, ..PlayerState::default() };
        let one_below = PlayerState { level: level - 1, ..PlayerState::default() };

        // Act
        let accepted = validate_equippable(&at_level, &catalogue, &item, slot, 20_000);
        let rejected = validate_equippable(&one_below, &catalogue, &item, slot, 20_000);

        // Assert
        assert_eq!(accepted, Ok(()));
        assert_eq!(rejected, Err(EquipmentError("level-requirement")));
    }

    #[test]
    fn armour_wear_skips_weapons_rings_and_adornments() {
        // Arrange: only a weapon is equipped.
        let catalogue = catalogue();
        let weapon = catalogue
            .definitions()
            .find(|definition| definition.kind.source_id == SOURCE_ITEM_WEAPON)
            .expect("a source weapon");
        let mut player = PlayerState::default();
        let mut slot = catalogue.new_slot(&weapon.name, 1).unwrap();
        slot.wear = 5;
        player.inventory.equip[7] = Some(slot);

        // Act
        let outcome = sub_equip_wear(&mut player, &catalogue, 1_000_000, false);

        // Assert
        assert_eq!(outcome, WeaponWearOutcome::default());
        assert_eq!(player.inventory.equip[7].as_ref().unwrap().wear, 5);
    }

    #[test]
    fn natural_wear_adds_unit_hurt_and_costs_one_point_at_the_hurt_limit() {
        // Arrange: 暗龙冠 has 伤害 2400 and 单位伤害 480 (ITEM-10).
        let catalogue = catalogue();
        let definition = catalogue.definition("暗龙冠").expect("暗龙冠");
        assert_eq!(
            (definition.stats.hurt_max, definition.stats.unit_hurt),
            (2400, 480),
            "the catalogue 单位伤害 reaches the server model"
        );
        let mut player = PlayerState::default();
        let mut item = catalogue.new_slot("暗龙冠", 1).unwrap();
        item.wear = 5;
        let slot = usize::from(item.kind);
        player.inventory.equip[slot] = Some(item);

        // Act: five ten-minute ticks (50 online minutes).
        let outcomes: Vec<_> = (0..5)
            .map(|_| sub_equip_wear(&mut player, &catalogue, 0, true))
            .collect();

        // Assert
        assert!(outcomes[..4].iter().all(|outcome| !outcome.durability_changed));
        assert!(outcomes[4].durability_changed);
        assert_eq!(player.inventory.equip[slot].as_ref().unwrap().wear, 4);
    }

    #[test]
    fn combat_wear_without_the_natural_flag_ignores_unit_hurt() {
        // Arrange
        let catalogue = catalogue();
        let mut player = PlayerState::default();
        let mut item = catalogue.new_slot("暗龙冠", 1).unwrap();
        item.wear = 5;
        let slot = usize::from(item.kind);
        player.inventory.equip[slot] = Some(item);

        // Act
        sub_equip_wear(&mut player, &catalogue, 0, false);

        // Assert
        assert_eq!(player.inventory.equip[slot].as_ref().unwrap().hurt, 0);
    }

    #[test]
    fn armour_wear_rotates_to_the_next_piece_like_the_source_list_tail_move() {
        // Arrange: two armour pieces whose limit a huge hit always reaches.
        let catalogue = catalogue();
        let names = armour_definitions(&catalogue);
        assert_eq!(names.len(), 2, "two source armour definitions");
        let mut player = PlayerState::default();
        for (slot, name) in [(0usize, &names[0]), (1usize, &names[1])] {
            let mut item = catalogue.new_slot(name, 1).unwrap();
            item.wear = 5;
            player.inventory.equip[slot] = Some(item);
        }

        // Act
        sub_equip_wear(&mut player, &catalogue, 1_000_000, false);
        sub_equip_wear(&mut player, &catalogue, 1_000_000, false);

        // Assert: each piece lost exactly one point.
        let wear: Vec<i64> = player
            .inventory
            .equip
            .iter()
            .take(2)
            .map(|item| i64::from(item.as_ref().unwrap().wear))
            .collect();
        assert_eq!(wear, vec![4, 4]);
    }

    #[test]
    fn weapon_loses_one_durability_each_time_accumulated_hurt_reaches_its_maximum() {
        // Arrange
        let catalogue = catalogue();
        let definition = catalogue
            .definitions()
            .find(|definition| {
                definition.kind.source_id == SOURCE_ITEM_WEAPON && definition.stats.hurt_max > 1
            })
            .expect("a source weapon with 伤害");
        let hurt_max = definition.stats.hurt_max;
        let mut player = PlayerState::default();
        let mut weapon = catalogue.new_slot(&definition.name, 1).unwrap();
        weapon.wear = 3;
        player.inventory.equip[7] = Some(weapon);

        // Act
        let below = sub_weapon_wear(&mut player, &catalogue, hurt_max - 1);
        let reached = sub_weapon_wear(&mut player, &catalogue, 1);

        // Assert
        assert_eq!(below, WeaponWearOutcome::default());
        assert_eq!(
            reached,
            WeaponWearOutcome {
                durability_changed: true,
                broke: false
            }
        );
        let weapon = player.inventory.equip[7].as_ref().unwrap();
        assert_eq!((weapon.wear, weapon.hurt), (2, 0));
    }

    #[test]
    fn last_durability_point_breaks_the_weapon() {
        // Arrange
        let catalogue = ItemCatalogue::default();
        let mut player = PlayerState::default();
        player.inventory.equip[7] = Some(ItemSlot {
            name: "测试刀".into(),
            quantity: 1,
            kind: SOURCE_ITEM_WEAPON,
            wear: 1,
            wear_max: 10,
            ..ItemSlot::default()
        });

        // Act
        let outcome = sub_weapon_wear(&mut player, &catalogue, 7);

        // Assert
        assert!(outcome.broke);
        assert_eq!(player.inventory.equip[7].as_ref().unwrap().wear, 0);
    }

    fn unrestricted_player() -> PlayerState {
        PlayerState {
            profession: Profession::Buddhist,
            level: 150,
            strength: 10_000,
            celerity: 10_000,
            body: 10_000,
            soul: 10_000,
            life: i32::MAX,
            thew: i32::MAX,
            mana: i32::MAX,
            dander: i32::MAX,
            ..PlayerState::default()
        }
    }

    fn item_of_kind(catalogue: &ItemCatalogue, kind: u8) -> ItemSlot {
        let definition = catalogue
            .definitions()
            .find(|item| item.kind.source_id == kind)
            .expect("representative source item");
        catalogue.new_slot(&definition.name, 1).expect("item slot")
    }

    fn satisfy_identity_requirements(
        player: &mut PlayerState,
        catalogue: &ItemCatalogue,
        item: &ItemSlot,
    ) {
        let requirements = &catalogue.definition(&item.name).unwrap().requirements;
        player.gender = if requirements.gender == 2 {
            Gender::Female
        } else {
            Gender::Male
        };
        player.profession = match requirements.profession {
            2 => Profession::Scholar,
            3 => Profession::Taoist,
            _ => Profession::Buddhist,
        };
    }

    #[test]
    fn the_mount_slot_cannot_change_while_riding() {
        // Arrange (ITEM-07)
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let mount = item_of_kind(&catalogue, 8);
        satisfy_identity_requirements(&mut player, &catalogue, &mount);
        player.inventory.equip[usize::from(MOUNT_SLOT)] = Some(mount);
        player.mount_active = true;
        player.mount_id = 1;
        assert!(player.is_mounted());
        let before = player.clone();

        // Act
        let result = unequip_to_bag(&mut player, &catalogue, MOUNT_SLOT, 20_000);

        // Assert
        assert_eq!(result, Err(EquipmentError("mount-change-while-mounted")));
        assert_eq!(
            serde_json::to_value(&player.inventory).unwrap(),
            serde_json::to_value(&before.inventory).unwrap()
        );
    }

    #[test]
    fn formal_wear_requires_the_standing_state() {
        // Arrange (ITEM-07): a 礼服 (`m_Equip > 2048`) while sitting.
        let catalogue = catalogue();
        let outfit = catalogue
            .definitions()
            .find(|definition| definition.equip_id > FORMAL_WEAR_EQUIP_ID)
            .expect("a source 礼服");
        let item = catalogue.new_slot(&outfit.name, 1).unwrap();
        let mut player = unrestricted_player();
        satisfy_identity_requirements(&mut player, &catalogue, &item);
        player.inventory.bag[0] = Some(item);
        let mut standing = player.clone();
        player.entity_state = xlqy3_shared::models::EntityState::Sit;
        standing.entity_state = xlqy3_shared::models::EntityState::Stand;

        // Act
        let sitting = equip_from_bag(&mut player, &catalogue, 0, 20_000);
        let stood = equip_from_bag(&mut standing, &catalogue, 0, 20_000);

        // Assert
        assert_eq!(sitting, Err(EquipmentError("formal-wear-requires-stand")));
        assert!(player.inventory.bag[0].is_some());
        assert!(stood.is_ok(), "{stood:?}");
    }

    #[test]
    fn all_ten_slots_follow_the_source_kind_map() {
        assert_eq!(SOURCE_SLOT_KINDS, [0, 1, 2, 2, 3, 4, 5, 6, 7, 8]);
        let catalogue = catalogue();
        for (slot, kind) in SOURCE_SLOT_KINDS.into_iter().enumerate() {
            let item = item_of_kind(&catalogue, kind);
            let mut player = unrestricted_player();
            satisfy_identity_requirements(&mut player, &catalogue, &item);
            assert_eq!(
                validate_equippable(&player, &catalogue, &item, slot as u8, 20_000),
                Ok(())
            );
        }
        let gem = item_of_kind(&catalogue, 9);
        let player = unrestricted_player();
        assert_eq!(
            validate_equippable(&player, &catalogue, &gem, 1, 20_000),
            Err(EquipmentError("equipment-must-be-single"))
        );
    }

    #[test]
    fn equip_swap_unequip_and_full_bag_are_atomic() {
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let first = item_of_kind(&catalogue, 0);
        satisfy_identity_requirements(&mut player, &catalogue, &first);
        let second = catalogue.new_slot(&first.name, 1).unwrap();
        player.inventory.bag[0] = Some(first);
        player.inventory.bag[1] = Some(second);
        equip_from_bag(&mut player, &catalogue, 0, 20_000).unwrap();
        assert!(player.inventory.bag[0].is_none());
        let equipped_name = player.inventory.equip[0].as_ref().unwrap().name.clone();
        equip_from_bag(&mut player, &catalogue, 1, 20_000).unwrap();
        assert_eq!(
            player.inventory.equip[0].as_ref().unwrap().name,
            equipped_name
        );
        assert!(player.inventory.bag[1].is_some());

        for slot in &mut player.inventory.bag {
            if slot.is_none() {
                *slot = Some(item_of_kind(&catalogue, 0));
            }
        }
        let before = player.clone();
        assert_eq!(
            unequip_to_bag(&mut player, &catalogue, 0, 20_000),
            Err(EquipmentError("inventory-full"))
        );
        assert_eq!(player.inventory.equip, before.inventory.equip);
        assert_eq!(player.inventory.bag, before.inventory.bag);
    }

    #[test]
    fn a_second_ring_auto_equips_into_the_empty_second_ring_slot() {
        // Arrange
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let first = item_of_kind(&catalogue, 2);
        satisfy_identity_requirements(&mut player, &catalogue, &first);
        let second = catalogue.new_slot(&first.name, 1).unwrap();
        player.inventory.equip[2] = Some(first.clone());
        player.inventory.bag[0] = Some(second);

        // Act
        equip_from_bag(&mut player, &catalogue, 0, 20_000).unwrap();

        // Assert: both rings are worn and the bag slot is now empty.
        assert_eq!(
            player.inventory.equip[2].as_ref().map(|item| &item.name),
            Some(&first.name)
        );
        assert!(player.inventory.equip[3].is_some());
        assert!(player.inventory.bag[0].is_none());
    }

    #[test]
    fn a_third_ring_swaps_the_first_ring_when_both_slots_are_worn() {
        // Arrange
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let first = item_of_kind(&catalogue, 2);
        satisfy_identity_requirements(&mut player, &catalogue, &first);
        player.inventory.equip[2] = Some(first.clone());
        player.inventory.equip[3] = catalogue.new_slot(&first.name, 1).ok();
        player.inventory.bag[0] = catalogue.new_slot(&first.name, 1).ok();

        // Act
        equip_from_bag(&mut player, &catalogue, 0, 20_000).unwrap();

        // Assert
        assert!(player.inventory.equip[2].is_some());
        assert!(player.inventory.equip[3].is_some());
        assert_eq!(
            player.inventory.bag[0].as_ref().map(|item| &item.name),
            Some(&first.name)
        );
    }

    #[test]
    fn worn_equipment_moves_straight_into_and_out_of_the_life_skill_box() {
        // Arrange: Combined.cpp swaps GpEquip's pick item from any list.
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let helmet = item_of_kind(&catalogue, 0);
        satisfy_identity_requirements(&mut player, &catalogue, &helmet);
        let name = helmet.name.clone();
        player.inventory.equip[0] = Some(helmet);
        recalculate_player(&mut player, &catalogue, 20_000);

        // Act: worn → 生活技能 box, then back onto the paper doll.
        let into_box = move_item(
            &mut player,
            &catalogue,
            ItemContainer::Equip,
            0,
            ItemContainer::Craft,
            3,
            20_000,
        );
        let boxed = (
            player.inventory.equip[0].clone(),
            player.inventory.craft[3].as_ref().map(|item| item.name.clone()),
        );
        let back = move_item(
            &mut player,
            &catalogue,
            ItemContainer::Craft,
            3,
            ItemContainer::Equip,
            0,
            20_000,
        );

        // Assert
        assert_eq!(into_box.map(|change| change.name), Ok(name.clone()));
        assert_eq!(boxed, (None, Some(name.clone())));
        assert_eq!(back.map(|change| change.name), Ok(name.clone()));
        assert!(player.inventory.craft[3].is_none());
        assert_eq!(player.inventory.equip[0].as_ref().map(|item| item.name.clone()), Some(name));
    }

    #[test]
    fn life_skill_box_items_cannot_be_worn_in_the_wrong_slot() {
        // Arrange: a gem in the box cannot be swapped onto a worn helmet slot.
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let helmet = item_of_kind(&catalogue, 0);
        satisfy_identity_requirements(&mut player, &catalogue, &helmet);
        player.inventory.equip[0] = Some(helmet);
        player.inventory.craft[0] = Some(item_of_kind(&catalogue, 9));
        let before = player.clone();

        // Act
        let gem_on = move_item(
            &mut player,
            &catalogue,
            ItemContainer::Craft,
            0,
            ItemContainer::Equip,
            0,
            20_000,
        );
        let helmet_swap = move_item(
            &mut player,
            &catalogue,
            ItemContainer::Equip,
            0,
            ItemContainer::Craft,
            0,
            20_000,
        );

        // Assert: both directions validate the item that would be worn.
        assert!(gem_on.is_err());
        assert!(helmet_swap.is_err());
        assert_eq!(player.inventory.equip, before.inventory.equip);
        assert_eq!(player.inventory.craft, before.inventory.craft);
    }

    #[test]
    fn equipment_rebuild_projects_clothes_and_weapon_source_ids() {
        let catalogue = catalogue();
        let clothes = catalogue
            .definitions()
            .find(|item| item.kind.source_id == 4 && item.equip_id == 7)
            .expect("source clothes appearance 007");
        let weapon = catalogue
            .definitions()
            .find(|item| item.kind.source_id == 6 && item.equip_id == 11)
            .expect("source weapon appearance 011");
        let mut player = unrestricted_player();
        player.inventory.equip[5] = Some(catalogue.new_slot(&clothes.name, 1).unwrap());
        player.inventory.equip[7] = Some(catalogue.new_slot(&weapon.name, 1).unwrap());

        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(player.cloth_appearance, 7);
        assert_eq!(player.weapon_appearance, 11);

        player.cloth_appearance = (3 << 8) | 2;
        player.weapon_appearance = 11;
        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(player.cloth_appearance, (3 << 8) | 2);
        assert_eq!(player.weapon_appearance, 0);

        player.cloth_appearance = 0;
        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(player.cloth_appearance, 7);
        assert_eq!(player.weapon_appearance, 11);
    }

    #[test]
    fn revert_body_transform_restores_equipped_appearance_and_classes_and_ignores_wedding() {
        let (mut player, catalogue) = equipped_with_classes(3, 4);
        let mount = catalogue
            .definitions()
            .find(|item| item.kind.source_id == 7 && item.equip_id > 0)
            .expect("source mount definition");
        player.inventory.equip[8] = Some(catalogue.new_slot(&mount.name, 1).unwrap());
        player.cloth_appearance = (1 << 8) | 99;
        player.weapon_appearance = 0;
        player.mount_id = 0;
        player.mount_active = true;
        player.cloth_class = 0;
        player.weapon_class = 0;

        assert!(is_body_transformed(player.cloth_appearance));
        assert!(revert_body_transform(&mut player, &catalogue, 20_000));
        assert!(!is_body_transformed(player.cloth_appearance));
        assert_eq!(player.cloth_appearance, 7);
        assert_eq!(player.weapon_appearance, 11);
        assert_eq!(player.cloth_class, 3);
        assert_eq!(player.weapon_class, 4);
        assert_eq!(player.mount_id, mount.equip_id as u8);
        assert!(!player.mount_active);
        assert!(!revert_body_transform(&mut player, &catalogue, 20_000));

        // Wedding outfit (high byte 8) is not treated as a stuck transformation.
        player.cloth_appearance = (8 << 8) | 1;
        assert!(!is_body_transformed(player.cloth_appearance));
        assert!(!revert_body_transform(&mut player, &catalogue, 20_000));
        assert_eq!(player.cloth_appearance, (8 << 8) | 1);
    }

    fn equipped_with_classes(cloth_class: i32, weapon_class: i32) -> (PlayerState, ItemCatalogue) {
        let catalogue = catalogue();
        let clothes = catalogue
            .definitions()
            .find(|item| item.kind.source_id == 4 && item.equip_id == 7)
            .expect("source clothes appearance 007");
        let weapon = catalogue
            .definitions()
            .find(|item| item.kind.source_id == 6 && item.equip_id == 11)
            .expect("source weapon appearance 011");
        let mut player = unrestricted_player();
        let mut clothes = catalogue.new_slot(&clothes.name, 1).unwrap();
        clothes.item_class = cloth_class;
        let mut weapon = catalogue.new_slot(&weapon.name, 1).unwrap();
        weapon.item_class = weapon_class;
        player.inventory.equip[5] = Some(clothes);
        player.inventory.equip[7] = Some(weapon);
        (player, catalogue)
    }

    #[test]
    fn divine_weapon_and_treasure_clothes_project_their_source_classes() {
        // Arrange
        let (mut player, catalogue) = equipped_with_classes(2, 4);

        // Act
        recalculate_player(&mut player, &catalogue, 20_000);

        // Assert
        assert_eq!((player.cloth_class, player.weapon_class), (2, 4));
    }

    #[test]
    fn ordinary_equipment_projects_no_effect_class() {
        // Arrange
        let (mut player, catalogue) = equipped_with_classes(0, 0);

        // Act
        recalculate_player(&mut player, &catalogue, 20_000);

        // Assert
        assert_eq!((player.cloth_class, player.weapon_class), (0, 0));
    }

    #[test]
    fn transformation_and_wedding_outfit_clear_the_effect_classes() {
        // Arrange
        let (mut transformed, catalogue) = equipped_with_classes(4, 4);
        let (mut wedding, _) = equipped_with_classes(4, 4);
        transformed.cloth_appearance = (3 << 8) | 2;
        let mut outfit = catalogue.new_slot("珠联璧合", 1).unwrap();
        outfit.item_class = 4;
        wedding.inventory.equip[5] = Some(outfit);

        // Act
        recalculate_player(&mut transformed, &catalogue, 20_000);
        recalculate_player(&mut wedding, &catalogue, 20_000);

        // Assert
        assert_eq!((transformed.cloth_class, transformed.weapon_class), (0, 0));
        assert_eq!((wedding.cloth_class, wedding.weapon_class), (0, 0));
    }

    #[test]
    fn the_look_of_a_wedding_outfit_goes_when_other_clothes_are_worn() {
        // Arrange
        let catalogue = catalogue();
        let slot = |name: &str| Some(catalogue.new_slot(name, 1).unwrap());
        let look = |name: &str| catalogue.definitions().find(|item| item.name == name).unwrap().equip_id as u16;
        let mut player = unrestricted_player();
        player.inventory.equip[5] = slot("珠联璧合");
        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(player.cloth_appearance, look("珠联璧合"));
        assert!(player.is_body_transformed());

        // Act
        player.inventory.equip[5] = slot("瑶池仙姬裙");
        recalculate_player(&mut player, &catalogue, 20_000);
        let changed = player.cloth_appearance;
        player.inventory.equip[5] = slot("珠联璧合");
        recalculate_player(&mut player, &catalogue, 20_000);
        player.inventory.equip[5] = None;
        recalculate_player(&mut player, &catalogue, 20_000);

        // Assert
        assert_eq!(changed, look("瑶池仙姬裙"));
        assert_eq!(player.cloth_appearance, 0);
        assert!(!player.is_body_transformed());
    }

    #[test]
    fn effect_classes_reach_every_observer_through_the_player_view() {
        // Arrange
        let (mut player, catalogue) = equipped_with_classes(3, 4);
        recalculate_player(&mut player, &catalogue, 20_000);

        // Act
        let view = crate::world::player_view_with(
            &player,
            &crate::skills::SkillCatalogue::default(),
            None,
        );

        // Assert
        assert_eq!((view.cloth_class, view.weapon_class), (3, 4));
    }

    fn turned_wu_xing_player(catalogue: &ItemCatalogue, turned: bool) -> PlayerState {
        let mut player = unrestricted_player();
        let weapon = catalogue
            .definitions()
            .filter(|item| item.kind.source_id == 6)
            .max_by_key(|item| item.stats.attack[0])
            .expect("source weapon");
        let mut weapon = catalogue.new_slot(&weapon.name, 1).expect("weapon slot");
        weapon.wu_xing = WuXing::Metal;
        let weapon_requirements = &catalogue.definition(&weapon.name).unwrap().requirements;
        let hat = catalogue
            .definitions()
            .find(|item| {
                item.kind.source_id == 0
                    && [0, weapon_requirements.profession].contains(&item.requirements.profession)
                    && [0, weapon_requirements.gender].contains(&item.requirements.gender)
            })
            .expect("a hat the weapon's wearer can use");
        let mut hat = catalogue.new_slot(&hat.name, 1).expect("hat slot");
        hat.wu_xing = WuXing::Wood;
        satisfy_identity_requirements(&mut player, catalogue, &weapon);
        player.inventory.equip[7] = Some(weapon);
        player.inventory.equip[0] = Some(hat);
        if turned {
            player.effects.timers[crate::effects::TIMER_TURN_ATTACK_WU] = 30;
        }
        player
    }

    #[test]
    fn turned_attack_wu_xing_drives_the_equipment_relation_pass() {
        // Arrange: a 金 weapon and a 木 hat. Unturned, 木 neither conquers nor
        // generates 金; turned (金 -> 火), 木 generates 火 and adds 5%.
        let catalogue = catalogue();
        let mut plain = turned_wu_xing_player(&catalogue, false);
        let mut turned = turned_wu_xing_player(&catalogue, true);

        // Act
        recalculate_player(&mut plain, &catalogue, 20_000);
        recalculate_player(&mut turned, &catalogue, 20_000);

        // Assert
        let base = plain.equipment_totals.attack[0];
        assert!(base >= 20, "{base}");
        assert_eq!(turned.equipment_totals.attack[0], base + base / 20);
        assert_eq!(turned.equipment_totals.attack_element, WuXing::Metal);
    }

    #[test]
    fn turned_wu_xing_start_and_end_rebuild_the_totals_once() {
        // Arrange
        let catalogue = catalogue();
        let mut player = turned_wu_xing_player(&catalogue, false);
        recalculate_player(&mut player, &catalogue, 20_000);
        let plain = player.equipment_totals.attack[0];
        player.effects.timers[crate::effects::TIMER_TURN_ATTACK_WU] = 30;

        // Act
        let started = refresh_turned_wu_relation(&mut player, &catalogue, 20_000);
        let repeated = refresh_turned_wu_relation(&mut player, &catalogue, 20_000);

        // Assert
        assert!(started && !repeated);
        assert_eq!(player.equipment_totals.attack[0], plain + plain / 20);
    }

    #[test]
    fn recalculation_is_assignment_based_and_does_not_drift() {
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        let mut weapon = item_of_kind(&catalogue, 6);
        weapon.appearance_flags = u32::MAX;
        player.inventory.equip[7] = Some(weapon);
        recalculate_player(&mut player, &catalogue, 20_000);
        let first = (
            player.phys_atk,
            player.magic_atk,
            player.life_max,
            player.thew_max,
            player.mana_max,
            player.accuracy,
            player.dodge,
            player.equipment_enhance,
        );
        recalculate_player(&mut player, &catalogue, 20_000);
        let second = (
            player.phys_atk,
            player.magic_atk,
            player.life_max,
            player.thew_max,
            player.mana_max,
            player.accuracy,
            player.dodge,
            player.equipment_enhance,
        );
        assert_eq!(first, second);
    }

    #[test]
    fn source_requirement_matrix_rejects_each_forged_equip_without_mutation() {
        let catalogue = catalogue();
        let mut item = catalogue.new_slot("暗龙冠", 1).unwrap();
        let mut player = unrestricted_player();
        player.gender = Gender::Male;
        player.profession = Profession::Scholar;
        player.level = 2;
        player.soul = 12;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Ok(())
        );

        let before = player.inventory.clone();
        player.gender = Gender::Female;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Err(EquipmentError("sex-requirement"))
        );
        player.gender = Gender::Male;
        player.profession = Profession::Taoist;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Err(EquipmentError("profession-requirement"))
        );
        player.profession = Profession::Scholar;
        player.level = 1;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Err(EquipmentError("level-requirement"))
        );
        player.asc_class = AscClass::First;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Ok(())
        );
        item.enchant = 30;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Ok(()),
            "stars never raise the level requirement (XLQY2 rule, owner 2026-12-07)"
        );
        item.enchant = 0;
        player.soul = 11;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Err(EquipmentError("soul-requirement"))
        );
        player.equipment_enhance[3] = 1;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Ok(()),
            "base 11 + equipment 增加精神 1 meets 需要精神 12 like the source totals"
        );
        player.equipment_enhance[3] = 0;
        player.soul = 12;
        item.wear = 0;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Err(EquipmentError("broken"))
        );
        item.wear = item.wear_max;
        item.expires_at_day = 19_999;
        assert_eq!(
            validate_equippable(&player, &catalogue, &item, 0, 20_000),
            Err(EquipmentError("equip-expired"))
        );
        assert_eq!(player.inventory.equip, before.equip);
        assert_eq!(player.inventory.bag, before.bag);

        let mut pet = item_of_kind(&catalogue, 8);
        let mut pet_owner = unrestricted_player();
        satisfy_identity_requirements(&mut pet_owner, &catalogue, &pet);
        pet.pet_life = 0;
        assert_eq!(
            validate_equippable(&pet_owner, &catalogue, &pet, 9, 20_000),
            Err(EquipmentError("dead-pet"))
        );
    }

    #[test]
    fn item_instance_modifiers_follow_source_integer_order() {
        let catalogue = catalogue();
        let mut definition = catalogue.definition("暗龙冠").unwrap().clone();
        definition.stats = ItemStats {
            attack: [100, 50, 25, 10, 5, 2],
            defend: [80, 40, 20, 8, 4, 1],
            accuracy: 20,
            dodge: 10,
            life: 100,
            thew: 50,
            mana: 40,
            luck: 7,
            restore: [2, 3, 4, 5],
            fetch: [1, 2, 3, 4],
            enhance: [10, 20, 30, 40],
            durability_max: 100,
            gem_max: 1,
            speed: 0,
            suit: 0,
            hurt_max: 0,
            unit_hurt: 0,
        };
        let item = ItemSlot {
            name: definition.name.clone(),
            quantity: 1,
            enchant: 2,
            bound: true,
            kind: 0,
            item_class: 2,
            quality: 3,
            ..ItemSlot::default()
        };
        let stats = EffectiveItemStats::from_source(
            &item,
            &definition,
            Some(crate::pet_mount::test_rules_shared()),
        );
        assert_eq!(stats.attack, [334, 166, 46, 18, 9, 2]);
        assert_eq!(stats.defend, [267, 133, 37, 14, 6, 1]);
        assert_eq!((stats.accuracy, stats.dodge), (66, 33));
        assert_eq!((stats.life, stats.thew, stats.mana), (468, 92, 74));
        assert_eq!(stats.enhance, [18, 37, 55, 74]);
        assert_eq!((stats.wear_max, stats.gem_max), (253, 5));
        assert_eq!(stats.restore, [2, 3, 4, 5]);
        assert_eq!(stats.fetch, [1, 2, 3, 4]);
        assert_eq!(stats.luck, 7);
    }

    #[test]
    fn profession_and_ascension_formulas_match_get_spc_state() {
        let catalogue = catalogue();
        let mut player = PlayerState {
            level: 10,
            strength: 12,
            celerity: 13,
            body: 14,
            soul: 15,
            life: i32::MAX,
            thew: i32::MAX,
            mana: i32::MAX,
            dander: i32::MAX,
            ..PlayerState::default()
        };
        for (profession, expected) in [
            (Profession::Buddhist, (13, 9, 23, 502, 524, 155)),
            (Profession::Scholar, (9, 13, 23, 374, 162, 580)),
            (Profession::Taoist, (11, 11, 23, 588, 162, 530)),
        ] {
            player.profession = profession;
            player.asc_class = AscClass::Mortal;
            recalculate_player(&mut player, &catalogue, 20_000);
            assert_eq!(
                (
                    player.phys_atk,
                    player.magic_atk,
                    player.accuracy,
                    player.life_max,
                    player.thew_max,
                    player.mana_max,
                ),
                expected
            );
        }
        player.profession = Profession::Buddhist;
        player.asc_class = AscClass::Third;
        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(
            (
                player.phys_atk,
                player.magic_atk,
                player.accuracy,
                player.life_max,
                player.thew_max,
                player.mana_max,
            ),
            (183, 179, 223, 2_762, 2_784, 1_215)
        );
    }

    #[test]
    fn a_mythic_pet_gives_its_passive_while_it_lives() {
        // Arrange
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = ItemCatalogue::load(&data).unwrap();
        let mut player = PlayerState {
            level: 200,
            ..PlayerState::default()
        };
        let mut perks_with = |life: i32| {
            let mut pet = catalogue.new_slot("雪刃虎", 1).unwrap();
            pet.pet_life = life;
            player.inventory.equip[9] = Some(pet);
            recalculate_player(&mut player, &catalogue, 20_000);
            player.perks
        };

        // Act
        let (alive, dead) = (perks_with(100), perks_with(0));

        // Assert
        let given = (alive.cleave_chance, alive.cleave_pct, alive.lifesteal_pct);
        assert_eq!(given, (0.22, 60.0, 5.0));
        assert_eq!(dead, Perks::default());
    }

    #[test]
    fn broken_expired_and_dead_pet_equipment_contribute_no_stats() {
        let catalogue = catalogue();
        let mut baseline = unrestricted_player();
        recalculate_player(&mut baseline, &catalogue, 20_000);
        let expected = (
            baseline.phys_atk,
            baseline.magic_atk,
            baseline.life_max,
            baseline.equipment_enhance,
        );

        let mut broken = baseline.clone();
        let mut hat = catalogue.new_slot("暗龙冠", 1).unwrap();
        hat.wear = 0;
        hat.appearance_flags = u32::MAX;
        broken.inventory.equip[0] = Some(hat);
        recalculate_player(&mut broken, &catalogue, 20_000);
        assert_eq!(
            (
                broken.phys_atk,
                broken.magic_atk,
                broken.life_max,
                broken.equipment_enhance,
            ),
            expected
        );

        let mut expired = baseline.clone();
        let mut hat = catalogue.new_slot("暗龙冠", 1).unwrap();
        hat.expires_at_day = 19_999;
        hat.appearance_flags = u32::MAX;
        expired.inventory.equip[0] = Some(hat);
        recalculate_player(&mut expired, &catalogue, 20_000);
        assert_eq!(
            (
                expired.phys_atk,
                expired.magic_atk,
                expired.life_max,
                expired.equipment_enhance,
            ),
            expected
        );

        let mut dead_pet = baseline;
        let mut pet = item_of_kind(&catalogue, 8);
        pet.pet_life = 0;
        pet.appearance_flags = u32::MAX;
        dead_pet.inventory.equip[9] = Some(pet);
        recalculate_player(&mut dead_pet, &catalogue, 20_000);
        assert_eq!(
            (
                dead_pet.phys_atk,
                dead_pet.magic_atk,
                dead_pet.life_max,
                dead_pet.equipment_enhance,
            ),
            expected
        );
    }

    #[test]
    fn equipment_restore_ticks_and_max_damage_fetch_are_capped() {
        let catalogue = catalogue();
        let data = source_data();
        let skills = crate::skills::SkillCatalogue::load(&data);
        let mut player = unrestricted_player();
        let mut hat = catalogue.new_slot("暗龙冠", 1).unwrap();
        hat.appearance_flags = (1 << 4) | (1 << 5) | (1 << 6) | (1 << 8) | (1 << 9) | (1 << 10);
        player.inventory.equip[0] = Some(hat);
        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(player.equipment_restore, [2, 2, 2]);
        assert_eq!(player.equipment_fetch, [1, 1, 1]);
        player.life = 1;
        player.thew = 1;
        player.mana = 1;
        crate::effects::tick_player_effects(&mut player, &skills, 1);
        assert_eq!((player.life, player.thew, player.mana), (3, 3, 3));
        crate::effects::apply_equipment_fetch(&mut player);
        assert_eq!((player.life, player.thew, player.mana), (4, 4, 4));

        player.life = player.life_max;
        player.thew = player.thew_max;
        player.mana = player.mana_max;
        crate::effects::apply_equipment_fetch(&mut player);
        assert_eq!(
            (player.life, player.thew, player.mana),
            (player.life_max, player.thew_max, player.mana_max)
        );
    }

    #[test]
    fn source_flags_double_completed_attack_defence_and_life_only() {
        let catalogue = catalogue();
        let mut player = unrestricted_player();
        recalculate_player(&mut player, &catalogue, 20_000);
        let baseline = (
            player.phys_atk,
            player.magic_atk,
            player.phys_def,
            player.magic_def,
            player.life_max,
            player.dander_max,
        );
        player.source_flags[crate::source_flags::DOUBLE_ATTACK] = 60;
        player.source_flags[crate::source_flags::DOUBLE_DEFENCE] = 60;
        player.source_flags[crate::source_flags::DOUBLE_LIFE] = 60;
        recalculate_player(&mut player, &catalogue, 20_000);
        assert_eq!(player.phys_atk, baseline.0 * 2);
        assert_eq!(player.magic_atk, baseline.1 * 2);
        assert_eq!(player.phys_def, baseline.2 * 2);
        assert_eq!(player.magic_def, baseline.3 * 2);
        assert_eq!(player.life_max, baseline.4 * 2);
        assert_eq!(player.dander_max, baseline.5);
    }
}
