//! Local lifecycle of the source 准备时间 bar (`KmStatus::DrawSkill`).
//!
//! The source bar is visible only while the client-side `m_Delay` is above
//! zero (GameClient Status.cpp:744-759); `KmNpc::Activate` counts it down
//! every activation (blade2 KmNpc.cpp:590-591), so a bar never outlives its
//! own duration even when no release or cancellation arrives. This module
//! keeps that guarantee for every bar kind (skill, resource, item) and also
//! retires the bar at once — independent of server timing — when the local
//! character dies, revives, changes map, or the session/character changes.

use bevy::prelude::*;

/// The one shared 准备时间 bar (skill, resource, item and craft bars).
#[derive(Resource, Clone, Default)]
pub(crate) struct CastPreparation {
    pub(crate) active: Option<ActiveCastPreparation>,
    pub(crate) actor_animation: crate::player::SourceCastAnimation,
}

#[derive(Clone)]
pub(crate) struct ActiveCastPreparation {
    pub(crate) cast_id: String,
    pub(crate) skill_id: String,
    pub(crate) skill_name: String,
    pub(crate) actor_action: String,
    pub(crate) started_at_ms: u64,
    pub(crate) duration_ms: u32,
}

/// The local-character facts that own a running preparation bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalOwner {
    pub name: String,
    pub map: String,
    pub dead: bool,
}

/// Retire an orphaned or expired bar.
///
/// `current` is `None` while no character is in the world (logged out,
/// disconnected, or before character selection).
pub(crate) fn retire(
    preparation: &mut CastPreparation,
    previous: &mut Option<LocalOwner>,
    current: Option<LocalOwner>,
    now_ms: u64,
) {
    let owner_changed = previous.as_ref() != current.as_ref();
    let orphaned = owner_changed || current.as_ref().is_none_or(|owner| owner.dead);
    *previous = current;
    if orphaned {
        preparation.active = None;
        // The held 法术 pose belongs to the same interrupted preparation, and
        // may outlive its bar while the release is awaited.
        preparation.actor_animation = Default::default();
        return;
    }
    let expired = preparation.active.as_ref().is_some_and(|active| {
        now_ms.saturating_sub(active.started_at_ms) >= u64::from(active.duration_ms)
    });
    if expired {
        preparation.active = None;
        preparation.actor_animation.expect_release(now_ms);
    }
}

pub fn retire_orphaned_preparation(
    timeline: Res<crate::clock::RenderTimeline>,
    mut preparation: ResMut<CastPreparation>,
    mut previous: Local<Option<LocalOwner>>,
) {
    let current = crate::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .filter(|world| !world.char.name.is_empty())
        .map(|world| LocalOwner {
            name: world.char.name.clone(),
            map: world.char.map.clone(),
            dead: world.char.dead,
        });
    if preparation.active.is_none() && previous.as_ref() == current.as_ref() {
        return;
    }
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    retire(&mut preparation, &mut previous, current, now_ms);
}

#[cfg(test)]
mod tests;
