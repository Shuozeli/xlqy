//! 洗练: roll, keep, discard, pity, locks, broadcast and stats.
use super::*;
use crate::items::ItemCatalogue;
use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use std::sync::OnceLock;

const STONE: &str = "洗练石";

struct Catalogues {
    items: ItemCatalogue,
    rules: RefineRules,
}

fn catalogues() -> &'static Catalogues {
    static CATALOGUES: OnceLock<Catalogues> = OnceLock::new();
    CATALOGUES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        Catalogues {
            rules: RefineRules::load(&data, &items).expect("refine rules"),
            items,
        }
    })
}

fn context() -> RefineContext<'static> {
    RefineContext {
        rules: &catalogues().rules,
        today: 20_000,
    }
}

fn weapon(item_class: i32) -> ItemSlot {
    let mut item = catalogues().items.new_slot("霜冥刃", 1).expect("weapon");
    item.item_class = item_class;
    item.source_instance_id = 41;
    item
}

fn player_with(item: ItemSlot, stones: u16) -> PlayerState {
    let mut player = PlayerState {
        name: "洗练者".into(),
        ..PlayerState::default()
    };
    player.inventory.craft[0] = Some(item);
    if stones > 0 {
        player.inventory.bag[0] = Some(catalogues().items.new_slot(STONE, stones).expect("stones"));
    }
    player
}

fn line(stat: RefineStat, tier: RefineTier, value: i32) -> RefineLine {
    RefineLine { stat, tier, value }
}

fn stones_left(player: &PlayerState) -> u16 {
    player.inventory.bag[0]
        .as_ref()
        .map_or(0, |stack| stack.quantity)
}

#[test]
fn a_roll_fills_every_slot_of_an_immortal_item_and_spends_one_stone() {
    // Arrange
    let mut player = player_with(weapon(3), 5);

    // Act
    let rolled = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(1),
    )
    .expect("roll");

    // Assert
    assert_eq!(rolled.pending.candidate.len(), 2);
    assert_eq!(rolled.pending.item_id, 41);
    assert_eq!(stones_left(&player), 4);
    assert!(player.equipment_progress.refine_rolls_since_purple <= 1);
    assert!(player.inventory.craft[0]
        .as_ref()
        .unwrap()
        .refine_lines
        .is_empty());
    for candidate in &rolled.pending.candidate {
        let (_, ranges) = catalogues()
            .rules
            .stats
            .iter()
            .find(|(stat, _)| *stat == candidate.stat)
            .unwrap();
        let tier_index = RefineTier::ALL
            .iter()
            .position(|tier| *tier == candidate.tier)
            .unwrap();
        let (min, max) = ranges[tier_index];
        assert!((min..=max).contains(&candidate.value));
    }
}

#[test]
fn an_artifact_has_three_lines_and_other_classes_none() {
    // Arrange
    let mut artifact = player_with(weapon(4), 5);
    let mut treasure = player_with(weapon(2), 5);

    // Act
    let rolled = roll(
        context(),
        &mut artifact,
        None,
        0,
        &mut StdRng::seed_from_u64(2),
    );
    let rejected = roll(
        context(),
        &mut treasure,
        None,
        0,
        &mut StdRng::seed_from_u64(2),
    );

    // Assert
    assert_eq!(rolled.expect("roll").pending.candidate.len(), 3);
    assert_eq!(
        rejected.expect_err("宝器").0,
        EquipmentRefineReject::NotRefinable
    );
    assert_eq!(stones_left(&treasure), 5);
}

#[test]
fn keep_replaces_the_lines_and_logs_it() {
    // Arrange
    let mut player = player_with(weapon(3), 5);
    let rolled = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(3),
    )
    .unwrap();

    // Act
    let kept = keep(context(), &mut player, Some(&rolled.pending));

    // Assert
    assert!(kept.is_ok());
    assert_eq!(
        player.inventory.craft[0].as_ref().unwrap().refine_lines,
        rolled.pending.candidate
    );
    assert_eq!(player.event_log.len(), 1);
}

#[test]
fn a_second_roll_with_a_pending_candidate_is_refused_without_spending() {
    // Arrange
    let mut player = player_with(weapon(3), 5);
    let rolled = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(4),
    )
    .unwrap();

    // Act
    let again = roll(
        context(),
        &mut player,
        Some(&rolled.pending),
        0,
        &mut StdRng::seed_from_u64(5),
    );

    // Assert
    assert_eq!(
        again.expect_err("pending").0,
        EquipmentRefineReject::CandidatePending
    );
    assert_eq!(stones_left(&player), 4);
}

#[test]
fn keep_after_the_item_changed_is_stale() {
    // Arrange
    let mut player = player_with(weapon(3), 5);
    let rolled = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(6),
    )
    .unwrap();
    player.inventory.craft[0]
        .as_mut()
        .unwrap()
        .source_instance_id = 99;

    // Act
    let kept = keep(context(), &mut player, Some(&rolled.pending));

    // Assert
    assert_eq!(kept.expect_err("stale").0, EquipmentRefineReject::Stale);
    assert!(player.inventory.craft[0]
        .as_ref()
        .unwrap()
        .refine_lines
        .is_empty());
}

