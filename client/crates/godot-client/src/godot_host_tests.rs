use super::*;
use std::sync::atomic::Ordering;
use serde_json::Value;
use crate::game_core::GameCore;
use crate::godot_bridge::unmultiply;

#[test]
fn unmultiply_restores_half_transparent_colours() {
    // Arrange
    let mut rgba = [100, 50, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0];
    // Act
    unmultiply(&mut rgba);
    // Assert
    assert_eq!(rgba, [199, 100, 0, 128, 9, 9, 9, 255, 0, 0, 0, 0]);
}

#[test]
fn game_core_publishes_initial_pregame_snapshot() {
    let mut core = GameCore::default();
    core.publish_snapshot(100, mobile_bridge::snapshot::LazyBuild::All);
    let snap: Value = serde_json::from_str(&full_snapshot_json()).expect("valid snapshot json");
    assert_eq!(snap["inGame"], false);
    assert_eq!(snap["session"]["screen"], "login");
}

#[test]
fn version_gate_outdated_blocks_auto_login_and_surfaces_in_snapshot() {
    version_gate::mark_outdated("客户端版本过旧，请更新");
    let mut core = GameCore::default();
    core.tick(0.016);
    core.publish_snapshot(200, mobile_bridge::snapshot::LazyBuild::All);
    let snap: Value = serde_json::from_str(&full_snapshot_json()).expect("valid snapshot json");
    assert_eq!(snap["session"]["versionGate"], "outdated");
}

#[test]
fn world_tap_on_ground_and_entity_never_reentrantly_locks_fbs_world() {
    // Arrange: populate live `FBS_WORLD` exactly like an active Android session in `杭州城`
    let mut w = ui::WorldSnapshot::default();
    w.char.name = "释明空法师2".into();
    w.char.map = "杭州城".into();
    w.char.x = 160 * 64 + 32;
    w.char.y = 208 * 32 + 16;
    w.char.life = [900, 1000];
    w.char.speed = 8;
    let mut mantis = ui::Entity::default();
    mantis.id = "entity/monster/mantis-1".into();
    mantis.name = "螳螂".into();
    mantis.kind = "enemy".into();
    mantis.x = w.char.x + 64;
    mantis.y = w.char.y;
    mantis.hp = 120;
    mantis.hp_max = 120;
    w.entities.push(mantis);
    *FBS_WORLD.lock().unwrap() = Some(w);
    FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);

    let mut core = GameCore::default();
    core.walker.pos = glam::Vec2::new(160.0 * 64.0 + 32.0, 208.0 * 32.0 + 16.0);
    core.walker.have_pos = true;
    core.walker.last_map = "杭州城".into();

    // Act 1: tap open ground — intentionally does NOT walk hero on mobile (8-way D-pad only!)
    let world_snapshot = FBS_WORLD.lock().unwrap().clone().unwrap();
    world_scene::touch(
        None,
        (820.0, 400.0),
        (1280.0, 570.0),
        &world_snapshot,
        &mut core.model,
        &mut core.walker,
        &core.grid,
        &core.remote_positions,
        &mut core.actions,
        &core.world_render,
    );
    assert!(core.walker.target.is_none());

    // Act 2: tap living enemy selects target lock; once enemy dies, `step_ui_state` clears lock immediately!
    let scale = (1280.0_f32 / 800.0).max(570.0 / 600.0);
    let enemy_sx = 640.0 + 64.0 * scale;
    let enemy_sy = 285.0 - 20.0 * scale;
    world_scene::touch(
        None,
        (enemy_sx, enemy_sy),
        (1280.0, 570.0),
        &world_snapshot,
        &mut core.model,
        &mut core.walker,
        &core.grid,
        &core.remote_positions,
        &mut core.actions,
        &core.world_render,
    );
    assert_eq!(
        core.model.locked_target_id.as_deref(),
        Some("entity/monster/mantis-1")
    );

    // Kill the monster in `FBS_WORLD` -> `step_ui_state` must clear `locked_target_id`!
    if let Some(live) = FBS_WORLD.lock().unwrap().as_mut() {
        live.entities[0].hp = 0;
        live.entities[0].state = 8;
    }
    core.step_ui_state(Vec::new(), 600);
    assert_eq!(core.model.locked_target_id, None);
}

