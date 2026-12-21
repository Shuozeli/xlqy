use super::*;
use crate::QueuedAction;
use bevy_egui::egui;

struct PointerFixture {
    mouse: ButtonInput<MouseButton>,
    keys: ButtonInput<KeyCode>,
    capture: ScreenInputCapture,
    window: Window,
    world: ui::WorldSnapshot,
    hover: VendingSignHover,
    model: ui::UiModel,
    walker: Walker,
    actions: Actions,
    casting: bool,
}

impl PointerFixture {
    fn new(button: MouseButton, cursor: Vec2) -> Self {
        let mut mouse = ButtonInput::default();
        mouse.press(button);
        let mut window = Window {
            resolution: (800, 600).into(),
            ..Default::default()
        };
        window.set_cursor_position(Some(cursor));
        let mut walker = Walker::default();
        walker.pos = Vec2::new(1_000.0, 1_000.0);
        walker.camera = walker.pos;
        Self {
            mouse,
            keys: ButtonInput::default(),
            capture: ScreenInputCapture::default(),
            window,
            world: ui::WorldSnapshot::default(),
            hover: VendingSignHover::default(),
            model: ui::UiModel::default(),
            walker,
            actions: Actions::default(),
            casting: false,
        }
    }

    fn act(&mut self) -> Option<GroundClick> {
        apply_pointer_click(
            PointerFrame {
                mouse: &self.mouse,
                keys: &self.keys,
                capture: &self.capture,
                window: &self.window,
                world: &self.world,
                hover: &self.hover,
                casting: self.casting,
            },
            &mut self.model,
            &mut self.walker,
            &mut self.actions,
        )
    }

    fn npc(&mut self, x: i64) {
        self.world.entities.push(ui::Entity {
            id: "npc-1".into(),
            kind: "npc".into(),
            interaction: ui::EntityInteraction::Talk,
            x,
            y: 1_000,
            ..Default::default()
        });
    }
}

#[test]
fn left_ground_click_requests_a_path_to_the_window_cursor_world_point() {
    // Arrange: the cursor is 100 logical source pixels right of screen centre.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));

    // Act: exercise the same click decision called by the Bevy Update system.
    fixture.act();

    // Assert: request_walk_path recorded the cursor-derived destination.
    let destination = Some(Vec2::new(1_120.0, 1_008.0));
    assert_eq!(fixture.walker.last_navigation_request, destination);
    assert_eq!(fixture.walker.route_destination, destination);
    assert!(fixture.actions.0.is_empty());
}

#[test]
fn zoomed_ground_click_walks_to_the_world_point_drawn_under_the_cursor() {
    // Arrange: at 70% the cursor 140 plane px right is 200 world px right.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(540.0, 300.0));
    fixture.walker.view = crate::movement_sync::WorldView::for_map(0.7, 8_000.0, 8_000.0);

    // Act
    fixture.act();

    // Assert: the snapped cell of world (1200, 1000).
    assert_eq!(fixture.walker.route_destination, Some(Vec2::new(1_184.0, 1_008.0)));
}

#[test]
fn zoomed_click_reaches_an_npc_beyond_the_source_view_edge() {
    // Arrange: an NPC 500 world px right is drawn 350 plane px right at 70%.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(750.0, 260.0));
    fixture.walker.view = crate::movement_sync::WorldView::for_map(0.7, 8_000.0, 8_000.0);
    fixture.npc(1_500);

    // Act
    fixture.act();

    // Assert: the click selects it and approaches to talk.
    assert_eq!(fixture.model.locked_target_id.as_deref(), Some("npc-1"));
    assert_eq!(fixture.walker.pending, Some(("talk".into(), "npc-1".into(), 0)));
}

#[test]
fn fifty_percent_ground_click_walks_to_the_world_point_drawn_under_the_cursor() {
    // Arrange: at 50% the cursor 100 plane px right is 200 world px right.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.walker.view = crate::movement_sync::WorldView::for_map(0.5, 8_000.0, 8_000.0);

    // Act
    fixture.act();

    // Assert: the snapped cell of world (1200, 1000).
    assert_eq!(fixture.walker.route_destination, Some(Vec2::new(1_184.0, 1_008.0)));
}

