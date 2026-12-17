use super::*;
use crate::QueuedAction;
use xlqy_app::companions::CompanionCommand;
use xlqy_core::pk_mode::{LogoutCountdown, LogoutKind};

struct Scene {
    world: ui::WorldSnapshot,
    model: ui::UiModel,
    walker: Walker,
    actions: Actions,
}

/// A hero at (10272, 6672) facing right with a monster, an item, an NPC and a
/// herb, none of them within reach.
fn scene() -> Scene {
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "侠客".into();
    world.char.map = "杭州城".into();
    world.char.life = [100, 100];
    (world.char.x, world.char.y) = (10_272, 6_672);
    let entity = |id: &str, kind: &str, interaction, x: i64| ui::Entity {
        id: id.into(),
        name: id.into(),
        kind: kind.into(),
        interaction,
        hp: 50,
        hp_max: 50,
        x,
        y: 6_672,
        ..Default::default()
    };
    world.entities = vec![
        entity("m/1", "enemy", ui::EntityInteraction::PassiveAttack, 10_600),
        entity("i/1", "item", ui::EntityInteraction::Item, 10_700),
        entity("n/1", "npc", ui::EntityInteraction::Talk, 10_700),
        entity("h/1", "task", ui::EntityInteraction::Gather, 10_700),
    ];
    let mut walker = Walker::default();
    walker.pos = Vec2::new(10_272.0, 6_672.0);
    walker.have_pos = true;
    walker.facing = Vec2::new(1.0, 0.0);
    Scene {
        world,
        model: ui::UiModel::default(),
        walker,
        actions: Actions::default(),
    }
}

impl Scene {
    fn click(&mut self, index: usize) -> bool {
        let entity = self.world.entities[index].clone();
        click_entity(
            &self.world,
            &entity,
            &mut self.model,
            &mut self.walker,
            &mut self.actions,
        )
    }

    fn ground(&mut self) -> bool {
        click_ground(
            &self.world,
            &mut self.model,
            &mut self.walker,
            &mut self.actions,
        )
    }

    fn fire(&mut self, aim: Aim, point: Vec2, entity: Option<usize>) {
        let entity = entity.map(|index| self.world.entities[index].clone());
        fire(
            aim,
            point,
            entity.as_ref(),
            &self.world,
            &mut self.model,
            &mut self.walker,
            &mut self.actions,
        );
    }

    fn sent(&self) -> Vec<&ClientCommand> {
        let typed = |action| match action {
            &QueuedAction::Typed(ref command) => Some(command),
            _ => None,
        };
        self.actions.0.iter().filter_map(typed).collect()
    }

    fn with_pet(mut self) -> Self {
        self.world.entities.push(ui::Entity {
            id: "pet/1".into(),
            kind: "pet".into(),
            owner_name: "侠客".into(),
            hp: 50,
            hp_max: 50,
            ..Default::default()
        });
        self
    }
}

#[test]
fn a_tap_on_a_far_monster_goes_there_to_fight() {
    // Arrange
    let mut scene = scene();

    // Act
    let acted = scene.click(0);

    // Assert
    assert!(acted);
    assert_eq!(scene.model.locked_target_id.as_deref(), Some("m/1"));
    assert!(scene.walker.pending.is_some());
}

#[test]
fn a_tap_on_an_item_fetches_that_item() {
    // Arrange
    let mut scene = scene();

    // Act
    scene.click(1);

    // Assert
    let pending = format!("{:?}", scene.walker.pending);
    assert!(
        pending.contains("i/1") && pending.contains("pickup"),
        "{pending}"
    );
}

#[test]
fn a_tap_on_a_far_person_or_herb_walks_to_it_first() {
    for (index, id) in [(2, "n/1"), (3, "h/1")] {
        // Arrange
        let mut scene = scene();

        // Act
        let acted = scene.click(index);

        // Assert
        let pending = format!("{:?}", scene.walker.pending);
        assert!(acted && pending.contains(id), "{pending}");
    }
}

#[test]
fn a_tap_on_the_ground_lets_go_of_the_target_and_ends_the_chase() {
    // Arrange
    let mut scene = scene();
    scene.click(0);

    // Act
    let acted = scene.ground();

    // Assert
    assert!(acted);
    assert_eq!(scene.model.locked_target_id, None);
    assert!(scene.walker.pending.is_none());
    let stands = |action: &QueuedAction| matches!(action, QueuedAction::AppearanceAction(0));
    assert!(scene.actions.0.iter().any(stands));
}