#[test]
fn tapping_a_monster_with_a_living_pet_makes_it_the_pets_combat_object() {
    // Arrange: source GameMain.cpp:686 stores the clicked monster in
    // `m_Spc.m_Object`; the owner's pet adopts it (KmNpc.cpp:1136-1146).
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "宠物主人".into();
    world.char.map = "杭州城".into();
    world.char.life = [900, 1000];
    let mut monster = ui::Entity::default();
    monster.id = "entity/monster/wolf-1".into();
    monster.kind = "enemy".into();
    monster.interaction = ui::EntityInteraction::PassiveAttack;
    monster.hp = 120;
    let mut pet = ui::Entity::default();
    pet.id = "entity/pet/1".into();
    pet.kind = "pet".into();
    pet.owner_name = "宠物主人".into();
    pet.hp = 50;
    world.entities = vec![monster.clone(), pet];
    let mut actions = Actions::default();

    // Act
    world_scene::publish_combat_object(&world, &monster, &mut actions);

    // Assert
    assert!(matches!(
        actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::Companion(
            xlqy_app::companions::CompanionCommand::CombatObject { target_id, .. }
        ))] if target_id == "entity/monster/wolf-1"
    ));
}

/// A hero standing at a cell centre beside a dead monster `dx` world
/// pixels to its right, on a 1280 x 570 phone canvas. `drawn` is the
/// visible box of its last 死亡 frame around the feet (left, top, right,
/// bottom), measured from the original art.
fn corpse_tap_core(name: &str, dx: i64, drawn: [f32; 4]) -> (GameCore, ui::WorldSnapshot) {
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "剥取者".into();
    world.char.map = "杭州城".into();
    world.char.x = 160 * 64 + 32;
    world.char.y = 208 * 32 + 16;
    world.char.life = [900, 1000];
    let mut corpse = ui::Entity::default();
    corpse.id = "entity/monster/corpse-1".into();
    corpse.name = name.into();
    corpse.kind = "enemy".into();
    corpse.interaction = ui::EntityInteraction::PassiveAttack;
    corpse.hp = 0;
    corpse.hp_max = 10;
    corpse.state = 8;
    corpse.x = world.char.x + dx;
    corpse.y = world.char.y;
    world.entities.push(corpse);
    let mut core = GameCore::default();
    core.walker.pos = glam::Vec2::new(world.char.x as f32, world.char.y as f32);
    core.walker.have_pos = true;
    core.walker.last_map = "杭州城".into();
    core.world_render.corpse_boxes.insert(
        "entity/monster/corpse-1".into(),
        (
            glam::Vec2::new(drawn[0], drawn[1]),
            glam::Vec2::new(drawn[2], drawn[3]),
        ),
    );
    (core, world)
}

/// Tap the world point `(dx, dy)` world pixels from the hero's feet.
fn tap_from_hero(core: &mut GameCore, world: &ui::WorldSnapshot, dx: f32, dy: f32) {
    aim_from_hero(None, core, world, dx, dy);
}

/// Point `(dx, dy)` world pixels off the hero, with a held key or without.
fn aim_from_hero(
    aim: Option<world_click::Aim>,
    core: &mut GameCore,
    world: &ui::WorldSnapshot,
    dx: f32,
    dy: f32,
) {
    let hero = glam::Vec2::new(world.char.x as f32, world.char.y as f32);
    let screen = map_view::view_geometry(
        1280.0,
        570.0,
        core.walker.view.zoom(),
        map_view::camera_follow(&core.walker, world),
        core.grid.world_w,
        core.grid.world_h,
    )
    .world_to_screen(1280.0, 570.0, hero + glam::Vec2::new(dx, dy));
    world_scene::touch(
        aim,
        (screen.x, screen.y),
        (1280.0, 570.0),
        world,
        &mut core.model,
        &mut core.walker,
        &core.grid,
        &core.remote_positions,
        &mut core.actions,
        &core.world_render,
    );
}

fn peeled(core: &GameCore) -> bool {
    core.actions.0.iter().any(|action| {
        matches!(action, QueuedAction::Routed(verb, id, 0)
            if verb == "skin" && id == "entity/monster/corpse-1")
    })
}

#[test]
fn tapping_a_fallen_bee_below_its_feet_peels_it() {
    // Arrange: a 蜜蜂 corpse 60 px right; its body reaches 13 px under
    // the feet line.
    let (mut core, world) = corpse_tap_core("蜜蜂", 60, [-26.0, -24.0, 27.0, 13.0]);

    // Act
    tap_from_hero(&mut core, &world, 60.0, 10.0);

    // Assert
    assert!(peeled(&core));
}

#[test]
fn tapping_a_poison_bee_corpse_beside_its_feet_peels_it() {
    // Arrange: a 毒蜂 corpse whose body lies up to 60 px right of its feet.
    let (mut core, world) = corpse_tap_core("毒蜂", 60, [9.0, -34.0, 60.0, 12.0]);

    // Act
    tap_from_hero(&mut core, &world, 60.0 + 55.0, -10.0);

    // Assert
    assert!(peeled(&core));
}