#[test]
fn fifty_percent_click_reaches_an_npc_by_the_wide_view_edge() {
    // Arrange: an NPC 780 world px right is drawn 390 plane px right at 50%.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(790.0, 280.0));
    fixture.walker.view = crate::movement_sync::WorldView::for_map(0.5, 8_000.0, 8_000.0);
    fixture.npc(1_780);

    // Act
    fixture.act();

    // Assert: the click selects it and approaches to talk.
    assert_eq!(fixture.model.locked_target_id.as_deref(), Some("npc-1"));
    assert_eq!(fixture.walker.pending, Some(("talk".into(), "npc-1".into(), 0)));
}

#[test]
fn left_npc_click_in_talk_range_queues_the_authoritative_interaction() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 260.0));
    fixture.npc(1_100);

    // Act
    fixture.act();

    // Assert
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "talk" && id == "npc-1"
    ));
    assert!(fixture.walker.last_navigation_request.is_none());
}

#[test]
fn left_npc_click_out_of_talk_range_requests_approach_before_talking() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(700.0, 260.0));
    fixture.npc(1_300);

    // Act
    fixture.act();

    // Assert: no premature Talk packet; the pending action follows movement.
    assert!(fixture.actions.0.is_empty());
    assert_eq!(
        fixture.walker.pending,
        Some(("talk".into(), "npc-1".into(), 0))
    );
    assert_eq!(
        fixture.walker.last_navigation_request,
        Some(Vec2::new(1_300.0, 1_000.0))
    );
}

#[test]
fn hud_capture_prevents_a_world_click_from_starting_a_walk() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture
        .capture
        .pointer_rects
        .push(egui::Rect::from_min_size(
            egui::pos2(480.0, 280.0),
            egui::vec2(40.0, 40.0),
        ));

    // Act
    fixture.act();

    // Assert
    assert!(fixture.walker.last_navigation_request.is_none());
    assert!(fixture.actions.0.is_empty());
}

#[test]
fn right_entity_click_queues_the_selected_skill_without_walking() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 260.0));
    fixture.world.entities.push(ui::Entity {
        id: "enemy-1".into(),
        kind: "enemy".into(),
        x: 1_100,
        y: 1_000,
        ..Default::default()
    });
    fixture.world.quick_skill_ids[2] = "道家/剑术/003".into();
    fixture.model.current_quick_skill = 2;

    // Act
    fixture.act();

    // Assert
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::UseSkill {
            skill_id,
            target_id,
            target_x: 1_100,
            target_y: 1_000,
            ..
        })] if skill_id == "道家/剑术/003" && target_id == "enemy-1"
    ));
    assert!(fixture.walker.last_navigation_request.is_none());
}

#[test]
fn ground_click_walks_with_a_window_open_when_close_on_move_is_off() {
    // Arrange: source GameMain.cpp:752-755 runs first; the option only closes.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    let _ = ui::reduce(
        &mut fixture.model,
        ui::UiEvent::OpenWindow(ui::WindowId::Inventory),
    );
    fixture.model.system_options[ui::SystemOption::CloseWindowsOnMove.index()] = false;

    // Act
    fixture.act();

    // Assert
    assert_eq!(
        fixture.walker.last_navigation_request,
        Some(Vec2::new(1_120.0, 1_008.0))
    );
    assert!(fixture.model.is_open(ui::WindowId::Inventory));
}

#[test]
fn ground_click_walks_and_closes_windows_when_close_on_move_is_on() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    let _ = ui::reduce(
        &mut fixture.model,
        ui::UiEvent::OpenWindow(ui::WindowId::Inventory),
    );
    fixture.model.system_options[ui::SystemOption::CloseWindowsOnMove.index()] = true;

    // Act
    fixture.act();

    // Assert
    assert!(fixture.walker.last_navigation_request.is_some());
    assert!(!fixture.model.is_open(ui::WindowId::Inventory));
}

#[test]
fn ground_click_does_nothing_while_the_shop_is_open() {
    // Arrange: source "正在买卖" guard.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    let _ = ui::reduce(
        &mut fixture.model,
        ui::UiEvent::OpenWindow(ui::WindowId::Shop),
    );

    // Act
    fixture.act();

    // Assert
    assert!(fixture.walker.last_navigation_request.is_none());
}

