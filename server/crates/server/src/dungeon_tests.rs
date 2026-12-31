use super::*;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use xlqy3_shared::models::EntityState;
use xlqy3_shared::wu_xing::WuXing;

const TEST_TOWER: &str = r#"{
  "format": "xlqy-tower",
  "version": 2,
  "base_map": "小比武场",
  "time_limit_secs": 600,
  "empty_grace_secs": 60,
  "strength": {"boss": {"life_pct": 1000, "attack_pct": 200, "defence_pct": 150}, "gatekeeper_life_pct": 200, "element_attack_pct": 6,
    "floors": [
      {"floor": 1, "level": 60, "life": 100, "attack": 100, "defence": 100, "accuracy": 100, "dodge": 100},
      {"floor": 4, "level": 90, "life": 800, "attack": 200, "defence": 200, "accuracy": 200, "dodge": 200}]},
  "gatekeeper_every": 3,
  "party": {"min": 1, "max": 5, "boss_hp_bonus_pct_per_extra_member": 50},
  "entry": {"x": 1312, "y": 1488},
  "boss_spot": {"x": 1312, "y": 976},
  "add_radius": 256,
  "return_point": {"map": "杭州城", "x": 10139, "y": 10265},
  "portal": {"template_id": "npc-template/test/portal", "name": "通天塔传送阵", "anchor_x": 158, "anchor_y": 161},
  "sweep": {"below_last_week_best": 1, "daily_floor_cap": 2},
  "floors": [
    {"floor": 1, "boss": "塔主", "adds": [{"monster": "小妖", "count": 4}],
     "first_clear": [{"kind": "numen", "amount": 100}, {"kind": "gold", "amount": 20000}],
     "all_time": [{"kind": "yuanbao", "amount": 2}]},
    {"floor": 2, "boss": "塔主", "adds": [{"monster": "小妖", "count": 5}],
     "first_clear": [{"kind": "numen", "amount": 200}, {"kind": "gold", "amount": 40000}],
     "all_time": [{"kind": "yuanbao", "amount": 4}]},
    {"floor": 3, "boss": "塔主", "gatekeeper": true, "adds": [{"monster": "小妖", "count": 8}],
     "first_clear": [{"kind": "numen", "amount": 300}],
     "all_time": [{"kind": "yuanbao", "amount": 6}, {"kind": "title", "title": "通天塔·三层"}]},
    {"floor": 4, "boss": "塔主", "adds": [{"monster": "小妖", "count": 4}],
     "first_clear": [{"kind": "numen", "amount": 400}]}
  ],
  "weekly_chests": [
    {"min_floor": 1, "rewards": [{"kind": "numen", "amount": 500}]},
    {"min_floor": 3, "rewards": [{"kind": "numen", "amount": 900}]}
  ],
  "leaderboard": {"size": 3}
}"#;

fn template(template_id: &str, name: &str, kind: EntityKind) -> NpcTemplate {
    NpcTemplate {
        template_id: template_id.to_string(),
        npc_list_backed: false,
        entity_kind: kind,
        chr_file: "/char/test.chr".to_string(),
        death_script: "\\task\\test.txt".to_string(),
        interaction: if kind == EntityKind::Enemy {
            EntityInteraction::ActiveAttack
        } else {
            EntityInteraction::Talk
        },
        source_action: if kind == EntityKind::Enemy { 2 } else { 0 },
        source_type: 0,
        source_class: 2,
        source_wu_xing: 1,
        fixed_position: false,
        name: name.to_string(),
        level: 60,
        life_max: 1_000,
        accuracy: 100,
        dodge: 100,
        phys_atk: 100,
        phys_def: 100,
        magic_atk: 0,
        magic_def: 0,
        fire_atk: 0,
        fire_def: 0,
        lightning_atk: 0,
        lightning_def: 0,
        ice_atk: 0,
        ice_def: 0,
        poison_atk: 0,
        poison_def: 0,
        element: WuXing::Metal,
        speed: 2,
        flying: false,
        attack_interval_secs: 2,
        magic_count: 0,
        magic_level: 0,
        magic_interval_secs: 2,
        magic_files: Vec::new(),
        behavior: 2,
        source_respawn_secs: 30,
        respawn_secs: 30,
        min_drop_count: 1,
        max_drop_count: 1,
        immune_slow: false,
        immune_fixup: false,
        immune_faint: false,
        exp_reward: 500,
        drop_table: "塔主".to_string(),
    }
}

