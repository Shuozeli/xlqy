use xlqy_app::SessionEvent;
use xlqy_core::world::{CharSnap, QueryRow, Quest, WorldSnapshot};

use super::*;
use crate::{LobbyCharacter, S2cKind};

fn lobby_row(name: &str) -> LobbyCharacter {
    LobbyCharacter {
        name: name.into(),
        level: 12,
        profession: 2,
        gender: 1,
        map: "杭州城".into(),
        portrait: 3,
    }
}

fn baseline(name: &str, map: &str) -> WorldSnapshot {
    WorldSnapshot {
        char: CharSnap {
            name: name.into(),
            map: map.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn trust_outcome(kind: u8, result: u8) -> S2cKind {
    S2cKind::ActionResult(crate::ActionOutcome {
        kind,
        result,
        actor_id: "entity/player/托管者".into(),
        target_id: "entity/player/托管者".into(),
        ability: "离线托管".into(),
        item_name: String::new(),
        quantity: 0,
        skill_id: String::new(),
        client_action_id: 0,
        target_x: 0,
        target_y: 0,
        direction: 0,
        target_life: 0,
        target_life_max: 0,
        reason: "trust-manage-refused".into(),
    })
}

#[test]
fn rejected_trust_manage_result_is_a_logout_refusal() {
    // Arrange
    let frame = trust_outcome(ACTION_KIND_TRUST_MANAGE, 2);

    // Act
    let event = session_event(&frame);

    // Assert
    assert_eq!(event, Some(SessionEvent::LogoutRefused));
}

#[test]
fn other_action_results_are_not_session_events() {
    // Arrange
    let frame = trust_outcome(7, 2);

    // Act
    let event = session_event(&frame);

    // Assert
    assert_eq!(event, None);
}

#[test]
fn login_ok_becomes_the_session_character_list() {
    // Arrange
    let frame = S2cKind::LoginOk(vec![lobby_row("网页角色")]);

    // Act
    let event = session_event(&frame);

    // Assert
    let Some(SessionEvent::LoginSucceeded(characters)) = event else {
        panic!("login result expected: {event:?}");
    };
    assert_eq!(characters[0].name, "网页角色");
    assert_eq!((characters[0].gender, characters[0].profession), (1, 2));
}

#[test]
fn refusals_and_kick_map_to_their_session_events() {
    // Arrange
    let frames = [
        S2cKind::LoginFail("密码错误".into()),
        S2cKind::SelectCharFail("角色已经在线".into()),
        S2cKind::Kick("您的帐号已在别处登录".into()),
        S2cKind::CreateCharResult {
            ok: false,
            reason: "名字已存在".into(),
            character: None,
        },
    ];

    // Act
    let events: Vec<_> = frames.iter().map(session_event).collect();

    // Assert
    assert_eq!(
        events,
        vec![
            Some(SessionEvent::LoginFailed("密码错误".into())),
            Some(SessionEvent::CharacterSelectFailed("角色已经在线".into())),
            Some(SessionEvent::Kicked("您的帐号已在别处登录".into())),
            Some(SessionEvent::CharacterCreateFailed("名字已存在".into())),
        ]
    );
}

#[test]
fn created_character_joins_the_lobby_and_world_frames_are_not_session_events() {
    // Arrange
    let created = S2cKind::CreateCharResult {
        ok: true,
        reason: String::new(),
        character: Some(lobby_row("新角色")),
    };
    let heartbeat = S2cKind::Pong { nonce: 1 };

    // Act
    let events = (session_event(&created), session_event(&heartbeat));

    // Assert
    assert!(matches!(
        events.0,
        Some(SessionEvent::CharacterCreateSucceeded(ref character)) if character.name == "新角色"
    ));
    assert_eq!(events.1, None);
}

#[test]
fn catalogue_marks_quests_the_character_already_took() {
    // Arrange
    let mut world = baseline("网页角色", "杭州城");
    world.quests = vec![Quest {
        title: "初入江湖".into(),
        ..Default::default()
    }];
    let rows = vec![
        QueryRow {
            task: "初入江湖".into(),
            ..Default::default()
        },
        QueryRow {
            task: "后续任务".into(),
            ..Default::default()
        },
    ];
    let catalogue: CatalogueParts = (vec![], vec![], Default::default(), rows, vec![]);

    // Act
    hydrate_from_catalogue(&mut world, &catalogue);

    // Assert
    let taken: Vec<_> = world.task_query.iter().map(|row| row.taken).collect();
    assert_eq!(taken, vec![true, false]);
}

#[test]
fn baseline_on_the_same_map_is_not_a_new_placement() {
    // Arrange
    let mut current = None;
    let first = merge_baseline(&mut current, baseline("网页角色", "杭州城"));

    // Act
    let again = merge_baseline(&mut current, baseline("网页角色", "杭州城"));
    let moved = merge_baseline(&mut current, baseline("网页角色", "洛阳城"));

    // Assert
    assert_eq!((first, again, moved), (true, false, true));
    assert_eq!(current.unwrap().char.map, "洛阳城");
}

#[test]
fn world_store_hydrates_the_baseline_and_applies_later_frames() {
    // Arrange
    let mut store = WorldStore::default();
    let rows = vec![QueryRow {
        task: "任务".into(),
        ..Default::default()
    }];
    store.receive(S2cKind::Catalogue(
        vec![],
        vec![],
        Default::default(),
        rows,
        vec![],
    ));

    // Act
    let placed = store.receive(S2cKind::World(Box::new(baseline("网页角色", "杭州城"))));
    let ignored = store.receive(S2cKind::Pong { nonce: 7 });

    // Assert
    assert_eq!((placed, ignored), (Some(true), None));
    let world = store.world().expect("world");
    assert_eq!(world.task_query.len(), 1);
    store.clear();
    assert!(store.world().is_none());
}

#[test]
fn only_a_dialogue_the_server_does_not_wait_on_is_dismissed_locally() {
    // Arrange
    let mut empty = WorldStore::default();
    let mut store = WorldStore::default();
    let mut world = baseline("网页角色", "杭州城");
    world.convo = Some(xlqy_core::Convo {
        requires_response: true,
        ..Default::default()
    });
    store.receive(S2cKind::World(Box::new(world)));

    // Act
    let without_world = empty.dismiss_dialogue();
    let awaiting = store.dismiss_dialogue();
    store.receive(S2cKind::DialogueNode(Some(xlqy_core::Convo::default())));
    let informational = store.dismiss_dialogue();

    // Assert
    assert!(!without_world && !awaiting && informational);
    assert!(store.world().unwrap().convo.is_none());
}

#[test]
fn a_catalogue_resent_in_game_replaces_the_descriptions_of_the_current_world() {
    // Arrange: a Chinese session, then the language switch re-sends the
    // catalogue with English descriptions (`C2sSetLocale`).
    let item = |description: &str| xlqy_core::world::ItemDef {
        name: "金创药".into(),
        description: description.into(),
        ..Default::default()
    };
    let mut store = WorldStore::default();
    store.receive(S2cKind::Catalogue(
        vec![item("恢复少量生命")],
        vec![],
        Default::default(),
        vec![],
        vec![],
    ));
    store.receive(S2cKind::World(Box::new(baseline("网页角色", "杭州城"))));

    // Act
    store.receive(S2cKind::Catalogue(
        vec![item("Restores a little HP")],
        vec![],
        Default::default(),
        vec![],
        vec![],
    ));

    // Assert
    let world = store.world().expect("world");
    assert_eq!(world.item_defs[0].description, "Restores a little HP");
    assert_eq!(world.char.name, "网页角色");
}
