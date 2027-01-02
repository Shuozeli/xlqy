use super::model::{validate_player_semantic, SkillAttack, SkillCosts, SkillStatBonus, SkillTiming, SkillUnlock};
use super::*;

#[derive(Debug, Clone, Default)]
pub struct SkillCatalogue {
    /// Unambiguous name index; production resolves by id or `learned_by_name`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub by_name: HashMap<String, SkillTemplate>,
    pub by_id: HashMap<String, SkillTemplate>,
    /// Legacy name-only save resolver restricted to definitions that can
    /// actually occupy a player's learned-skill list. Monster, weather,
    /// effect, and flying definitions may share display names but are not
    /// valid migration candidates.
    learned_by_name: HashMap<String, SkillTemplate>,
    /// Server-task `Summon(path, level)` skills are transient item/event
    /// definitions rather than learned combat skills, but share this runtime
    /// dependency so every task VM receives one selected-source catalogue.
    pub summons: crate::summons::SourceSummonCatalogue,
    /// Versioned new-character F1–F10 layout, validated against this
    /// catalogue by `load_required` (docs/default-quick-bar.md).
    pub default_quick_bar: crate::default_quick_bar::DefaultQuickBar,
}

fn skill_string(value: Option<&str>, field: &str) -> anyhow::Result<String> {
    value
        .map(str::to_owned)
        .with_context(|| format!("skill catalogue is missing {field}"))
}

fn decode_skill_attack(value: p::SkillAttackStorage<'_>) -> SkillAttack {
    SkillAttack {
        phys: value.phys(),
        magic: value.magic(),
        fire: value.fire(),
        lightning: value.lightning(),
        ice: value.ice(),
        poison: value.poison(),
    }
}

fn decode_skill_level(value: p::SkillLevelStorage<'_>) -> anyhow::Result<SkillLevel> {
    let costs = value.costs().context("skill level is missing costs")?;
    let bonus = value
        .stat_bonus()
        .context("skill level is missing stat bonus")?;
    let timing = value.timing().context("skill level is missing timing")?;
    let mut effects = HashMap::new();
    for effect in value.effects().context("skill level is missing effects")? {
        let key = skill_string(effect.key(), "effect key")?;
        if effects.insert(key.clone(), effect.value()).is_some() {
            bail!("skill level contains duplicate effect '{key}'")
        }
    }
    Ok(SkillLevel {
        req_level: value.req_level(),
        fight_point_cost: value.fight_point_cost(),
        req_numen: value.req_numen(),
        req_skill: skill_string(value.req_skill(), "required skill")?,
        req_skill_level: value.req_skill_level(),
        req_item: skill_string(value.req_item(), "required item")?,
        percent: value.percent(),
        wu_xing_code: value.wu_xing_code(),
        summon: value.summon(),
        appendable: value.appendable(),
        costs: SkillCosts {
            mana: costs.mana(),
            thew: costs.thew(),
            life: costs.life(),
            dander: costs.dander(),
            numen: costs.numen(),
        },
        attack: value.attack().map(decode_skill_attack),
        defend: value.defend().map(decode_skill_attack),
        stat_bonus: SkillStatBonus {
            bonus_life: bonus.bonus_life(),
            bonus_thew: bonus.bonus_thew(),
            bonus_mana: bonus.bonus_mana(),
            bonus_accuracy: bonus.bonus_accuracy(),
            bonus_dodge: bonus.bonus_dodge(),
        },
        timing: SkillTiming {
            cooldown: timing.cooldown(),
            duration: timing.duration(),
            cast_delay: timing.cast_delay(),
            aoe_range: timing.aoe_range(),
            max_distance: timing.max_distance(),
            projectile_speed: timing.projectile_speed(),
            is_ultimate: timing.is_ultimate(),
        },
        effects,
    })
}

fn decode_skill_semantic(value: p::SkillSemanticStorage<'_>) -> anyhow::Result<SkillSemantic> {
    let outcomes = value
        .outcomes()
        .context("skill semantic plan is missing outcomes")?
        .iter()
        .map(|outcome| SkillOutcomeSemantic {
            kind: outcome.kind(),
            channel: outcome.channel(),
            operation: outcome.operation(),
            lifecycle: outcome.lifecycle(),
            value_source: outcome.value_source(),
        })
        .collect();
    Ok(SkillSemantic {
        activation: value.activation(),
        function: value.function(),
        target: value.target(),
        delivery: value.delivery(),
        outcomes,
    })
}