fn templates() -> HashMap<String, Arc<NpcTemplate>> {
    [
        template(
            &crate::world::template_id_for_name("塔主"),
            "塔主",
            EntityKind::Enemy,
        ),
        template(
            &crate::world::template_id_for_name("小妖"),
            "小妖",
            EntityKind::Enemy,
        ),
        template(
            "npc-template/test/portal",
            "守阵一族",
            EntityKind::FriendlyNpc,
        ),
    ]
    .into_iter()
    .map(|template| (template.template_id.clone(), Arc::new(template)))
    .collect()
}

fn catalogue() -> TowerCatalogue {
    TowerCatalogue::parse(TEST_TOWER, &templates(), &ItemCatalogue::default())
        .expect("test tower declaration")
}

pub(crate) fn world() -> World {
    let mut world = World::new(
        templates()
            .into_iter()
            .map(|(id, template)| (id, template.as_ref().clone()))
            .collect(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(
        "小比武场".into(),
        crate::world::MapInstance::new("小比武场".into()),
    );
    world.maps.insert(
        "杭州城".into(),
        crate::world::MapInstance::new("杭州城".into()),
    );
    world.dungeons.tower = Some(catalogue());
    world
}

pub(crate) type Inbox = mpsc::Receiver<crate::world::RemoteRecallSessionEvent>;

pub(crate) fn join(world: &mut World, name: &str, map: &str) -> Inbox {
    let player = PlayerState {
        name: name.into(),
        map: map.into(),
        x: 1_300,
        y: 1_400,
        level: 60,
        life: 100,
        life_max: 100,
        gold: 1_000_000,
        ..PlayerState::default()
    };
    world.online.insert(name.into(), player);
    let (sender, receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.remote_recall.attach(name.into(), sender);
    receiver
}

pub(crate) fn move_to(world: &mut World, name: &str, map: &str) {
    world.online.get_mut(name).expect("online").map = map.into();
}

pub(crate) fn drain(inbox: &mut Inbox) -> Vec<DungeonSessionEvent> {
    let mut events = Vec::new();
    while let Ok(event) = inbox.try_recv() {
        if let crate::world::RemoteRecallSessionEvent::Dungeon(event) = event {
            events.push(event);
        }
    }
    events
}

pub(crate) fn kill_boss(world: &mut World, key: &str) {
    let boss = world.dungeons.instances[key]
        .tower
        .as_ref()
        .expect("tower run")
        .boss_id
        .clone();
    let npc = world
        .maps
        .get_mut(key)
        .and_then(|map| map.find_npc_mut(&boss))
        .expect("boss");
    npc.hp = 0;
    npc.state = EntityState::Dead;
}

pub(crate) fn enter(world: &mut World, name: &str, now: Instant) -> TowerEntry {
    let player = world.online[name].clone();
    enter_tower(world, &player, now).expect("tower entry")
}

#[test]
fn entering_creates_a_private_copy_of_the_base_map() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", "杭州城");
    let now = Instant::now();

    // Act
    let entry = enter(&mut world, "甲", now);

    // Assert
    assert!(entry.key.starts_with("小比武场@tower:"));
    assert_eq!(entry.floor, 1);
    assert_eq!(entry.participants, ["甲"]);
    let map = &world.maps[&entry.key];
    assert_eq!(xlqy3_shared::map_key::base_map_name(&map.name), "小比武场");
    assert_eq!(map.pk_mode, 2);
    assert_eq!(map.npcs.len(), 5, "boss plus four adds");
    assert!(map.npcs.iter().all(|npc| npc.template.exp_reward == 0
        && npc.template.drop_table.is_empty()
        && npc.template.death_script.is_empty()
        && npc.template.source_type == 1));
    assert!(may_enter_map(&world, &entry.key, "甲"));
    assert!(!may_enter_map(&world, &entry.key, "乙"));
}

#[test]
fn instance_entities_are_invisible_from_the_public_map_and_other_instances() {
    // Arrange
    let mut world = world();
    let _a = join(&mut world, "甲", "杭州城");
    let _c = join(&mut world, "丙", "杭州城");
    let now = Instant::now();
    let mine = enter(&mut world, "甲", now);
    let theirs = enter(&mut world, "丙", now);
    move_to(&mut world, "甲", &mine.key);
    move_to(&mut world, "丙", &theirs.key);
    let _b = join(&mut world, "乙", "小比武场");

    // Act
    let public_view = world.visible_entities_at("小比武场", 1_300, 1_400, "乙");
    let other_instance_view = world.visible_entities_at(&theirs.key, 1_300, 1_400, "丙");
    let own_view = world.visible_entities_at(&mine.key, 1_300, 1_400, "甲");

    // Assert
    let mine_ids: HashSet<String> = world.maps[&mine.key]
        .npcs
        .iter()
        .map(|npc| npc.id.clone())
        .collect();
    assert_ne!(mine.key, theirs.key);
    assert!(public_view.iter().all(|view| !mine_ids.contains(&view.id)));
    assert!(public_view.iter().all(|view| view.name != "甲"));
    assert!(other_instance_view
        .iter()
        .all(|view| !mine_ids.contains(&view.id) && view.name != "甲"));
    assert!(own_view.iter().any(|view| mine_ids.contains(&view.id)));
}

#[test]
fn the_client_receives_the_base_map_name_for_an_instance() {
    // Arrange
    let key = instance_key("小比武场", TOWER_KIND, "9");
    let message = S2cMsg::EnterMap {
        map_id: key,
        x: 1,
        y: 2,
        direction: None,
        npcs: Vec::new(),
        items: Vec::new(),
        pk_mode: 2,
        portals: Vec::new(),
    };

    // Act
    let decoded = xlqy3_shared::encode::decode_s2c(&xlqy3_shared::encode::encode_s2c(&message))
        .expect("decode");

    // Assert
    assert!(matches!(decoded, S2cMsg::EnterMap { ref map_id, .. } if map_id == "小比武场"));
}

#[test]
fn passability_of_an_instance_uses_its_base_map() {
    // Arrange
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("小比武场", 2, 1, vec![0, crate::passability::MAP_OBST]);
    let key = instance_key("小比武场", TOWER_KIND, "1");

    // Act
    let open = passability.is_passable(&key, 10, 10, false);
    let blocked = passability.is_passable(&key, 70, 10, false);

    // Assert
    assert!(open);
    assert!(!blocked);
}

#[test]
fn an_empty_instance_is_recycled_after_sixty_seconds() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", "杭州城");
    let now = Instant::now();
    let entry = enter(&mut world, "甲", now);

    // Act
    tick(&mut world, now);
    tick(&mut world, now + Duration::from_secs(59));
    let kept = world.maps.contains_key(&entry.key);
    tick(&mut world, now + Duration::from_secs(60));

    // Assert
    assert!(kept);
    assert!(!world.maps.contains_key(&entry.key));
    assert!(!world.dungeons.instances.contains_key(&entry.key));
}

#[test]
fn logging_out_inside_an_instance_saves_at_the_return_point() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", "杭州城");
    let entry = enter(&mut world, "甲", Instant::now());
    let mut player = world.online["甲"].clone();
    player.map = entry.key;

    // Act
    let persisted = crate::session::player_for_disconnect_save(&world, &player);
    let mut stored = player.clone();
    let sanitized = sanitize_durable_location(&mut stored);

    // Assert
    assert_eq!(persisted.map, "杭州城");
    assert_eq!((persisted.x, persisted.y), (RETURN_X, RETURN_Y));
    assert!(sanitized);
    assert_eq!(stored.map, RETURN_MAP);
}

