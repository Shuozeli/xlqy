use bevy::prelude::*;

use super::unseen::track_unseen_world;
use crate::game_render::{
    actors::corpse_fade::Presentation,
    hurt_numbers::{HurtNumbers, Owner},
    WorldVisualRegistry,
};
use crate::runtime::inbox;
use crate::ui::{ChatLine, Entity as WorldEntity, WorldSnapshot};

/// The inboxes and the world are process-wide: tests that set them take
/// turns and leave no world behind.
struct Turn(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

impl Turn {
    fn take() -> Self {
        Self(
            inbox::LOCAL_ACTION_TEST_SERIAL
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        )
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *inbox::FBS_WORLD.lock().unwrap() = None;
    }
}

fn monster(id: &str, state: i64, hp: i64) -> WorldEntity {
    WorldEntity {
        id: id.into(),
        kind: "enemy".into(),
        state,
        hp,
        hp_max: 100,
        x: 400,
        y: 300,
        ..WorldEntity::default()
    }
}

fn app(entities: Vec<WorldEntity>) -> App {
    let mut world = WorldSnapshot::default();
    world.char.name = "测试".into();
    world.char.map = "杭州城".into();
    world.entities = entities;
    *inbox::FBS_WORLD.lock().unwrap() = Some(world);
    let mut app = App::new();
    app.init_resource::<crate::RemoteMotions>()
        .init_resource::<HurtNumbers>()
        .init_resource::<WorldVisualRegistry>()
        .insert_resource(crate::clock::RenderTimeline::new(false))
        .add_systems(Update, track_unseen_world);
    app
}

fn at(app: &mut App, seconds: f64) {
    app.world_mut()
        .resource_mut::<crate::clock::RenderTimeline>()
        .now = std::time::Duration::from_secs_f64(seconds);
    app.update();
}

#[test]
fn queues_that_drawing_drains_stay_empty() {
    // Arrange
    let _turn = Turn::take();
    let mut app = app(vec![monster("m1", 1, 100)]);

    // Act
    for step in 0..50 {
        inbox::NPC_DEATH_LIFE
            .lock()
            .unwrap()
            .insert(format!("m{step}"), 7);
        inbox::REMOTE_CAST_ACTION_INBOX
            .lock()
            .unwrap()
            .push(inbox::RemoteCastAction {
                actor_id: "entity/player/别人".into(),
                cast_id: step.to_string(),
                action: "法术",
            });
        at(&mut app, f64::from(step) * 0.04);
    }

    // Assert
    assert!(inbox::NPC_DEATH_LIFE.lock().unwrap().is_empty());
    assert!(inbox::REMOTE_CAST_ACTION_INBOX.lock().unwrap().is_empty());
    assert!(inbox::COMBAT_OUTCOME_INBOX.lock().unwrap().is_empty());
}

#[test]
fn life_lost_meanwhile_is_not_one_big_number_afterwards() {
    // Arrange
    let _turn = Turn::take();
    let mut app = app(vec![monster("m1", 1, 100)]);
    let observe = |app: &mut App, hp| {
        let mut numbers = app.world_mut().resource_mut::<HurtNumbers>();
        numbers
            .0
            .observe_life("m1", hp, Owner::Monster, Vec2::ZERO, None);
        numbers.0.floaters.len()
    };
    observe(&mut app, 100);

    // Act
    at(&mut app, 1.0);
    let on_restore = observe(&mut app, 20);
    let next_hit = observe(&mut app, 10);

    // Assert
    assert_eq!((on_restore, next_hit), (0, 1));
}

#[test]
fn a_death_meanwhile_has_already_faded_on_restore() {
    // Arrange
    let _turn = Turn::take();
    let mut app = app(vec![monster("chest", 1, 100)]);
    at(&mut app, 1.0);
    inbox::FBS_WORLD.lock().unwrap().as_mut().unwrap().entities = vec![monster("chest", 8, 0)];

    // Act
    at(&mut app, 2.0);

    // Assert
    let mut registry = app.world_mut().resource_mut::<WorldVisualRegistry>();
    let phase = registry.actor_state_phase_ms("chest", 8, 60_000);
    let presentation = registry.corpse_fade.observe("chest", 8, true, 60_000);
    assert_eq!((phase, presentation), (58_000, Presentation::Removed));
}

#[test]
fn old_chat_does_not_pop_up_as_bubbles_on_restore() {
    // Arrange
    let _turn = Turn::take();
    let mut app = app(Vec::new());
    at(&mut app, 1.0);
    let line = ChatLine {
        channel: 0,
        from: "路人".into(),
        text: "有人吗".into(),
        ..ChatLine::default()
    };
    std::sync::Arc::make_mut(&mut inbox::FBS_WORLD.lock().unwrap().as_mut().unwrap().chat_log)
        .push(line);

    // Act
    at(&mut app, 2.0);
    at(&mut app, 600.0);

    // Assert
    let registry = app.world().resource::<WorldVisualRegistry>();
    assert!(registry.overhead_chat.active_text("路人", 600.0).is_none());
    assert_eq!(registry.overhead_chat.len(), 0);
}

#[test]
fn the_authoritative_world_is_left_as_the_server_sent_it() {
    // Arrange
    let _turn = Turn::take();
    let mut app = app(vec![monster("m1", 2, 100)]);
    let before = inbox::FBS_WORLD.lock().unwrap().clone();

    // Act
    at(&mut app, 3.0);

    // Assert
    let after = inbox::FBS_WORLD.lock().unwrap().clone();
    assert!(before.unwrap().entities == after.unwrap().entities);
}
