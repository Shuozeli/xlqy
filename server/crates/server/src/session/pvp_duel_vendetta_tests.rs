//! 切磋 / 仇杀 session rules (docs/design/pvp-duel-vendetta.md §5.1).
//!
//! Each test drives the victim's authenticated `advance_pvp_hit` (or the
//! killer's `deliver_kill_credit`) against a small world, and asserts the
//! damage, death accounting, notices and punishments the original
//! `SpcBeAttackByMpc` (GameServer GameMain.cpp:4957-5103) produces.

use super::*;
use crate::world::{
    CombatSessionEvent, MapInstance, PvpHit, PvpHitSource, PvpKillCredit, RemoteRecallSessionEvent,
    SessionVisibility, World,
};
use std::sync::OnceLock;
use tokio::sync::{broadcast, mpsc};
use xlqy3_shared::wu_xing::WuXing;

const MAP: &str = "切磋仇杀测试地图";
const VICTIM: &str = "受害者";
const KILLER: &str = "攻击者";

fn data() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn task_ir() -> crate::task_ir::TaskIrCatalogue {
    static IR: OnceLock<crate::task_ir::TaskIrCatalogue> = OnceLock::new();
    IR.get_or_init(|| crate::task_ir::TaskIrCatalogue::load(&data()).expect("task IR"))
        .clone()
}

fn items() -> &'static crate::items::ItemCatalogue {
    static ITEMS: OnceLock<crate::items::ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| crate::items::ItemCatalogue::load(&data()).expect("items"))
}