#[test]
fn a_party_enters_one_shared_instance_owned_by_the_party() {
    // Arrange
    let mut world = world();
    let _a = join(&mut world, "队长", "杭州城");
    let _b = join(&mut world, "队员", "杭州城");
    let _c = join(&mut world, "路人", "杭州城");
    let leader = world.online["队长"].clone();
    let member = world.online["队员"].clone();
    world.parties.create(&leader).expect("party");
    world.parties.accept_invite("队长", &member).expect("join");
    let now = Instant::now();

    // Act
    let entry = enter(&mut world, "队长", now);
    let joined = enter(&mut world, "队员", now);

    // Assert
    assert_eq!(entry.participants, ["队长", "队员"]);
    assert_eq!(joined.key, entry.key);
    let boss = world.dungeons.instances[&entry.key]
        .tower
        .as_ref()
        .unwrap()
        .boss_id
        .clone();
    let boss_life = world.maps[&entry.key]
        .find_npc(&boss)
        .unwrap()
        .template
        .life_max;
    assert_eq!(boss_life, 1_500, "two members: +50% boss life");
    assert!(may_enter_map(&world, &entry.key, "队员"));
    assert!(!may_enter_map(&world, &entry.key, "路人"));
}

#[test]
fn a_member_who_is_offline_neither_counts_in_the_tower_nor_shuts_it() {
    // Arrange: five of six are away, and 甲, who leads, is one of them.
    let mut world = world();
    let names = ["甲", "乙", "丙", "丁", "戊", "己"];
    let _lanes = names.map(|name| join(&mut world, name, "杭州城"));
    let first = world.online["甲"].clone();
    world.parties.create(&first).expect("party");
    for name in &names[1..] {
        let member = world.online[*name].clone();
        world.parties.accept_invite("甲", &member).expect("join");
    }
    for name in names.iter().filter(|name| **name != "己") {
        world.parties.go_offline(name).expect("a member");
    }
    let last = world.online["己"].clone();

    // Act
    let too_early = enter_tower(&mut world, &last, Instant::now());
    let start = world.simulation_clock.unix_time_ms();
    world.parties.pass_time(start);
    world.parties.pass_time(start + 60_000);
    let entry = enter(&mut world, "己", Instant::now());

    // Assert
    assert_eq!(
        too_early.err().as_deref(),
        Some("队长不在线，约 60 秒后会自动转给在线的队员，请到时再试")
    );
    assert_eq!(entry.participants, ["己"]);
    let boss = &world.dungeons.instances[&entry.key]
        .tower
        .as_ref()
        .unwrap()
        .boss_id;
    let boss = world.maps[&entry.key].find_npc(boss).unwrap();
    assert_eq!(boss.template.life_max, 1_000, "as for somebody alone");
}

