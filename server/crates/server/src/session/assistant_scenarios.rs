//! State-based 仙侣助手 scenarios: declare a game state, run the real
//! assistant through the real session callbacks, and assert what it does.
//!
//! Each `*.scenario.json` under `tests/fixtures/assistant_scenarios/` names a
//! validated test world, the settings a player would choose in the assistant
//! form, state overrides (pools, bag, nearby catalogue NPCs, ground items,
//! other real sessions) and an ordered list of expectations over the trace.
//! The runner admits real character sessions against a temporary SQLite save,
//! starts the assistant with the ordinary `AssistantUpdateConfig` +
//! `AssistantStart` commands, then advances a controlled clock and dispatches
//! the same callbacks `ws::game_loop` and `world::tick_loop` do (100 ms
//! assistant poll, 1 s effect tick, basic-attack/skill deadlines, session
//! channels, map broadcasts, 40 ms NPC frames and the 1 Hz world AI pass).
//! No browser, socket or storage is involved. See the fixture README.
#![cfg(test)]

pub(in crate::session) mod driver;
mod expect;
pub(super) mod schema;
pub(super) mod setup;

use crate::assistant::{sight, Intent};
use crate::world::World;
use std::cell::RefCell;
use xlqy3_shared::models::PlayerState;

thread_local! {
    /// Intents executed by `handle_assistant_tick` for the observed player.
    /// `#[tokio::test]` runs on a current-thread runtime, so the session
    /// callbacks of one scenario all execute on the test's own thread.
    static INTENTS: RefCell<Option<(String, Vec<Intent>)>> = const { RefCell::new(None) };
}

/// Test-only hook called for every intent the real session loop executes.
/// Whatever the test is about, nothing out of sight may be gone for.
pub(super) fn observe_intent(world: &World, player: &PlayerState, intent: &Intent) {
    if let Some(target) = target_of(intent) {
        let is_here = (world.maps.get(&player.map)).is_some_and(|map| {
            map.find_npc(target).is_some() || map.floor_items.iter().any(|item| item.id == target)
        });
        assert!(
            !is_here || sight::where_is(world, player, target).is_some(),
            "{} at {}, {} goes for {target}, which is out of sight: {intent:?}",
            player.name,
            player.x,
            player.y
        );
    }
    INTENTS.with(|cell| {
        if let Some((observed, intents)) = cell.borrow_mut().as_mut() {
            if *observed == player.name {
                intents.push(intent.clone());
            }
        }
    });
}

fn target_of(intent: &Intent) -> Option<&str> {
    match intent {
        Intent::NavigateToEntity { target_entity_id, .. }
        | Intent::UseSkill { target_entity_id, .. }
        | Intent::BasicAttack { target_entity_id, .. }
        | Intent::ResourceAction { target_entity_id, .. }
        | Intent::PickupItem { drop_id: target_entity_id, .. } => Some(target_entity_id),
        Intent::PrepareCombat { token } => Some(&token.target_entity_id),
        Intent::CoordinateCompanions { token } => Some(&token.target_entity_id),
        _ => None,
    }
}

struct IntentRecorder;

impl IntentRecorder {
    fn install(player: &str) -> Self {
        INTENTS.with(|cell| *cell.borrow_mut() = Some((player.to_string(), Vec::new())));
        Self
    }

    fn drain(&self) -> Vec<Intent> {
        INTENTS.with(|cell| {
            cell.borrow_mut()
                .as_mut()
                .map(|(_, intents)| std::mem::take(intents))
                .unwrap_or_default()
        })
    }
}

impl Drop for IntentRecorder {
    fn drop(&mut self) {
        INTENTS.with(|cell| *cell.borrow_mut() = None);
    }
}

async fn run_named(file: &str) {
    // Arrange
    let scenario = setup::load_scenario(file);
    // Act
    let outcome = driver::run(&scenario)
        .await
        .unwrap_or_else(|error| panic!("scenario {file} could not run: {error:#}"));
    // Assert
    expect::check(file, &scenario, &outcome);
}

macro_rules! scenarios {
    ($($test:ident => $file:literal),* $(,)?) => {
        $(
            #[tokio::test]
            async fn $test() {
                run_named($file).await;
            }
        )*
        const ALL_SCENARIOS: &[&str] = &[$($file),*];
    };
}

