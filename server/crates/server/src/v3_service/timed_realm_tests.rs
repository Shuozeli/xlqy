use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use xlqy3_shared::models::PlayerState;

use super::{
    sanitize_expired_timed_realm_on_login, tick_timed_realms, TIMED_REALM_RETURN_MAP,
    TIMED_REALM_RETURN_X, TIMED_REALM_RETURN_Y,
};
use crate::passability::PassabilityMap;
use crate::v3_config;
use crate::v3_service::V3RuntimeService;
use crate::world::{RemoteRecallSessionEvent, World};

fn init_cfg() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let _ = v3_config::init_global(&data);
}

#[test]
fn tick_emits_5m_1m_warnings_once_and_ejects_on_expiry() {
    init_cfg();
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let base_ms = 1_700_000_000_000u64;
    let clock = engine_clock::controlled_clock_start_paused(Some(base_ms));
    world.set_simulation_clock(clock.clone());

    let mut player = PlayerState::default();
    player.name = "超时旅人".into();
    player.map = "灵材秘境".into();
    player.x = 6400;
    player.y = 4800;
    world.v3.ensure_player_record(&player);
    world
        .v3
        .set_timed_realm_expires_at(&player.name, "灵材秘境", base_ms + 300_000);
    world.online.insert(player.name.clone(), player.clone());
    let (msg_tx, mut msg_rx) = tokio::sync::mpsc::channel(16);
    let (recall_tx, mut recall_rx) = tokio::sync::mpsc::channel(16);
    world.mailboxes.messages.attach(player.name.clone(), msg_tx);
    world
        .mailboxes
        .remote_recall
        .attach(player.name.clone(), recall_tx);

    // 5-min warning fires once.
    tick_timed_realms(&mut world);
    let m1 = msg_rx.try_recv().expect("5-min warning");
    assert!(format!("{m1:?}").contains("5 分钟"));
    tick_timed_realms(&mut world);
    assert!(msg_rx.try_recv().is_err(), "5-min warning must not repeat");

    // 1-min warning fires once at <= 60s remaining.
    let _ = clock.advance(Duration::from_secs(245));
    tick_timed_realms(&mut world);
    let m2 = msg_rx.try_recv().expect("1-min warning");
    assert!(format!("{m2:?}").contains("1 分钟"));
    assert!(recall_rx.try_recv().is_err());
    tick_timed_realms(&mut world);
    assert!(msg_rx.try_recv().is_err(), "1-min warning must not repeat");

    // At expiry: TimedRealmExit posted to 杭州城 (7094, 7366).
    let _ = clock.advance(Duration::from_secs(55));
    tick_timed_realms(&mut world);
    let ev = recall_rx.try_recv().expect("TimedRealmExit event");
    match ev {
        RemoteRecallSessionEvent::TimedRealmExit(exit) => {
            assert_eq!(exit.from_map, "灵材秘境");
            assert_eq!(exit.dest_map, TIMED_REALM_RETURN_MAP);
            assert_eq!(
                (exit.dest_x, exit.dest_y),
                (TIMED_REALM_RETURN_X, TIMED_REALM_RETURN_Y)
            );
            assert!(exit.revive);
        }
        other => panic!("expected TimedRealmExit, got {other:?}"),
    }
    // Throttled on immediate next second while exit is in flight.
    tick_timed_realms(&mut world);
    assert!(recall_rx.try_recv().is_err());
}

#[test]
fn login_sanitization_relocates_expired_and_keeps_active_players() {
    init_cfg();
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let now_ms = 1_700_000_000_000u64;
    let clock = engine_clock::controlled_clock_start_paused(Some(now_ms));
    world.set_simulation_clock(clock);

    // Expired offline -> relocated to 杭州城 (7094, 7366).
    let mut expired = PlayerState::default();
    expired.name = "离线超时者".into();
    expired.map = "灵材秘境".into();
    expired.x = 2000;
    expired.y = 2000;
    world.v3.ensure_player_record(&expired);
    world
        .v3
        .set_timed_realm_expires_at(&expired.name, "灵材秘境", now_ms - 1_000);
    let notice = sanitize_expired_timed_realm_on_login(&world, &mut expired);
    assert!(notice.is_some());
    assert_eq!(expired.map, TIMED_REALM_RETURN_MAP);
    assert_eq!((expired.x, expired.y), (TIMED_REALM_RETURN_X, TIMED_REALM_RETURN_Y));

    // Active ticket -> stays in 灵材秘境.
    let mut active = PlayerState::default();
    active.name = "有效通行者".into();
    active.map = "灵材秘境".into();
    active.x = 2000;
    active.y = 2000;
    world.v3.ensure_player_record(&active);
    world
        .v3
        .set_timed_realm_expires_at(&active.name, "灵材秘境", now_ms + 600_000);
    let notice2 = sanitize_expired_timed_realm_on_login(&world, &mut active);
    assert!(notice2.is_none());
    assert_eq!(active.map, "灵材秘境");
    assert_eq!((active.x, active.y), (2000, 2000));
}

#[test]
fn in_place_renewal_helper_matches_only_when_inside_and_buying_tier() {
    init_cfg();
    let cfg = v3_config::current();
    let mut p = PlayerState::default();
    p.map = "杭州城".into();
    assert!(!V3RuntimeService::is_in_place_timed_realm_renewal(
        &p, cfg, "spirit_material_realm", 60
    ));
    p.map = "灵材秘境".into();
    assert!(V3RuntimeService::is_in_place_timed_realm_renewal(
        &p, cfg, "spirit_material_realm", 60
    ));
    assert!(!V3RuntimeService::is_in_place_timed_realm_renewal(
        &p, cfg, "spirit_material_realm", 0
    ));
    assert!(!V3RuntimeService::is_in_place_timed_realm_renewal(
        &p, cfg, "qixing_2f", 60
    ));
}

#[test]
fn spirit_realm_internal_passability_portals_and_tier8_gathering_load() {
    init_cfg();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = PassabilityMap::load(&root);
    let portals = crate::teleport::SourcePortalCatalogue::load(&root).expect("portal catalogue");
    let items = crate::items::ItemCatalogue::load(&root).expect("items");
    let gathering =
        crate::gathering::SourceGatheringCatalogue::load(&root, &items).expect("gathering");

    assert_eq!(passability.map_count(), 93);
    assert_eq!(portals.map_count(), 93);
    assert_eq!(portals.pk_mode("灵材秘境"), 2);
    assert_eq!(
        passability.collision_at("灵材秘境", 6400, 4800),
        crate::passability::CollisionClass::Passable
    );
    assert!(gathering.len() >= 93);
    use xlqy3_shared::models::EntityInteraction;
    for (inter, node, reward) in [
        (EntityInteraction::Dig, "八级矿藏", "玄天陨铁"),
        (EntityInteraction::Dig, "八级灵石", "太初灵石"),
        (EntityInteraction::Gather, "八级药草", "九叶还魂草"),
        (EntityInteraction::Gather, "八级神木", "建木神枝"),
        (EntityInteraction::Gather, "八级灵泉", "瑶池仙露"),
        (EntityInteraction::Item, "灵境雪麟", "太古兽皮"),
        (EntityInteraction::Item, "太古玄龟", "神兽灵筋"),
    ] {
        let rule = gathering.rule(inter, node).expect(node);
        assert_eq!(rule.required_level, 8, "{node}");
        assert!(gathering.may_yield(inter, node, reward), "{node} -> {reward}");
    }
}