fn decode_skill_template(value: p::SkillTemplateStorage<'_>) -> anyhow::Result<SkillTemplate> {
    let unlock = value.unlock().context("skill template is missing unlock")?;
    let anim = value
        .anim_timing()
        .context("skill template is missing animation timing")?;
    Ok(SkillTemplate {
        id: skill_string(value.id(), "id")?,
        name: skill_string(value.name(), "name")?,
        description: skill_string(value.description(), "description")?,
        profession: skill_string(value.profession(), "profession")?,
        school: skill_string(value.school(), "school")?,
        func: skill_string(value.func(), "function")?,
        func_name: skill_string(value.func_name(), "function name")?,
        kind: value.kind(),
        target: skill_string(value.target(), "target")?,
        target_code: skill_string(value.target_code(), "target code")?,
        wu_xing: skill_string(value.wu_xing(), "wu xing")?,
        req_profession: skill_string(value.req_profession(), "required profession")?,
        max_level: value.max_level(),
        damage_cap: value.damage_cap(),
        damage_hits: value.damage_hits(),
        attack_range: value.attack_range(),
        move_code: value.move_code(),
        move_type: skill_string(value.move_type(), "move type")?,
        direction: value.direction(),
        position: value.position(),
        follow: value.follow_(),
        cast_action: value.cast_action(),
        appendable: value.appendable(),
        unlock: SkillUnlock {
            req_level: unlock.req_level(),
            fight_point_cost: unlock.fight_point_cost(),
            req_numen: unlock.req_numen(),
            req_skill: skill_string(unlock.req_skill(), "unlock required skill")?,
            req_skill_level: unlock.req_skill_level(),
            req_item: skill_string(unlock.req_item(), "unlock required item")?,
        },
        runtime_base: decode_skill_level(
            value
                .runtime_base()
                .context("skill template is missing runtime base")?,
        )?,
        levels: value
            .levels()
            .context("skill template is missing levels")?
            .iter()
            .map(decode_skill_level)
            .collect::<anyhow::Result<Vec<_>>>()?,
        anim_timing: SkillAnimationTiming {
            cast_time: skill_string(anim.cast_time(), "cast time")?,
            fly_time: skill_string(anim.fly_time(), "fly time")?,
            explode_time: skill_string(anim.explode_time(), "explode time")?,
        },
        semantic: decode_skill_semantic(
            value
                .semantic()
                .context("skill template is missing typed semantic plan")?,
        )?,
    })
}