#[test]
fn a_ground_click_reports_its_snapped_cell_for_the_marker_and_held_follow() {
    // Arrange: 100 px right, 0 px down of the camera at (1000, 1000).
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(
        ground,
        Some(GroundClick {
            cell: Vec2::new(1_120.0, 1_008.0),
            follow: true,
        })
    );
}

#[test]
fn an_entity_click_spawns_no_marker_and_does_not_follow() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 260.0));
    fixture.npc(1_100);

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(ground, None);
}

#[test]
fn a_right_click_is_never_a_ground_click() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 300.0));

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(ground, None);
}

#[test]
fn a_shift_ground_order_spawns_the_marker_without_held_follow() {
    // Arrange: Shift sends the companion order (source SetMousePos ran first).
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.keys.press(KeyCode::ShiftLeft);
    fixture.world.char.map = "trial".into();
    fixture.world.char.life = [100, 100];

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(
        ground,
        Some(GroundClick {
            cell: Vec2::new(1_120.0, 1_008.0),
            follow: false,
        })
    );
    assert_eq!(fixture.walker.last_navigation_request, None);
}

fn push_dead_enemy(fixture: &mut PointerFixture, name: &str, x: i64) {
    // A live NpcDied keeps the enemy kind and its source attack interaction.
    fixture.world.entities.push(ui::Entity {
        id: "corpse-1".into(),
        name: name.into(),
        kind: "enemy".into(),
        interaction: ui::EntityInteraction::PassiveAttack,
        hp: 0,
        hp_max: 10,
        state: 8,
        x,
        y: 1_000,
        ..Default::default()
    });
}

#[test]
fn a_far_peelable_corpse_click_walks_there_before_peeling() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(700.0, 260.0));
    push_dead_enemy(&mut fixture, "野兔", 1_300);

    // Act
    fixture.act();

    // Assert: no premature 剥取; the pending peel follows the approach.
    assert!(fixture.actions.0.is_empty());
    assert_eq!(
        fixture.walker.pending,
        Some(("skin".into(), "corpse-1".into(), 0))
    );
    assert_eq!(
        fixture.walker.last_navigation_request,
        Some(Vec2::new(1_300.0, 1_000.0))
    );
}

#[test]
fn a_near_peelable_corpse_click_peels_immediately() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 260.0));
    push_dead_enemy(&mut fixture, "野兔", 1_100);

    // Act
    fixture.act();

    // Assert
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "skin" && id == "corpse-1"
    ));
}

#[test]
fn an_unpeelable_corpse_click_falls_through_to_the_ground() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(700.0, 300.0));
    push_dead_enemy(&mut fixture, "恶蛆", 1_300);

    // Act
    let ground = fixture.act();

    // Assert: KmObj::PtInObj skips it, so this is an ordinary ground run.
    assert!(fixture.actions.0.is_empty());
    assert!(fixture.walker.pending.is_none());
    assert_eq!(
        ground.map(|click| click.cell),
        Some(Vec2::new(1_312.0, 1_008.0))
    );
}

#[test]
fn alt_ground_click_requests_a_jump_to_the_snapped_cell_instead_of_running() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.keys.press(KeyCode::AltLeft);

    // Act
    let ground = fixture.act();

    // Assert: GameMain.cpp:663-664 cell centre, no run and no held follow.
    let cell = Vec2::new(1_120.0, 1_008.0);
    assert_eq!(fixture.walker.requested_jump, Some(cell));
    assert_eq!(fixture.walker.last_navigation_request, None);
    assert_eq!(ground, Some(GroundClick { cell, follow: false }));
}

#[test]
fn ctrl_takes_priority_over_alt_on_a_ground_click() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.keys.press(KeyCode::AltLeft);
    fixture.keys.press(KeyCode::ControlLeft);

    // Act
    fixture.act();

    // Assert
    assert_eq!(fixture.walker.requested_jump, None);
}

#[test]
fn ctrl_ground_click_forces_an_attack_at_the_snapped_cell_instead_of_running() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.keys.press(KeyCode::ControlLeft);

    // Act
    let ground = fixture.act();

    // Assert: GameMain.cpp:736-744 swings at the cell centre; no run.
    let cell = Vec2::new(1_120.0, 1_008.0);
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::ForcedAttack {
            x: 1_120,
            y: 1_008
        })]
    ));
    assert_eq!(fixture.walker.last_navigation_request, None);
    assert_eq!(
        ground,
        Some(GroundClick {
            cell,
            follow: false
        })
    );
}