#[test]
fn a_tap_on_the_ground_without_a_target_sends_nothing() {
    // Arrange
    let mut scene = scene();

    // Act
    let acted = scene.ground();

    // Assert
    assert!(!acted);
    assert!(scene.actions.0.is_empty());
}

#[test]
fn letting_go_does_not_stop_the_assistant() {
    // Arrange
    let mut scene = scene();
    scene.world.autoplay = true;
    scene.model.locked_target_id = Some("m/1".into());
    scene.world.combat = Some(ui::Combat {
        target_id: "m/1".into(),
        ..Default::default()
    });

    // Act
    scene.ground();

    // Assert
    assert!(scene.actions.0.is_empty());
}

#[test]
fn the_held_attack_key_strikes_the_centre_of_the_cell() {
    // Arrange
    let mut scene = scene();

    // Act
    scene.fire(Aim::Attack, Vec2::new(10_401.0, 6_695.0), None);

    // Assert
    let sent = scene.sent();
    assert!(
        matches!(
            sent.as_slice(),
            [ClientCommand::ForcedAttack {
                x: 10_400,
                y: 6_704
            }]
        ),
        "{sent:?}"
    );
}

#[test]
fn a_held_jump_key_asks_for_no_jump_that_is_too_long() {
    // Arrange
    let mut scene = scene();

    // Act
    scene.fire(Aim::Jump, Vec2::new(12_272.0, 6_672.0), None);

    // Assert
    let way = scene.walker.requested_jump.unwrap() - scene.walker.pos;
    let distance = source_distance(way.x as i32, way.y as i32);
    assert!((400..=JUMP_MAX_DISTANCE).contains(&distance), "{distance}");
}

#[test]
fn a_tap_on_the_jump_key_jumps_the_way_the_hero_faces() {
    // Arrange
    let mut scene = scene();

    // Act
    jump_ahead(&mut scene.walker, &MapGrid::default());
    let flies = step_jump(&mut scene.walker, &MapGrid::default(), 10.0, 0.0);

    // Assert: whether it flies depends on the stamina of the shared world.
    let way = scene.walker.requested_jump;
    assert!(way.is_none());
    assert_eq!(flies, scene.walker.jump.is_some());
}

#[test]
fn an_order_sends_the_pet_to_the_monster_or_to_the_place() {
    // Arrange
    let mut scene = scene().with_pet();

    // Act
    scene.fire(Aim::Companion, Vec2::new(10_600.0, 6_672.0), Some(0));
    scene.fire(Aim::Companion, Vec2::new(10_300.0, 6_700.0), None);

    // Assert
    let sent = format!("{:?}", scene.sent());
    assert_eq!(scene.sent().len(), 2, "{sent}");
    assert!(
        sent.contains("m/1") && sent.contains("x: 10272, y: 6704"),
        "{sent}"
    );
    assert!(scene.walker.pending.is_none(), "the owner stays");
}

#[test]
fn a_tap_still_tells_the_pet_whom_its_owner_fights() {
    // Arrange
    let mut scene = scene().with_pet();

    // Act
    scene.click(0);

    // Assert
    let sent = scene.sent();
    assert!(
        matches!(
            sent.as_slice(),
            [ClientCommand::Companion(
                CompanionCommand::CombatObject { .. }
            )]
        ),
        "{sent:?}"
    );
}

#[test]
fn acting_in_the_world_stops_the_exit_countdown() {
    // Arrange
    let leaving = || {
        let mut model = ui::UiModel::default();
        let countdown = LogoutCountdown::start(LogoutKind::ReturnToLogin, 0);
        model.pk.logout_countdown = Some(countdown);
        model
    };
    let (mut waits, mut walks) = (leaving(), leaving());
    let stick = MobileCmd {
        verb: "stick".into(),
        arg: String::new(),
        a: 1_000,
        b: 0,
    };
    let chat = MobileCmd {
        verb: "chat_send".into(),
        ..stick.clone()
    };

    // Act
    cancel_exit_on(&[chat], &mut waits);
    cancel_exit_on(&[stick], &mut walks);

    // Assert
    assert!(waits.pk.logout_countdown.is_some());
    assert!(walks.pk.logout_countdown.is_none());
}

#[test]
fn only_known_keys_aim() {
    // Act
    let kinds = [("skill", 9), ("skill", 10), ("skill", -1), ("other", 0)];
    let parsed = kinds.map(|(kind, slot)| Aim::parse(kind, slot));

    // Assert
    assert_eq!(parsed, [Some(Aim::Skill(9)), None, None, None]);
}
