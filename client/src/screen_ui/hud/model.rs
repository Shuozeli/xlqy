use crate::ui;

#[derive(Clone, Debug, PartialEq)]
pub struct TargetHudProjection {
    pub label: String,
    pub fraction: f32,
    pub subline: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TopHudProjection {
    pub level: String,
    pub state: String,
    pub map_and_position: String,
    pub life: ResourceProjection,
    pub thew: ResourceProjection,
    pub mana: ResourceProjection,
    pub dander: ResourceProjection,
    pub target: Option<TargetHudProjection>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResourceProjection {
    pub label: String,
    pub fraction: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickItemProjection {
    pub name: String,
    pub icon: String,
    pub quantity: u32,
    pub occupant: ui::ItemRef,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickSkillProjection {
    pub skill_id: String,
    pub name: String,
    /// Seconds left before the skill can be used again (server cooldown).
    pub cooldown_remaining: i64,
    /// The learned level's full interval in seconds (m_Interval).
    pub cooldown_total: i64,
    /// Learned (level, 熟练度). A change is a fresh source NM_EQUIP_SKILL for
    /// this skill (e.g. AddLiveExp after a successful 剥取/采集/挖矿).
    pub progress: (i64, i64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BottomHudProjection {
    pub quick_items: [Option<QuickItemProjection>; 5],
    pub quick_skills: [Option<QuickSkillProjection>; 10],
    pub experience_label: String,
    pub experience_fraction: f32,
}

impl ResourceProjection {
    fn new(values: [i64; 2]) -> Self {
        let current = values[0].max(0);
        let maximum = values[1].max(0);
        Self {
            label: format!("{current}/{maximum}"),
            fraction: if maximum == 0 {
                0.0
            } else {
                (current as f32 / maximum as f32).clamp(0.0, 1.0)
            },
        }
    }
}

impl TopHudProjection {
    #[cfg(test)]
    pub(crate) fn from_world(
        world: &ui::WorldSnapshot,
        location: &super::location::HudLocation,
        control: &xlqy_core::ControlClock,
    ) -> Self {
        Self::from_world_with_target(world, location, control, None)
    }

    pub(crate) fn from_world_with_target(
        world: &ui::WorldSnapshot,
        location: &super::location::HudLocation,
        control: &xlqy_core::ControlClock,
        locked_target_id: Option<&str>,
    ) -> Self {
        // KmMenu::Update writes the 特殊效果 text (眩晕/定身/变速 N秒) over
        // the base 人物状态 text, keeping the base colour.
        let base = if world.char.dead {
            xlqy_core::tr!("死亡")
        } else if world.char.mount {
            xlqy_core::tr!("乘骑")
        } else {
            xlqy_core::tr!("正常")
        };
        Self {
            level: world.char.level.to_string(),
            state: control.status_text().unwrap_or_else(|| base.into()),
            map_and_position: location.label(),
            life: ResourceProjection::new(world.char.life),
            thew: ResourceProjection::new(world.char.thew),
            mana: ResourceProjection::new(world.char.mana),
            dander: ResourceProjection::new(world.char.dander),
            target: project_target(
                world,
                locked_target_id,
                control.finding_hidden() || world.control.find_hide_seconds > 0,
            ),
        }
    }
}

/// Original `KmMenu::DrawSelNpc` (`Menu.cpp:432-466`): shows the locked
/// combat target's `%s[%d级]` name and life bar when alive, visible, named,
/// and carrying positive `hp_max`.
fn project_target(
    world: &ui::WorldSnapshot,
    locked_target_id: Option<&str>,
    viewer_find_hide: bool,
) -> Option<TargetHudProjection> {
    let target_id = locked_target_id?;
    let entity = world
        .entities
        .iter()
        .find(|entity| entity.id == target_id)?;
    if entity.name.is_empty()
        || entity.state == 8
        || entity.kind == "corpse"
        || entity.hp_max <= 0
        || xlqy_core::entity_is_stealthed_from_viewer(world, entity, viewer_find_hide)
        || !matches!(entity.kind.as_str(), "enemy" | "player" | "pet" | "summon")
    {
        return None;
    }
    let fraction = (entity.hp.max(0) as f32 / entity.hp_max as f32).clamp(0.0, 1.0);
    let subline = (entity.kind == "pet")
        .then(|| {
            xlqy_core::v3_ui::pet_transmog_target_subline(
                &entity.pet_species,
                &entity.transmog_skin,
            )
        })
        .flatten();
    Some(TargetHudProjection {
        label: xlqy_core::tr!("{}[{}级]", entity.name, entity.level),
        fraction,
        subline,
    })
}

impl BottomHudProjection {
    pub fn from_world(world: &ui::WorldSnapshot) -> Self {
        let quick_items = std::array::from_fn(|index| {
            world
                .quick_items
                .iter()
                .find(|item| item.i == index as i64)
                .and_then(|item| {
                    let occupant = ui::slot_occupant(world, ui::SlotRef::QuickItem(index as u32))?;
                    let icon = world
                        .item_defs
                        .iter()
                        .find(|definition| definition.definition_id == item.definition_id)
                        .map(|definition| definition.visual_asset_id.clone())
                        .filter(|icon| !icon.is_empty())
                        .unwrap_or_else(|| item.icon.clone());
                    Some(QuickItemProjection {
                        name: item.name.clone(),
                        icon,
                        quantity: item.qty.max(0) as u32,
                        occupant,
                    })
                })
        });
        let quick_skills = std::array::from_fn(|index| {
            let skill_id = world.quick_skill_ids[index].clone();
            (!skill_id.is_empty()).then(|| {
                let name = world
                    .skills
                    .iter()
                    .find(|skill| skill.skill_id == skill_id)
                    .map(|skill| skill.name.clone())
                    .or_else(|| {
                        world
                            .skill_defs
                            .iter()
                            .find(|skill| skill.skill_id == skill_id)
                            .map(|skill| skill.name.clone())
                    })
                    .unwrap_or_else(|| skill_id.clone());
                let learned = world.skills.iter().find(|skill| skill.skill_id == skill_id);
                let cooldown_remaining = learned.map_or(0, |skill| skill.cooldown.max(0));
                let cooldown_total = learned
                    .and_then(|skill| {
                        let level = usize::try_from(skill.level.max(1) - 1).ok()?;
                        world
                            .skill_defs
                            .iter()
                            .find(|definition| definition.skill_id == skill_id)?
                            .levels
                            .get(level)
                            .map(|level| i64::from(level.cooldown))
                    })
                    .unwrap_or(0)
                    .max(cooldown_remaining);
                QuickSkillProjection {
                    progress: learned.map_or((0, 0), |skill| (skill.level, skill.exp)),
                    skill_id,
                    name,
                    cooldown_remaining,
                    cooldown_total,
                }
            })
        });
        let (current, required) =
            ui::source_level_progress(world.char.level, world.char.exp, world.char.asc_class);
        Self {
            quick_items,
            quick_skills,
            experience_label: if required == 0 {
                "0.00%".into()
            } else {
                format!("{:.2}%", current as f64 / required as f64 * 100.0)
            },
            experience_fraction: if required == 0 {
                0.0
            } else {
                (current as f32 / required as f32).clamp(0.0, 1.0)
            },
        }
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