fn fighter(name: &str, level: u8, pk: i32, x: u16) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: x,
            y: 320,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: level,
            exp: 1_000_000,
            numen: 10_000,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            speed: 5,
            life_max: 1_000,
            thew_max: 100,
            mana_max: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 1_000,
            thew: 100,
            mana: 100,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 100_000,
            ..Default::default()
        },
        standing: xlqy3_shared::models::PlayerStanding {
            pk: pk,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn victim(level: u8, pk: i32) -> PlayerState {
    fighter(VICTIM, level, pk, 320)
}

fn killer(level: u8, pk: i32) -> PlayerState {
    fighter(KILLER, level, pk, 340)
}

struct Arena {
    world: SharedWorld,
    killer_events: mpsc::UnboundedReceiver<CombatSessionEvent>,
    killer_remote: mpsc::UnboundedReceiver<RemoteRecallSessionEvent>,
    map_events: broadcast::Receiver<S2cMsg>,
}

fn put_online(world: &mut World, player: &PlayerState) {
    let mut online = player.clone();
    let (epoch, now) = (world.movement_timer_epoch, world.simulation_clock.now());
    crate::movement::reset_runtime(&mut online, epoch, now);
    world.online.insert(player.name.clone(), online);
}

fn base_world(map_pk_mode: u8, skills: crate::skills::SkillCatalogue) -> World {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(MAP, 40, 40, vec![0; 40 * 40]);
    let mut world = World::new(
        HashMap::new(),
        skills,
        passability,
        crate::mounts::MountCatalogue::load(&data()).unwrap(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data()).expect("items");
    world.data_mut().task_ir = Some(task_ir());
    let clock = engine_clock::controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    world.set_simulation_clock(clock);
    let mut map = MapInstance::new(MAP.into());
    map.pk_mode = map_pk_mode;
    world.maps.insert(MAP.into(), map);
    world
}

fn arena_with(
    victim: &PlayerState,
    killer: &PlayerState,
    map_pk_mode: u8,
    prepare: impl FnOnce(&mut World),
) -> Arena {
    let mut world = base_world(map_pk_mode, crate::skills::SkillCatalogue::default());
    put_online(&mut world, victim);
    put_online(&mut world, killer);
    let (events_tx, killer_events) = mpsc::unbounded_channel();
    world
        .mailboxes
        .combat
        .attach(killer.name.clone(), events_tx);
    let (remote_tx, killer_remote) = mpsc::unbounded_channel();
    world
        .mailboxes
        .remote_recall
        .attach(killer.name.clone(), remote_tx);
    let map_events = world.maps[MAP].observe();
    prepare(&mut world);
    Arena {
        world: crate::world::share(world),
        killer_events,
        killer_remote,
        map_events,
    }
}

fn arena(victim: &PlayerState, killer: &PlayerState, map_pk_mode: u8) -> Arena {
    arena_with(victim, killer, map_pk_mode, |_| {})
}

fn basic_hit(killer: &PlayerState, damage: i32) -> PvpHit {
    PvpHit {
        target_player: VICTIM.into(),
        attacker_name: killer.name.clone(),
        attacker_entity_id: crate::world::player_entity_id(&killer.name),
        map_id: MAP.into(),
        action_kind: ActionKind::BasicAttack,
        ability: String::new(),
        attacker_x: killer.location.x,
        attacker_y: killer.location.y,
        direction: 0,
        damage,
        shield_remaining: 0,
        critical: false,
        is_miss: false,
        element: WuXing::default(),
        source: PvpHitSource::Basic,
    }
}

async fn strike(victim: &mut PlayerState, arena: &Arena, hit: PvpHit) -> Vec<S2cMsg> {
    let mut revision = 0;
    advance_pvp_hit("pvp-test", &mut revision, victim, &arena.world, "", hit)
        .await
        .expect("PvP hit transaction")
}

fn system_texts(messages: &[S2cMsg]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn drained_texts(receiver: &mut broadcast::Receiver<S2cMsg>) -> Vec<String> {
    let mut texts = Vec::new();
    while let Ok(message) = receiver.try_recv() {
        if let S2cMsg::Chat { text, .. } = message {
            texts.push(text);
        }
    }
    texts
}

fn kill_credits(arena: &mut Arena) -> Vec<PvpKillCredit> {
    let mut credits = Vec::new();
    while let Ok(event) = arena.killer_remote.try_recv() {
        if let RemoteRecallSessionEvent::PvpKill(credit) = event {
            credits.push(credit);
        }
    }
    credits
}

fn charm() -> xlqy3_shared::models::ItemSlot {
    items()
        .new_slot(crate::social::PROTECTION_CHARM, 1)
        .unwrap_or_else(|_| xlqy3_shared::models::ItemSlot {
            name: crate::social::PROTECTION_CHARM.into(),
            quantity: 1,
            ..xlqy3_shared::models::ItemSlot::default()
        })
}

fn substitute_token(count: u16) -> xlqy3_shared::models::ItemSlot {
    items()
        .new_slot("替身符", count)
        .unwrap_or_else(|_| xlqy3_shared::models::ItemSlot {
            name: "替身符".into(),
            quantity: count,
            ..xlqy3_shared::models::ItemSlot::default()
        })
}

// ── §5.1 #1 / #2 / #3: 切磋 ──────────────────────────────────────────────────

#[tokio::test]
async fn teammates_in_mutual_duel_take_no_damage() {
    // Arrange
    let mut target = victim(10, crate::social::PK_MODE_DUEL);
    let attacker = killer(10, crate::social::PK_MODE_DUEL);
    let arena = arena_with(&target, &attacker, 0, |world| {
        world.parties.create(&attacker);
        world.parties.accept_invite(KILLER, &target);
    });

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert!(messages.is_empty());
    assert_eq!(target.pools.life, 1_000);
}

#[tokio::test]
async fn town_mutual_duel_damages_and_kills_without_any_criminal_accounting() {
    // Arrange
    let mut target = victim(10, crate::social::PK_MODE_DUEL);
    let mut attacker = killer(10, crate::social::PK_MODE_DUEL);
    attacker.standing.honor = 5; // red-named killers stay unpunished in a duel (§7 Q1)
    target.relations.friends = vec![KILLER.into()];
    let mut arena = arena(&target, &attacker, 0);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert
    assert!(target.actor.dead);
    assert_eq!(target.progress.exp, 1_000_000, "no SpcDiePunish");
    assert_eq!(target.wallet.gold, 100_000);
    assert!(target.relations.enemies.is_empty(), "no automatic 仇人");
    assert!(system_texts(&messages)
        .iter()
        .all(|text| !text.contains("杀死了")));
    assert!(kill_credits(&mut arena).is_empty(), "no PK value");
    let rewards: Vec<_> = std::iter::from_fn(|| arena.killer_events.try_recv().ok()).collect();
    assert!(
        rewards.is_empty(),
        "no remake-only 你击败了 message (§7 Q7)"
    );
}

#[tokio::test]
async fn town_duel_against_a_peaceful_player_is_refused() {
    // Arrange
    let mut target = victim(40, crate::social::PK_MODE_PEACE);
    let attacker = killer(40, crate::social::PK_MODE_DUEL);
    let arena = arena(&target, &attacker, 0);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert!(messages.is_empty());
    assert_eq!(target.pools.life, 1_000);
}

#[tokio::test]
async fn town_feud_is_refused() {
    // Arrange
    let mut target = victim(40, crate::social::PK_MODE_FEUD);
    let attacker = killer(40, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 0);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert!(messages.is_empty());
    assert_eq!(target.pools.life, 1_000);
}

// ── §5.1 #4–#7: 仇杀 eligibility ────────────────────────────────────────────

#[tokio::test]
async fn level_29_feud_attacker_cannot_hurt_level_30() {
    // Arrange
    let mut target = victim(30, crate::social::PK_MODE_PEACE);
    let attacker = killer(29, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 1);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert_eq!(target.pools.life, 1_000);
}

#[tokio::test]
async fn field_feud_hurts_a_peaceful_player() {
    // Arrange
    let mut target = victim(30, crate::social::PK_MODE_PEACE);
    let attacker = killer(30, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 1);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert_eq!(target.pools.life, 900);
}

#[tokio::test]
async fn protection_charm_blocks_feud_damage_without_being_consumed() {
    // Arrange
    let mut target = victim(30, crate::social::PK_MODE_PEACE);
    target.inventory.bag[0] = Some(charm());
    let attacker = killer(30, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 1);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert!(messages.is_empty());
    assert_eq!(target.pools.life, 1_000);
    assert_eq!(
        target.inventory.bag[0].as_ref().map(|item| item.quantity),
        Some(1)
    );
}

#[tokio::test]
async fn disabled_feud_config_blocks_field_feud_damage() {
    // Arrange
    let mut target = victim(30, crate::social::PK_MODE_PEACE);
    let attacker = killer(30, crate::social::PK_MODE_FEUD);
    let arena = arena_with(&target, &attacker, 1, |world| {
        world.data_mut().pk_rules.allow_feud = false;
    });

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert_eq!(target.pools.life, 1_000);
}

#[tokio::test]
async fn peaceful_player_striking_back_kills_feud_attacker_without_gaining_pk_value() {
    // Arrange: the feud player is now the victim of the peaceful one.
    let mut feud = victim(35, crate::social::PK_MODE_FEUD);
    let peaceful = killer(35, crate::social::PK_MODE_PEACE);
    let mut arena = arena(&feud, &peaceful, 1);

    // Act
    strike(&mut feud, &arena, basic_hit(&peaceful, 5_000)).await;

    // Assert
    assert!(feud.actor.dead);
    assert!(kill_credits(&mut arena).is_empty());
}

#[tokio::test]
async fn same_guild_and_partner_cannot_feud() {
    // Arrange
    let mut guild_mate = victim(35, crate::social::PK_MODE_PEACE);
    guild_mate.relations.guild_name = "同一帮".into();
    let mut attacker = killer(35, crate::social::PK_MODE_FEUD);
    attacker.relations.guild_name = "同一帮".into();
    let guild_arena = arena(&guild_mate, &attacker, 1);
    let mut partner = victim(35, crate::social::PK_MODE_PEACE);
    partner.relations.partner = KILLER.into();
    let plain_killer = killer(35, crate::social::PK_MODE_FEUD);
    let partner_arena = arena(&partner, &plain_killer, 1);

    // Act
    strike(&mut guild_mate, &guild_arena, basic_hit(&attacker, 100)).await;
    strike(&mut partner, &partner_arena, basic_hit(&plain_killer, 100)).await;

    // Assert
    assert_eq!((guild_mate.pools.life, partner.pools.life), (1_000, 1_000));
}

#[tokio::test]
async fn hidden_gm_neither_deals_nor_takes_damage() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_DUEL);
    let mut attacker = killer(35, crate::social::PK_MODE_DUEL);
    attacker.clocks.source_flags[crate::source_flags::HIDE] = 600;
    let arena = arena(&target, &attacker, 1);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert_eq!(target.pools.life, 1_000);
}

// ── §5.1 #8–#11: 仇杀 death ─────────────────────────────────────────────────

#[tokio::test]
async fn feud_kill_of_a_white_player_credits_pk_value_notices_and_enemy() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_PEACE);
    target.relations.friends = vec!["好友".into()];
    target.relations.guild_name = "受害帮".into();
    let attacker = killer(35, crate::social::PK_MODE_FEUD);
    let (friend_tx, mut friend_rx) = mpsc::unbounded_channel();
    let (mate_tx, mut mate_rx) = mpsc::unbounded_channel();
    let (guild_tx, mut guild_rx) = mpsc::unbounded_channel();
    let teammate = fighter("队友", 35, 0, 600);
    let victim_state = target.clone();
    let mut arena = arena_with(&target, &attacker, 1, |world| {
        world.mailboxes.messages.attach("好友".into(), friend_tx);
        world.mailboxes.messages.attach("队友".into(), mate_tx);
        world.mailboxes.messages.attach("帮友".into(), guild_tx);
        world.parties.create(&victim_state);
        world.parties.accept_invite(VICTIM, &teammate);
        world.guilds.guilds.insert(
            "受害帮".into(),
            crate::guild::Guild {
                name: "受害帮".into(),
                master: VICTIM.into(),
                level: 1,
                exp: 0,
                fame: 0,
                money: 0,
                members: HashMap::new(),
                member_order: vec![VICTIM.into(), "帮友".into()],
                notices: Vec::new(),
            },
        );
    });

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert
    assert!(target.actor.dead);
    assert!(system_texts(&messages).contains(&format!("你被『{KILLER}』杀死了")));
    assert_eq!(target.relations.enemies, [KILLER]);
    assert!(target.progress.exp < 1_000_000, "SpcDiePunish applied");
    assert_eq!(
        kill_credits(&mut arena),
        [PvpKillCredit {
            killer: KILLER.into(),
            victim: VICTIM.into(),
            map_id: MAP.into(),
            honor: 1,
        }]
    );
    let chat = |receiver: &mut mpsc::UnboundedReceiver<S2cMsg>| loop {
        match receiver.try_recv() {
            Ok(S2cMsg::Chat { text, .. }) => break text,
            Ok(_) => continue,
            Err(error) => panic!("expected a notice, got {error:?}"),
        }
    };
    assert_eq!(
        chat(&mut friend_rx),
        format!("你的好友『{VICTIM}』被『{KILLER}』杀死了")
    );
    assert_eq!(
        chat(&mut mate_rx),
        format!("你的队友『{VICTIM}』被『{KILLER}』杀死了")
    );
    assert_eq!(
        chat(&mut guild_rx),
        format!("本门『{VICTIM}』被『{KILLER}』杀死了")
    );
}