#[test]
fn only_the_party_leader_opens_the_tower() {
    // Arrange
    let mut world = world();
    let _a = join(&mut world, "队长", "杭州城");
    let _b = join(&mut world, "队员", "杭州城");
    let leader = world.online["队长"].clone();
    let member = world.online["队员"].clone();
    world.parties.create(&leader).expect("party");
    world.parties.accept_invite("队长", &member).expect("join");

    // Act
    let result = enter_tower(&mut world, &member, Instant::now());

    // Assert
    assert!(result.is_err());
    assert!(world.dungeons.instances.is_empty());
}

#[test]
fn boss_death_spawns_a_portal_and_the_portal_starts_the_next_floor() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", "杭州城");
    let now = Instant::now();
    let entry = enter(&mut world, "甲", now);
    move_to(&mut world, "甲", &entry.key);
    kill_boss(&mut world, &entry.key);

    // Act
    tick(&mut world, now + Duration::from_secs(30));
    let portal = world.dungeons.instances[&entry.key]
        .tower
        .as_ref()
        .unwrap()
        .portal_id
        .clone();
    let portal_known = tower_portal_owner(&world, &entry.key, &portal);
    let outcome = advance_tower_floor(&mut world, &entry.key, now + Duration::from_secs(40));

    // Assert
    assert!(portal_known);
    assert_eq!(
        drain(&mut inbox),
        [DungeonSessionEvent::FloorCleared {
            key: entry.key.clone(),
            floor: 1,
            elapsed_ms: 30_000,
        }]
    );
    assert_eq!(outcome, Ok(PortalOutcome::NextFloor(2)));
    let run = world.dungeons.instances[&entry.key].tower.clone().unwrap();
    assert_eq!(run.floor, 2);
    assert_eq!(run.phase, TowerPhase::Fighting);
    let map = &world.maps[&entry.key];
    assert!(map.find_npc(&portal).is_none());
    assert_eq!(map.npcs.len(), 6, "floor-2 boss plus five adds");
    let boss = map.find_npc(&run.boss_id).unwrap();
    assert_eq!(boss.template.life_max, 2_000, "ten times a monster of floor 2");
}

