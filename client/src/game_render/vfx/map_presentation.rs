//! Routing of the map presentation inbox into weather, attached effects and
//! the level-up tip.
//!
//! * `WeatherLayer` → `KmGame::WeatherEffect` (a `KmFallItem::Start`).
//! * `SelfAttachedEffect` → `m_Spc.AddEffect`: a `KmEffect` on the receiving
//!   client's own character, played as an ActorEffect at that actor.
//! * `LevelUp` → `KmMessageTip::ShowTip("恭喜升级！请查看 %d 级提示。")`
//!   with `\Sound\效果\006.wav` (GameMain.cpp 1415-1426).

use xlqy_core::{
    MapPresentationEvent, MapPresentationKind, SkillPresentation, SkillPresentationKind,
    SkillVisualDeclaration,
};

/// Exported copy of `\Sound\效果\006.wav` (same SHA-256 as the source wav).
pub(crate) const LEVEL_UP_TIP_SOUND: &str = "assets/ui/trade/invitation.wav";

/// What one inbox event asks the renderer to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MapPresentationAction {
    Weather(String),
    AttachedEffect(SkillPresentation),
    LevelUpTip(u8),
}

/// The local character an attached effect anchors on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LocalActor<'a> {
    pub id: &'a str,
    pub map: &'a str,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
}

/// Plan one inbox event. Presentations for another map are dropped.
pub(crate) fn plan(
    event: MapPresentationEvent,
    actor: LocalActor<'_>,
) -> Option<MapPresentationAction> {
    let presentation = match event {
        MapPresentationEvent::LevelUp { level, .. } => {
            return Some(MapPresentationAction::LevelUpTip(level));
        }
        MapPresentationEvent::Presentation(presentation) => presentation,
    };
    if presentation.map_id != actor.map {
        return None;
    }
    Some(match presentation.kind {
        MapPresentationKind::WeatherLayer => {
            MapPresentationAction::Weather(presentation.definition_id)
        }
        MapPresentationKind::SelfAttachedEffect => {
            MapPresentationAction::AttachedEffect(SkillPresentation {
                kind: SkillPresentationKind::ActorEffect,
                cast_id: presentation.event_id.clone(),
                geometry_seed: presentation.event_id,
                actor_id: actor.id.to_owned(),
                target_id: String::new(),
                skill_id: presentation.definition_id,
                level: 1,
                actor_x: actor.x,
                actor_y: actor.y,
                target_x: actor.x,
                target_y: actor.y,
                direction: actor.direction,
                geometry_phase: 0,
                retire_x: 0,
                retire_y: 0,
                explode: false,
                map_id: presentation.map_id,
                timer_carry: 0,
                duration_ms: 0,
            })
        }
    })
}

/// `KmNpc::OnMagic` (`KmNpc.cpp:816-837`): delayed player spells spawn an
/// attached gather/charge effect (`\Skill\效果\聚气\001..003.txt`) for the
/// cast delay, cancelled when the actor moves or releases.
pub(crate) fn cast_gather_effect(event: &SkillPresentation) -> Option<SkillPresentation> {
    if event.kind != SkillPresentationKind::Preparing
        || event.duration_ms == 0
        || !event.actor_id.starts_with("entity/player/")
    {
        return None;
    }
    const VARIANTS: [&str; 3] = ["效果/聚气/001", "效果/聚气/002", "效果/聚气/003"];
    let hash = event
        .cast_id
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(usize::from(b)));
    let skill_id = VARIANTS[hash % VARIANTS.len()].to_owned();
    Some(SkillPresentation {
        kind: SkillPresentationKind::ActorEffect,
        skill_id,
        geometry_phase: 0,
        ..event.clone()
    })
}

/// `KmEffect::Activate` on EFFECT_SEND: `Owner->AddEffect(Init.附加, m_Life)`
/// adds a second effect to the same owner (e.g. 效果/出生/001下 under 001).
pub(crate) fn attached_effect(
    event: &SkillPresentation,
    declaration: &SkillVisualDeclaration,
) -> Option<SkillPresentation> {
    if event.kind != SkillPresentationKind::ActorEffect {
        return None;
    }
    let skill_id = declaration.attached_effect_id.clone()?;
    Some(SkillPresentation {
        cast_id: xlqy_core::tr!("{}/附加", event.cast_id),
        geometry_seed: xlqy_core::tr!("{}/附加", event.geometry_seed),
        skill_id,
        ..event.clone()
    })
}
