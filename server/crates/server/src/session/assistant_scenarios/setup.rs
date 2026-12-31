//! Arrange: load and validate a scenario, build the authoritative world from
//! the production catalogues, and translate form settings into the stored
//! assistant config. Unknown names and invalid positions fail loudly.
#![cfg(test)]

use super::schema::{
    ActivitySettings, AssistantSettings, BossPolicySetting, NpcSpec, Scenario, SkillSlotSettings,
    WorldRef,
};
use crate::world::World;
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use xlqy3_shared::models::{
    EntityState, NpcTargetKind, PlayerState, StoredAssistantActivityConfig,
    StoredAssistantActivityKind, StoredAssistantBossPolicy, StoredAssistantConfig,
    StoredAssistantEfficiencyConfig, StoredAssistantSkillSlot, StoredAssistantTargetFilter,
};

pub(super) const START_UNIX_MS: u64 = 1_788_134_400_000;

pub(in crate::session) fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn scenario_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/assistant_scenarios")
}

fn world_fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../test-world/tests/fixtures")
}

const SUFFIX: &str = ".scenario.json";

pub(super) fn scenario_names() -> Vec<String> {
    std::fs::read_dir(scenario_dir())
        .expect("read assistant scenario directory")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(SUFFIX).map(str::to_string)
        })
        .collect()
}

pub(super) fn load_scenario(name: &str) -> Scenario {
    let path = scenario_dir().join(format!("{name}{SUFFIX}"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let scenario: Scenario = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("invalid scenario {}: {error}", path.display()));
    if let Err(error) = validate(&scenario) {
        panic!("invalid scenario {}: {error:#}", path.display());
    }
    scenario
}

fn validate(scenario: &Scenario) -> Result<()> {
    ensure!(
        !scenario.description.trim().is_empty(),
        "description is empty"
    );
    ensure!(
        scenario.source.iter().any(|line| line.contains(".cpp")),
        "cite at least one original C++ line in `source`"
    );
    let world = &scenario.world;
    ensure!(
        [
            world.fixture.is_some(),
            world.inline.is_some(),
            world.fresh.is_some()
        ]
        .into_iter()
        .filter(|present| *present)
        .count()
            == 1,
        "world needs exactly one of `fixture`, `inline` or `fresh`"
    );
    if world.fresh.is_some() {
        ensure!(
            scenario.state.location.is_some() && scenario.state.other_players.is_empty(),
            "a fresh character needs state.location and no other_players"
        );
    }
    let assistant = &scenario.assistant;
    if assistant.character_defaults {
        ensure!(
            assistant.combat.is_none()
                && assistant.gather.is_none()
                && assistant.mine.is_none()
                && assistant.skin.is_none()
                && assistant.pickup.is_none()
                && assistant.attack_skills.is_empty()
                && assistant.support_skills.is_empty()
                && assistant.medicine.is_none()
                && assistant.meditation.is_none()
                && assistant.escape.is_none()
                && assistant.efficiency_seconds.is_none()
                && !assistant.auto_open_package
                && !assistant.auto_mount
                && !assistant.auto_capture,
            "character_defaults replaces every other assistant setting"
        );
    }
    let step = scenario.run.step_ms;
    ensure!(
        step > 0 && 40 % step == 0 && 100 % step == 0,
        "run.step_ms must divide both 40 and 100"
    );
    ensure!(
        scenario.run.duration_ms > 0 && scenario.run.duration_ms <= 600_000,
        "run.duration_ms must be in 1..=600000"
    );
    ensure!(!scenario.expect.is_empty(), "expect is empty");
    let mut labels = std::collections::HashSet::new();
    for label in scenario
        .state
        .npcs
        .iter()
        .map(|npc| npc.label.as_ref().unwrap_or(&npc.name))
        .chain(
            scenario
                .state
                .ground_items
                .iter()
                .map(|item| item.label.as_ref().unwrap_or(&item.item)),
        )
    {
        ensure!(labels.insert(label.clone()), "duplicate label {label}");
    }
    Ok(())
}

pub(super) fn load_test_world(world: &WorldRef) -> Result<xlqy3_test_world::TestWorld> {
    if let Some(inline) = &world.inline {
        return Ok(inline.clone());
    }
    let name = world.fixture.as_ref().expect("validated world reference");
    let path = world_fixture_dir().join(name);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    xlqy3_test_world::parse(&text).map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))
}