#[test]
fn tapping_a_far_hare_corpse_walks_there_to_peel() {
    // Arrange: a 野兔 corpse 240 px away, tapped on its body below the feet.
    let (mut core, world) = corpse_tap_core("野兔", 240, [-11.0, -2.0, 20.0, 11.0]);

    // Act
    tap_from_hero(&mut core, &world, 240.0 + 8.0, 8.0);

    // Assert
    assert!(core.actions.0.is_empty());
    assert_eq!(
        core.walker.pending,
        Some(("skin".into(), "entity/monster/corpse-1".into(), 0))
    );
}

#[test]
fn tapping_the_ground_beside_a_corpse_does_not_peel_it() {
    // Arrange
    let (mut core, world) = corpse_tap_core("蜜蜂", 200, [-26.0, -24.0, 27.0, 13.0]);

    // Act: 45 px right of its feet, past the body and the finger margin.
    tap_from_hero(&mut core, &world, 200.0 + 45.0, 0.0);

    // Assert
    assert!(!peeled(&core));
    assert!(core.walker.pending.is_none());
}

/// A hero beside another player standing 60 px to the right, in town.
fn person_tap_core() -> (GameCore, ui::WorldSnapshot) {
    let (core, mut world) = corpse_tap_core("占位", 60, [0.0; 4]);
    world.entities[0] = ui::Entity {
        id: "entity/player/p-1".into(),
        name: "路人乙".into(),
        kind: "player".into(),
        hp: 100,
        hp_max: 100,
        x: world.char.x + 60,
        y: world.char.y,
        ..Default::default()
    };
    (core, world)
}

fn menu_name(core: &GameCore) -> Option<&str> {
    core.model
        .player_menu
        .as_ref()
        .map(|menu| menu.name.as_str())
}

#[test]
fn tapping_a_person_opens_the_player_menu_and_keeps_the_target() {
    // Arrange
    let (mut core, world) = person_tap_core();

    // Act
    tap_from_hero(&mut core, &world, 60.0, -20.0);

    // Assert: no walk, no command, only the menu and the target as before.
    assert_eq!(menu_name(&core), Some("路人乙"));
    assert_eq!(
        core.model.locked_target_id.as_deref(),
        Some("entity/player/p-1")
    );
    assert!(core.actions.0.is_empty());
    assert!(core.walker.pending.is_none());
}

#[test]
fn tapping_a_duel_opponent_fights_and_opens_no_menu() {
    // Arrange: both sides have 切磋 on.
    let (mut core, mut world) = person_tap_core();
    world.char.pk_mode = xlqy_core::pk_mode::DUEL;
    world.entities[0].pk = i64::from(xlqy_core::pk_mode::DUEL);

    // Act
    tap_from_hero(&mut core, &world, 60.0, -20.0);

    // Assert
    assert_eq!(menu_name(&core), None);
    assert_eq!(
        core.model.locked_target_id.as_deref(),
        Some("entity/player/p-1")
    );
    assert!(core.walker.pending.is_some() || !core.actions.0.is_empty());
}

#[test]
fn a_held_attack_key_strikes_the_ground_under_the_finger() {
    // Arrange
    let (mut core, world) = person_tap_core();

    // Act
    let aim = Some(world_click::Aim::Attack);
    aim_from_hero(aim, &mut core, &world, -200.0, 60.0);

    // Assert
    let cell = [(world.char.x - 200) / 64, (world.char.y + 60) / 32];
    assert!(matches!(
        core.actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::ForcedAttack { x, y })]
            if [i64::from(*x) / 64, i64::from(*y) / 32] == cell
    ));
    assert_eq!(menu_name(&core), None);
}

#[test]
fn tapping_a_stall_keeper_opens_the_stall_and_no_menu() {
    // Arrange
    let (mut core, mut world) = person_tap_core();
    world.entities[0].on_sale = true;

    // Act
    tap_from_hero(&mut core, &world, 60.0, -20.0);

    // Assert
    assert_eq!(menu_name(&core), None);
    assert!(matches!(
        core.actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::Vending { .. })]
    ));
}

#[test]
fn tapping_a_person_with_a_monster_or_an_npc_in_the_same_place_opens_no_menu() {
    for kind in ["enemy", "npc"] {
        // Arrange
        let (mut core, mut world) = person_tap_core();
        world.entities.push(ui::Entity {
            id: "entity/other".into(),
            name: "别的".into(),
            kind: kind.into(),
            hp: 10,
            hp_max: 10,
            ..world.entities[0].clone()
        });

        // Act
        tap_from_hero(&mut core, &world, 60.0, -20.0);

        // Assert
        assert_eq!(menu_name(&core), None, "{kind}");
    }
}