impl SkillCatalogue {
    fn load_catalogue(data_dir: &Path) -> anyhow::Result<Self> {
        let mut by_name = HashMap::new();
        let mut by_id = HashMap::new();
        let mut learned_by_name = HashMap::new();
        let summons = crate::summons::SourceSummonCatalogue::default();
        let catalogue_path = data_dir.join("skills/catalogue.fbs");
        let raw = std::fs::read(&catalogue_path).with_context(|| {
            format!("read required skill catalogue {}", catalogue_path.display())
        })?;
        let catalogue = flatbuffers::size_prefixed_root::<p::SkillCatalogueStorage>(&raw)
            .with_context(|| {
                format!(
                    "verify required skill catalogue {}",
                    catalogue_path.display()
                )
            })?;
        if catalogue.schema_version() != 2 {
            bail!(
                "unsupported skill catalogue schema {} in {}",
                catalogue.schema_version(),
                catalogue_path.display(),
            );
        }
        let encoded = catalogue
            .skills()
            .context("skill catalogue has no definitions")?;
        if catalogue.source_file_count() as usize != encoded.len() {
            bail!(
                "skill catalogue source count {} does not match {} entries",
                catalogue.source_file_count(),
                encoded.len(),
            );
        }
        if encoded.is_empty() {
            bail!("skill catalogue contains no selected-source entries");
        }
        let mut ambiguous_names = HashSet::new();
        let mut ambiguous_learned_names = HashSet::new();
        for encoded_template in encoded {
            let template = decode_skill_template(encoded_template)?;
            if is_player_learnable_template(&template) {
                validate_player_semantic(&template)?;
            }
            if template.id.trim().is_empty() || template.name.trim().is_empty() {
                bail!("skill catalogue contains an empty id or display name");
            }
            if by_id.contains_key(&template.id) {
                bail!("duplicate skill id '{}'", template.id);
            }
            if ambiguous_names.contains(&template.name) {
                // Retain the stable id below while keeping the display alias
                // unavailable.
            } else if by_name.remove(&template.name).is_some() {
                ambiguous_names.insert(template.name.clone());
            } else {
                by_name.insert(template.name.clone(), template.clone());
            }
            if is_player_learnable_template(&template) {
                if ambiguous_learned_names.contains(&template.name) {
                    // A second conflict remains fatal below.
                } else if learned_by_name.remove(&template.name).is_some() {
                    ambiguous_learned_names.insert(template.name.clone());
                } else {
                    learned_by_name.insert(template.name.clone(), template.clone());
                }
            }
            by_id.insert(template.id.clone(), template);
        }
        if !ambiguous_learned_names.is_empty() {
            let mut names = ambiguous_learned_names.into_iter().collect::<Vec<_>>();
            names.sort();
            bail!(
                "skill catalogue has ambiguous player-learnable display names: {}",
                names.join(", "),
            );
        }

        tracing::info!(
            "Loaded {} skill templates ({} unambiguous display names, {} legacy learned aliases)",
            by_id.len(),
            by_name.len(),
            learned_by_name.len(),
        );
        Ok(Self {
            by_name,
            by_id,
            learned_by_name,
            summons,
            default_quick_bar: Default::default(),
        })
    }

    #[cfg(test)]
    /// Compatibility loader for reduced unit-test fixtures. Production uses
    /// `load_required` and fails startup if the selected catalogue is missing
    /// or malformed.
    pub fn load(data_dir: &Path) -> Self {
        match Self::load_catalogue(data_dir) {
            Ok(catalogue) => catalogue,
            Err(error) => {
                tracing::warn!("Unable to load skill catalogue: {error:#}");
                Self::default()
            }
        }
    }

    /// Production loader: both learned skills and task summons are selected
    /// authoritative inputs and must fail startup when absent or stale.
    pub fn load_required(data_dir: &Path) -> anyhow::Result<Self> {
        let mut catalogue = Self::load_catalogue(data_dir)?;
        catalogue.summons = crate::summons::SourceSummonCatalogue::load(data_dir)?;
        catalogue.default_quick_bar =
            crate::default_quick_bar::DefaultQuickBar::load(data_dir, &catalogue)?;
        tracing::info!(
            "Loaded {} selected source summon skills",
            catalogue.summons.len()
        );
        Ok(catalogue)
    }

    #[cfg(test)]
    pub fn get_by_name(&self, name: &str) -> Option<&SkillTemplate> {
        self.by_name.get(name)
    }

    pub fn get_by_id(&self, id: &str) -> Option<&SkillTemplate> {
        self.by_id.get(id)
    }

