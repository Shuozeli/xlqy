//! The starter pack's sect mount: a bound level-50 宝器 with every 附加属性
//! (owner decision 2026-12-26, [`MountRules::new_starter`]).
//!
//! The rest is the maxed 神器 mount of the 2.0 pack (user decision
//! 2026-11-22), which the backfill still gives.
//!
//! That mount is the level-60 base model of the sect's 坐骑升级
//! line (灵风 / 金华 / 耀仙), so a new character rides it at once, with every
//! other value maxed (coordinator decision 2026-11-22). It is built through
//! the helpers the 欧冶子 and 灵兽使者 windows use, so it validates and saves
//! like any played item:
//!
//! 1. 锻造神器 ([`forge::forged_item`]): class 4 with every `SetItemAppe`
//!    roll bit set, which switches on every per-item 附加属性 the template
//!    carries (提高, 回复 incl. 回复生命, 摄取, 附加攻, 防加防 incl. 冰火电防,
//!    增加) at its template value;
//! 2. 坐骑升阶 to the last declared tier (10);
//! 3. 洗练: one gold line per 神器 slot (3) at the declared gold maximum for
//!    [`REFINE_STATS`].
//!
//! The level is never changed: an existing 70/80/90 mount keeps its model
//! (the backfill never lowers a level), and players take the 60 mount to 90
//! through the ordinary 坐骑升级. 镶嵌 is not added (it is uncapped). Stars,
//! binding, gems and every other instance field are kept.

use anyhow::{anyhow, ensure, Context, Result};
use xlqy3_shared::equipment_progression::{RefineLine, RefineStat, RefineTier};
use xlqy3_shared::models::{ItemSlot, Profession};

use crate::{
    equipment_lines::{EquipmentLine, EquipmentLineCatalogue},
    equipment_progression::{
        classes::{ALL_ROLL_BITS, ARTIFACT_CLASS, IMMORTAL_CLASS, TOP_QUALITY},
        forge,
        refine::RefineRules,
    },
    items::ItemCatalogue,
    pet_mount::{PetMountRules, MOUNT_KIND},
};

/// Level of the starter mount.
const STARTER_TIER: u8 = 50;
/// Level of a new maxed mount.
const MAXED_TIER: u8 = 60;
/// Source `m_Class` of a 宝器.
const TREASURE_CLASS: i32 = 2;

/// The three 洗练 lines of the maxed mount, in slot order.
///
/// The 洗练 declaration has no 回复生命 line (回复生命 is a per-item 附加属性,
/// switched on by the 回复类 roll bits above), so the life line is 生命%.
/// 法防% is the magic-defence line (the element lines are flat points on one
/// element only, 60 at most, against 12% of the finished value). The third is
/// 物防%: a mount is a defensive item (its own stats are 防御/法防/元素防/生命),
/// and 物防 pairs with 法防 for every sect, where an attack line would only
/// suit the sects that attack that way.
pub(crate) const REFINE_STATS: [RefineStat; 3] = [
    RefineStat::LifePercent,
    RefineStat::MagicDefensePercent,
    RefineStat::PhysicalDefensePercent,
];

/// Line slot of the declared mount lines.
const MOUNT_LINE_SLOT: &str = "mount";

/// The catalogues the maxed mount is built from.
#[derive(Clone, Copy)]
pub(crate) struct MountRules<'a> {
    pub(crate) items: &'a ItemCatalogue,
    pub(crate) lines: &'a EquipmentLineCatalogue,
    pub(crate) refine: &'a RefineRules,
    pub(crate) pet_mount: &'a PetMountRules,
}

impl<'a> MountRules<'a> {
    /// The rules of a running world (`pet_mount` is installed at startup).
    pub(crate) fn from_world(world: &'a crate::world::World) -> Result<Self> {
        Ok(Self {
            items: &world.data.items,
            lines: &world.data.equipment_lines,
            refine: &world.data.equipment_refine,
            pet_mount: world
                .data
                .items
                .pet_mount_rules()
                .context("pet/mount progression rules are not installed")?,
        })
    }

