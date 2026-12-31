use crate::{Entity, SkillFunction, SkillTarget, WorldSnapshot};

/// The target id and point a `UseSkill` command carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillAim {
    pub target_id: String,
    pub x: u16,
    pub y: u16,
}

/// Actor kinds a skill may name as its target. Items on the ground, corpses
/// and gather/dig nodes are never skill targets (KmSpc::UseSkill clears them).
fn is_actor(entity: &Entity) -> bool {
    matches!(
        entity.kind.as_str(),
        "enemy" | "npc" | "player" | "pet" | "summon"
    )
}

fn coordinate(value: i64) -> u16 {
    value.clamp(0, i64::from(u16::MAX)) as u16
}

/// Resolve the cast target for `skill_id`.
///
/// `candidate` is the selected or hovered entity; `point` is the world point
/// to use when no entity is aimed at (the clicked spot, or the caster).
pub fn source_skill_aim(
    world: &WorldSnapshot,
    skill_id: &str,
    candidate: Option<&Entity>,
    point: (u16, u16),
) -> SkillAim {
    let def = world
        .skill_defs
        .iter()
        .find(|definition| definition.skill_id == skill_id);
    let automation = def.map(|definition| &definition.automation);
    let candidate = candidate.filter(|entity| is_actor(entity));
    let own = (coordinate(world.char.x), coordinate(world.char.y));
    let Some(automation) = automation.filter(|a| a.function != SkillFunction::Unspecified) else {
        // Unknown catalogue entry: keep the aimed actor unchanged.
        return aim(candidate, point);
    };
    // Source KmSpc::UseSkill (blade2/src/KmSpc.cpp:224-230) & GameServer
    // (GameMain.cpp:2217-2239): teleport skills (FUNC_MOVE, e.g. 移行幻影) are
    // Enhance + 目标 0 yet teleport the caster to the clicked world point
    // `DestX/DestY`, never to `own`.
    let is_teleport = def.is_some_and(|definition| {
        definition.levels.iter().any(|level| {
            level
                .effects
                .iter()
                .any(|(key, value)| key == "move" && *value > 0)
        })
    });
    if is_teleport {
        return aim(None, point);
    }
    // 目标 0 (`m_ObjKind == 0`, exported as SELF_OR_CASTER_AREA) is "no forced
    // target": KmSpc::UseSkill only clears `m_Npc`, while DestX/DestY keep the
    // point KmGame::UseQuickSkill chose (the aimed actor, else the mouse).
    // The magic's 运动 code then places it (OWNER/sector at the caster,
    // FIXED/fall/line regions at that point), so an offensive area skill such
    // as 牧野流星 must carry the cursor point, never the caster position.
    let no_forced_target = automation.target == SkillTarget::SelfOrCasterArea;
    let hostile = automation.function.is_offensive();
    if no_forced_target && hostile {
        let point = candidate.map_or(point, |entity| (coordinate(entity.x), coordinate(entity.y)));
        return aim(None, point);
    }
    let candidate =
        candidate.filter(|entity| !no_forced_target && (hostile || entity.kind == "player"));
    match candidate {
        Some(entity) => aim(Some(entity), point),
        // Friendly skills without a player target are centred on the caster
        // (the Taoist heals are POINT_OR_AREA; buffs are OWNER objects).
        None if no_forced_target || !hostile => aim(None, own),
        None => aim(None, point),
    }
}

fn aim(entity: Option<&Entity>, point: (u16, u16)) -> SkillAim {
    match entity {
        Some(entity) => SkillAim {
            target_id: entity.id.clone(),
            x: coordinate(entity.x),
            y: coordinate(entity.y),
        },
        None => SkillAim {
            target_id: String::new(),
            x: point.0,
            y: point.1,
        },
    }
}
