//! Status-bound MAGIC_OWNER loops reconciled from durable status membership.

use super::stage_motion::offset_point;
use super::{
    SkillVfxMachine, SkillVisualDeclaration, SkillVisualInstance, SkillVisualMotion,
    SkillVisualPlayback, SkillVisualPoint, SkillVisualStage,
};

impl SkillVfxMachine {
    /// Reconcile durable, server-authored status membership into the source
    /// MAGIC_OWNER fly loops. Existing instances retain their animation phase
    /// while their origin follows the current actor position plus `m_Pos`.
    /// Missing status ids are removed immediately, and a reconnect can
    /// recreate every loop from the latest complete status snapshot.
    pub fn reconcile_status_effects<'a>(
        &mut self,
        declarations: impl IntoIterator<Item = &'a SkillVisualDeclaration>,
        map_id: &str,
        actor: SkillVisualPoint,
        now_ms: u64,
    ) {
        self.reconcile_status_effects_with_lift(declarations, map_id, actor, 0, now_ms);
    }

    /// Reconcile status-bound `MAGIC_OWNER` loops while also tracking the
    /// local owner's vertical `m_Z` lift (flying mount or jump arc).
    pub fn reconcile_status_effects_with_lift<'a>(
        &mut self,
        declarations: impl IntoIterator<Item = &'a SkillVisualDeclaration>,
        map_id: &str,
        actor: SkillVisualPoint,
        lift: i32,
        now_ms: u64,
    ) {
        let declarations = declarations
            .into_iter()
            .filter(|declaration| declaration.loops_while_status_active())
            .collect::<Vec<_>>();
        let active_ids = declarations
            .iter()
            .map(|declaration| declaration.skill_id.as_str())
            .collect::<std::collections::HashSet<_>>();

        self.active.retain(|visual| {
            visual.playback != SkillVisualPlayback::LoopWhileStatusActive
                || (visual.map_id == map_id && active_ids.contains(visual.skill_id.as_str()))
        });

        for declaration in declarations {
            let origin = offset_point(actor, 0, declaration.ground_offset);
            if let Some(visual) = self.active.iter_mut().find(|visual| {
                visual.playback == SkillVisualPlayback::LoopWhileStatusActive
                    && visual.skill_id == declaration.skill_id
            }) {
                visual.origin = origin;
                visual.motion = SkillVisualMotion::Fixed { lift };
                continue;
            }
            let Some(fly) = declaration.fly else {
                continue;
            };
            self.active.push(SkillVisualInstance {
                cast_id: format!("status/{}", declaration.skill_id),
                owner_id: String::new(),
                map_id: map_id.to_owned(),
                skill_id: declaration.skill_id.clone(),
                geometry_phase: 0,
                stage: SkillVisualStage::Fly,
                playback: SkillVisualPlayback::LoopWhileStatusActive,
                origin,
                motion: SkillVisualMotion::Fixed { lift },
                actor_effect_layer: None,
                direction: 0,
                direction_dx: 0,
                direction_dy: 0,
                single_direction: false,
                started_at_ms: now_ms,
                duration_ms: fly.duration_ms(),
            });
        }
    }
}