    /// Resolve a task-script `AddSkill` file reference to the selected source
    /// catalogue identity.
    ///
    /// Six shipped task calls use historical life-skill filenames that are
    /// not present in the selected archive. The Windows-visible display names
    /// identify their surviving canonical files unambiguously, so keep these
    /// aliases explicit rather than manufacturing duplicate templates.
    pub fn player_template_for_source_reference(&self, id: &str) -> Option<&SkillTemplate> {
        let canonical = match id {
            "生活/制帽" => xlqy3_shared::tr!("生活/头戴"),
            "生活/制护腕" => xlqy3_shared::tr!("生活/腕戴"),
            "生活/制武器" => xlqy3_shared::tr!("生活/武器"),
            "生活/制衣服" => xlqy3_shared::tr!("生活/身穿"),
            "生活/采矿" => xlqy3_shared::tr!("生活/挖矿"),
            _ => id,
        };
        self.by_id
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(canonical))
            .map(|(_, template)| template)
            .filter(|template| is_player_learnable_template(template))
    }

    /// Resolve a learned entry by stable identity and verify that the retained
    /// display name belongs to the same selected-source template.
    pub fn template_for_entry(&self, entry: &SkillEntry) -> Option<&SkillTemplate> {
        let template = if entry.skill_id.is_empty() {
            self.learned_by_name.get(&entry.name)?
        } else {
            self.by_id.get(&entry.skill_id)?
        };
        (is_player_learnable_template(template) && template.name == entry.name).then_some(template)
    }

    /// Migrate historical name-only entries and reject unknown, forged,
    /// duplicate, or non-player catalogue identities before session admission.
    pub fn normalize_player_skills(&self, player: &mut PlayerState) -> anyhow::Result<bool> {
        let mut changed = false;
        let mut seen_ids = HashSet::new();
        for entry in &mut player.skills {
            let template = if entry.skill_id.is_empty() {
                self.learned_by_name.get(&entry.name).ok_or_else(|| {
                    anyhow::anyhow!(
                        "legacy learned skill '{}' has no unique player catalogue identity",
                        entry.name,
                    )
                })?
            } else {
                self.by_id.get(&entry.skill_id).ok_or_else(|| {
                    anyhow::anyhow!(
                        "learned skill '{}' references unknown source id '{}'",
                        entry.name,
                        entry.skill_id,
                    )
                })?
            };
            if !is_player_learnable_template(template) {
                bail!(
                    "learned skill '{}' references non-player source id '{}'",
                    entry.name,
                    template.id,
                );
            }
            if template.name != entry.name {
                bail!(
                    "learned skill id '{}' names '{}' but save retained '{}'",
                    template.id,
                    template.name,
                    entry.name,
                );
            }
            if !seen_ids.insert(template.id.clone()) {
                bail!("learned skill id '{}' appears more than once", template.id);
            }
            if entry.skill_id.is_empty() {
                entry.skill_id = template.id.clone();
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Validate the durable selected-client `m_QuickSkill` identities.
    ///
    /// Quick entries are a unique ordered subset of learned skills. Level zero
    /// remains legal after a source reset (casting rejects it later), while
    /// passive and life skills can never enter the bar through the Windows UI.
    pub fn normalize_player_quick_skills(&self, player: &PlayerState) -> anyhow::Result<()> {
        let mut seen = HashSet::new();
        for (slot, skill_id) in player.quick_skill_ids.iter().enumerate() {
            if skill_id.is_empty() {
                continue;
            }
            let entry = player
                .skills
                .iter()
                .find(|entry| entry.skill_id == *skill_id)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "quick skill slot {} references unlearned source id '{}'",
                        slot,
                        skill_id,
                    )
                })?;
            let template = self.template_for_entry(entry).ok_or_else(|| {
                anyhow::anyhow!(
                    "quick skill slot {} cannot resolve learned source id '{}'",
                    slot,
                    skill_id,
                )
            })?;
            let function = source_skill_function(template).ok_or_else(|| {
                anyhow::anyhow!(
                    "quick skill slot {} references unsupported source function for '{}'",
                    slot,
                    skill_id,
                )
            })?;
            if function.active_cast_rejection().is_some() {
                bail!(
                    "quick skill slot {} references non-placeable source id '{}'",
                    slot,
                    skill_id,
                );
            }
            if !seen.insert(skill_id) {
                bail!("quick skill id '{}' appears more than once", skill_id);
            }
        }
        Ok(())
    }

    #[cfg(test)]
    /// Resolve the source `m_Function`/`m_Kind` pair retained by a learned
    /// skill entry.
    ///
    /// Historical web saves contain only the display name, while the Windows
    /// character file stores the stable skill path.  A display name can name
    /// more than one catalogue entry, so `by_name` deliberately rejects those
    /// aliases.  ResetFightPoint only needs the two source classification
    /// fields; accept an alias when every matching source entry agrees on
    /// both, and fail closed if a future catalogue introduces a conflict.
    pub fn source_classification_by_name(&self, name: &str) -> Option<(i32, i32)> {
        let mut classification = None;
        for template in self.by_id.values().filter(|template| template.name == name) {
            let candidate = (template.func.parse::<i32>().unwrap_or(0), template.kind);
            if classification.is_some_and(|current| current != candidate) {
                return None;
            }
            classification = Some(candidate);
        }
        classification
    }

    pub fn source_classification(&self, skill: &SkillEntry) -> Option<(i32, i32)> {
        let template = self.template_for_entry(skill)?;
        Some((template.func.parse::<i32>().unwrap_or(0), template.kind))
    }

    #[cfg(test)]
    /// Recover whether the Windows skill's internal source name contains the
    /// `生活` path component used by `DeleteSpcSkill`.
    ///
    /// Durable web saves historically retained only the display name. Accept
    /// that legacy representation only when every matching selected-source
    /// template agrees; otherwise the caller must fail closed before deleting
    /// a skill or changing the player's profession.
    pub fn source_internal_name_is_life_by_name(&self, name: &str) -> Option<bool> {
        let mut is_life = None;
        for template in self.by_id.values().filter(|template| template.name == name) {
            let candidate = template.id.contains("生活");
            if is_life.is_some_and(|current| current != candidate) {
                return None;
            }
            is_life = Some(candidate);
        }
        is_life
    }

    pub fn source_internal_name_is_life(&self, skill: &SkillEntry) -> Option<bool> {
        self.template_for_entry(skill)
            .map(|template| template.id.contains("生活"))
    }
}