#[tokio::test]
async fn killer_six_levels_above_a_white_victim_skips_the_punishment_but_not_the_notices() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_PEACE);
    let attacker = killer(41, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 1);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert
    assert!(target.actor.dead);
    assert_eq!(
        (target.progress.exp, target.wallet.gold),
        (1_000_000, 100_000)
    );
    assert_eq!(target.relations.enemies, [KILLER]);
    assert!(system_texts(&messages).contains(&format!("你被『{KILLER}』杀死了")));
}

#[tokio::test]
async fn killer_five_levels_above_punishes_the_victim() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_PEACE);
    let attacker = killer(40, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 1);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert: band PK<3 loses 1/1000 EXP (≤10,000) and 1% gold (≤10,000).
    assert_eq!(target.progress.exp, 1_000_000 - 1_000);
    assert_eq!(target.wallet.gold, 100_000 - 1_000);
}

#[tokio::test]
async fn substitute_token_is_consumed_instead_of_the_punishment() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_PEACE);
    target.inventory.bag[3] = Some(substitute_token(2));
    let attacker = killer(35, crate::social::PK_MODE_FEUD);
    let arena = arena(&target, &attacker, 1);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert
    assert_eq!(
        (target.progress.exp, target.wallet.gold),
        (1_000_000, 100_000)
    );
    assert_eq!(
        target.inventory.bag[3].as_ref().map(|item| item.quantity),
        Some(1)
    );
    assert!(system_texts(&messages).contains(&format!("你被『{KILLER}』杀死了")));
}

