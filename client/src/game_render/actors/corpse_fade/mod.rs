//! Source `尸体=0` death fade.
//!
//! `KmGame::RecvNpcDie` (GameMain.cpp:1503-1523) calls `SetAlpha(2)` before
//! `DoDie` for an NPC whose CHR declares `尸体=0`: the actor holds its `死亡`
//! frame (an ACT_ITEM chest's opened lid) while `KmNpc::GotoAlpha`
//! (KmNpc.cpp:2276-2286) lowers `m_Alpha` from 31 by one per 25 Hz activation
//! and `Delete()`s it at 1. An NPC introduced already dead by `NM_MAP_NPC`
//! takes `ChangeState(NPC_DIE)` without the alpha flag, so a late viewer keeps
//! seeing the persistent opened image until the server relives it.
use bevy::prelude::*;
use bevy::platform::collections::HashMap;

/// Source `EntityState::Dead`.
const DEAD_STATE: i64 = 8;
/// One source client activation (`m_Delay = Speed * 25` per second).
const SOURCE_TICK_MS: u64 = 40;
/// `SetAlpha(2)` starts at 31 and deletes once the value would pass 1.
const START_ALPHA: u64 = 31;
const FADE_TICKS: u64 = START_ALPHA - 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Presentation {
    /// Ordinary rendering; any `死亡` frame is held at full opacity.
    Opaque,
    /// `DrawTrans` with `m_Alpha / 32`.
    Fading(f32),
    /// The source client deleted the actor after its fade.
    Removed,
}

#[derive(Default)]
pub(crate) struct Tracker {
    /// Last observed state, and when a death observed live began.
    actors: HashMap<String, (i64, Option<u64>)>,
}

impl Tracker {
    /// Forget actors no longer in the snapshot. A later sighting is a new
    /// introduction (`NM_MAP_NPC`), which is what the source client sees too.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.actors.retain(|id, _| keep(id));
    }

    /// Tracked actors (resource probe).
    pub(crate) fn len(&self) -> usize {
        self.actors.len()
    }

    /// Observe one remote actor this frame and decide its source opacity.
    pub(crate) fn observe(
        &mut self,
        id: &str,
        state: i64,
        corpse_fades: bool,
        now_ms: u64,
    ) -> Presentation {
        let entry = self.actors.entry(id.to_owned()).or_insert((state, None));
        if entry.0 != state {
            // Only a transition seen on screen is RecvNpcDie; a first sighting
            // of a dead actor is the NM_MAP_NPC introduction.
            entry.1 = (state == DEAD_STATE).then_some(now_ms);
            entry.0 = state;
        }
        match entry.1 {
            Some(started) if corpse_fades && state == DEAD_STATE => {
                fade(now_ms.saturating_sub(started))
            }
            _ => Presentation::Opaque,
        }
    }
}

/// Re-tint the actor sprite after this frame's upsert re-inserted it opaque.
pub(crate) fn apply(commands: &mut Commands, sprite: Option<Entity>, opacity: f32) {
    let Some(sprite) = sprite else {
        return;
    };
    commands
        .entity(sprite)
        .queue(move |mut entity: EntityWorldMut| {
            if let Some(mut sprite) = entity.get_mut::<Sprite>() {
                sprite.color.set_alpha(opacity);
            }
        });
}

pub(crate) fn fade(elapsed_ms: u64) -> Presentation {
    let ticks = elapsed_ms / SOURCE_TICK_MS;
    if ticks >= FADE_TICKS {
        Presentation::Removed
    } else {
        Presentation::Fading((START_ALPHA - ticks) as f32 / 32.0)
    }
}

#[cfg(test)]
mod tests;