#[test]
fn ctrl_click_on_an_npc_keeps_the_selected_interaction() {
    // Arrange: `m_SelObj` is handled before the Ctrl ground branch.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 260.0));
    fixture.keys.press(KeyCode::ControlLeft);
    fixture.npc(1_100);

    // Act
    fixture.act();

    // Assert
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "talk" && id == "npc-1"
    ));
}

#[test]
fn a_vending_players_ctrl_ground_click_does_not_attack() {
    // Arrange: GameMain.cpp:731-735 returns before the Ctrl branch.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.keys.press(KeyCode::ControlLeft);
    fixture.world.on_sale = true;

    // Act
    fixture.act();

    // Assert
    assert!(fixture.actions.0.is_empty());
}

#[test]
fn alt_click_on_an_entity_interacts_instead_of_jumping() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(520.0, 260.0));
    fixture.keys.press(KeyCode::AltLeft);
    fixture.npc(1_120);

    // Act
    fixture.act();

    // Assert
    assert_eq!(fixture.walker.requested_jump, None);
}

#[test]
fn ctrl_right_click_on_a_player_opens_the_popmenu_instead_of_casting() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 260.0));
    fixture.keys.press(KeyCode::ControlLeft);
    fixture.world.char.name = "我".into();
    fixture.world.entities.push(ui::Entity {
        id: "player-2".into(),
        kind: "player".into(),
        name: "路人乙".into(),
        x: 1_100,
        y: 1_000,
        ..Default::default()
    });
    fixture.world.quick_skill_ids[2] = "道家/剑术/003".into();
    fixture.model.current_quick_skill = 2;

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(ground, None);
    assert!(fixture.actions.0.is_empty());
    assert_eq!(
        fixture.model.player_menu,
        Some(ui::PlayerMenu {
            source: ui::PlayerMenuSource::World {
                nearby_index: Some(0)
            },
            name: "路人乙".into(),
            anchor: [500, 260],
        })
    );
}

fn push_monster(fixture: &mut PointerFixture, x: i64, y: i64) {
    fixture.world.entities.push(ui::Entity {
        id: "enemy-1".into(),
        kind: "enemy".into(),
        name: "山鸡".into(),
        interaction: ui::EntityInteraction::PassiveAttack,
        hp: 10,
        hp_max: 10,
        x,
        y,
        ..Default::default()
    });
}

#[test]
fn clicking_a_monsters_upper_body_attacks_it_like_the_attack_cursor() {
    // Arrange: the cursor is 70 px above the monster's feet, inside the
    // source PtInObj body box but far outside the old 36 px feet radius.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(420.0, 230.0));
    push_monster(&mut fixture, 1_020, 1_000);

    // Act
    let ground = fixture.act();

    // Assert: the click is an attack on the monster, never a ground walk.
    assert_eq!(ground, None);
    assert_eq!(fixture.model.locked_target_id.as_deref(), Some("enemy-1"));
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "attack" && id == "enemy-1"
    ));
}

#[test]
fn a_ground_item_beside_a_monster_wins_the_click_like_the_source_order() {
    // Arrange: both boxes contain the cursor; the monster's feet are nearer.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(410.0, 280.0));
    push_monster(&mut fixture, 1_010, 1_002);
    fixture.world.entities.push(ui::Entity {
        id: "item-1".into(),
        kind: "item".into(),
        name: "金疮药".into(),
        interaction: ui::EntityInteraction::Item,
        x: 1_000,
        y: 1_030,
        ..Default::default()
    });

    // Act
    fixture.act();

    // Assert
    assert_eq!(fixture.model.locked_target_id.as_deref(), Some("item-1"));
}

#[test]
fn a_dead_players_ground_click_starts_no_local_walk() {
    // Arrange
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.world.char.dead = true;

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(ground, None);
    assert_eq!(fixture.walker.last_navigation_request, None);
    assert!(fixture.actions.0.is_empty());
}

