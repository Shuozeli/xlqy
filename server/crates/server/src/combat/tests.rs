use super::*;
use rand::SeedableRng;
use std::sync::Arc;

#[test]
fn boss_class_kills_name_the_npc_and_the_owner() {
    // Arrange
    let (npc, owner) = ("火麒麟", "勇者");

    // Act
    let boss = boss_kill_notice(2, npc, owner);
    let elite = boss_kill_notice(1, npc, owner);

    // Assert
    assert_eq!(boss.as_deref(), Some("『火麒麟』被『勇者』杀死了"));
    assert_eq!(elite, None);
}

fn owned_attack_npc(id: &str, name: &str, kind: EntityKind, x: u16, y: u16) -> NpcInstance {
    let template = NpcTemplate {
        name: name.to_string(),
        level: 80,
        life_max: 10_000,
        accuracy: 20_000,
        phys_atk: 500,
        ..NpcTemplate::default()
    };
    NpcInstance {
        id: id.to_string(),
        spawn_id: format!("spawn/{id}"),
        owner_name: String::new(),
        entity_kind: kind,
        chr_file: "/char/test.chr".into(),
        direction: 0,
        state: EntityState::Stand,
        interaction: xlqy3_shared::models::EntityInteraction::PassiveAttack,
        source_action: 1,
        anchor_x: x,
        anchor_y: y,
        has_anchor: true,
        home_x: x,
        home_y: y,
        provenance: Default::default(),
        template: Arc::new(template),
        element: xlqy3_shared::wu_xing::WuXing::None,
        hp: 10_000,
        x,
        y,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

#[test]
fn queued_owned_attack_actor_accepts_only_attack_or_reset_stand_for_the_same_target() {
    // Arrange.
    let mut summon = owned_attack_npc("summon/guard", "土魔", EntityKind::Summon, 1_000, 1_000);
    summon.owner_name = "守卫者".into();
    summon.owned_target_id = "npc/original-target".into();

    // Act / Assert: the emitted action and its next-pass reset are valid.
    summon.state = EntityState::Attack;
    assert!(matches_queued_owned_attack(
        &summon,
        "守卫者",
        "npc/original-target"
    ));
    summon.state = EntityState::Stand;
    assert!(matches_queued_owned_attack(
        &summon,
        "守卫者",
        "npc/original-target"
    ));

    // Act / Assert: movement, death, ownership changes, and target reuse
    // cannot consume an old queued event.
    summon.state = EntityState::Run;
    assert!(!matches_queued_owned_attack(
        &summon,
        "守卫者",
        "npc/original-target"
    ));
    summon.state = EntityState::Attack;
    summon.hp = 0;
    assert!(!matches_queued_owned_attack(
        &summon,
        "守卫者",
        "npc/original-target"
    ));
    summon.hp = 10_000;
    assert!(!matches_queued_owned_attack(
        &summon,
        "其他人",
        "npc/original-target"
    ));
    assert!(!matches_queued_owned_attack(
        &summon,
        "守卫者",
        "npc/reused-target"
    ));
}

#[tokio::test]
async fn queued_owned_summon_hit_survives_the_next_world_pose_reset() {
    // Arrange: the world has already emitted the private attack event, then
    // its next one-second AI pass advanced the presentation pose to Stand.
    // Ownership, retained target, life, map, range, and collision remain valid.
    let map_id = "召唤结算竞态图";
    let owner_name = "召唤结算者";
    let summon_id = "summon/queued-hit";
    let target_id = "npc/queued-hit-target";
    let mut player = PlayerState {
        name: owner_name.into(),
        map: map_id.into(),
        level: 80,
        life: 10_000,
        life_max: 10_000,
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(map_id, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let mut summon = owned_attack_npc(summon_id, "土魔", EntityKind::Summon, 1_000, 1_000);
    summon.owner_name = owner_name.into();
    summon.owned_target_id = target_id.into();
    summon.state = EntityState::Stand;
    let target = owned_attack_npc(target_id, "结算目标", EntityKind::Enemy, 1_040, 1_000);
    let mut map = crate::world::MapInstance::new(map_id.into());
    map.npcs.extend([summon, target]);
    world.maps.insert(map_id.into(), map);
    let world = crate::world::share(world);
    let attack = crate::world::OwnedSummonAttack {
        owner_name: owner_name.into(),
        map_id: map_id.into(),
        summon_id: summon_id.into(),
        target_id: target_id.into(),
        target_kind: EntityKind::Enemy,
        target_player: String::new(),
    };

    // Act.
    let result = process_owned_summon_attack(&attack, &mut player, &world)
        .await
        .expect("queued owned attack settlement");

    // Assert: a presentation-only pose transition cannot erase an attack
    // that the authoritative world already approved and delivered once.
    assert!(result.is_some());
    assert!(
        world.lease().await.maps[map_id]
            .find_npc(target_id)
            .unwrap()
            .hp
            < 10_000
    );
}

fn basic_attack_fixture(
    pk_mode: u8,
    player_level: u8,
) -> (PlayerState, crate::world::SharedWorld, String) {
    let map_id = "近战结算图";
    let target_id = "npc/basic-attack-target";
    let player = PlayerState {
        name: "近战者".into(),
        map: map_id.into(),
        level: player_level,
        life: 10_000,
        life_max: 10_000,
        phys_atk: 300,
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(map_id, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let target = owned_attack_npc(target_id, "结算目标", EntityKind::Enemy, 1_040, 1_000);
    let mut map = crate::world::MapInstance::new(map_id.into());
    map.pk_mode = pk_mode;
    map.npcs.push(target);
    world.maps.insert(map_id.into(), map);
    (player, crate::world::share(world), target_id.to_string())
}

#[tokio::test]
async fn an_early_second_basic_hit_is_dropped_and_extends_the_source_wait() {
    // Arrange
    let (mut player, world, target_id) = basic_attack_fixture(1, 80);
    let first = process_attack(
        &target_id,
        &mut player,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();
    assert!(first.is_some());

    // Act
    let second = process_attack(
        &target_id,
        &mut player,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();

    // Assert
    assert!(
        second.is_none(),
        "m_Check[9] drops a hit inside the same second"
    );
    assert_eq!(player.source_attack_check, 2, "the early hit adds a second");
}

#[test]
fn the_physical_hit_check_reopens_after_its_source_seconds_elapse() {
    // Arrange
    let mut player = PlayerState {
        source_attack_check: 2,
        ..PlayerState::default()
    };

    // Act
    crate::effects::tick_player_effects(
        &mut player,
        &crate::skills::SkillCatalogue::default(),
        2,
    );

    // Assert
    assert_eq!(player.source_attack_check, 0);
    assert!(source_accept_physical_hit(&mut player));
}

#[tokio::test]
async fn guild_arena_refuses_a_monster_more_than_ten_levels_away() {
    // Arrange
    let (mut player, world, target_id) = basic_attack_fixture(3, 69);

    // Act
    let result = process_attack(
        &target_id,
        &mut player,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();

    // Assert
    assert!(result.is_none());
    let world = world.lease().await;
    let npc = world.maps["近战结算图"].find_npc(&target_id).unwrap();
    assert_eq!(npc.hp, 10_000);
    assert!(npc.contributions.is_empty());
}

#[tokio::test]
async fn guild_arena_allows_a_monster_within_ten_levels() {
    // Arrange
    let (mut player, world, target_id) = basic_attack_fixture(3, 70);

    // Act
    let result = process_attack(
        &target_id,
        &mut player,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap();

    // Assert
    assert!(result.is_some());
}

#[tokio::test]
async fn every_basic_hit_wears_the_equipped_weapon_and_reports_it() {
    // Arrange
    let (mut player, world, target_id) = basic_attack_fixture(1, 80);
    player.inventory.equip[7] = Some(xlqy3_shared::models::ItemSlot {
        name: "测试刀".into(),
        quantity: 1,
        kind: crate::equipment::SOURCE_ITEM_WEAPON,
        wear: 5,
        wear_max: 5,
        ..xlqy3_shared::models::ItemSlot::default()
    });

    // Act
    let result = process_attack(
        &target_id,
        &mut player,
        &world,
        ActionKind::BasicAttack,
        "普通攻击",
    )
    .await
    .unwrap()
    .unwrap();

    // Assert
    // An unknown definition has `伤害` 0, so every hit costs one point.
    assert_eq!(player.inventory.equip[7].as_ref().unwrap().wear, 4);
    assert!(result
        .direct_events
        .iter()
        .any(|event| matches!(event, S2cMsg::Inventory { .. })));
}

fn source_magic_npc(magic_level: u8) -> NpcInstance {
    let mut npc = owned_attack_npc("npc/magic", "万恶聚灵", EntityKind::Enemy, 1_000, 1_000);
    npc.template = Arc::new(NpcTemplate {
        magic_level,
        magic_atk: 2_000,
        ..(*npc.template).clone()
    });
    npc
}

fn source_skill_catalogue() -> crate::skills::SkillCatalogue {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    crate::skills::SkillCatalogue::load_required(&data).expect("required catalogue")
}

#[test]
fn monster_magic_above_the_skill_cap_reads_init_and_still_does_magic_damage() {
    // Arrange: 怒雪狂暴 has 等级上限=5; 万恶聚灵 casts it at 法术等级=10.
    let npc = source_magic_npc(10);
    let player = PlayerState {
        level: 80,
        life: 100_000,
        life_max: 100_000,
        ..PlayerState::default()
    };
    let catalogue = source_skill_catalogue();

    // Act
    let resolved = resolve_npc_player_hit(
        &npc,
        &player,
        &catalogue,
        NpcAttackKind::Magic,
        "\\Skill\\怪物\\怒雪狂暴.txt",
        &mut rand::rngs::SmallRng::seed_from_u64(3),
    );

    // Assert: GetMagicLife with the [Init] row (no skill attack) and the
    // [Init] 攻击范围, not the one-point unknown-magic fallback.
    let (_, level) = resolved.skill.as_ref().expect("[Init] row");
    assert!(level.attack.is_none());
    assert_eq!(resolved.impact_range, 128);
    assert!(resolved.hit.is_miss || resolved.hit.damage > 1);
}

#[test]
fn monster_magic_level_zero_uses_the_empty_zero_section() {
    // Arrange
    let catalogue = source_skill_catalogue();
    let template = catalogue
        .get_by_id("怪物/怒雪狂暴")
        .expect("selected skill");

    // Act
    let zero = crate::skills::npc_magic_runtime_level(template, 0);
    let one = crate::skills::npc_magic_runtime_level(template, 1);

    // Assert
    assert!(zero.attack.is_none());
    assert_eq!(one.attack.as_ref().map(|a| a.ice), Some(64));
}

#[test]
fn damage_reduction_halves_a_monster_hit() {
    // Arrange
    let npc = owned_attack_npc("npc/hit", "减伤测试", EntityKind::Enemy, 1_000, 1_000);
    let plain = PlayerState {
        level: 80,
        life: 10_000,
        life_max: 10_000,
        ..PlayerState::default()
    };
    let mut covered = plain.clone();
    covered.perks.damage_reduce_pct = 50.0;
    let catalogue = crate::skills::SkillCatalogue::default();
    let hit = |player: &PlayerState| {
        let mut rng = rand::rngs::SmallRng::seed_from_u64(9);
        let kind = NpcAttackKind::Physical;
        resolve_npc_player_hit(&npc, player, &catalogue, kind, "", &mut rng).hit
    };

    // Act
    let [full, half] = [&plain, &covered].map(hit);

    // Assert
    assert!(full.damage > 10, "{}", full.damage);
    assert_eq!(half.damage, covered.perks.reduce(full.damage));
}

#[test]
fn lifesteal_heals_a_share_of_the_damage_up_to_full_life() {
    // Arrange
    let mut player = PlayerState {
        life: 100,
        ..PlayerState::default()
    };
    player.perks.lifesteal_pct = 10.0;

    // Act
    let first = drain_life(&mut player, 500, 200);
    let after_first = player.life;
    let second = drain_life(&mut player, 5_000, 200);
    let third = drain_life(&mut player, 5_000, 200);

    // Assert
    assert_eq!((after_first, player.life), (150, 200));
    assert_eq!((first, second, third), (true, true, false));
}

#[test]
fn full_dander_never_strengthens_the_defender() {
    // Arrange
    let npc = owned_attack_npc("npc/rage", "怒气测试", EntityKind::Enemy, 1_000, 1_000);
    let calm = PlayerState {
        level: 80,
        life: 10_000,
        life_max: 10_000,
        phys_def: 200,
        dander: 0,
        dander_max: 1_000,
        ..PlayerState::default()
    };
    let enraged = PlayerState {
        dander: 1_000,
        ..calm.clone()
    };
    let catalogue = crate::skills::SkillCatalogue::default();

    // Act
    let calm_hit = resolve_npc_player_hit(
        &npc,
        &calm,
        &catalogue,
        NpcAttackKind::Physical,
        "",
        &mut rand::rngs::SmallRng::seed_from_u64(9),
    );
    let enraged_hit = resolve_npc_player_hit(
        &npc,
        &enraged,
        &catalogue,
        NpcAttackKind::Physical,
        "",
        &mut rand::rngs::SmallRng::seed_from_u64(9),
    );

    // Assert
    assert_eq!(calm_hit.hit.damage, enraged_hit.hit.damage);
}

#[test]
fn npc_magic_choice_draws_file_number_one_through_magic_count() {
    // Arrange
    let template = NpcTemplate {
        magic_count: 3,
        // 法术文件2 is absent in the source section.
        magic_files: vec!["\\Skill\\一.txt".into()],
        ..NpcTemplate::default()
    };
    let mut rng = rand::rngs::SmallRng::seed_from_u64(1);

    // Act
    let picks = (0..200)
        .map(|_| crate::world::source_npc_magic_file(&template, &mut rng))
        .collect::<Vec<_>>();

    // Assert
    let empty = picks.iter().filter(|file| file.is_empty()).count();
    assert!(
        empty > 100 && empty < 165,
        "two of three numbers are empty: {empty}"
    );
    assert!(picks.iter().any(|file| file == "\\Skill\\一.txt"));
}

#[test]
fn source_task_drop_view_prefers_canonical_source_log() {
    let mut player = PlayerState::default();
    player.task_vars.insert("task_朱妮被劫".to_string(), 9);
    player
        .task_state
        .source_logs
        .insert("朱妮被劫".to_string(), 0);

    let values = source_drop_task_vars(&player);
    assert_eq!(values.get("task_朱妮被劫"), Some(&0));
}

#[test]
fn shengdi_jue_raises_the_player_crit_rate_at_every_level() {
    // Arrange: the same roll sequence for every 圣地诀 level, so each
    // level's crits are a superset of the previous level's.
    const HITS: usize = 20_200;
    let catalogue = source_skill_catalogue();
    let template = catalogue
        .get_by_id("道家/剑术/002")
        .expect("圣地诀")
        .clone();
    let target = owned_attack_npc("npc/dummy", "木桩", EntityKind::Enemy, 1_000, 1_000);
    let mut crits_per_level = Vec::new();

    for level in 0..=template.max_level {
        let player = PlayerState {
            level: 80,
            phys_atk: 500,
            skills: vec![xlqy3_shared::models::SkillEntry {
                skill_id: template.id.clone(),
                name: template.name.clone(),
                level,
                exp: 0,
                cooldown_ticks: 0,
            }].into(),
            ..PlayerState::default()
        };
        let attacker = effects::effective_player_stats(&player, &catalogue);
        let mut rng = rand::rngs::SmallRng::seed_from_u64(7);

        // Act
        let crits = (0..HITS)
            .filter(|_| {
                resolve_effective_player_npc_hit(
                    &player,
                    attacker,
                    &target,
                    PrimaryDamage::Physical,
                    None,
                    &mut rng,
                )
                .is_crit
            })
            .count();
        crits_per_level.push(crits);
    }

    // Assert: GmRandom(0, 100) < 5 + 会心, i.e. (5 + level) / 101.
    for (level, pair) in crits_per_level.windows(2).enumerate() {
        assert!(
            pair[1] > pair[0],
            "level {} must crit more often than level {level}: {crits_per_level:?}",
            level + 1,
        );
    }
    for (level, &crits) in crits_per_level.iter().enumerate() {
        let p = (5 + level) as f64 / 101.0;
        let expected = HITS as f64 * p;
        let tolerance = 5.0 * (HITS as f64 * p * (1.0 - p)).sqrt();
        assert!(
            (crits as f64 - expected).abs() < tolerance,
            "level {level}: {crits} crits, expected about {expected:.0}",
        );
    }
}

#[test]
fn player_to_npc_hit_uses_the_targets_source_dodge() {
    let mut player = PlayerState::default();
    player.level = 10;
    player.phys_atk = 1_000;
    player.accuracy = 0;

    let mut target = NpcTemplate {
        level: 10,
        life_max: 10_000,
        dodge: 20_000,
        ..NpcTemplate::default()
    };
    let mut rng = rand::rngs::SmallRng::seed_from_u64(42);
    let dodged = resolve_player_npc_physical_hit(&player, &target, &mut rng);
    assert_eq!(dodged.damage, 10);
    assert!(!dodged.is_miss);

    target.dodge = 0;
    let mut rng = rand::rngs::SmallRng::seed_from_u64(42);
    let undodged = resolve_player_npc_physical_hit(&player, &target, &mut rng);
    assert!(undodged.damage > dodged.damage);
}

#[test]
fn reported_damage_is_capped_to_the_targets_current_life() {
    assert_eq!(source_applied_damage(500, 37), 37);
    assert_eq!(source_applied_damage(20, 37), 20);
}

#[test]
fn team_activity_multiplies_only_the_capped_ordinary_reward_base() {
    assert_eq!(source_team_activity_exp(21, 0, 0, 8, 0), 21);
    assert_eq!(source_team_activity_exp(21, 0, 0, 8, 1), 21);
    assert_eq!(source_team_activity_exp(21, 0, 0, 2, 6), 42);
    assert_eq!(source_team_activity_exp(21, 0, 0, 8, 6), 126);

    // Persistent class-three boss: (321 - 300) * 2 + 300. The class
    // bonus comes after the activity multiplier.
    assert_eq!(source_team_activity_exp(321, 3, 0, 2, 6), 342);
    // Temporary/nonpersistent classed NPCs have no selected boss bonus.
    assert_eq!(source_team_activity_exp(21, 3, 1, 2, 6), 42);
}

#[test]
fn web_professions_translate_to_the_source_primary_formula() {
    assert_eq!(
        source_skill_primary(Profession::Buddhist),
        PrimaryDamage::Physical
    );
    assert_eq!(
        source_skill_primary(Profession::Scholar),
        PrimaryDamage::Magical
    );
    assert_eq!(
        source_skill_primary(Profession::Taoist),
        PrimaryDamage::Magical
    );
}

#[test]
fn player_and_npc_secondary_channels_reach_runtime_resolution() {
    let mut player = PlayerState::default();
    player.level = 10;
    player.phys_atk = 100;
    player.accuracy = 0;
    player.fire_atk = 50;
    let target = NpcTemplate {
        level: 10,
        life_max: 10_000,
        phys_def: 0,
        fire_def: 10,
        ..NpcTemplate::default()
    };
    let mut rng = rand::rngs::mock::StepRng::new(100, 0);
    let hit = resolve_player_npc_physical_hit(&player, &target, &mut rng);
    assert!(
        hit.damage == 90 || hit.damage == 140,
        "damage={}",
        hit.damage
    );
}

#[test]
fn magical_percent_skill_keeps_signed_primary_and_flat_fire_values() {
    let mut player = PlayerState::default();
    player.profession = Profession::Taoist;
    player.level = 10;
    player.magic_atk = 200;
    player.accuracy = 0;
    player.fire_atk = 10;
    let target = NpcTemplate {
        level: 10,
        life_max: 10_000,
        fire_def: 5,
        ..NpcTemplate::default()
    };
    let skill = SkillDamage {
        attack: DamageChannels {
            magical: -60,
            fire: 30,
            ..DamageChannels::default()
        },
        percent: true,
    };
    let mut rng = rand::rngs::mock::StepRng::new(100, 0);
    let hit = resolve_player_npc_hit(
        &player,
        &target,
        source_skill_primary(player.profession),
        Some(skill),
        &mut rng,
    );
    assert!(
        hit.damage == 75 || hit.damage == 115,
        "damage={}",
        hit.damage
    );
}

#[test]
fn calibrated_combat_wear_prevents_high_damage_crits_from_breaking_weapons_too_fast() {
    assert_eq!(calibrated_combat_wear_life(50_000, 2_400, 12), 200);
    assert_eq!(calibrated_combat_wear_life(80, 2_400, 12), 80);

    let cat = crate::items::ItemCatalogue::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
    )
    .expect("items");
    let mut player = PlayerState::default();
    let wep = cat.new_slot("幽冥剑", 1).expect("幽冥剑");
    let start_wear = wep.wear;
    player.inventory.equip[7] = Some(wep);
    for _ in 0..10 {
        let out = apply_source_weapon_wear(&mut player, &cat, 50_000);
        assert!(!out.broke);
    }
    let after_10 = player.inventory.equip[7].as_ref().unwrap().wear;
    assert!(
        start_wear - after_10 <= 1,
        "10 huge 50k hits must lose at most 1 wear point (lost {})",
        start_wear - after_10
    );
}
