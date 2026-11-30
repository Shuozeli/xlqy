use super::placement::effect_quad;
use super::*;
use xlqy_core::{
    SkillVisualInstance, SkillVisualMotion, SkillVisualPlacement, SkillVisualPlayback,
    SkillVisualPoint, SkillVisualStage,
};

fn ground(x: i32, y: i32) -> SkillVisualPlacement {
    SkillVisualPlacement { x, y, lift: 0 }
}

fn player_at(x: i32, y: i32) -> crate::WorldDrawable {
    crate::WorldDrawable {
        quad: crate::source_quad_at(x, y),
        kind: crate::WorldDrawableKind::Player,
    }
}

fn explode_visual(single_direction: bool) -> SkillVisualInstance {
    SkillVisualInstance {
        cast_id: "cast-1".into(),
        owner_id: String::new(),
        map_id: "trial".into(),
        skill_id: "道家/符术/001".into(),
        geometry_phase: 0,
        stage: SkillVisualStage::Explode,
        playback: SkillVisualPlayback::Once,
        origin: SkillVisualPoint { x: 0, y: 0 },
        motion: SkillVisualMotion::Fixed { lift: 0 },
        actor_effect_layer: None,
        direction: 3,
        direction_dx: 100,
        direction_dy: 0,
        single_direction,
        started_at_ms: 0,
        duration_ms: 480,
    }
}

#[test]
fn effect_quad_places_the_source_offsets_on_the_ground_point() {
    // Arrange
    let stage = super::StageGeometry {
        quad_offsets: Some([[2, -31], [-56, -2], [-1, 26], [57, -3]]),
        ..Default::default()
    };

    // Act
    let quad = effect_quad(ground(300, 400), &stage);

    // Assert
    assert_eq!(quad, [[302, 369], [244, 398], [299, 426], [357, 397]]);
}

#[test]
fn effect_quad_without_offsets_uses_the_source_default_diamond() {
    // Arrange
    let stage = super::StageGeometry::default();

    // Act
    let quad = effect_quad(ground(300, 400), &stage);

    // Assert
    assert_eq!(quad, crate::source_quad_at(300, 400));
}

#[test]
fn effect_behind_an_actor_is_painted_before_it() {
    // Arrange
    let ordered = vec![player_at(100, 300)];

    // Act
    let (world, effects) = painter_slots(ordered, [crate::source_quad_at(100, 200)]);

    // Assert
    assert_eq!(effects, [0]);
    assert_eq!(world[&crate::WorldDrawableKind::Player], 1);
}

#[test]
fn effect_in_front_of_an_actor_is_painted_after_it() {
    // Arrange
    let ordered = vec![player_at(100, 300)];

    // Act
    let (world, effects) = painter_slots(ordered, [crate::source_quad_at(100, 400)]);

    // Assert
    assert_eq!(world[&crate::WorldDrawableKind::Player], 0);
    assert_eq!(effects, [1]);
}

#[test]
fn actor_lookup_resolves_the_local_player_and_unknown_ids() {
    // Arrange
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    let lookup = actor_lookup(&world, Vec2::new(120.4, 230.0), &[]);

    // Act
    let player = lookup("entity/player/hero");
    let missing = lookup("entity/enemy/9");

    // Assert
    assert_eq!(player, Some(SkillVisualPoint { x: 120, y: 230 }));
    assert_eq!(missing, None);
}

#[test]
fn single_direction_blow_reads_every_frame_as_row_zero() {
    // Arrange
    let stage = super::StageGeometry {
        directions: Some(16),
        frames_per_direction: Some(3),
        ..Default::default()
    };

    // Act
    let blown = stage_rows(&explode_visual(true), &stage, 48);
    let directional = stage_rows(&explode_visual(false), &stage, 48);

    // Assert
    assert_eq!(blown, (0, 48));
    assert_eq!(directional, (12, 3));
}

#[test]
fn actor_effect_layers_behind_and_in_front_of_its_owner_at_the_same_point() {
    let ordered = vec![player_at(100, 300)];
    let quad = crate::source_quad_at(100, 300);

    let (world, effects) = painter_slots_layered(
        ordered,
        [
            (
                quad,
                Some(EffectOwnerLayer {
                    owner: crate::WorldDrawableKind::Player,
                    behind: false,
                }),
            ),
            (
                quad,
                Some(EffectOwnerLayer {
                    owner: crate::WorldDrawableKind::Player,
                    behind: true,
                }),
            ),
        ],
    );

    assert_eq!(effects[1], 0);
    assert_eq!(world[&crate::WorldDrawableKind::Player], 1);
    assert_eq!(effects[0], 2);
}

#[test]
fn actor_lookup_with_lift_restores_remote_jumper_ground_y_and_reports_lift() {
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    world.entities.push(ui::Entity {
        id: "entity/player/jumper".into(),
        kind: "player".into(),
        state: 6,
        ..Default::default()
    });
    let positions = [xlqy_core::RemoteMotionPoint { x: 250.0, y: 36.0 }];
    let lifts = [64];
    let lookup = actor_lookup_with_lift(&world, Vec2::new(100.0, 200.0), 60, &positions, &lifts);

    assert_eq!(lookup("entity/player/hero"), Some((SkillVisualPoint { x: 100, y: 200 }, 60)));
    assert_eq!(lookup("entity/player/jumper"), Some((SkillVisualPoint { x: 250, y: 100 }, 64)));
}

#[test]
fn stage_rows_uses_live_direction_vector_for_tracing_projectiles() {
    let stage = super::StageGeometry {
        directions: Some(16),
        frames_per_direction: Some(3),
        ..Default::default()
    };
    let visual = explode_visual(false);
    // Static visual aimed east (100, 0) -> dir 12; live target south (0, 1024) -> dir 0.
    assert_eq!(stage_rows_with_direction(&visual, &stage, 48, 100, 0), (12, 3));
    assert_eq!(stage_rows_with_direction(&visual, &stage, 48, 0, 1024), (0, 3));
}