#[test]
fn a_vending_players_ground_click_marks_the_ground_but_does_not_run() {
    // Arrange: SetMousePos (GameMain.cpp:713) runs before the OnSale return.
    let mut fixture = PointerFixture::new(MouseButton::Left, Vec2::new(500.0, 300.0));
    fixture.world.on_sale = true;

    // Act
    let ground = fixture.act();

    // Assert
    assert!(matches!(ground, Some(GroundClick { follow: false, .. })));
    assert_eq!(fixture.walker.last_navigation_request, None);
    assert_eq!(fixture.walker.requested_jump, None);
    assert!(fixture.actions.0.is_empty());
}

#[test]
fn right_click_while_vending_refuses_to_cast_and_logs_source_notice() {
    // Arrange: source GameMain.cpp:2287-2291.
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 300.0));
    fixture.world.on_sale = true;
    fixture.world.quick_skill_ids[0] = "道家/剑术/001".into();
    fixture.model.current_quick_skill = 0;

    // Act
    let ground = fixture.act();

    // Assert
    assert_eq!(ground, None);
    assert!(fixture.actions.0.is_empty());
    assert_eq!(
        fixture.model.chat_notice.as_deref(),
        Some("摆摊时不能使用技能")
    );
}

#[test]
fn right_click_cancels_repair_or_identify_cursor_even_while_shop_is_open() {
    // Arrange: source GameMain.cpp:587-591 precedes the shop-open return.
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 300.0));
    let _ = ui::reduce(
        &mut fixture.model,
        ui::UiEvent::OpenWindow(ui::WindowId::Shop),
    );
    let _ = ui::reduce(
        &mut fixture.model,
        ui::UiEvent::SetShopService(Some(xlqy_core::ShopItemService::Repair)),
    );
    fixture.world.quick_skill_ids[0] = "道家/剑术/001".into();

    // Act
    let ground = fixture.act();

    // Assert: cursor cancelled, no skill cast.
    assert_eq!(ground, None);
    assert!(fixture.actions.0.is_empty());
    assert!(fixture.model.shop_service.is_none());
}

#[test]
fn right_click_on_ground_item_does_not_overwrite_locked_monster_target() {
    // Arrange: monster is locked; player right-clicks near a ground item.
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(400.0, 290.0));
    fixture.world.char.x = 1_000;
    fixture.world.char.y = 1_000;
    fixture.world.quick_skill_ids[0] = "道家/剑术/001".into();
    push_monster(&mut fixture, 1_120, 1_000);
    fixture.world.entities.push(ui::Entity {
        id: "item-1".into(),
        kind: "item".into(),
        name: "金疮药".into(),
        interaction: ui::EntityInteraction::Item,
        x: 1_000,
        y: 1_000,
        ..Default::default()
    });
    fixture.model.locked_target_id = Some("enemy-1".into());

    // Act
    fixture.act();

    // Assert: item is never locked; cast keeps aiming at the locked monster.
    assert_eq!(fixture.model.locked_target_id.as_deref(), Some("enemy-1"));
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::UseSkill {
            target_id,
            target_x: 1_120,
            target_y: 1_000,
            ..
        })] if target_id == "enemy-1"
    ));
}

#[test]
fn subsequent_right_click_on_empty_ground_keeps_locked_monster_target() {
    // Arrange: hero at (1000, 1000) with enemy-1 locked at (1100, 1000),
    // and server `world.combat` already cleared after the first cast.
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(600.0, 420.0));
    fixture.world.char.x = 1_000;
    fixture.world.char.y = 1_000;
    fixture.world.quick_skill_ids[2] = "道家/剑术/001".into();
    fixture.model.current_quick_skill = 2;
    push_monster(&mut fixture, 1_100, 1_000);
    fixture.model.locked_target_id = Some("enemy-1".into());

    // Act
    fixture.act();

    // Assert: right-clicking blank ground still targets the locked monster.
    assert!(matches!(
        fixture.actions.0.as_slice(),
        [QueuedAction::Typed(xlqy_app::ClientCommand::UseSkill {
            skill_id,
            target_id,
            target_x: 1_100,
            target_y: 1_000,
            ..
        })] if skill_id == "道家/剑术/001" && target_id == "enemy-1"
    ));
}

