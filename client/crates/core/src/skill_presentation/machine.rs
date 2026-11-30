//! Ordered reducer from server-authored presentation events to active stages.

use super::geometry::{source_move_kind, SourceMoveKind};
use super::stage_motion::{
    source_move_motion, source_release_blow_motion, source_retire_blow_motion, source_send_motion,
};
use super::{
    ActorEffectLayer, SkillPresentation, SkillPresentationKind, SkillStageDeclaration,
    SkillVisualDeclaration, SkillVisualInstance, SkillVisualMotion, SkillVisualPlayback,
    SkillVisualPoint, SkillVisualStage,
};

/// `KmMagicList::OnRegionWall` builds nine pieces; the server numbers each
/// damage pulse `pulse * 9 + piece` (MOVE_REGION_WALL 26, _DELAY 27).
fn source_wall_piece(move_code: i32, geometry_phase: u16) -> Option<u16> {
    matches!(move_code, 26 | 27).then_some(geometry_phase % 9)
}

/// `KmMagic::OnLineWall` deletes a piece when `m_LastTime` (持续时间 * 25)
/// runs out, or after 75 BLOW activations without one (KmMagic.cpp:494-501).
fn source_wall_life_ms(duration_seconds: u32) -> u64 {
    if duration_seconds > 0 {
        u64::from(duration_seconds) * 1_000
    } else {
        76 * 40
    }
}

#[derive(Debug, Default)]
pub struct SkillVfxMachine {
    pub(super) active: Vec<SkillVisualInstance>,
}

struct StagePlan {
    stage: SkillVisualStage,
    clip: SkillStageDeclaration,
    playback: SkillVisualPlayback,
    origin: SkillVisualPoint,
    motion: SkillVisualMotion,
    single_direction: bool,
    started_at_ms: u64,
}

impl SkillVfxMachine {
    pub fn active(&self) -> &[SkillVisualInstance] {
        &self.active
    }

    pub fn advance_to(&mut self, now_ms: u64) {
        self.active.retain(|visual| !visual.is_finished_at(now_ms));
    }

    pub fn apply(
        &mut self,
        event: &SkillPresentation,
        declaration: &SkillVisualDeclaration,
        now_ms: u64,
    ) {
        self.apply_with_local_actor(event, declaration, Some(event.actor_id.as_str()), now_ms);
    }

    /// Apply one presentation event, knowing which actor is reconciled locally
    /// via `reconcile_status_effects`. Remote players' status-bound looping
    /// buff/shield/aura skills (`loops_while_status_active`) are not in the
    /// local player's `world.status_effects`, so they loop directly from
    /// `Released` for their declared duration (`KmMagic.cpp:182-217`).
    pub fn apply_with_local_actor(
        &mut self,
        event: &SkillPresentation,
        declaration: &SkillVisualDeclaration,
        local_actor_id: Option<&str>,
        now_ms: u64,
    ) {
        self.advance_to(now_ms);
        match event.kind {
            SkillPresentationKind::Released => {
                self.release(event, declaration, local_actor_id, now_ms);
            }
            SkillPresentationKind::Retired => self.retire(event, declaration, now_ms),
            SkillPresentationKind::ActorEffect => self.actor_effect(event, declaration, now_ms),
            // An interrupted preparation deletes its attached source effect
            // (`KmNpc::DoRun` removes 聚气效果, blade2 KmNpc.cpp:276-285).
            SkillPresentationKind::Cancelled => {
                self.active.retain(|visual| visual.cast_id != event.cast_id);
            }
            SkillPresentationKind::Preparing => {}
            SkillPresentationKind::Unspecified => {}
        }
    }

    fn push_stage(&mut self, event: &SkillPresentation, plan: StagePlan) {
        let (direction_dx, direction_dy) = match plan.motion {
            SkillVisualMotion::Flight { ray_x, ray_y, .. } => (ray_x, ray_y),
            SkillVisualMotion::TraceFlight {
                fallback_ray_x,
                fallback_ray_y,
                ..
            } => (fallback_ray_x, fallback_ray_y),
            _ => (
                i32::from(event.target_x) - i32::from(event.actor_x),
                i32::from(event.target_y) - i32::from(event.actor_y),
            ),
        };
        self.active.push(SkillVisualInstance {
            cast_id: event.cast_id.clone(),
            owner_id: event.actor_id.clone(),
            map_id: event.map_id.clone(),
            skill_id: event.skill_id.clone(),
            geometry_phase: event.geometry_phase,
            stage: plan.stage,
            playback: plan.playback,
            origin: plan.origin,
            motion: plan.motion,
            actor_effect_layer: None,
            direction: event.direction,
            direction_dx,
            direction_dy,
            single_direction: plan.single_direction,
            started_at_ms: plan.started_at_ms,
            duration_ms: plan.clip.duration_ms(),
        });
    }