/// Create a character through the real CreateChar onboarding.
pub(in crate::session) fn fresh_character(
    world: &mut World,
    fresh: &super::schema::FreshCharacter,
    name: &str,
) -> Result<PlayerState> {
    let source_profession = match fresh.profession.as_str() {
        "释家" => 0,
        "儒家" => 1,
        "道家" => 2,
        other => bail!("unknown fresh profession {other}"),
    };
    let mut player = crate::db::build_source_character(&crate::db::SourceCharacterCreationSpec {
        name: name.to_string(),
        source_gender: u16::from(fresh.female),
        source_portrait: 0,
        source_profession,
        spawn_index: 0,
    })?;
    crate::session::new_character::onboard(world, &mut player)?;
    if let Some(level) = fresh.trained_to_level {
        train(world, &mut player, level)?;
    }
    if let Some(profession) = &fresh.change_class_to {
        use xlqy3_shared::models::Profession;
        let profession = match profession.as_str() {
            "释家" => Profession::Buddhist,
            "儒家" => Profession::Scholar,
            "道家" => Profession::Taoist,
            other => bail!("unknown profession {other}"),
        };
        crate::session::new_character::ascension_tests::change_class(
            world,
            &mut player,
            profession,
        );
        crate::effects::refill_player_resources_to_effective_max(&mut player, &world.data.skills);
    }
    Ok(player)
}

/// See `FreshCharacter::trained_to_level`.
fn train(world: &World, player: &mut PlayerState, level: u8) -> Result<()> {
    use xlqy3_shared::{formulas, models::AscClass};
    player.asc_class = AscClass::Third;
    let exp = formulas::exp_for_next_level_at_class(level - 1, AscClass::Third as u8);
    formulas::add_exp(player, exp);
    ensure!(
        player.level == level,
        "training did not reach level {level}"
    );
    crate::starter_pack::skills::learn_reached(player, &world.data.skills);
    crate::equipment::recalculate_player(
        player,
        &world.data.items,
        crate::inventory::source_local_day(),
    );
    crate::effects::refill_player_resources_to_effective_max(player, &world.data.skills);
    Ok(())
}

pub(in crate::session) fn materialize(
    world: &xlqy3_test_world::TestWorld,
    character: &str,
) -> Result<PlayerState> {
    crate::test_world_harness::materialize_scenario_character(world, &data_dir(), character)
}

/// The production catalogues `runtime::run_server` loads, minus storage-backed
/// registries. Only the maps the scenario uses are instantiated, and they
/// start without their source population so the declared state is the whole
/// visible world.
pub(in crate::session) fn build_world(maps: &[String]) -> Result<World> {
    let data = data_dir();
    let templates = crate::world::load_npc_templates(&data)?;
    let skills = crate::skills::SkillCatalogue::load_required(&data)?;
    let passability = crate::passability::PassabilityMap::load(&data);
    let mounts = crate::mounts::MountCatalogue::load(&data)?;
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data)?;
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)?;
    let items = crate::items::ItemCatalogue::load(&data)?;
    let mut world = World::new(templates, skills, passability, mounts);
    world.data_mut().task_ir = Some(task_ir);
    world.data_mut().task_objectives = task_objectives;
    world.data_mut().source_portals = crate::teleport::SourcePortalCatalogue::load(&data)?;
    world.source_drops = crate::loot::SourceDropCatalogue::load(&data)?;
    world.source_death_scripts = crate::death_scripts::SourceDeathScriptCatalogue::load(&data)?;
    world.data_mut().pets = crate::pets::PetCatalogue::load(&data, &items)?;
    world.source_gathering = crate::gathering::SourceGatheringCatalogue::load(&data, &items)?;
    world.data_mut().items = items;
    for map in maps {
        ensure!(
            world.data.passability.contains_map(map),
            "unknown map {map} in scenario"
        );
        let mut instance = crate::world::MapInstance::new(map.clone());
        instance.pk_mode = world.data.source_portals.pk_mode(map);
        world.maps.insert(map.clone(), instance);
    }
    world.simulation_clock = engine_clock::controlled_clock_at(START_UNIX_MS);
    world.simulation_clock.pause()?;
    Ok(world)
}

pub(super) fn ensure_passable(world: &World, map: &str, x: u16, y: u16, what: &str) -> Result<()> {
    ensure!(
        world.data.passability.is_passable(map, x, y, false),
        "{what} at {map} ({x}, {y}) is not on a passable source cell"
    );
    Ok(())
}

fn template_id_for(world: &World, name: &str, template_id: Option<&str>) -> Result<String> {
    let mut matches: Vec<_> = world
        .data
        .npc_templates
        .values()
        .filter(|template| template.name == name)
        .filter(|template| template_id.is_none_or(|id| template.template_id == id))
        .map(|template| template.template_id.clone())
        .collect();
    matches.sort();
    match matches.as_slice() {
        [one] => Ok(one.clone()),
        [] => bail!("no NPC template named {name}"),
        many => bail!("NPC name {name} is ambiguous; add template_id: {many:?}"),
    }
}