#[test]
fn right_click_rotates_f1_to_f6_while_cooling_and_returns_to_f1_on_reset() {
    // Arrange: F1..F3 configured; F1 starts on cooldown, F2 and F3 ready.
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 260.0));
    fixture.world.char.x = 1_000;
    fixture.world.char.y = 1_000;
    push_monster(&mut fixture, 1_100, 1_000);
    for (idx, (id, cd)) in [
        ("道家/剑术/015", 5),
        ("道家/咒术/013", 0),
        ("道家/咒术/005", 0),
    ]
    .into_iter()
    .enumerate()
    {
        fixture.world.quick_skill_ids[idx] = id.into();
        fixture.world.skills.push(xlqy_core::SkillEntry {
            skill_id: id.into(),
            name: id.into(),
            level: 1,
            cooldown: cd,
            ..Default::default()
        });
    }
    fixture.model.current_quick_skill = 0;

    // Click 1: F1 cooling -> casts F2, current_quick_skill stays anchored at 0 (F1).
    fixture.act();
    assert_eq!(fixture.model.current_quick_skill, 0);
    assert_eq!(fixture.model.right_click_rr_cursor, Some(1));
    assert!(matches!(
        fixture.actions.0.pop(),
        Some(QueuedAction::Typed(xlqy_app::ClientCommand::UseSkill { skill_id, .. }))
            if skill_id == "道家/咒术/013"
    ));

    // Click 2: F1 still cooling -> round-robin advances to F3!
    fixture.act();
    assert_eq!(fixture.model.right_click_rr_cursor, Some(2));
    assert!(matches!(
        fixture.actions.0.pop(),
        Some(QueuedAction::Typed(xlqy_app::ClientCommand::UseSkill { skill_id, .. }))
            if skill_id == "道家/咒术/005"
    ));

    // Click 3: F1 cooldown resets to 0 -> immediately returns to F1!
    fixture.world.skills[0].cooldown = 0;
    fixture.act();
    assert_eq!(fixture.model.right_click_rr_cursor, None);
    assert!(matches!(
        fixture.actions.0.pop(),
        Some(QueuedAction::Typed(xlqy_app::ClientCommand::UseSkill { skill_id, .. }))
            if skill_id == "道家/剑术/015"
    ));
}

#[test]
fn right_click_when_all_f1_to_f6_cooling_sends_nothing_and_logs_cooldown_once() {
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 260.0));
    fixture.world.quick_skill_ids[0] = "道家/剑术/015".into();
    fixture.world.quick_skill_ids[1] = "道家/咒术/013".into();
    for id in ["道家/剑术/015", "道家/咒术/013"] {
        fixture.world.skills.push(xlqy_core::SkillEntry {
            skill_id: id.into(),
            name: id.into(),
            level: 1,
            cooldown: 3,
            ..Default::default()
        });
    }

    // Act
    fixture.act();

    // Assert: zero wire packet + source cooldown text.
    assert!(fixture.actions.0.is_empty());
    assert_eq!(
        fixture.model.chat_notice.as_deref(),
        Some("重复使用该技能需要一定时间间隔")
    );
}

#[test]
fn right_click_while_running_stops_walker_without_advancing_rotation_or_logging_cd() {
    let mut fixture = PointerFixture::new(MouseButton::Right, Vec2::new(500.0, 260.0));
    fixture.walker.motion.moving = true;
    fixture.walker.motion.target = Some(Vec2::new(1_064.0, 1_000.0));
    fixture
        .walker
        .motion
        .waypoints
        .push(Vec2::new(1_128.0, 1_000.0));
    fixture.world.quick_skill_ids[0] = "道家/剑术/015".into();
    fixture.world.skills.push(xlqy_core::SkillEntry {
        skill_id: "道家/剑术/015".into(),
        name: "万仞穿心".into(),
        level: 1,
        cooldown: 4,
        ..Default::default()
    });

    // Act
    fixture.act();

    // Assert: stopped at next waypoint, no packet sent, no spurious cooldown notice.
    assert!(fixture.walker.motion.waypoints.is_empty());
    assert!(fixture.actions.0.is_empty());
    assert_eq!(fixture.model.chat_notice, None);
    assert_eq!(fixture.model.right_click_rr_cursor, None);
}