#[test]
fn the_top_floor_portal_leads_out() {
    // Arrange
    let mut world = world();
    let _inbox = join(&mut world, "甲", "杭州城");
    world.online.get_mut("甲").unwrap().tower.week.best_floor = 3;
    let now = Instant::now();
    let entry = enter(&mut world, "甲", now);
    move_to(&mut world, "甲", &entry.key);
    kill_boss(&mut world, &entry.key);
    tick(&mut world, now + Duration::from_secs(1));

    // Act
    let outcome = advance_tower_floor(&mut world, &entry.key, now + Duration::from_secs(2));

    // Assert
    assert_eq!(entry.floor, 4);
    assert_eq!(outcome, Ok(PortalOutcome::Exit));
}

#[test]
fn a_timeout_sends_everyone_home_and_recycles_the_failed_instance() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", "杭州城");
    let now = Instant::now();
    let entry = enter(&mut world, "甲", now);
    move_to(&mut world, "甲", &entry.key);

    // Act
    tick(&mut world, now + Duration::from_secs(601));
    let events = drain(&mut inbox);
    tick(&mut world, now + Duration::from_secs(602));
    let repeated = drain(&mut inbox);
    move_to(&mut world, "甲", "杭州城");
    tick(&mut world, now + Duration::from_secs(603));

    // Assert
    assert!(matches!(
        events.as_slice(),
        [DungeonSessionEvent::Transfer(transfer)] if transfer.map == "杭州城" && !transfer.revive
    ));
    assert!(repeated.is_empty(), "the exit is sent once");
    assert!(!world.maps.contains_key(&entry.key));
}

#[test]
fn death_inside_the_tower_revives_the_character_in_hangzhou() {
    // Arrange
    let mut world = world();
    let mut inbox = join(&mut world, "甲", "杭州城");
    let now = Instant::now();
    let entry = enter(&mut world, "甲", now);
    move_to(&mut world, "甲", &entry.key);
    world.online.get_mut("甲").unwrap().dead = true;

    // Act
    tick(&mut world, now + Duration::from_secs(5));

    // Assert
    assert!(matches!(
        drain(&mut inbox).as_slice(),
        [DungeonSessionEvent::Transfer(transfer)]
            if transfer.map == "杭州城" && transfer.revive
    ));
}

#[test]
fn leaving_the_party_inside_the_instance_sends_the_character_home() {
    // Arrange
    let mut world = world();
    let _a = join(&mut world, "队长", "杭州城");
    let mut member_inbox = join(&mut world, "队员", "杭州城");
    let leader = world.online["队长"].clone();
    let member = world.online["队员"].clone();
    world.parties.create(&leader).expect("party");
    world.parties.accept_invite("队长", &member).expect("join");
    let now = Instant::now();
    let entry = enter(&mut world, "队长", now);
    move_to(&mut world, "队长", &entry.key);
    move_to(&mut world, "队员", &entry.key);
    world.parties.leave("队员").expect("leave");

    // Act
    tick(&mut world, now + Duration::from_secs(1));

    // Assert
    assert!(matches!(
        drain(&mut member_inbox).as_slice(),
        [DungeonSessionEvent::Transfer(transfer)] if transfer.map == "杭州城"
    ));
}