scenarios! {
    gather_walks_to_the_nearest_herb_and_gathers_it => "gather-herb",
    mine_walks_to_the_ore_and_digs_it => "mine-ore",
    combat_attacks_the_nearest_eligible_enemy => "combat-nearest-enemy",
    one_hero_attacks_the_boss_he_stands_beside => "combat-boss-alone",
    a_hero_behind_a_full_ring_still_attacks_the_boss => "combat-boss-full-ring",
    combat_name_filter_skips_unlisted_monster => "combat-name-filter",
    combat_web_boss_policy_is_rejected_at_start => "combat-boss-policy-rejected",
    escape_flag_without_master_never_targets_that_class => "combat-skip-escape-class",
    combat_without_escape_flags_attacks_a_green_boss => "combat-allows-green-boss",
    low_life_uses_the_configured_medicine => "medicine-low-life",
    low_mana_meditates_when_meditation_is_configured => "meditation-low-mana",
    low_mana_uses_medicine_when_only_medicine_is_configured => "medicine-low-mana",
    escape_runs_from_a_green_monster_within_700 => "escape-green-monster",
    escape_ignores_low_life_without_a_class_monster => "escape-not-on-low-life",
    gather_counterattacks_an_attacker_within_100 => "gather-counterattack",
    contested_herb_moves_on_to_the_next_node => "gather-contested-node",
    pickup_collects_a_nearby_ground_item => "pickup-ground-item",
    pickup_and_open_continue_past_40_entries => "bag-forty-one-still-picks-up",
    auto_open_still_runs_at_exactly_40_entries => "bag-forty-still-opens",
    auto_open_uses_a_broken_package => "auto-open-package",
    roams_when_nothing_is_visible => "roam-empty-field",
    combat_kill_then_picks_up_its_drop => "combat-kill-then-pickup",
    combat_points_the_pet_at_the_target => "combat-pet-joins",
    medicine_runs_while_the_assistant_is_stopped => "medicine-while-stopped",
    gather_yields_to_a_strictly_nearer_enemy => "gather-defers-to-nearer-enemy",
    meditation_moves_instead_of_sitting_near_an_attacker => "meditation-moves-away-from-attacker",
    pickup_ignores_items_beyond_400 => "pickup-ignores-far-item",
    death_suspends_without_stopping_the_run => "death-keeps-running",
    skipped_life_interval_delays_the_mana_rule => "medicine-interval-gates-later-rules",
    gather_in_progress_is_cancelled_for_a_counterattack => "gather-interrupted-by-attacker",
    pickup_filter_leaves_unlisted_items => "pickup-filter",
    pickup_does_not_retry_a_protected_drop => "pickup-protected-drop-once",
    cheap_potion_restores_a_percentage_of_a_large_pool => "medicine-scaled-low-tier-high-level",
    cash_potion_keeps_its_flat_restore => "medicine-cash-unscaled",
    fresh_character_can_kill_a_green_monster_on_first_start => "fresh-character-green-kill",
    fresh_character_assistant_attacks_with_its_default_f1 => "fresh-character-default-f1-attack",
    capture_casts_catch_on_a_capturable_pet => "capture-catches-capturable-pet",
    capture_is_skipped_when_the_bag_is_full => "capture-skips-when-bag-full",
    capture_fights_a_monster_it_cannot_catch => "capture-fights-uncapturable-monster",
    default_f10_support_row_never_self_casts_catch => "default-f10-support-never-self-casts-catch",
    capture_keeps_the_pet_off_a_capture_target => "capture-holds-pet-off-the-target",
    combat_with_a_pet_runs_to_a_far_target => "combat-pet-far-target-approaches",
    combat_pet_only_runs_to_a_far_target => "combat-pet-only-far-target",
    combat_fights_a_gold_monster_until_it_dies => "combat-gold-monster-until-death",
    efficiency_protection_stays_in_a_standing_fight => "efficiency-stays-in-a-fight",
    combat_owner_region_runs_into_its_reach_before_casting => "combat-owner-region-approaches-into-reach",
    default_attack_buddhist => "default-attack-buddhist",
    default_attack_class_change_to_buddhist => "default-attack-class-change-to-buddhist",
    default_attack_class_change_to_scholar => "default-attack-class-change-to-scholar",
    default_attack_class_change_to_taoist => "default-attack-class-change-to-taoist",
    default_attack_level_one_buddhist => "default-attack-level-one-buddhist",
    default_attack_level_one_scholar => "default-attack-level-one-scholar",
    default_attack_level_one_taoist => "default-attack-level-one-taoist",
    default_attack_own_skill_kept => "default-attack-own-skill-kept",
    default_attack_pickup_only => "default-attack-pickup-only",
    default_attack_rows_off => "default-attack-rows-off",
    default_attack_scholar => "default-attack-scholar",
    default_attack_taoist => "default-attack-taoist",
    default_attack_while_running => "default-attack-while-running",
    ordinary_attack_buddhist => "ordinary-attack-buddhist",
    ordinary_attack_scholar => "ordinary-attack-scholar",
    ordinary_attack_taoist => "ordinary-attack-taoist",
}

#[test]
fn every_scenario_fixture_has_a_test() {
    // Arrange
    let mut on_disk = setup::scenario_names();
    let mut declared: Vec<_> = ALL_SCENARIOS.iter().map(|name| name.to_string()).collect();
    // Act
    on_disk.sort();
    declared.sort();
    // Assert
    assert_eq!(on_disk, declared, "add a scenarios! row for every fixture");
}