pub(super) fn is_player_learnable_template(template: &SkillTemplate) -> bool {
    matches!(
        template.profession.as_str(),
        "释家" | "道家" | "儒家" | "生活"
    )
}

pub(crate) fn source_profession_matches(player: &PlayerState, template: &SkillTemplate) -> bool {
    match template.req_profession.as_str() {
        "" | "ANY" => true,
        "释家" => player.profession == xlqy3_shared::models::Profession::Buddhist,
        "道家" => player.profession == xlqy3_shared::models::Profession::Taoist,
        "儒家" => player.profession == xlqy3_shared::models::Profession::Scholar,
        _ => false,
    }
}

/// Source `TotalPoint` (GameMain.cpp:16084): rebuild `m_TotalPoint[kind - 1]`
/// from every learned skill with a positive school kind. Unknown templates are
/// skipped (they contribute nothing, as an unloaded `KsSkill` has kind zero).
pub fn refresh_source_total_points(player: &mut PlayerState, catalogue: &SkillCatalogue) {
    let mut totals = [0_i32; 4];
    for skill in &player.skills {
        let Some(template) = catalogue.template_for_entry(skill) else {
            continue;
        };
        if let Some(slot) = usize::try_from(template.kind)
            .ok()
            .and_then(|kind| kind.checked_sub(1))
            .and_then(|index| totals.get_mut(index))
        {
            *slot = slot.wrapping_add(paid_source_rank(template, skill.level));
        }
    }
    player.source_total_points = totals;
}

/// The free rank of the gathering skills (owner decision 2026-12-13): every
/// character mines, gathers and peels at rank 5 from the start.
pub(crate) const FREE_GATHERING_RANK: u8 = 5;

/// The free rank a 生活 skill holds (docs/new-character-starter-pack.md):
/// [`FREE_GATHERING_RANK`] for 采矿, 摘取 and 剥取, 1 for the crafting skills
/// and 捕捉 (user decisions 2026-11-19 and 2026-11-20). It was never bought
/// with a 生活点, so it is never refunded and never counts as spent.
pub(crate) fn free_life_skill_rank(skill_id: &str) -> u8 {
    match skill_id {
        "生活/挖矿" | "生活/采集" | "生活/剥取" => FREE_GATHERING_RANK,
        _ => 1,
    }
}

/// The ranks of `level` that were paid for with points. Remake divergence
/// (CHAR-02): the source `TotalPoint` counts every rank, but the remake gives
/// each 生活 skill its first ranks for free; counting them as spent would make the
/// `AddSpcExp` level-up gate (`m_LivePoint + m_TotalPoint[3] < m_Level`)
/// withhold 13 生活点 for life.
pub(crate) fn paid_source_rank(template: &SkillTemplate, level: u8) -> i32 {
    // Source function 19 (捕捉) / 20 (生活): every 生活-profession skill.
    if matches!(template.func.as_str(), "19" | "20") {
        i32::from(level.saturating_sub(free_life_skill_rank(&template.id)))
    } else {
        i32::from(level)
    }
}