    /// Explode clip and direction mode; `MagicBlow` plays all frames once.
    fn explode_plan(
        declaration: &SkillVisualDeclaration,
        origin: SkillVisualPoint,
        motion: SkillVisualMotion,
        started_at_ms: u64,
    ) -> Option<StagePlan> {
        let single_direction = source_move_kind(declaration.move_code).blows_single_direction();
        let clip = if single_direction {
            declaration.explode_all_frames.or(declaration.explode)
        } else {
            declaration.explode
        }?;
        Some(StagePlan {
            stage: SkillVisualStage::Explode,
            clip,
            playback: SkillVisualPlayback::Once,
            origin,
            motion,
            single_direction,
            started_at_ms,
        })
    }

    fn release(
        &mut self,
        event: &SkillPresentation,
        declaration: &SkillVisualDeclaration,
        local_actor_id: Option<&str>,
        now_ms: u64,
    ) {
        self.active.retain(|visual| {
            visual.cast_id != event.cast_id
                || (visual.geometry_phase != event.geometry_phase
                    && visual.actor_effect_layer.is_none())
        });
        // Every source object owns its SEND image; a geometry phase starts
        // after its server launch delay (`m_Delay` suppresses Draw).
        let mut cursor = now_ms.saturating_add(u64::from(event.duration_ms));
        if let Some(cast) = declaration.cast {
            let (origin, motion) = source_send_motion(declaration, event);
            self.push_stage(
                event,
                StagePlan {
                    stage: SkillVisualStage::Cast,
                    clip: cast,
                    playback: SkillVisualPlayback::Once,
                    origin,
                    motion,
                    single_direction: false,
                    started_at_ms: cursor,
                },
            );
            cursor = cursor.saturating_add(cast.duration_ms());
        } else if source_move_kind(declaration.move_code) == SourceMoveKind::Flight {
            // An imageless SEND still lasts one NextFrame cycle; the server
            // impact schedule counts it before the first MOVE activation.
            cursor = cursor.saturating_add(declaration.send_frame_ms);
        }
        let status_loop = declaration.loops_while_status_active();
        let status_owner = if declaration.move_code == 0
            && !event.target_id.is_empty()
            && event.target_id.starts_with("entity/player/")
        {
            event.target_id.as_str()
        } else {
            event.actor_id.as_str()
        };
        let reconciled_locally =
            status_loop && local_actor_id.is_some_and(|local| local == status_owner);
        let fly = declaration
            .fly
            .filter(|_| !reconciled_locally)
            .and_then(|fly| Some((fly, source_move_motion(declaration, event)?)));
        if let Some((fly, (origin, motion))) = fly {
            if declaration.move_code == 0 {
                // Original `KmMagicList::OnOwner` (`KmMagicList.cpp:152-153`):
                // clear any prior MOVE_FIX_OWNER visual for this actor/skill so
                // repeated casts replace instead of stacking.
                self.active.retain(|visual| {
                    !(visual.owner_id == event.actor_id
                        && visual.skill_id == event.skill_id
                        && visual.stage == SkillVisualStage::Fly
                        && visual.actor_effect_layer.is_none())
                });
            }
            let remote_status_loop = status_loop && !reconciled_locally;
            let playback = if declaration.projectile {
                SkillVisualPlayback::LoopUntilRetired
            } else if remote_status_loop {
                SkillVisualPlayback::LoopUntilExpired
            } else {
                SkillVisualPlayback::Once
            };
            self.push_stage(
                event,
                StagePlan {
                    stage: SkillVisualStage::Fly,
                    clip: fly,
                    playback,
                    origin,
                    motion,
                    single_direction: false,
                    started_at_ms: cursor,
                },
            );
            if remote_status_loop {
                if let Some(visual) = self.active.last_mut() {
                    visual.duration_ms = u64::from(declaration.duration_seconds) * 1_000;
                }
            }
            if !declaration.projectile && !remote_status_loop {
                cursor = cursor.saturating_add(fly.duration_ms());
            }
        }
        // Non-offensive skills have no Retired event. Their declared clips are
        // therefore a finite local sequence anchored by the authoritative
        // Released event. Offensive explosions wait for Retired.
        if !declaration.offensive {
            let (origin, motion) = source_release_blow_motion(declaration, event);
            if let Some(plan) = Self::explode_plan(declaration, origin, motion, cursor) {
                self.push_stage(event, plan);
            }
        }
    }