/// Place one real catalogue NPC with a scenario-unique runtime identity.
pub(super) fn spawn_npc(
    world: &mut World,
    map: &str,
    spec: &NpcSpec,
    player_name: &str,
) -> Result<(String, String)> {
    let template_id = template_id_for(world, &spec.name, spec.template_id.as_deref())?;
    ensure_passable(world, map, spec.x, spec.y, &spec.name)?;
    world.spawn_map(map, &[(template_id, 1, spec.x, spec.y)]);
    let label = spec.label.clone().unwrap_or_else(|| spec.name.clone());
    let npc = world
        .maps
        .get_mut(map)
        .and_then(|instance| instance.npcs.last_mut())
        .context("spawned NPC disappeared")?;
    npc.spawn_id = format!("npc-spawn/scenario/{map}/{label}");
    npc.id = crate::world::runtime_entity_id(&npc.spawn_id);
    if let Some(percent) = spec.life_percent {
        ensure!(
            (1..=100).contains(&percent),
            "{label}: life_percent 1..=100"
        );
        npc.hp = (npc.template.life_max * i32::from(percent) / 100).max(1);
    }
    let opponent = spec
        .targets_player
        .then_some(player_name)
        .or(spec.targets_other_player.as_deref());
    if let Some(opponent) = opponent {
        npc.target_player = opponent.to_string();
        npc.target_kind = NpcTargetKind::Player;
        npc.active_ai = true;
    }
    debug_assert_eq!(npc.state, EntityState::Stand);
    let id = npc.id.clone();
    // The id was changed in place, so the lookup by id starts over.
    let instance = world.maps.get_mut(map).context("scenario map disappeared")?;
    let npcs = std::mem::take(&mut instance.npcs);
    instance.set_npcs(npcs);
    Ok((id, label))
}

fn validate_npc_names(world: &World, names: &[String]) -> Result<()> {
    for name in names {
        ensure!(
            world
                .data
                .npc_templates
                .values()
                .any(|template| &template.name == name),
            "filter name {name} is not a catalogue NPC"
        );
    }
    Ok(())
}

fn validate_item_names(world: &World, names: &[String]) -> Result<()> {
    for name in names {
        ensure!(
            world.data.items.definition(name).is_some(),
            "filter name {name} is not a catalogue item"
        );
    }
    Ok(())
}

fn stored_activity(
    world: &World,
    kind: StoredAssistantActivityKind,
    settings: Option<&ActivitySettings>,
) -> Result<StoredAssistantActivityConfig> {
    let Some(settings) = settings else {
        return Ok(StoredAssistantActivityConfig {
            kind,
            enabled: false,
            filter: StoredAssistantTargetFilter::default(),
        });
    };
    let names: Vec<String> = settings
        .only_names
        .iter()
        .chain(&settings.exclude_names)
        .cloned()
        .collect();
    if kind == StoredAssistantActivityKind::Pickup {
        validate_item_names(world, &names)?;
    } else {
        validate_npc_names(world, &names)?;
    }
    Ok(StoredAssistantActivityConfig {
        kind,
        enabled: settings.enabled,
        filter: StoredAssistantTargetFilter {
            // Source AutoPeel has no 剥取过滤 checkbox: the skin row keeps
            // the "absent" switch unless a scenario pins its rejection.
            name_filter_enabled: (kind != StoredAssistantActivityKind::Skin
                || !settings.only_names.is_empty())
            .then_some(!settings.only_names.is_empty()),
            include_exact_names: settings.only_names.clone(),
            exclude_exact_names: settings.exclude_names.clone(),
            boss_policy: match settings.boss_policy {
                BossPolicySetting::Any => StoredAssistantBossPolicy::Any,
                BossPolicySetting::ExcludeBosses => StoredAssistantBossPolicy::ExcludeBosses,
                BossPolicySetting::OnlyBosses => StoredAssistantBossPolicy::OnlyBosses,
            },
            ..Default::default()
        },
    })
}

fn stored_slots(
    player: &PlayerState,
    slots: &[SkillSlotSettings],
) -> Result<Vec<StoredAssistantSkillSlot>> {
    slots
        .iter()
        .map(|slot| {
            let bound = player
                .quick_skill_ids
                .get(usize::from(slot.quick_slot))
                .with_context(|| format!("quick slot {} out of range", slot.quick_slot))?;
            ensure!(
                !bound.is_empty(),
                "quick slot {} has no skill bound in the world fixture",
                slot.quick_slot
            );
            Ok(StoredAssistantSkillSlot {
                quick_slot: Some(slot.quick_slot),
                min_interval_ms: slot.interval_ms,
                ..Default::default()
            })
        })
        .collect()
}