#[test]
fn weekly_rollover_moves_the_week_to_history_and_settles_by_best_floor() {
    // Arrange
    let tower = catalogue();
    let mut progress = TowerProgress::default();
    progress.week = TowerWeekRecord {
        week_id: 100,
        best_floor: 3,
        elapsed_ms: 90_000,
        reached_at_ms: 1,
    };

    // Act
    let rolled = roll_week(&mut progress, 101);
    let pending = pending_settlements(&progress);
    let chest = weekly_chest(&tower, &pending[0]).expect("a chest");

    // Assert
    assert!(rolled);
    assert_eq!(progress.week.week_id, 101);
    assert_eq!(progress.week.best_floor, 0);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].best_floor, 3);
    assert_eq!(chest.rewards, [RewardEntry::Numen { amount: 900 }]);
}

#[test]
fn weeks_start_on_monday_midnight() {
    // Arrange
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let day = |y, m, d| (chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap() - epoch).num_days();

    // Act
    let sunday = week_id_for_day(day(2026, 11, 22));
    let monday = week_id_for_day(day(2026, 11, 23));
    let next_sunday = week_id_for_day(day(2026, 11, 29));

    // Assert
    assert_eq!(monday, sunday + 1);
    assert_eq!(next_sunday, monday);
}

#[test]
fn a_week_starts_at_local_midnight_of_its_monday() {
    for week in [0, 2_970, 2_971] {
        // Act
        let start = week_start_ms(week);

        // Assert: its first millisecond is in the week, the one before is not.
        if week > 0 {
            assert_eq!(week_id_for_day(local_day_at(start)), week);
            assert_eq!(week_id_for_day(local_day_at(start - 1)), week - 1);
        } else {
            assert_eq!(start, 0, "before 1970 is clamped");
        }
    }
}

#[test]
fn first_clear_rewards_are_granted_once_per_week() {
    // Arrange
    let tower = catalogue();
    let mut progress = TowerProgress::default();
    progress.week.week_id = 50;
    let first = record_floor_clear(&mut progress, &tower, 1, 40_000, 10);

    // Act
    let again = record_floor_clear(&mut progress, &tower, 1, 20_000, 20);
    roll_week(&mut progress, 51);
    let next_week = record_floor_clear(&mut progress, &tower, 1, 30_000, 30);

    // Assert
    assert_eq!(
        first.iter().map(|bundle| bundle.source).collect::<Vec<_>>(),
        ["tower.first_clear", "tower.all_time_first"]
    );
    assert!(again.is_empty());
    assert_eq!(
        next_week
            .iter()
            .map(|bundle| bundle.source)
            .collect::<Vec<_>>(),
        ["tower.first_clear"],
        "all-time rewards are lifetime-once"
    );
    assert_eq!(progress.week.elapsed_ms, 30_000);
}

#[test]
fn all_time_rewards_and_titles_are_granted_once() {
    // Arrange
    let tower = catalogue();
    let mut player = PlayerState::default();
    player.tower.week.week_id = 7;
    player.tower.week.best_floor = 2;
    player.tower.all_time_best_floor = 2;
    let bundles = record_floor_clear(&mut player.tower, &tower, 3, 1, 1);
    let source = crate::reward_grant::RewardSource {
        kind: "test",
        detail: String::new(),
        day: 20_776,
    };
    for bundle in &bundles {
        crate::reward_grant::grant_reward(
            &mut player,
            &ItemCatalogue::default(),
            &source,
            &bundle.rewards,
        )
        .unwrap();
    }

    // Act
    roll_week(&mut player.tower, 8);
    let again = record_floor_clear(&mut player.tower, &tower, 3, 1, 2);

    // Assert
    assert_eq!(player.item_gold, 6);
    assert_eq!(player.tower.titles, ["通天塔·三层"]);
    assert!(again
        .iter()
        .all(|bundle| bundle.source != "tower.all_time_first"));
}

#[test]
fn sweep_reaches_last_weeks_best_minus_the_margin_within_the_daily_cap() {
    // Arrange
    let tower = catalogue();
    let mut progress = TowerProgress::default();
    progress.week.week_id = 10;
    progress.week.best_floor = 4;
    roll_week(&mut progress, 11);

    // Act
    let first = sweep(&mut progress, &tower, 500, 1).expect("sweep");
    let capped = sweep(&mut progress, &tower, 500, 2);
    let next_day = sweep(&mut progress, &tower, 501, 3);

    // Assert
    assert_eq!(sweep_limit(&progress, &tower), 3, "last week 4 minus 1");
    assert_eq!(first.0, 2, "daily cap of two floors");
    assert_eq!(first.1.len(), 2);
    assert_eq!(first.1[0].source, "tower.sweep");
    assert!(capped.is_err());
    assert_eq!(next_day.map(|(reached, _)| reached), Ok(3));
    assert_eq!(progress.week.elapsed_ms, 3 * 600_000);
    assert!(
        sweep(&mut progress, &tower, 502, 4).is_err(),
        "limit reached"
    );
}

