//! Shared fixtures for skill presentation behavior tests.

use super::*;

mod actor_effect;
mod direction;
mod flight_timing;
mod lifecycle;
mod placement;
mod release_stages;
mod status;
mod wall;

fn event(kind: SkillPresentationKind) -> SkillPresentation {
    SkillPresentation {
        kind,
        cast_id: "cast-1".into(),
        geometry_seed: "seed-1".into(),
        actor_id: "player/one".into(),
        target_id: "enemy/one".into(),
        skill_id: "道家/符术/001".into(),
        level: 1,
        actor_x: 100,
        actor_y: 200,
        target_x: 300,
        target_y: 200,
        direction: 0,
        geometry_phase: 0,
        retire_x: 290,
        retire_y: 205,
        explode: true,
        map_id: "武夷山".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

fn clip(frame_count: usize) -> Option<SkillStageDeclaration> {
    Some(SkillStageDeclaration {
        frame_count,
        frame_ms: 40,
    })
}

/// Source MOVE_FLY_SINGLE_TRACE (10) projectile.
fn projectile() -> SkillVisualDeclaration {
    SkillVisualDeclaration {
        skill_id: "道家/符术/001".into(),
        offensive: true,
        projectile: true,
        projectile_speed: 20,
        max_distance: 0,
        move_code: 10,
        ground_offset: 0,
        source_directions: 16,
        owner_attached: false,
        follow_owner: true,
        attached_effect_id: None,
        status_bound: false,
        duration_seconds: 0,
        send_frame_ms: 0,
        cast: clip(2),
        fly: clip(4),
        explode: clip(3),
        explode_all_frames: clip(48),
    }
}

/// A one-direction declaration for `move_code` with `位置 = 1` (m_Pos 16).
fn source_move(move_code: i32, offensive: bool) -> SkillVisualDeclaration {
    SkillVisualDeclaration {
        offensive,
        projectile: matches!(move_code, 1..=5 | 8 | 10 | 11 | 14 | 15 | 20 | 21),
        move_code,
        ground_offset: 16,
        source_directions: 1,
        owner_attached: move_code == 0 || move_code == 17,
        explode_all_frames: clip(3),
        ..projectile()
    }
}

fn no_actor(_: &str) -> Option<SkillVisualPoint> {
    None
}

fn point(x: u16, y: u16) -> SkillVisualPoint {
    SkillVisualPoint { x, y }
}