#[tokio::test]
async fn killing_a_wanted_criminal_exiles_them_with_a_world_announcement() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_PEACE);
    target.standing.honor = 24;
    let attacker = killer(35, crate::social::PK_MODE_PEACE);
    let mut arena = arena(&target, &attacker, 1);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert
    assert!(target.actor.dead);
    assert_eq!(
        target.clocks.source_flags[crate::source_flags::PUNISH],
        6 * 3_600
    );
    assert_eq!(target.location.return_map, crate::social::PRISON_MAP);
    assert!(drained_texts(&mut arena.map_events).contains(&format!(
        "通缉犯『{VICTIM}』被『{KILLER}』捉拿归案并流放6小时"
    )));
    assert!(
        kill_credits(&mut arena).is_empty(),
        "red victims give no PK value"
    );
}

// ── §5.1 #12: personal arena ─────────────────────────────────────────────────

#[tokio::test]
async fn personal_arena_kill_grants_exp_and_world_announcement_without_punishment() {
    // Arrange
    let mut target = victim(40, crate::social::PK_MODE_PEACE);
    let attacker = killer(45, crate::social::PK_MODE_PEACE);
    let mut arena = arena(&target, &attacker, 4);

    // Act
    let messages = strike(&mut target, &arena, basic_hit(&attacker, 5_000)).await;

    // Assert
    assert!(target.actor.dead);
    assert_eq!(target.progress.exp, 1_000_000);
    assert!(target.relations.enemies.is_empty());
    assert!(system_texts(&messages)
        .iter()
        .all(|text| !text.contains("杀死了")));
    let exp = match arena.killer_events.try_recv() {
        Ok(CombatSessionEvent::Reward(reward)) => reward.exp,
        other => panic!("expected the arena reward, got {other:?}"),
    };
    assert_eq!(exp, 40 * 40);
    assert!(drained_texts(&mut arena.map_events).contains(&format!(
        "『{KILLER}』在比武中战胜『{VICTIM}』，获得1600经验"
    )));
}