#[test]
fn keep_without_a_candidate_is_refused() {
    // Arrange
    let mut player = player_with(weapon(3), 5);

    // Act
    let kept = keep(context(), &mut player, None);

    // Assert
    assert_eq!(
        kept.expect_err("none").0,
        EquipmentRefineReject::NoCandidate
    );
}

#[test]
fn a_locked_line_is_copied_and_costs_one_more_stone() {
    // Arrange
    let mut item = weapon(4);
    let locked = line(RefineStat::IceAttack, RefineTier::Gold, 60);
    item.refine_lines = vec![
        locked,
        line(RefineStat::DodgePercent, RefineTier::White, 1),
        line(RefineStat::LifePercent, RefineTier::White, 2),
    ];
    let mut player = player_with(item, 5);

    // Act
    let rolled = roll(
        context(),
        &mut player,
        None,
        0b001,
        &mut StdRng::seed_from_u64(7),
    )
    .expect("roll");

    // Assert
    assert_eq!(rolled.pending.candidate[0], locked);
    assert_eq!(rolled.stones, 2);
    assert_eq!(stones_left(&player), 3);
}

#[test]
fn locking_a_missing_line_or_every_slot_is_invalid() {
    // Arrange
    let mut item = weapon(3);
    item.refine_lines = vec![
        line(RefineStat::IceAttack, RefineTier::Blue, 12),
        line(RefineStat::FireAttack, RefineTier::Blue, 12),
    ];
    let mut full = player_with(item, 9);
    let mut empty = player_with(weapon(3), 9);

    // Act
    let all_locked = roll(
        context(),
        &mut full,
        None,
        0b11,
        &mut StdRng::seed_from_u64(8),
    );
    let missing = roll(
        context(),
        &mut empty,
        None,
        0b01,
        &mut StdRng::seed_from_u64(8),
    );

    // Assert
    assert_eq!(
        all_locked.expect_err("all").0,
        EquipmentRefineReject::LockInvalid
    );
    assert_eq!(
        missing.expect_err("missing").0,
        EquipmentRefineReject::LockInvalid
    );
}

#[test]
fn too_few_stones_are_refused_with_the_count() {
    // Arrange
    let mut player = player_with(weapon(3), 0);

    // Act
    let rejected = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(9),
    );

    // Assert
    assert_eq!(
        rejected.expect_err("short"),
        (
            EquipmentRefineReject::StoneShort,
            "洗练石不足1个".to_string()
        )
    );
}

#[test]
fn twenty_rolls_without_purple_force_at_least_purple() {
    // Arrange
    let rules = &catalogues().rules;
    let progress = EquipmentProgress {
        refine_rolls_since_purple: rules.purple_after,
        ..EquipmentProgress::default()
    };

    // Act: many seeds, each starting from a full purple pity.
    let tiers = (0..200_u64)
        .map(|seed| {
            let mut fresh = progress.clone();
            let candidate = roll_candidate(
                rules,
                &mut fresh,
                &[],
                2,
                0,
                &mut StdRng::seed_from_u64(seed),
            );
            (candidate[0].tier, fresh.refine_rolls_since_purple)
        })
        .collect::<Vec<_>>();

    // Assert
    assert!(tiers
        .iter()
        .all(|(tier, since)| *tier >= RefineTier::Purple && *since == 0));
}

#[test]
fn one_hundred_rolls_without_gold_force_gold() {
    // Arrange
    let rules = &catalogues().rules;
    let mut progress = EquipmentProgress {
        refine_rolls_since_purple: 3,
        refine_rolls_since_gold: rules.gold_after,
        ..EquipmentProgress::default()
    };

    // Act
    let candidate = roll_candidate(
        rules,
        &mut progress,
        &[],
        3,
        0,
        &mut StdRng::seed_from_u64(11),
    );

    // Assert
    assert_eq!(candidate[0].tier, RefineTier::Gold);
    assert_eq!(
        (
            progress.refine_rolls_since_purple,
            progress.refine_rolls_since_gold
        ),
        (0, 0)
    );
}

#[test]
fn rolls_without_purple_advance_both_counters() {
    // Arrange: a seed whose two lines both stay below 紫.
    let rules = &catalogues().rules;
    let seed = (0_u64..1_000)
        .find(|seed| {
            let mut probe = EquipmentProgress::default();
            roll_candidate(
                rules,
                &mut probe,
                &[],
                2,
                0,
                &mut StdRng::seed_from_u64(*seed),
            )
            .iter()
            .all(|line| line.tier < RefineTier::Purple)
        })
        .expect("a low roll");
    let mut progress = EquipmentProgress::default();

    // Act
    roll_candidate(
        rules,
        &mut progress,
        &[],
        2,
        0,
        &mut StdRng::seed_from_u64(seed),
    );

    // Assert
    assert_eq!(
        (
            progress.refine_rolls_since_purple,
            progress.refine_rolls_since_gold
        ),
        (1, 1)
    );
}