#[test]
fn sweep_without_last_week_progress_is_refused() {
    // Arrange
    let tower = catalogue();
    let mut progress = TowerProgress::default();
    progress.week.week_id = 3;

    // Act
    let result = sweep(&mut progress, &tower, 1, 1);

    // Assert
    assert!(result.is_err());
    assert_eq!(progress.week.best_floor, 0);
}

#[test]
fn the_assistant_targets_only_the_instance_monsters() {
    // Arrange
    let mut world = world();
    let _a = join(&mut world, "甲", "杭州城");
    let entry = enter(&mut world, "甲", Instant::now());
    move_to(&mut world, "甲", &entry.key);
    let _b = join(&mut world, "乙", "小比武场");
    let inside = world.online["甲"].clone();
    let outside = world.online["乙"].clone();

    // Act
    let inside_targets = crate::assistant::observe_world(&inside, &world, None).targets;
    let outside_targets = crate::assistant::observe_world(&outside, &world, None).targets;

    // Assert
    let ids: HashSet<String> = world.maps[&entry.key]
        .npcs
        .iter()
        .map(|npc| npc.id.clone())
        .collect();
    assert!(!inside_targets.is_empty());
    assert!(inside_targets
        .iter()
        .all(|target| ids.contains(&target.entity_id)));
    assert!(outside_targets
        .iter()
        .all(|target| !ids.contains(&target.entity_id)));
}

#[test]
fn source_scripts_naming_the_base_map_only_touch_the_public_map() {
    // Arrange
    let mut world = world();
    let _a = join(&mut world, "甲", "杭州城");
    let entry = enter(&mut world, "甲", Instant::now());
    let before = world.maps[&entry.key].npcs.len();
    let intent = crate::death_scripts::SourceSpawnIntent {
        npc_name: "小妖".into(),
        count: 2,
        location: crate::death_scripts::SourceSpawnLocation::FixedMap {
            map_id: "小比武场".into(),
            x: 100,
            y: 100,
        },
    };

    // Act
    world.spawn_source_script_npcs(&intent, &mut rand::thread_rng());

    // Assert
    assert_eq!(world.maps["小比武场"].npcs.len(), 2);
    assert_eq!(world.maps[&entry.key].npcs.len(), before);
}

#[test]
fn production_tower_declaration_validates_against_source_data() {
    // Arrange
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates: HashMap<String, Arc<NpcTemplate>> = crate::world::load_npc_templates(&data)
        .expect("templates")
        .into_iter()
        .map(|(id, template)| (id, Arc::new(template)))
        .collect();
    let items = ItemCatalogue::load(&data).expect("items");

    // Act
    let tower = TowerCatalogue::load(&data, &templates, &items).expect("tower declaration");

    // Assert
    assert_eq!(tower.top_floor(), 30);
    assert_eq!(tower.base_map, "小比武场");
    assert_eq!(tower.time_limit_secs, 600);
    assert!(tower
        .floors
        .iter()
        .all(|floor| floor.gatekeeper == (floor.floor % 10 == 0)));
}

#[test]
fn unknown_tower_versions_and_fields_fail_closed() {
    // Arrange
    let future = TEST_TOWER.replace("\"version\": 2", "\"version\": 3");
    let extra = TEST_TOWER.replace("\"version\": 2,", "\"version\": 2, \"surprise\": true,");

    // Act
    let future = TowerCatalogue::parse(&future, &templates(), &ItemCatalogue::default());
    let extra = TowerCatalogue::parse(&extra, &templates(), &ItemCatalogue::default());

    // Assert
    assert!(future.is_err());
    assert!(extra.is_err());
}