#[tokio::test]
async fn personal_arena_requires_the_same_level_bracket() {
    // Arrange
    let mut target = victim(59, crate::social::PK_MODE_PEACE);
    let attacker = killer(60, crate::social::PK_MODE_PEACE);
    let arena = arena(&target, &attacker, 4);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    assert_eq!(target.pools.life, 1_000);
}

// ── Killer side: AddSpcHonor ─────────────────────────────────────────────────

async fn credit(player: &mut PlayerState, world: &SharedWorld, honor: i32) -> Vec<S2cMsg> {
    let mut revision = 0;
    let mut writer = crate::session::Out::new();
    let mut map_rx = None;
    let mut visibility = SessionVisibility::new(&player.name, &player.location.map, 0, 0, &[]);
    pvp::deliver_kill_credit(
        "pvp-test",
        &mut revision,
        player,
        world,
        &mut writer,
        &mut map_rx,
        &mut visibility,
        PvpKillCredit {
            killer: player.name.clone(),
            victim: VICTIM.into(),
            map_id: player.location.map.clone(),
            honor,
        },
    )
    .await
    .expect("kill credit");
    crate::session::outgoing::game_messages(&writer)
}

#[tokio::test]
async fn kill_credit_adds_pk_value_and_announces_wanted_above_twenty() {
    // Arrange
    let target = victim(35, crate::social::PK_MODE_PEACE);
    let mut attacker = killer(35, crate::social::PK_MODE_FEUD);
    attacker.standing.honor = 20;
    let mut arena = arena(&target, &attacker, 1);

    // Act
    let frames = credit(&mut attacker, &arena.world, 1).await;

    // Assert
    assert_eq!(attacker.standing.honor, 21);
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::PkUpdate { honor: 21, .. })));
    assert!(
        drained_texts(&mut arena.map_events).contains(&format!("『{KILLER}』因杀人过多被系统通缉"))
    );
    assert_eq!(attacker.location.map, MAP);
}