#[test]
fn tier_odds_follow_the_declared_weights() {
    // Arrange
    let rules = &catalogues().rules;
    let mut rng = StdRng::seed_from_u64(2026);
    let mut counts = [0_u32; 4];

    // Act
    for _ in 0..100_000 {
        let tier = roll_tier(rules, RefineTier::White, &mut rng);
        counts[RefineTier::ALL.iter().position(|t| *t == tier).unwrap()] += 1;
    }

    // Assert: within ±1 percentage point of 60/28/10/2.
    for (count, expected) in counts.iter().zip([60_000, 28_000, 10_000, 2_000]) {
        assert!((i64::from(*count) - expected).abs() < 1_000, "{counts:?}");
    }
}

#[test]
fn a_gold_line_is_announced_to_the_world() {
    // Arrange
    let mut player = player_with(weapon(3), 5);
    player.equipment_progress.refine_rolls_since_gold = catalogues().rules.gold_after;

    // Act
    let rolled = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(12),
    )
    .unwrap();

    // Assert
    let text = rolled.broadcast.expect("gold broadcast");
    assert!(
        text.starts_with("恭喜『洗练者』在欧冶子处洗练霜冥刃，得到传说属性："),
        "{text}"
    );
}

#[test]
fn state_shows_lines_candidate_cost_and_pity() {
    // Arrange
    let mut item = weapon(4);
    item.refine_lines = vec![line(RefineStat::FireAttack, RefineTier::Blue, 15)];
    let mut player = player_with(item, 7);
    player.equipment_progress.refine_rolls_since_purple = 6;
    let pending = PendingRefine {
        item_id: 41,
        item_name: "霜冥刃".into(),
        base_lines: player.inventory.craft[0]
            .as_ref()
            .unwrap()
            .refine_lines
            .clone(),
        candidate: vec![line(RefineStat::IceAttack, RefineTier::White, 5); 3],
        lock_mask: 0b1,
    };

    // Act
    let view = state(context(), &player, Some(&pending), 0, None);

    // Assert
    assert_eq!(view.reject, EquipmentRefineReject::None);
    assert_eq!((view.item_class, view.line_slots), (4, 3));
    assert_eq!(view.lines.len(), 1);
    assert_eq!(view.candidate.len(), 3);
    assert_eq!(
        (view.lock_mask, view.stone_cost, view.stones_available),
        (1, 2, 7)
    );
    assert_eq!(
        (view.rolls_since_purple, view.purple_pity, view.gold_pity),
        (6, 20, 100)
    );
}

#[test]
fn worn_refine_lines_add_to_the_character_stats() {
    // Arrange
    let items = &catalogues().items;
    let mut player = PlayerState {
        progress: xlqy3_shared::models::PlayerProgress {
            level: 60,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut weapon = weapon(3);
    weapon.refine_lines = vec![
        line(RefineStat::PhysicalAttackPercent, RefineTier::Gold, 10),
        line(RefineStat::FireAttack, RefineTier::Gold, 50),
    ];
    let plain = {
        let mut plain = weapon.clone();
        plain.refine_lines.clear();
        plain
    };
    player.inventory.equip[7] = Some(plain);
    crate::equipment::recalculate_player(&mut player, items, 20_000);
    let (attack_before, fire_before) = (player.derived.phys_atk, player.derived.fire_atk);
    player.inventory.equip[7] = Some(weapon);

    // Act
    crate::equipment::recalculate_player(&mut player, items, 20_000);

    // Assert
    assert_eq!(player.derived.phys_atk, attack_before + attack_before / 10);
    assert_eq!(player.derived.fire_atk, fire_before + 50);
}

#[test]
fn roll_and_keep_queue_reward_ledger_rows() {
    // Arrange
    let mut player = player_with(weapon(3), 5);
    let rolled = roll(
        context(),
        &mut player,
        None,
        0,
        &mut StdRng::seed_from_u64(4),
    )
    .unwrap();

    // Act
    let kept = keep(context(), &mut player, Some(&rolled.pending));

    // Assert
    assert!(kept.is_ok());
    let rows: Vec<_> = player
        .welfare
        .pending_grants
        .iter()
        .map(|grant| (grant.source.clone(), grant.items.clone()))
        .collect();
    let item = player.inventory.craft[0].as_ref().unwrap().name.clone();
    assert_eq!(
        rows,
        [
            (
                format!("{SOURCE_ROLL}:{item}"),
                vec![(context().rules.stone.clone(), u32::from(rolled.stones))]
            ),
            (format!("{SOURCE_KEEP}:{item}"), Vec::new()),
        ]
    );
}
