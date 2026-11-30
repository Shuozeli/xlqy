use super::map_presentation::*;
use xlqy_core::{
    MapPresentation, MapPresentationEvent, MapPresentationKind, SkillPresentationKind,
};

fn local() -> LocalActor<'static> {
    LocalActor {
        id: "entity/player/新郎",
        map: "杭州城",
        x: 1_200,
        y: 900,
        direction: 4,
    }
}

fn presentation(
    kind: MapPresentationKind,
    map_id: &str,
    definition_id: &str,
) -> MapPresentationEvent {
    MapPresentationEvent::Presentation(MapPresentation {
        event_id: "task-map-presentation/42".into(),
        map_id: map_id.into(),
        kind,
        definition_id: definition_id.into(),
    })
}

#[test]
fn weather_layer_starts_the_named_fall_definition() {
    // Arrange
    let event = presentation(MapPresentationKind::WeatherLayer, "杭州城", "效果/天气/002");

    // Act
    let action = plan(event, local());

    // Assert
    assert_eq!(
        action,
        Some(MapPresentationAction::Weather("效果/天气/002".into()))
    );
}

#[test]
fn self_attached_effect_is_an_actor_effect_on_the_local_character() {
    // Arrange
    let event = presentation(
        MapPresentationKind::SelfAttachedEffect,
        "杭州城",
        "效果/结婚/005",
    );

    // Act
    let action = plan(event, local());

    // Assert
    let Some(MapPresentationAction::AttachedEffect(effect)) = action else {
        panic!("expected an attached effect, got {action:?}");
    };
    assert_eq!(effect.kind, SkillPresentationKind::ActorEffect);
    assert_eq!(effect.actor_id, "entity/player/新郎");
    assert_eq!(effect.skill_id, "效果/结婚/005");
    assert_eq!(effect.cast_id, "task-map-presentation/42");
    assert_eq!(
        (effect.actor_x, effect.actor_y, effect.direction),
        (1_200, 900, 4)
    );
    assert_eq!(effect.map_id, "杭州城");
}

#[test]
fn a_presentation_for_another_map_is_dropped() {
    // Arrange
    let event = presentation(MapPresentationKind::WeatherLayer, "长安城", "效果/天气/001");

    // Act
    let action = plan(event, local());

    // Assert
    assert_eq!(action, None);
}

#[test]
fn level_up_shows_the_tip_for_the_new_level() {
    // Arrange
    let event = MapPresentationEvent::LevelUp {
        level: 15,
        base_pts: 5,
    };

    // Act
    let action = plan(event, local());

    // Assert
    assert_eq!(action, Some(MapPresentationAction::LevelUpTip(15)));
}

#[test]
fn the_tip_sound_is_the_exported_source_message_tip_wav() {
    // Arrange / Act
    let sound = LEVEL_UP_TIP_SOUND;

    // Assert: the trade manifest exports `/sound/效果/006.wav` under this name.
    assert_eq!(sound, "assets/ui/trade/invitation.wav");
}

fn spawn_declaration(attached: Option<&str>) -> xlqy_core::SkillVisualDeclaration {
    xlqy_core::SkillVisualDeclaration {
        skill_id: "效果/出生/001".into(),
        offensive: false,
        projectile: false,
        projectile_speed: 0,
        max_distance: 0,
        move_code: 0,
        ground_offset: 16,
        source_directions: 1,
        owner_attached: true,
        follow_owner: true,
        attached_effect_id: attached.map(str::to_owned),
        status_bound: false,
        duration_seconds: 1,
        send_frame_ms: 80,
        cast: None,
        fly: None,
        explode: None,
        explode_all_frames: None,
    }
}

fn spawn_event(kind: SkillPresentationKind) -> xlqy_core::SkillPresentation {
    xlqy_core::SkillPresentation {
        kind,
        cast_id: "login-spawn/新来者/1".into(),
        geometry_seed: "login-spawn/新来者/1".into(),
        actor_id: "entity/player/新来者".into(),
        target_id: String::new(),
        skill_id: "效果/出生/001".into(),
        level: 1,
        actor_x: 2_000,
        actor_y: 1_500,
        target_x: 2_000,
        target_y: 1_500,
        direction: 5,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: "杭州城".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

#[test]
fn an_actor_effect_with_an_attachment_adds_it_to_the_same_owner() {
    // Arrange
    let event = spawn_event(SkillPresentationKind::ActorEffect);
    let declaration = spawn_declaration(Some("效果/出生/001下"));

    // Act
    let attached = attached_effect(&event, &declaration).expect("附加 effect");

    // Assert
    assert_eq!(attached.skill_id, "效果/出生/001下");
    assert_eq!(attached.cast_id, "login-spawn/新来者/1/附加");
    assert_eq!(attached.actor_id, event.actor_id);
    assert_eq!((attached.actor_x, attached.actor_y), (2_000, 1_500));
}

#[test]
fn effects_without_an_attachment_or_of_another_kind_add_nothing() {
    // Arrange
    let plain = spawn_declaration(None);
    let attaching = spawn_declaration(Some("效果/出生/001下"));

    // Act
    let without = attached_effect(&spawn_event(SkillPresentationKind::ActorEffect), &plain);
    let released = attached_effect(&spawn_event(SkillPresentationKind::Released), &attaching);

    // Assert
    assert!(without.is_none());
    assert!(released.is_none());
}

#[test]
fn preparing_player_spell_synthesizes_timed_gather_qi_effect() {
    let mut preparing = spawn_event(SkillPresentationKind::Preparing);
    preparing.duration_ms = 1_600;

    let gather = cast_gather_effect(&preparing).expect("gather effect");
    assert_eq!(gather.kind, SkillPresentationKind::ActorEffect);
    assert_eq!(gather.cast_id, preparing.cast_id);
    assert_eq!(gather.duration_ms, 1_600);
    assert!(
        matches!(
            gather.skill_id.as_str(),
            "效果/聚气/001" | "效果/聚气/002" | "效果/聚气/003"
        ),
        "unexpected gather skill_id: {}",
        gather.skill_id
    );

    let mut instant = preparing.clone();
    instant.duration_ms = 0;
    assert!(cast_gather_effect(&instant).is_none());

    let mut monster = preparing;
    monster.actor_id = "entity/enemy/1".into();
    assert!(cast_gather_effect(&monster).is_none());
}
