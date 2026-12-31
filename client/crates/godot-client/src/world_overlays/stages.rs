//! Skill effects.

use xlqy_core::{
    SkillPresentation, SkillPresentationKind, SkillStageDeclaration, SkillVisualDeclaration,
    SkillVisualInstance, SkillVisualPlacement, SkillVisualStage,
};

use super::painter::{source_quad_at, SourceQuad};
use super::skill_art::{SkillArtManifest, SkillArtStage};

pub fn skill_stage_name(stage: SkillVisualStage) -> &'static str {
    match stage {
        SkillVisualStage::Cast => "cast",
        SkillVisualStage::Fly => "fly",
        SkillVisualStage::Explode => "explode",
    }
}

/// One direction of the stage; `None` without pictures.
fn stage_declaration(stage: Option<&SkillArtStage>) -> Option<SkillStageDeclaration> {
    let stage = stage.filter(|stage| !stage.frames.is_empty())?;
    Some(SkillStageDeclaration {
        frame_count: stage.frames_in_direction(),
        frame_ms: stage.frame_ms.max(1),
    })
}

pub fn skill_visual_declaration(
    manifest: &SkillArtManifest,
    skill_id: &str,
) -> Option<SkillVisualDeclaration> {
    let art = manifest.skill(skill_id)?;
    let function = art.function.as_str();
    let explode = art.stages.explode.as_ref();
    Some(SkillVisualDeclaration {
        skill_id: skill_id.to_string(),
        offensive: matches!(function, "ATTACK" | "LOWER"),
        projectile: matches!(art.move_code, 1..=5 | 8 | 10 | 11 | 14 | 15 | 20 | 21),
        owner_attached: art.move_type == "OWNER",
        follow_owner: art.follow.unwrap_or(1) == 1,
        attached_effect_id: art.attached.clone(),
        status_bound: matches!(
            function,
            "ENHANCE" | "REBOUND" | "IMMUNITY" | "TURN" | "APPEND"
        ),
        duration_seconds: art.duration.unwrap_or(0),
        projectile_speed: art.projectile_speed.unwrap_or(0),
        max_distance: art.max_distance.unwrap_or(0),
        move_code: art.move_code,
        ground_offset: art.position.saturating_mul(16),
        source_directions: art.direction,
        send_frame_ms: art.send_frame_ms,
        cast: stage_declaration(art.stages.cast.as_ref()),
        fly: stage_declaration(art.stages.fly.as_ref()),
        explode: stage_declaration(explode),
        explode_all_frames: explode
            .filter(|stage| !stage.frames.is_empty())
            .map(|stage| SkillStageDeclaration {
                frame_count: stage.frames.len(),
                frame_ms: stage.frame_ms.max(1),
            }),
    })
}

pub fn effect_quad(placement: SkillVisualPlacement, stage: Option<&SkillArtStage>) -> SourceQuad {
    let mut quad = source_quad_at(placement.x, placement.y);
    if let Some(stage) = stage {
        for (vertex, [dx, dy]) in quad.iter_mut().zip(stage.quad_offsets) {
            *vertex = [placement.x + dx, placement.y + dy];
        }
    }
    quad
}

/// The row of the pictures for this direction, and how many a row has.
pub fn stage_rows_with_direction(
    visual: &SkillVisualInstance,
    stage: &SkillArtStage,
    direction_dx: i32,
    direction_dy: i32,
) -> (usize, usize) {
    if visual.single_direction {
        return (0, stage.frames.len());
    }
    let directions = stage.directions.max(1);
    let direction = if directions >= 16 {
        xlqy_core::source_magic_direction(direction_dx, direction_dy, directions)
    } else if directions >= 8 {
        usize::from(visual.direction).min(directions - 1)
    } else {
        0
    };
    (direction, stage.frames_in_direction())
}

pub fn cast_gather_effect(event: &SkillPresentation) -> Option<SkillPresentation> {
    if event.kind != SkillPresentationKind::Preparing
        || event.duration_ms == 0
        || !event.actor_id.starts_with("entity/player/")
    {
        return None;
    }
    const VARIANTS: [&str; 3] = ["效果/聚气/001", "效果/聚气/002", "效果/聚气/003"];
    let hash = event.cast_id.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    Some(SkillPresentation {
        kind: SkillPresentationKind::ActorEffect,
        skill_id: VARIANTS[hash % VARIANTS.len()].to_owned(),
        geometry_phase: 0,
        ..event.clone()
    })
}

pub fn attached_effect(
    event: &SkillPresentation,
    declaration: &SkillVisualDeclaration,
) -> Option<SkillPresentation> {
    if event.kind != SkillPresentationKind::ActorEffect {
        return None;
    }
    let skill_id = declaration.attached_effect_id.clone()?;
    Some(SkillPresentation {
        cast_id: format!("{}/附加", event.cast_id),
        geometry_seed: format!("{}/附加", event.geometry_seed),
        skill_id,
        ..event.clone()
    })
}