/// Source `CheckSpcPoint` life-point correction (GameMain.cpp:18220-18224):
/// the allowance is the level, floored at the previous stages' cap, and a
/// character below it is raised to it. Uses the paid ranks only (CHAR-02), so
/// it restores the 生活点 that the free ranks withheld before that fix, and
/// gives back the points spent on ranks that became free (2026-12-13).
/// Idempotent: a second call never changes anything. Returns whether
/// `live_pts` changed.
pub(crate) fn restore_life_point_allowance(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
) -> bool {
    const STAGE_FLOOR: [i32; 6] = [0, 60, 70, 80, 90, 100];
    refresh_source_total_points(player, catalogue);
    let floor = STAGE_FLOOR
        .get(player.asc_class as usize)
        .copied()
        .unwrap_or(STAGE_FLOOR[5]);
    let allowance = i32::from(player.level).max(floor);
    let spent = player.source_total_points[3];
    if player.live_pts.saturating_add(spent) < allowance {
        player.live_pts = allowance - spent;
        return true;
    }
    false
}

fn source_school_total(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
    kind: i32,
) -> Result<i32, String> {
    if !(1..=4).contains(&kind) {
        return Err("Skill has invalid source school".into());
    }
    player.skills.iter().try_fold(0_i32, |total, skill| {
        let template = catalogue
            .template_for_entry(skill)
            .ok_or_else(|| format!("Unknown learned skill identity '{}'", skill.skill_id))?;
        Ok(if template.kind == kind {
            total.wrapping_add(i32::from(skill.level))
        } else {
            total
        })
    })
}

fn source_prerequisite_skill_is_learned(player: &PlayerState, name: &str, level: u8) -> bool {
    name.is_empty()
        || player
            .skills
            .iter()
            .any(|skill| skill.name == name && skill.level >= level)
}

fn source_life_required_exp(template: &SkillTemplate, level: u8) -> i32 {
    let level = i32::from(level);
    if template.func == "19" {
        50_i32.wrapping_mul(level).wrapping_mul(level)
    } else {
        let factor: i32 = if matches!(template.name.as_str(), "剥取" | "摘取" | "采矿") {
            100
        } else {
            50
        };
        factor
            .wrapping_mul(level.wrapping_add(1))
            .wrapping_mul(level.wrapping_add(1))
    }
}


/// Check if player can learn a skill; if so, add it to their skills list.
pub fn learn_skill(player: &mut PlayerState, template: &SkillTemplate) -> Result<(), String> {
    if !is_player_learnable_template(template) {
        return Err("Skill is not player-learnable".into());
    }
    if !source_profession_matches(player, template) {
        return Err("Profession requirement not met".into());
    }
    // Check if already learned.
    if player.skills.iter().any(|s| s.skill_id == template.id) {
        return Err("Already learned".into());
    }
    // `AddSpcSkill` equips the definition at level zero. Level, school-point,
    // numen, and prior-skill requirements belong to the first AddPoint.
    player.skills.push(SkillEntry {
        skill_id: template.id.clone(),
        name: template.name.clone(),
        level: 0,
        exp: 0,
        cooldown_ticks: 0,
    });

    Ok(())
}