/// Translate the assistant form into the stored config the client would send.
pub(super) fn stored_config(
    world: &World,
    player: &PlayerState,
    settings: &AssistantSettings,
) -> Result<StoredAssistantConfig> {
    if settings.character_defaults {
        return Ok(player.assistant_profile.config.clone());
    }
    use StoredAssistantActivityKind as Kind;
    let activities = [
        (Kind::Pickup, settings.pickup.as_ref()),
        (Kind::Skin, settings.skin.as_ref()),
        (Kind::Gather, settings.gather.as_ref()),
        (Kind::Mine, settings.mine.as_ref()),
        (Kind::Combat, settings.combat.as_ref()),
    ]
    .into_iter()
    .map(|(kind, settings)| stored_activity(world, kind, settings))
    .collect::<Result<Vec<_>>>()?;
    for rule in settings
        .medicine
        .iter()
        .flat_map(|medicine| {
            [
                &medicine.life,
                &medicine.thew,
                &medicine.mana,
                &medicine.pet_life,
            ]
        })
        .filter(|rule| rule.enabled)
    {
        validate_item_names(world, std::slice::from_ref(&rule.item_name))?;
    }
    Ok(StoredAssistantConfig {
        activities,
        attack_skills: stored_slots(player, &settings.attack_skills)?,
        support_skills: stored_slots(player, &settings.support_skills)?,
        medicine: settings.medicine.clone().unwrap_or_default(),
        meditation: settings.meditation.clone().unwrap_or_default(),
        escape: settings.escape.clone().unwrap_or_default(),
        efficiency: settings
            .efficiency_seconds
            .map(|interval_seconds| StoredAssistantEfficiencyConfig {
                enabled: true,
                interval_seconds,
            })
            .unwrap_or_default(),
        auto_mount: settings.auto_mount,
        auto_open_package: settings.auto_open_package,
        auto_capture: settings.auto_capture,
        ..Default::default()
    })
}

/// Item entries by display name across bag, quick bar and the pick cursor.
pub(super) fn item_counts(player: &PlayerState) -> HashMap<String, u32> {
    let mut counts = HashMap::new();
    for item in player
        .inventory
        .bag
        .iter()
        .chain(&player.inventory.quick)
        .chain(std::iter::once(&player.inventory.cursor))
        .flatten()
    {
        *counts.entry(item.name.clone()).or_default() += u32::from(item.quantity);
    }
    counts
}

pub(super) fn apply_pool(
    current: &mut i32,
    max: i32,
    percent: Option<u8>,
    what: &str,
) -> Result<()> {
    if let Some(percent) = percent {
        ensure!(percent <= 100, "{what}_percent must be 0..=100");
        *current = (max * i32::from(percent) / 100).max(if percent > 0 { 1 } else { 0 });
    }
    Ok(())
}

pub(super) fn add_bag_items(
    player: &mut PlayerState,
    world: &World,
    state: &super::schema::StateOverrides,
) -> Result<()> {
    for entry in &state.bag {
        let item = world
            .data
            .items
            .new_slot(&entry.item, entry.quantity)
            .with_context(|| format!("unknown bag item {}", entry.item))?;
        crate::inventory::add_to_bag(&mut player.inventory, &world.data.items, item)
            .map_err(|error| anyhow::anyhow!("cannot add {}: {}", entry.item, error.0))?;
    }
    if let Some(fill) = &state.fill_bag {
        let mut remaining = fill.slots.unwrap_or(u16::MAX);
        for index in 0..player.inventory.bag.len() {
            if remaining == 0 {
                break;
            }
            if player.inventory.bag[index].is_some() {
                continue;
            }
            let mut item = world
                .data
                .items
                .new_slot(&fill.item, 1)
                .with_context(|| format!("unknown fill item {}", fill.item))?;
            player.inventory.prepare_source_item_for_insert(&mut item);
            let id = item.source_instance_id;
            player.inventory.bag[index] = Some(item);
            player
                .inventory
                .note_source_item_appended(xlqy3_shared::models::ItemContainer::Bag, id);
            remaining -= 1;
        }
        ensure!(
            remaining == 0 || fill.slots.is_none(),
            "bag has too few free slots for fill_bag"
        );
    }
    player.inventory.normalize_source_item_order();
    Ok(())
}