#[tokio::test]
async fn kill_credit_at_the_prison_value_exiles_and_moves_the_killer() {
    // Arrange
    let target = victim(35, crate::social::PK_MODE_PEACE);
    let mut attacker = killer(35, crate::social::PK_MODE_FEUD);
    attacker.standing.honor = 99;
    let portals = crate::teleport::SourcePortalCatalogue::load(&data()).expect("portals");
    let prison = portals
        .resolve_script_map(crate::social::PRISON_MAP)
        .expect("prison map")
        .to_string();
    let prison_map = prison.clone();
    let mut arena = arena_with(&target, &attacker, 1, |world| {
        world.data_mut().source_portals = portals;
        world
            .maps
            .insert(prison_map.clone(), MapInstance::new(prison_map));
    });

    // Act
    let frames = credit(&mut attacker, &arena.world, 1).await;

    // Assert
    assert_eq!(attacker.standing.honor, 100);
    assert_eq!(
        attacker.clocks.source_flags[crate::source_flags::PUNISH],
        25 * 3_600
    );
    assert_eq!(
        (
            attacker.location.map.as_str(),
            attacker.location.x,
            attacker.location.y
        ),
        (
            prison.as_str(),
            crate::social::PRISON_X,
            crate::social::PRISON_Y
        )
    );
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::EnterMap { map_id, .. } if *map_id == prison)));
    assert!(drained_texts(&mut arena.map_events)
        .contains(&format!("『{KILLER}』因杀人过多被系统流放25小时")));
}

// ── Rebound and owned actors ────────────────────────────────────────────────

#[tokio::test]
async fn physical_rebound_returns_damage_to_the_attacking_player() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_DUEL);
    target.effects.values[crate::effects::VALUE_REBOUND_ATTACK] = 50;
    let attacker = killer(35, crate::social::PK_MODE_DUEL);
    let mut arena = arena(&target, &attacker, 1);

    // Act
    strike(&mut target, &arena, basic_hit(&attacker, 100)).await;

    // Assert
    match arena.killer_events.try_recv() {
        Ok(CombatSessionEvent::PlayerHit(hit)) => {
            assert_eq!((hit.target_player.as_str(), hit.damage), (KILLER, 50));
            assert!(matches!(hit.source, PvpHitSource::Rebound));
        }
        other => panic!("expected a rebound hit, got {other:?}"),
    }
}

#[tokio::test]
async fn a_rebound_hit_never_rebounds_again() {
    // Arrange: the original attacker now receives the reflection.
    let mut target = victim(35, crate::social::PK_MODE_DUEL);
    target.effects.values[crate::effects::VALUE_REBOUND_ATTACK] = 50;
    let reflector = killer(35, crate::social::PK_MODE_DUEL);
    let mut arena = arena(&target, &reflector, 1);
    let mut hit = basic_hit(&reflector, 40);
    hit.source = PvpHitSource::Rebound;

    // Act
    strike(&mut target, &arena, hit).await;

    // Assert
    assert_eq!(target.pools.life, 960);
    assert!(arena.killer_events.try_recv().is_err());
}

#[tokio::test]
async fn pet_hits_on_a_duelling_player_land_for_the_owner() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_DUEL);
    let owner = killer(35, crate::social::PK_MODE_DUEL);
    let target_id = crate::world::player_entity_id(VICTIM);
    let mut pet = crate::world::source_instance(
        xlqy3_shared::models::NpcTemplate {
            name: "宠物".into(),
            level: 10,
            life_max: 100,
            ..Default::default()
        },
        "pet/攻击者",
        EntityKind::Pet,
        "",
        0,
        xlqy3_shared::models::EntityInteraction::Unspecified,
        0,
        0,
        0,
        false,
        330,
        320,
        Default::default(),
    );
    pet.owner_name = KILLER.into();
    pet.state = EntityState::Attack;
    pet.owned_target_id = target_id;
    pet.hp = 100;
    let pet_id = pet.id.clone();
    let arena = arena_with(&target, &owner, 1, |world| {
        world.maps.get_mut(MAP).unwrap().npcs.push(pet);
    });
    let mut hit = basic_hit(&owner, 100);
    hit.attacker_entity_id = pet_id;
    hit.attacker_x = 330;
    hit.source = PvpHitSource::Owned;

    // Act
    strike(&mut target, &arena, hit).await;

    // Assert
    assert_eq!(target.pools.life, 900);
}

// ── §5.1 #15: skills (SpcPkMpc / DelSpcHurt) ─────────────────────────────────

const LOCKED_SKILL: &str = "释家/武道/001";

fn skill_world(victim: &PlayerState, caster: &PlayerState, map_pk_mode: u8) -> World {
    let skills = crate::skills::SkillCatalogue::load_required(&data()).unwrap();
    let mut world = base_world(map_pk_mode, skills);
    put_online(&mut world, victim);
    put_online(&mut world, caster);
    world
}