/// Place or move one learned active skill in the source F1–F10 bar.
///
/// The returned identity is the skill displaced from the destination cell;
/// the Windows client keeps that value only in its local picked-skill cursor.
pub fn assign_quick_skill(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    skill_id: &str,
    slot: u8,
) -> Result<Option<String>, String> {
    let slot = usize::from(slot);
    if slot >= xlqy3_shared::models::QUICK_SKILL_SLOTS {
        return Err("Quick skill slot outside F1-F10".into());
    }
    let entry = player
        .skills
        .iter()
        .find(|entry| entry.skill_id == skill_id)
        .ok_or_else(|| "Quick skill is not learned".to_string())?;
    if entry.level == 0 {
        return Err("Level-zero skill cannot enter quick bar".into());
    }
    let template = catalogue
        .template_for_entry(entry)
        .ok_or_else(|| "Unknown quick skill identity".to_string())?;
    let function = source_skill_function(template)
        .ok_or_else(|| "Unsupported quick skill function".to_string())?;
    // GameClient Status.cpp:474-477 rejects a dropped FUNC_BASIC skill with
    // its own quick-bar wording, not the skill-window cast wording.
    if function == SourceSkillFunction::Passive {
        return Err("Passive skill cannot enter quick bar".into());
    }
    if let Some(reason) = function.active_cast_rejection() {
        return Err(reason.into());
    }

    if player.quick_skill_ids[slot] == skill_id {
        return Ok(None);
    }
    let displaced = std::mem::take(&mut player.quick_skill_ids[slot]);
    for existing in &mut player.quick_skill_ids {
        if existing == skill_id {
            existing.clear();
        }
    }
    player.quick_skill_ids[slot] = skill_id.to_string();
    Ok((!displaced.is_empty()).then_some(displaced))
}

/// Remove a picked quick skill by identity, matching `RecvPickSkill`.
pub fn clear_quick_skill(player: &mut PlayerState, skill_id: &str) -> Result<bool, String> {
    if skill_id.is_empty() {
        return Err("Missing quick skill identity".into());
    }
    let mut changed = false;
    for existing in &mut player.quick_skill_ids {
        if existing == skill_id {
            existing.clear();
            changed = true;
        }
    }
    Ok(changed)
}

/// Upgrade a skill the player already has.
pub fn upgrade_skill(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    template: &SkillTemplate,
) -> Result<u8, String> {
    let idx = player
        .skills
        .iter()
        .position(|s| s.skill_id == template.id)
        .ok_or_else(|| "Skill not learned".to_string())?;
    if !source_profession_matches(player, template) {
        return Err("Profession requirement not met".into());
    }
    let current_level = player.skills[idx].level;
    if current_level >= template.max_level {
        return Err("Already max level".into());
    }

    let is_life = matches!(template.func.as_str(), "19" | "20");
    let (req_level, req_school_points, req_numen, req_skill, req_skill_level) = if is_life {
        (
            template.runtime_base.req_level,
            template.runtime_base.fight_point_cost,
            template.runtime_base.req_numen,
            template.runtime_base.req_skill.as_str(),
            template.runtime_base.req_skill_level,
        )
    } else if current_level == 0 {
        (
            template.unlock.req_level,
            template.unlock.fight_point_cost,
            template.unlock.req_numen,
            template.unlock.req_skill.as_str(),
            template.unlock.req_skill_level,
        )
    } else {
        let current = template
            .levels
            .get(usize::from(current_level - 1))
            .ok_or_else(|| "Missing current source level".to_string())?;
        (
            current.req_level,
            current.fight_point_cost,
            current.req_numen,
            current.req_skill.as_str(),
            current.req_skill_level,
        )
    };

    if player.level < req_level {
        return Err(format!("Need level {req_level}"));
    }
    if source_school_total(player, catalogue, template.kind)? < req_school_points {
        return Err(format!("Need {req_school_points} school points"));
    }
    if player.numen < req_numen {
        return Err(format!("Need {req_numen} numen"));
    }
    if !source_prerequisite_skill_is_learned(player, req_skill, req_skill_level) {
        return Err(format!("Need level {req_skill_level} {req_skill}"));
    }
    if is_life {
        if player.live_pts <= 0 {
            return Err("Need a life skill point".into());
        }
        let required_exp = source_life_required_exp(template, current_level);
        if player.skills[idx].exp < required_exp {
            return Err(format!("Need {required_exp} proficiency"));
        }
        player.live_pts -= 1;
        player.skills[idx].exp = 0;
    } else {
        if player.fight_pts <= 0 {
            return Err("Need a combat skill point".into());
        }
        player.fight_pts -= 1;
    }
    player.skills[idx].level += 1;
    let new_level = player.skills[idx].level;
    Ok(new_level)
}

