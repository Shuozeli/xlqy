//! Typed, validated equipment lines and the upgrade cost table.
use super::declaration::{Declaration, LineDecl};
use crate::items::ItemCatalogue;
use crate::pet_mount::MOUNT_UPGRADE_FROM_TIERS;
use anyhow::{anyhow, bail, ensure, Context, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Upgrades stop at the 90 band: no 90→100 (user decision 2026-11-16).
pub(crate) const MAX_TARGET_TIER: u8 = 90;
const TIER_STEP: u8 = 10;
const PROFESSION_LABELS: [&str; 4] = [xlqy3_shared::tr!("通用"), xlqy3_shared::tr!("释"), xlqy3_shared::tr!("儒"), xlqy3_shared::tr!("道")];
const GENDER_LABELS: [&str; 3] = [xlqy3_shared::tr!("通用"), xlqy3_shared::tr!("男"), xlqy3_shared::tr!("女")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMember {
    pub template_id: String,
    pub name: String,
    pub tier: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentLine {
    pub id: String,
    pub slot: String,
    pub profession: i32,
    pub gender: i32,
    pub upgradable: bool,
    pub members: Vec<LineMember>,
}

impl EquipmentLine {
    /// The member at `tier`, e.g. `line("weapon/释/男/main").tier(50)`.
    pub fn tier(&self, tier: u8) -> Option<&LineMember> {
        self.members.iter().find(|member| member.tier == tier)
    }

    /// The next member when this line may upgrade into it.
    pub fn successor(&self, tier: u8) -> Option<&LineMember> {
        let next = tier.checked_add(TIER_STEP)?;
        (self.upgradable && next <= MAX_TARGET_TIER)
            .then(|| self.tier(next))
            .flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpgradeClass {
    pub(crate) label: String,
    pub(crate) item_class: i32,
    pub(crate) gem: String,
}

#[derive(Debug, Default)]
pub struct EquipmentLineCatalogue {
    lines: Vec<EquipmentLine>,
    by_template: HashMap<String, (usize, usize)>,
    by_id: HashMap<String, usize>,
    classes: Vec<UpgradeClass>,
    /// (from tier, item class) → gem count.
    costs: HashMap<(u8, i32), u16>,
    /// 坐骑升级 (pet/mount progression): from tier → second material and
    /// count, charged on top of the gem for every `mount` line.
    mount_materials: HashMap<u8, (String, u16)>,
}

impl EquipmentLineCatalogue {
    pub fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read equipment lines {}", path.display()))?;
        let declaration = crate::world_tables_fbs::equipment::decode_equipment_lines(&raw)
            .with_context(|| format!("decode equipment lines {}", path.display()))?;
        Self::from_decl(declaration, items)
            .with_context(|| format!("validate equipment lines {}", path.display()))
    }

    #[cfg(test)]
    pub(crate) fn from_declaration(raw: &str, items: &ItemCatalogue) -> Result<Self> {
        let declaration = Declaration::decode(raw)?;
        Self::from_decl(declaration, items)
    }

    fn from_decl(declaration: Declaration, items: &ItemCatalogue) -> Result<Self> {
        declaration.check_header()?;
        let mut catalogue = Self::default();
        catalogue.install_classes(&declaration, items)?;
        catalogue.install_costs(&declaration)?;
        for line in &declaration.lines {
            catalogue.install_line(line, items, false)?;
        }
        catalogue.check_upgrade_costs()?;
        super::lint::check(
            &catalogue.lines,
            items,
            MAX_TARGET_TIER,
            &declaration.lint_exceptions,
        )?;
        Ok(catalogue)
    }

    fn install_classes(&mut self, declaration: &Declaration, items: &ItemCatalogue) -> Result<()> {
        ensure!(!declaration.classes.is_empty(), "no upgrade classes");
        let max_count = declaration.costs.iter().map(|cost| cost.count).max();
        let mut seen = HashSet::new();
        for class in &declaration.classes {
            ensure!(
                seen.insert(class.item_class) && !class.label.is_empty(),
                "duplicate or unnamed upgrade class {}",
                class.label
            );
            let gem = items
                .definition(&class.gem)
                .ok_or_else(|| anyhow!("unknown upgrade gem {}", class.gem))?;
            ensure!(
                !gem.kind.equipment
                    && gem.behavior.stack.enabled
                    && Some(gem.behavior.stack.limit) >= max_count,
                "upgrade gem {} cannot hold every cost in one stack",
                class.gem
            );
            self.classes.push(UpgradeClass {
                label: class.label.clone(),
                item_class: class.item_class,
                gem: class.gem.clone(),
            });
        }
        Ok(())
    }

    fn install_costs(&mut self, declaration: &Declaration) -> Result<()> {
        for cost in &declaration.costs {
            let class = self
                .classes
                .iter()
                .find(|class| class.label == cost.class)
                .ok_or_else(|| anyhow!("cost names unknown class {}", cost.class))?;
            ensure!(
                cost.gem == class.gem
                    && cost.count > 0
                    && cost.tier % TIER_STEP == 0
                    && cost.tier < MAX_TARGET_TIER,
                "invalid upgrade cost at tier {} class {}",
                cost.tier,
                cost.class
            );
            ensure!(
                self.costs
                    .insert((cost.tier, class.item_class), cost.count)
                    .is_none(),
                "duplicate upgrade cost at tier {} class {}",
                cost.tier,
                cost.class
            );
        }
        Ok(())
    }

    /// Add the 坐骑升级 lines (50→60→70→80→90) of the pet/mount progression
    /// declaration. They share the gem cost table and add the declared
    /// 坐骑灵羽 per step.
    pub(crate) fn install_mount_lines(
        &mut self,
        rules: &crate::pet_mount::PetMountRules,
        items: &ItemCatalogue,
    ) -> Result<()> {
        let upgrade = &rules.mount_upgrade;
        let first = self.lines.len();
        for line in &upgrade.lines {
            let mut members = Vec::with_capacity(line.members.len());
            for name in &line.members {
                let definition = items
                    .definition(name)
                    .ok_or_else(|| anyhow!("mount line {} names unknown item {name}", line.id))?;
                let tier = u8::try_from(definition.requirements.level / 10 * 10)
                    .map_err(|_| anyhow!("mount {name} has an invalid level"))?;
                members.push(super::declaration::MemberDecl {
                    item: definition.id.clone(),
                    name: name.clone(),
                    tier,
                });
            }
            ensure!(
                members.first().is_some_and(|member| member.tier == MOUNT_UPGRADE_FROM_TIERS[0])
                    && members.last().is_some_and(|member| member.tier == MAX_TARGET_TIER),
                "mount line {} must run from {} to {MAX_TARGET_TIER}",
                line.id,
                MOUNT_UPGRADE_FROM_TIERS[0]
            );
            let decl = LineDecl {
                id: line.id.clone(),
                slot: "mount".into(),
                profession: line.profession,
                gender: 0,
                upgradable: true,
                members,
                reason: None,
            };
            self.install_line(&decl, items, true)?;
        }
        for step in &upgrade.steps {
            ensure!(
                self.mount_materials
                    .insert(step.from_tier, (upgrade.material.clone(), step.count))
                    .is_none(),
                "duplicate 坐骑升级 step {}",
                step.from_tier
            );
        }
        // Tiers are consecutive by `install_line`; the base-stat lint is not
        // applied: the source mounts' own thew dips (e.g. 烨火→天灵焰) are data.
        ensure!(self.lines.len() > first, "no mount lines installed");
        self.check_upgrade_costs()?;
        Ok(())
    }

    fn install_line(
        &mut self,
        line: &LineDecl,
        items: &ItemCatalogue,
        allow_mount: bool,
    ) -> Result<()> {
        ensure!(!line.members.is_empty(), "line {} has no members", line.id);
        let label = |labels: &[&'static str], value: i32| {
            usize::try_from(value)
                .ok()
                .and_then(|index| labels.get(index).copied())
                .ok_or_else(|| anyhow!("line {} has an unknown code {value}", line.id))
        };
        let prefix = format!(
            "{}/{}/{}/",
            line.slot,
            label(&PROFESSION_LABELS, line.profession)?,
            label(&GENDER_LABELS, line.gender)?
        );
        let name = line
            .id
            .strip_prefix(&prefix)
            .filter(|name| !name.is_empty() && !name.contains('/'))
            .ok_or_else(|| anyhow!("line id {} does not start with {prefix}", line.id))?;
        ensure!(
            line.upgradable == (name == "main"),
            "line {}: only main lines are upgradable",
            line.id
        );
        let index = self.lines.len();
        ensure!(
            self.by_id.insert(line.id.clone(), index).is_none(),
            "duplicate line id {}",
            line.id
        );
        let mut members = Vec::with_capacity(line.members.len());
        for (position, member) in line.members.iter().enumerate() {
            let definition = items
                .definition_by_id(&member.item)
                .ok_or_else(|| anyhow!("line {} names unknown item {}", line.id, member.item))?;
            let requirements = &definition.requirements;
            ensure!(
                definition.name == member.name
                    && definition.kind.equipment
                    && definition.kind.name != "pet"
                    && (allow_mount || definition.kind.name != "mount")
                    && definition.kind.name == line.slot
                    && requirements.profession == line.profession
                    && requirements.gender == line.gender,
                "line {}: {} does not match the line's slot/profession/gender",
                line.id,
                member.name
            );
            ensure!(
                i32::from(member.tier) == requirements.level / 10 * 10,
                "line {}: {} is not at tier {}",
                line.id,
                member.name,
                member.tier
            );
            if let Some(previous) = members.last() {
                let LineMember { tier, .. } = previous;
                ensure!(
                    member.tier == tier + TIER_STEP,
                    "line {} has non-consecutive tiers at {}",
                    line.id,
                    member.name
                );
            }
            if self
                .by_template
                .insert(definition.id.clone(), (index, position))
                .is_some()
            {
                bail!("{} belongs to more than one line", member.name);
            }
            members.push(LineMember {
                template_id: definition.id.clone(),
                name: definition.name.clone(),
                tier: member.tier,
            });
        }
        self.lines.push(EquipmentLine {
            id: line.id.clone(),
            slot: line.slot.clone(),
            profession: line.profession,
            gender: line.gender,
            upgradable: line.upgradable,
            members,
        });
        Ok(())
    }

    /// Every upgrade step has a cost row for every class.
    fn check_upgrade_costs(&self) -> Result<()> {
        for line in &self.lines {
            for member in &line.members {
                if line.successor(member.tier).is_none() {
                    continue;
                }
                for class in &self.classes {
                    ensure!(
                        self.costs.contains_key(&(member.tier, class.item_class)),
                        "no upgrade cost for tier {} class {}",
                        member.tier,
                        class.label
                    );
                }
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    // Addressing API for drops, shops, test worlds and the assistant
    // (design §6); production upgrades use `line_of`/`tier_of`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn lines(&self) -> &[EquipmentLine] {
        &self.lines
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn line(&self, id: &str) -> Option<&EquipmentLine> {
        self.by_id.get(id).map(|index| &self.lines[*index])
    }

    pub fn line_of(&self, template_id: &str) -> Option<&EquipmentLine> {
        self.by_template
            .get(template_id)
            .map(|(line, _)| &self.lines[*line])
    }

    pub fn tier_of(&self, template_id: &str) -> Option<u8> {
        self.by_template
            .get(template_id)
            .map(|(line, member)| self.lines[*line].members[*member].tier)
    }

    pub(crate) fn class(&self, item_class: i32) -> Option<&UpgradeClass> {
        self.classes
            .iter()
            .find(|class| class.item_class == item_class)
    }

    pub(crate) fn gem_count(&self, tier: u8, item_class: i32) -> Option<u16> {
        self.costs.get(&(tier, item_class)).copied()
    }

    /// The extra material of an upgrade step from `tier` on `line` (only
    /// mount lines have one).
    pub(crate) fn extra_material(&self, line: &EquipmentLine, tier: u8) -> Option<(&str, u16)> {
        if line.slot != "mount" {
            return None;
        }
        self.mount_materials
            .get(&tier)
            .map(|(name, count)| (name.as_str(), *count))
    }
}