    /// The declared 坐骑升级 line of `profession` (50 → 90).
    pub(crate) fn sect_line(&self, profession: Profession) -> Result<&'a EquipmentLine> {
        let source = crate::inventory::source_profession(profession);
        ensure!(
            source != 0,
            "the starter mount requires a playable profession"
        );
        self.lines
            .lines()
            .iter()
            .find(|line| line.slot == MOUNT_LINE_SLOT && line.profession == source)
            .ok_or_else(|| anyhow!("no declared mount line for profession {source}"))
    }

    /// The last 坐骑升阶 tier of the declaration.
    pub(crate) fn max_tier(&self) -> Result<u8> {
        self.pet_mount
            .mount_tier
            .levels
            .last()
            .map(|level| level.tier)
            .context("the mount tier declaration is empty")
    }

    /// The three gold 洗练 lines at their declared maximum.
    pub(crate) fn refine_lines(&self) -> Result<Vec<RefineLine>> {
        let gold = RefineTier::ALL
            .iter()
            .position(|tier| *tier == RefineTier::Gold)
            .expect("gold is a refine tier");
        let slots = usize::from(self.refine.slots_for(ARTIFACT_CLASS));
        ensure!(
            slots == REFINE_STATS.len(),
            "an artifact has {slots} refine slots, the starter mount fills {}",
            REFINE_STATS.len()
        );
        REFINE_STATS
            .iter()
            .map(|stat| {
                let (_, ranges) = self
                    .refine
                    .stats
                    .iter()
                    .find(|(declared, _)| declared == stat)
                    .ok_or_else(|| anyhow!("refine declaration lacks {}", stat.key()))?;
                Ok(RefineLine {
                    stat: *stat,
                    tier: RefineTier::Gold,
                    value: ranges[gold].1,
                })
            })
            .collect()
    }

    /// The model of `profession`'s line at `tier`.
    pub(crate) fn sect_mount_name(&self, profession: Profession, tier: u8) -> Result<&'a str> {
        let line = self.sect_line(profession)?;
        line.members
            .iter()
            .find(|member| member.tier == tier)
            .map(|member| member.name.as_str())
            .with_context(|| format!("mount line {} has no level {tier}", line.id))
    }

    /// The starter mount: a bound level-50 宝器 whose every 附加属性 is on. Its
    /// 坐骑阶, stars, gems and level are left to the player.
    pub(crate) fn new_starter(&self, profession: Profession) -> Result<ItemSlot> {
        let name = self.sect_mount_name(profession, STARTER_TIER)?;
        let mut mount = self.items.new_task_reward_slot(
            name,
            TREASURE_CLASS,
            TOP_QUALITY,
            ALL_ROLL_BITS,
            true,
            0,
        )?;
        mount.wear = mount.wear_max;
        xlqy3_shared::pet_mount::validate_item(&mount).map_err(anyhow::Error::msg)?;
        self.items
            .validate_slot(&mount)
            .context("starter mount rejected by the item catalogue")?;
        Ok(mount)
    }

    /// Whether `item` is the starter mount or what it was upgraded to: on
    /// `profession`'s line, at least a 宝器, every 附加属性 on.
    pub(crate) fn is_starter_or_better(&self, item: &ItemSlot, profession: Profession) -> bool {
        self.is_sect_mount(item, profession)
            && item.item_class >= TREASURE_CLASS
            && item.appearance_flags & ALL_ROLL_BITS == ALL_ROLL_BITS
    }

    /// A new bound maxed mount: the level-60 base model of `profession`'s line.
    pub(crate) fn new_maxed(&self, profession: Profession) -> Result<ItemSlot> {
        let name = self.sect_mount_name(profession, MAXED_TIER)?;
        let item = self.items.new_task_reward_slot(
            name,
            IMMORTAL_CLASS,
            TOP_QUALITY,
            0,
            true,
            0,
        )?;
        self.maxed(&item, profession)
    }

    /// `item` (any member of `profession`'s mount line) maxed in place at its
    /// own level and model: same instance, binding, stars and gems.
    pub(crate) fn maxed(&self, item: &ItemSlot, profession: Profession) -> Result<ItemSlot> {
        let line = self.sect_line(profession)?;
        ensure!(
            line.members.iter().any(|member| member.name == item.name),
            "{} is not on mount line {}",
            item.name,
            line.id
        );
        ensure!(item.kind == MOUNT_KIND, "{} is not a mount", item.name);
        let mut mount = item.clone();
        // The pack always gives 极品.
        mount.quality = mount.quality.max(TOP_QUALITY);
        // 1. 锻造神器 with every roll bit.
        let definition = self
            .items
            .definition(&mount.name)
            .ok_or_else(|| anyhow!("missing definition of {}", mount.name))?;
        mount = forge::forged_item(&mount, definition, ALL_ROLL_BITS)?;
        // 2. 坐骑升阶.
        mount.mount_tier = self.max_tier()?;
        // 3. 洗练.
        mount.refine_lines = self.refine_lines()?;
        mount.wear = mount.wear_max;
        xlqy3_shared::pet_mount::validate_item(&mount).map_err(anyhow::Error::msg)?;
        self.items
            .validate_slot(&mount)
            .context("maxed mount rejected by the item catalogue")?;
        Ok(mount)
    }

    /// Whether `item` already is a maxed mount of `profession`'s line, at any
    /// level (50 to 90).
    pub(crate) fn is_maxed(&self, item: &ItemSlot, profession: Profession) -> bool {
        let Ok(line) = self.sect_line(profession) else {
            return false;
        };
        let (Ok(tier), Ok(lines)) = (self.max_tier(), self.refine_lines()) else {
            return false;
        };
        item.kind == MOUNT_KIND
            && line.members.iter().any(|member| member.name == item.name)
            && item.item_class == ARTIFACT_CLASS
            && item.quality >= TOP_QUALITY
            && item.appearance_flags & ALL_ROLL_BITS == ALL_ROLL_BITS
            && item.mount_tier == tier
            && item.refine_lines == lines
    }

    /// Whether `item` is a member of `profession`'s mount line.
    pub(crate) fn is_sect_mount(&self, item: &ItemSlot, profession: Profession) -> bool {
        item.kind == MOUNT_KIND
            && self
                .sect_line(profession)
                .is_ok_and(|line| line.members.iter().any(|member| member.name == item.name))
    }
}

/// Load the production mount lines and 洗练 rules into a test world built
/// with `World::new` (which leaves them empty).
#[cfg(test)]
pub(crate) fn install_test_rules(world: &mut crate::world::World) {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let pet_mount = crate::pet_mount::test_rules_shared();
    let mut lines =
        EquipmentLineCatalogue::load(&data, &world.data.items).expect("equipment lines");
    lines
        .install_mount_lines(pet_mount, &world.data.items)
        .expect("mount lines");
    world.data_mut().equipment_lines = lines;
    world.data_mut().equipment_refine =
        RefineRules::load(&data, &world.data.items).expect("refine rules");
}