fn skill_caster(pk: i32) -> PlayerState {
    let mut caster = killer(35, pk);
    caster.profile.profession = xlqy3_shared::models::Profession::Buddhist;
    caster.skills = vec![xlqy3_shared::models::SkillEntry {
        skill_id: LOCKED_SKILL.into(),
        name: "无相退魔斩".into(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    }];
    caster
}

fn locked_cast(caster: &PlayerState) -> crate::world::pvp_skill::PvpSkillCast {
    crate::world::pvp_skill::PvpSkillCast {
        caster_name: caster.name.clone(),
        map_id: MAP.into(),
        skill_id: LOCKED_SKILL.into(),
        caster_x: caster.location.x,
        caster_y: caster.location.y,
        dest_x: 320,
        dest_y: 320,
        target_player: VICTIM.into(),
    }
}

#[tokio::test]
async fn attack_skill_on_a_duelling_player_resolves_into_a_victim_hit() {
    // Arrange
    let target = victim(35, crate::social::PK_MODE_DUEL);
    let caster = skill_caster(crate::social::PK_MODE_DUEL);
    let mut world = skill_world(&target, &caster, 0);
    let (victim_tx, mut victim_rx) = mpsc::unbounded_channel();
    world.mailboxes.combat.attach(VICTIM.into(), victim_tx);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);

    // Act
    world.queue_spc_pk_mpc(&locked_cast(&caster));
    world.resolve_due_pvp_hurts(&mut rng);
    let early = victim_rx.try_recv().is_err();
    world.resolve_due_pvp_hurts(&mut rng);

    // Assert: a locked skill queues one hurt with source delay 2.
    assert!(early);
    match victim_rx.try_recv() {
        Ok(CombatSessionEvent::PlayerHit(hit)) => {
            assert_eq!(hit.attacker_name, KILLER);
            assert!(hit.damage > 0);
            assert!(matches!(hit.source, PvpHitSource::Skill { .. }));
        }
        other => panic!("expected a skill hit, got {other:?}"),
    }
}

#[tokio::test]
async fn attack_skill_on_a_non_pk_player_queues_nothing() {
    // Arrange
    let target = victim(35, crate::social::PK_MODE_PEACE);
    let caster = skill_caster(crate::social::PK_MODE_DUEL);
    let mut world = skill_world(&target, &caster, 0);

    // Act
    world.queue_spc_pk_mpc(&locked_cast(&caster));

    // Assert
    assert!(world.pending_pvp_hurts.is_empty());
}

#[tokio::test]
async fn skill_hurt_misses_a_victim_who_moved_out_of_range() {
    // Arrange
    let target = victim(35, crate::social::PK_MODE_DUEL);
    let caster = skill_caster(crate::social::PK_MODE_DUEL);
    let mut world = skill_world(&target, &caster, 0);
    let (victim_tx, mut victim_rx) = mpsc::unbounded_channel();
    world.mailboxes.combat.attach(VICTIM.into(), victim_tx);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);
    world.queue_spc_pk_mpc(&locked_cast(&caster));
    world.online.get_mut(VICTIM).unwrap().location.x = 2_000;

    // Act
    world.resolve_due_pvp_hurts(&mut rng);
    world.resolve_due_pvp_hurts(&mut rng);

    // Assert
    assert!(victim_rx.try_recv().is_err());
    assert!(world.pending_pvp_hurts.is_empty());
}

#[tokio::test]
async fn resolved_skill_hit_damages_the_duelling_victim_session() {
    // Arrange
    let mut target = victim(35, crate::social::PK_MODE_DUEL);
    let caster = skill_caster(crate::social::PK_MODE_DUEL);
    let mut world = skill_world(&target, &caster, 0);
    let (victim_tx, mut victim_rx) = mpsc::unbounded_channel();
    world.mailboxes.combat.attach(VICTIM.into(), victim_tx);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(7);
    world.queue_spc_pk_mpc(&locked_cast(&caster));
    world.resolve_due_pvp_hurts(&mut rng);
    world.resolve_due_pvp_hurts(&mut rng);
    let Ok(CombatSessionEvent::PlayerHit(hit)) = victim_rx.try_recv() else {
        panic!("skill hit");
    };
    let damage = hit.damage.min(1_000);
    let shared = crate::world::share(world);
    let mut revision = 0;

    // Act
    advance_pvp_hit("pvp-test", &mut revision, &mut target, &shared, "", hit)
        .await
        .expect("skill hit transaction");

    // Assert
    assert_eq!(target.pools.life, 1_000 - damage);
}