    fn retire(
        &mut self,
        event: &SkillPresentation,
        declaration: &SkillVisualDeclaration,
        now_ms: u64,
    ) {
        self.active.retain(|visual| {
            visual.cast_id != event.cast_id
                || visual.geometry_phase != event.geometry_phase
                || visual.stage == SkillVisualStage::Explode
                || visual.playback == SkillVisualPlayback::Once
        });
        if !event.explode {
            return;
        }
        let wall_piece = source_wall_piece(declaration.move_code, event.geometry_phase);
        if let Some(piece) = wall_piece {
            // A firewall piece is one source object whose BLOW image loops
            // for its whole life; the server's 13-activation damage pulses
            // (CheckFireWall) must not stack a new explosion on it.
            let lit = self.active.iter().any(|visual| {
                visual.cast_id == event.cast_id
                    && visual.stage == SkillVisualStage::Explode
                    && visual.geometry_phase == piece
            });
            if lit {
                return;
            }
        }
        let (origin, motion) = source_retire_blow_motion(declaration, event);
        if wall_piece.is_some() {
            // Original `KmMagicList::FreeWall` (`KmMagicList.cpp:770-785`):
            // only one firewall piece owned by the same caster may occupy a cell
            // (`|x1 - x2| < 8 && |y1 - y2| < 8`).
            self.active.retain(|visual| {
                !(visual.cast_id != event.cast_id
                    && visual.owner_id == event.actor_id
                    && visual.stage == SkillVisualStage::Explode
                    && visual.playback == SkillVisualPlayback::LoopUntilExpired
                    && (i32::from(visual.origin.x) - i32::from(origin.x)).abs() < 8
                    && (i32::from(visual.origin.y) - i32::from(origin.y)).abs() < 8)
            });
        }
        let Some(plan) = Self::explode_plan(declaration, origin, motion, now_ms) else {
            return;
        };
        self.push_stage(event, plan);
        if let (Some(piece), Some(visual)) = (wall_piece, self.active.last_mut()) {
            visual.geometry_phase = piece;
            visual.playback = SkillVisualPlayback::LoopUntilExpired;
            visual.duration_ms = source_wall_life_ms(declaration.duration_seconds);
        }
    }

    fn actor_effect(
        &mut self,
        event: &SkillPresentation,
        declaration: &SkillVisualDeclaration,
        now_ms: u64,
    ) {
        self.active.retain(|visual| visual.cast_id != event.cast_id);
        let origin = SkillVisualPoint {
            x: event.actor_x,
            y: event.actor_y,
        };
        let stage = declaration
            .cast
            .map(|clip| (SkillVisualStage::Cast, clip))
            .or_else(|| declaration.fly.map(|clip| (SkillVisualStage::Fly, clip)))
            .or_else(|| {
                declaration
                    .explode
                    .map(|clip| (SkillVisualStage::Explode, clip))
            });
        let Some((stage, clip)) = stage else {
            return;
        };
        // `KmEffect::Load(File, Life)` replaces the TXT 持续 with a nonzero
        // explicit life; when Life == 0, EFFECT_TIME falls back to the TXT 持续
        // (`duration_seconds`, KmEffect.cpp:27-30).
        let life_ms = if event.duration_ms > 0 {
            u64::from(event.duration_ms)
        } else if declaration.move_code == 1 && declaration.duration_seconds > 0 {
            u64::from(declaration.duration_seconds) * 1_000
        } else {
            0
        };
        let timed = declaration.move_code == 1 && life_ms > 0;
        self.push_stage(
            event,
            StagePlan {
                stage,
                clip,
                playback: if timed {
                    SkillVisualPlayback::LoopUntilExpired
                } else {
                    SkillVisualPlayback::Once
                },
                origin,
                // `KmEffect::Activate` copies the owner's m_X/m_Y every
                // activation unless the TXT sets 跟随=0 (fireworks, items).
                motion: if declaration.follow_owner {
                    SkillVisualMotion::Actor {
                        actor_id: event.actor_id.clone(),
                        offset_y: 0,
                    }
                } else {
                    SkillVisualMotion::Fixed { lift: 0 }
                },
                single_direction: false,
                started_at_ms: now_ms,
            },
        );
        if let Some(visual) = self.active.last_mut() {
            visual.actor_effect_layer = Some(ActorEffectLayer {
                owner_id: event.actor_id.clone(),
                behind: declaration.ground_offset == 0,
            });
            if timed {
                visual.duration_ms = life_ms;
            }
        }
    }
}