#[test]
fn the_own_pet_does_not_shield_the_monster_it_fights_from_a_tap() {
    for kind in ["pet", "summon"] {
        // Arrange: the pet stands a step nearer to the finger.
        let (mut core, mut world) = person_tap_core();
        let actor = |id: &str, kind: &str, dx: i64| ui::Entity {
            id: id.into(),
            name: id.into(),
            kind: kind.into(),
            owner_name: world.char.name.clone(),
            hp: 10,
            hp_max: 10,
            x: world.char.x + dx,
            ..world.entities[0].clone()
        };
        world.entities = vec![
            actor("entity/own", kind, 60),
            actor("entity/foe", "enemy", 80),
        ];

        // Act
        tap_from_hero(&mut core, &world, 60.0, -20.0);

        // Assert
        assert_eq!(
            core.model.locked_target_id.as_deref(),
            Some("entity/foe"),
            "{kind}"
        );
    }
}

#[test]
fn tapping_the_ground_opens_no_menu() {
    // Arrange
    let (mut core, world) = person_tap_core();

    // Act
    tap_from_hero(&mut core, &world, -200.0, 0.0);

    // Assert
    assert_eq!(menu_name(&core), None);
}

/// Run one command of the phone's windows through the shared reducer.
fn run_verb(core: &mut GameCore, world: &ui::WorldSnapshot, verb: &str, arg: &str, a: i32) {
    let mut events = Vec::new();
    mobile_bridge::commands::execute_commands(
        vec![mobile_bridge::commands::MobileCmd {
            verb: verb.into(),
            arg: arg.into(),
            a,
            b: 0,
        }],
        &mut core.mobile_runtime,
        true,
        0.0,
        &mut Vec::new(),
        world,
        &mut core.model,
        &mut core.walker,
        &core.grid,
        &mut core.actions,
        &mut events,
        &mut core.dialogue_state,
    );
    for event in events {
        let sent = ui::reduce_with_world(&mut core.model, event, world);
        assert!(
            sent.is_empty(),
            "{verb} sent something before it was confirmed"
        );
    }
}

#[test]
fn destroying_a_bag_item_asks_then_sends_the_menu_command_and_not_the_drop() {
    // Arrange
    let (mut core, mut world) = person_tap_core();
    world.bag.push(ui::ItemInstance {
        i: 12,
        name: "信物".into(),
        discard_guard: 91,
        qty: 3,
        ..Default::default()
    });
    run_verb(&mut core, &world, "destroy_bag", "90", 12);
    assert!(matches!(&core.model.modal, Some(ui::Modal::Notice { .. })));
    ui::reduce_with_world(&mut core.model, ui::UiEvent::ModalCancel, &world);
    run_verb(&mut core, &world, "destroy_bag", "91", 12);
    assert!(matches!(&core.model.modal,
        Some(ui::Modal::Confirm { msg, .. }) if msg.contains("信物」×3") && msg.contains("整组永久删除")));

    // Act
    let sent = ui::reduce_with_world(&mut core.model, ui::UiEvent::ModalConfirm, &world);

    // Assert
    let commands: Vec<_> = sent
        .into_iter()
        .map(|action| xlqy_app::ClientCommand::try_from(action).unwrap())
        .collect();
    assert_eq!(
        commands,
        [xlqy_app::ClientCommand::ItemCommand {
            discard_guard: 91,
            command: 6,
            container: 0,
            slot: 12,
            value: String::new(),
        }]
    );
    assert!(core.actions.0.is_empty());
}

#[test]
fn destroying_an_empty_slot_asks_nothing() {
    // Arrange
    let (mut core, world) = person_tap_core();

    // Act
    run_verb(&mut core, &world, "destroy_bag", "", 12);

    // Assert
    assert!(core.model.modal.is_none());
}

#[test]
fn a_team_list_row_opens_the_menu_of_that_member() {
    // Arrange
    let (mut core, mut world) = person_tap_core();
    world.team.members = ["剥取者", "路人乙"]
        .map(|name| ui::TeamMember {
            name: name.into(),
            ..Default::default()
        })
        .into();

    // Act
    run_verb(&mut core, &world, "player_menu_team", "路人乙", 10);

    // Assert
    assert_eq!(
        core.model.player_menu.as_ref().map(|menu| menu.source),
        Some(xlqy_core::PlayerMenuSource::TeamHud { member_index: 1 })
    );
}
