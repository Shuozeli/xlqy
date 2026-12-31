//! Provenance-backed selected Windows pet-item and visual catalogue.
//!
//! PET-001 stops at normalization: persistent ownership and runtime behavior
//! belong to PET-002 through PET-005.

use crate::items::ItemCatalogue;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;
use xlqy3_shared::models::{PlayerState, S2cMsg, SkillPresentationKind};

pub(crate) mod services;

/// The name of the player's pet, while it is alive.
pub(crate) fn pet_out(player: &PlayerState) -> Option<&str> {
    let pet = player.inventory.equip.get(crate::pet_mount::PET_SLOT)?;
    pet.as_ref()
        .filter(|pet| pet.pet_life > 0)
        .map(|pet| pet.name.as_str())
}

pub(crate) fn level_effect_message(player: &PlayerState, effect_index: u8) -> S2cMsg {
    let pet = player.inventory.equip[9].as_ref();
    let cast_id = format!(
        "pet-level/{}/{}/{}",
        pet.map_or(0, |item| item.source_instance_id),
        pet.map_or(0, |item| item.pet_level),
        effect_index,
    );
    S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::ActorEffect,
        geometry_seed: cast_id.clone(),
        cast_id,
        actor_id: format!("entity/pet/{}", player.name),
        target_id: String::new(),
        skill_id: xlqy3_shared::tr!(fmt "效果/升级/{effect_index:03}"),
        level: 1,
        actor_x: player.x,
        actor_y: player.y,
        target_x: player.x,
        target_y: player.y,
        direction: 0,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: player.map.clone(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

const SCHEMA_VERSION: u8 = 1;
const PET_IMAGE_ITEM_COUNT: usize = 143;
const TRUE_PET_ITEM_COUNT: usize = 139;
const RESOLVED_CHARACTER_COUNT: usize = 138;
const UNRESOLVED_CHARACTER_COUNT: usize = 5;
#[cfg(test)]
const FLYING_CHARACTER_COUNT: usize = 33;
const PET_KIND: u8 = 8;
const ITEM_CATALOGUE_SHA256: &str =
    "a36dfc241e6dc539ada91412d44b67f631c990f06582a7a1a6adb9a9ffd8137b";
const ACTION_NAMES: [&str; 4] = ["站立", xlqy3_shared::tr!("跑步"), xlqy3_shared::tr!("攻击"), xlqy3_shared::tr!("死亡")];

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceContract {
    pub(crate) selected_build: String,
    pub(crate) item_catalogue: String,
    pub(crate) item_catalogue_sha256: String,
    pub(crate) pet_kind: u8,
    pub(crate) client_chr_rule: String,
    pub(crate) client_chr_rule_source: String,
    pub(crate) archive_order: Vec<String>,
    pub(crate) action_archive_order: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Counts {
    pub(crate) pet_image_items: usize,
    pub(crate) true_pet_items: usize,
    pub(crate) non_pet_image_items: usize,
    pub(crate) resolved_characters: usize,
    pub(crate) unresolved_characters: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PetKind {
    pub(crate) source_id: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceItem {
    pub(crate) catalogue_sha256: String,
    pub(crate) server_line: usize,
    pub(crate) client_line: usize,
    pub(crate) kind: PetKind,
    pub(crate) equip_id: i32,
    pub(crate) image_base: String,
    pub(crate) visual_asset_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PetAction {
    pub(crate) action: String,
    pub(crate) status: String,
    pub(crate) source: Option<String>,
    pub(crate) source_sha256: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PetCharacter {
    pub(crate) status: String,
    pub(crate) virtual_path: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) source_sha256: Option<String>,
    pub(crate) identity: Option<PetCharacterIdentity>,
    pub(crate) actions: Option<Vec<PetAction>>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PetCharacterIdentity {
    pub(crate) speed: u8,
    pub(crate) behavior: u8,
    #[serde(default)]
    pub(crate) flying: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PetDefinition {
    pub id: String,
    pub name: String,
    pub(crate) source_order: usize,
    pub(crate) source_item: SourceItem,
    pub(crate) classification: String,
    pub(crate) character: PetCharacter,
    pub(crate) unresolved_reasons: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceCatalogue {
    pub(crate) schema_version: u8,
    pub(crate) source_contract: SourceContract,
    pub(crate) counts: Counts,
    pub(crate) pets: Vec<PetDefinition>,
}

#[derive(Debug, Default)]
pub struct PetCatalogue {
    definitions: Vec<PetDefinition>,
}

impl PetCatalogue {
    pub fn load(data_dir: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read selected pet catalogue {}", path.display()))?;
        let source = crate::world_tables_fbs::pets_mounts::decode_pets(&raw)
            .context("decode selected pet catalogue")?;
        validate_source(&source, items)?;
        Ok(Self {
            definitions: source.pets,
        })
    }

    pub fn len(&self) -> usize {
        self.definitions.len()
    }

    pub fn true_pet_count(&self) -> usize {
        self.definitions
            .iter()
            .filter(|definition| definition.classification == "pet")
            .count()
    }

    pub fn resolved_character_count(&self) -> usize {
        self.definitions
            .iter()
            .filter(|definition| definition.character.status == "resolved")
            .count()
    }

    pub(crate) fn runtime_visual(&self, item_id: &str) -> Option<PetRuntimeVisual> {
        let definition = self
            .definitions
            .iter()
            .find(|definition| definition.id == item_id)?;
        let identity = definition.character.identity.as_ref()?;
        Some(PetRuntimeVisual {
            equip_id: u16::try_from(definition.source_item.equip_id).ok()?,
            chr_file: definition.character.virtual_path.clone()?,
            speed: identity.speed,
            behavior: identity.behavior,
            flying: identity.flying,
        })
    }

    pub(crate) fn runtime_visual_by_name(&self, name: &str) -> Option<PetRuntimeVisual> {
        let definition = self
            .definitions
            .iter()
            .find(|definition| definition.name == name)?;
        let identity = definition.character.identity.as_ref()?;
        Some(PetRuntimeVisual {
            equip_id: u16::try_from(definition.source_item.equip_id).ok()?,
            chr_file: definition.character.virtual_path.clone()?,
            speed: identity.speed,
            behavior: identity.behavior,
            flying: identity.flying,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PetRuntimeVisual {
    pub(crate) equip_id: u16,
    pub(crate) chr_file: String,
    pub(crate) speed: u8,
    pub(crate) behavior: u8,
    pub(crate) flying: bool,
}

fn validate_source(source: &SourceCatalogue, items: &ItemCatalogue) -> Result<()> {
    if source.schema_version != SCHEMA_VERSION {
        bail!(
            "unsupported pet catalogue schema version {}",
            source.schema_version
        );
    }
    let contract = &source.source_contract;
    if contract.selected_build != "xlqy2-windows-client-server"
        || !contract.item_catalogue.starts_with("xlqy3/data/items/catalogue")
        || contract.item_catalogue_sha256 != ITEM_CATALOGUE_SHA256
        || contract.pet_kind != PET_KIND
        || contract.client_chr_rule != r"\char\动物\%03d.chr"
        || contract.client_chr_rule_source != "archive/xlqy2/blade2/src/KmPet.cpp:42-52"
        || contract.archive_order != ["char", "char2"]
        || contract.action_archive_order != ["npc1", "npc2", "npc3", "npc4", "npc5", "npc6"]
    {
        bail!("pet catalogue does not match the selected Windows client");
    }
    let counts = &source.counts;
    if counts.pet_image_items != PET_IMAGE_ITEM_COUNT
        || counts.true_pet_items != TRUE_PET_ITEM_COUNT
        || counts.non_pet_image_items != PET_IMAGE_ITEM_COUNT - TRUE_PET_ITEM_COUNT
        || counts.resolved_characters != RESOLVED_CHARACTER_COUNT
        || counts.unresolved_characters != UNRESOLVED_CHARACTER_COUNT
        || source.pets.len() != PET_IMAGE_ITEM_COUNT
    {
        bail!("pet catalogue count contract is inconsistent");
    }

    let mut ids = HashSet::with_capacity(source.pets.len());
    for definition in &source.pets {
        if !ids.insert(definition.id.as_str())
            || definition.name.trim().is_empty()
            || definition.source_item.server_line == 0
            || definition.source_item.client_line == 0
            || definition.source_item.catalogue_sha256 != ITEM_CATALOGUE_SHA256
            || !definition
                .source_item
                .image_base
                .replace('\\', "/")
                .to_lowercase()
                .contains("/item/宠物/")
            || definition.source_item.visual_asset_id.is_empty()
        {
            bail!("pet '{}' has incomplete item provenance", definition.name);
        }
        let item = items.definition_by_id(&definition.id).with_context(|| {
            format!(
                "pet '{}' references an unknown source item",
                definition.name
            )
        })?;
        if item.name != definition.name
            || item.source_order != definition.source_order
            || item.kind.source_id != definition.source_item.kind.source_id
            || item.equip_id != definition.source_item.equip_id
        {
            bail!(
                "pet '{}' differs from the source item catalogue",
                definition.name
            );
        }
        let is_pet = definition.source_item.kind.source_id == PET_KIND;
        if (definition.classification == "pet") != is_pet {
            bail!("pet '{}' has an invalid classification", definition.name);
        }
        validate_character(definition)?;
    }
    Ok(())
}

fn validate_character(definition: &PetDefinition) -> Result<()> {
    let character = &definition.character;
    match character.status.as_str() {
        "resolved" => {
            let expected = xlqy3_shared::tr!("/char/动物/{:03}.chr", definition.source_item.equip_id);
            if character.virtual_path.as_deref() != Some(expected.as_str())
                || !complete_source(
                    character.source.as_deref(),
                    character.source_sha256.as_deref(),
                )
            {
                bail!(
                    "pet '{}' has incomplete character provenance",
                    definition.name
                );
            }
            let actions = character.actions.as_deref().unwrap_or_default();
            if actions.len() != ACTION_NAMES.len() {
                bail!("pet '{}' lacks the four source actions", definition.name);
            }
            for (action, expected_name) in actions.iter().zip(ACTION_NAMES) {
                if action.action != expected_name
                    || (action.status == "resolved"
                        && !complete_source(
                            action.source.as_deref(),
                            action.source_sha256.as_deref(),
                        ))
                    || !matches!(action.status.as_str(), "resolved" | "unresolved")
                {
                    bail!("pet '{}' has invalid action provenance", definition.name);
                }
            }
        }
        "unresolved" => {
            if definition.unresolved_reasons.is_empty() || character.actions.is_some() {
                bail!("pet '{}' hides an unresolved character", definition.name);
            }
        }
        other => bail!(
            "pet '{}' has unknown character status '{other}'",
            definition.name
        ),
    }
    Ok(())
}

fn complete_source(source: Option<&str>, digest: Option<&str>) -> bool {
    source.is_some_and(|value| !value.is_empty()) && digest.is_some_and(|value| value.len() == 64)
}

/// `LoadItemData` item level for a pet (KsItem.cpp:268-272): the pet's own
/// level, lowered by each faith point above 150, never below 1. Unlike the
/// original, stars add nothing on top (`equipment::equip_level_requirement`).
pub(crate) fn source_item_level(item: &xlqy3_shared::models::ItemSlot) -> i32 {
    let level = i32::from(item.pet_level);
    let discount = item.pet_faith.saturating_sub(150).max(0);
    level.saturating_sub(discount).max(1)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PetCombatExpOutcome {
    pub changed: bool,
    pub levels_gained: u8,
    pub exp_added: i64,
}

/// Apply the selected `AddSpcFightExp` -> `AddPetExp` path to equipment slot
/// 9. Pet EXP is derived before character double/triple EXP flags, while the
/// dedicated pet flag doubles only this value. The source retains accumulated
/// EXP across levels and raises the threshold by incrementing the level.
pub(crate) fn apply_combat_exp(
    player: &mut xlqy3_shared::models::PlayerState,
    items: &ItemCatalogue,
    fight_exp: i64,
) -> Result<PetCombatExpOutcome> {
    // AddSpcFightExp returns before any pet EXP while the owner is NPC_DIE.
    if fight_exp <= 0 || player.dead {
        return Ok(PetCombatExpOutcome::default());
    }
    let player_level = player.level;
    let double_pet_exp = crate::source_flags::active(player, crate::source_flags::DOUBLE_PET_EXP);
    let Some(pet) = player.inventory.equip[9].as_mut() else {
        return Ok(PetCombatExpOutcome::default());
    };
    if pet.kind != PET_KIND || pet.pet_life <= 0 || pet.pet_level >= player_level {
        return Ok(PetCombatExpOutcome::default());
    }

    let denominator = i64::from(player_level) + i64::from(pet.pet_level);
    anyhow::ensure!(denominator > 0, "pet combat experience denominator is zero");
    let mut exp_added = fight_exp
        .checked_mul(i64::from(pet.pet_level))
        .context("pet combat experience overflow")?
        / denominator;
    exp_added = exp_added.max(1);
    if double_pet_exp {
        exp_added = exp_added
            .checked_mul(2)
            .context("double pet experience overflow")?;
    }
    pet.pet_exp = pet
        .pet_exp
        .checked_add(exp_added)
        .context("pet accumulated experience overflow")?;

    let mut levels_gained = 0u8;
    loop {
        let level = i64::from(pet.pet_level);
        let threshold = level
            .checked_mul(level)
            .and_then(|value| value.checked_mul(level))
            .and_then(|value| value.checked_mul(i64::from(pet.item_class) + 1))
            .context("pet experience threshold overflow")?;
        anyhow::ensure!(threshold > 0, "pet experience threshold is not positive");
        if pet.pet_exp < threshold {
            break;
        }
        pet.pet_level = pet.pet_level.checked_add(1).context("pet level overflow")?;
        levels_gained = levels_gained
            .checked_add(1)
            .context("pet level gain overflow")?;
        if pet.pet_faith < 150 {
            pet.pet_faith += 1;
        }
    }
    if levels_gained > 0 {
        let definition = items
            .definition(&pet.name)
            .with_context(|| format!("pet item '{}' is absent from source catalogue", pet.name))?;
        pet.pet_life = crate::equipment::EffectiveItemStats::from_source(
            pet,
            definition,
            items.pet_mount_rules(),
        )
        .life;
    }
    Ok(PetCombatExpOutcome {
        changed: true,
        levels_gained,
        exp_added,
    })
}

/// Apply one source `AddSpcFightExp` pet share per recorded fight-EXP call,
/// in call order, so each call keeps its own minimum of 1 pet EXP.
pub(crate) fn apply_combat_exp_calls(
    player: &mut xlqy3_shared::models::PlayerState,
    items: &ItemCatalogue,
    fight_exp_calls: &[i64],
) -> Result<PetCombatExpOutcome> {
    let mut total = PetCombatExpOutcome::default();
    for &fight_exp in fight_exp_calls {
        let outcome = apply_combat_exp(player, items, fight_exp)?;
        total.changed |= outcome.changed;
        total.levels_gained = total.levels_gained.saturating_add(outcome.levels_gained);
        total.exp_added = total.exp_added.saturating_add(outcome.exp_added);
    }
    Ok(total)
}

#[cfg(test)]
#[path = "pets/runtime_tests.rs"]
mod runtime_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn source_data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn loads_all_selected_pet_image_items_with_explicit_unresolved_records() {
        let data = source_data();
        let items = ItemCatalogue::load(&data).expect("selected items");
        let pets = PetCatalogue::load(&data, &items).expect("selected pets");
        assert_eq!(pets.len(), PET_IMAGE_ITEM_COUNT);
        assert_eq!(pets.true_pet_count(), TRUE_PET_ITEM_COUNT);
        assert_eq!(pets.resolved_character_count(), RESOLVED_CHARACTER_COUNT);
        assert_eq!(
            pets.definitions
                .iter()
                .filter_map(|definition| definition.character.identity.as_ref())
                .filter(|identity| identity.flying)
                .count(),
            FLYING_CHARACTER_COUNT
        );
        assert!(
            pets.runtime_visual(&pets.definitions[0].id)
                .expect("first selected pet visual")
                .flying,
            "equip 96 inherits 飞行=1 from the selected Windows .chr"
        );
        assert_eq!(
            pets.definitions
                .iter()
                .filter(|definition| !definition.unresolved_reasons.is_empty())
                .count(),
            7
        );
    }

    #[test]
    fn combat_exp_uses_pre_character_flag_value_and_source_retained_thresholds() {
        let data = source_data();
        let items = ItemCatalogue::load(&data).expect("selected items");
        let definition = items
            .definitions()
            .find(|definition| definition.kind.source_id == PET_KIND)
            .expect("source pet")
            .clone();
        let mut player = xlqy3_shared::models::PlayerState {
            level: 10,
            ..Default::default()
        };
        player.source_flags[crate::source_flags::DOUBLE_PET_EXP] = 60;
        let mut pet = items
            .new_slot(&definition.name, 1)
            .expect("source pet item");
        pet.pet_level = 2;
        pet.pet_exp = 0;
        pet.pet_faith = 50;
        pet.pet_life = 1;
        pet.item_class = 0;
        player.inventory.equip[9] = Some(pet);

        let outcome = apply_combat_exp(&mut player, &items, 100).expect("combat pet exp");
        let pet = player.inventory.equip[9].as_ref().unwrap();
        assert_eq!(outcome.exp_added, 32, "(100 * 2 / 12) * 2");
        assert_eq!(outcome.levels_gained, 2);
        assert_eq!(pet.pet_exp, 32, "source does not subtract level thresholds");
        assert_eq!(pet.pet_level, 4);
        assert_eq!(pet.pet_faith, 52);
        assert_eq!(
            pet.pet_life,
            crate::equipment::EffectiveItemStats::from_source(
                pet,
                &definition,
                Some(crate::pet_mount::test_rules_shared())
            )
            .life
        );
    }

    #[test]
    fn combat_exp_calls_keep_the_minimum_of_one_pet_exp_per_call() {
        // Arrange
        let data = source_data();
        let items = ItemCatalogue::load(&data).expect("selected items");
        let definition = items
            .definitions()
            .find(|definition| definition.kind.source_id == PET_KIND)
            .expect("source pet")
            .clone();
        let mut player = xlqy3_shared::models::PlayerState {
            level: 50,
            ..Default::default()
        };
        let mut pet = items
            .new_slot(&definition.name, 1)
            .expect("source pet item");
        pet.pet_level = 1;
        pet.pet_exp = 0;
        pet.pet_life = 1;
        pet.item_class = 100;
        player.inventory.equip[9] = Some(pet);

        // Act
        let outcome = apply_combat_exp_calls(&mut player, &items, &[1, 1, 1]).unwrap();

        // Assert
        assert_eq!(outcome.exp_added, 3, "each 1 * 1 / 51 share rounds up to 1");
        assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_exp, 3);
    }

    #[test]
    fn dead_or_owner_level_pet_receives_no_combat_exp() {
        let data = source_data();
        let items = ItemCatalogue::load(&data).expect("selected items");
        let definition = items
            .definitions()
            .find(|definition| definition.kind.source_id == PET_KIND)
            .expect("source pet")
            .clone();
        let mut player = xlqy3_shared::models::PlayerState {
            level: 5,
            ..Default::default()
        };
        let mut pet = items
            .new_slot(&definition.name, 1)
            .expect("source pet item");
        pet.pet_level = 5;
        pet.pet_life = 10;
        player.inventory.equip[9] = Some(pet);
        assert_eq!(
            apply_combat_exp(&mut player, &items, 100).unwrap(),
            PetCombatExpOutcome::default()
        );
        player.inventory.equip[9].as_mut().unwrap().pet_level = 4;
        player.inventory.equip[9].as_mut().unwrap().pet_life = 0;
        assert_eq!(
            apply_combat_exp(&mut player, &items, 100).unwrap(),
            PetCombatExpOutcome::default()
        );
        player.inventory.equip[9].as_mut().unwrap().pet_life = 10;
        player.dead = true;
        assert_eq!(
            apply_combat_exp(&mut player, &items, 100).unwrap(),
            PetCombatExpOutcome::default(),
            "a dead owner's pet gains nothing"
        );
    }

    #[test]
    fn pet_level_effect_targets_the_stable_pet_with_selected_upgrade_identity() {
        let mut player = PlayerState {
            name: "主人".into(),
            map: "杭州城".into(),
            x: 123,
            y: 456,
            ..Default::default()
        };
        let mut pet = xlqy3_shared::models::ItemSlot::default();
        pet.source_instance_id = 7001;
        pet.pet_level = 4;
        player.inventory.equip[9] = Some(pet);
        for index in 1..=5 {
            assert!(matches!(
                level_effect_message(&player, index),
                S2cMsg::SkillPresentation {
                    kind: SkillPresentationKind::ActorEffect,
                    ref actor_id,
                    ref skill_id,
                    actor_x: 123,
                    actor_y: 456,
                    ref map_id,
                    ..
                } if actor_id == "entity/pet/主人"
                    && skill_id == &format!("效果/升级/{index:03}")
                    && map_id == "杭州城"
            ));
        }
    }

    #[test]
    fn restored_classic_wild_pets_and_hongdoupeng_materialize_with_resolved_sprites() {
        let data = source_data();
        let items = ItemCatalogue::load(&data).expect("selected items");
        let pets = PetCatalogue::load(&data, &items).expect("selected pets");
        let npc_templates = crate::world::load_npc_templates(&data).expect("npc templates");
        let passability = crate::passability::PassabilityMap::load(&data);
        let mut world = crate::world::World::new(
            npc_templates,
            crate::skills::SkillCatalogue::default(),
            passability,
            crate::mounts::MountCatalogue::default(),
        );
        world.data_mut().items = items;
        world.data_mut().pets = pets;
        world.data_mut().source_portals =
            crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
        crate::world::load_maps_lazy(&mut world, &data).expect("lazy maps");

        // 1. Verify 红斗篷 & 极品红斗篷 & 从从 & 冬之幻灵 & 启娴幻灵 resolve items, visuals, and sprite sheets.
        for name in ["红斗篷", "极品红斗篷", "从从", "冬之幻灵", "启娴幻灵", "扣扣", "小飞鱼", "盘丝仙子"] {
            let def = world
                .data
                .items
                .definition(name)
                .unwrap_or_else(|| panic!("missing item {name}"));
            assert_eq!(def.kind.source_id, PET_KIND, "{name} must be pet kind 8");
            let vis = world
                .data
                .pets
                .runtime_visual_by_name(name)
                .unwrap_or_else(|| panic!("missing pet runtime visual for {name}"));
            assert!(
                world.data.sprites.resolve("pet", name, &vis.chr_file).is_some(),
                "missing pet sprite sheet for {name} ({})",
                vis.chr_file
            );
        }
        assert!(world.data.pets.runtime_visual_by_name("红斗篷").unwrap().flying);

        // 2. Verify all 29 restored classic wild pets materialize on their maps with live capturable entities & resolved sprites.
        let cfg = crate::v3_config::current();
        assert_eq!(cfg.pets_gacha.extra_wild_pet_spawns.len(), 29);

        let mut checked_maps = std::collections::HashSet::new();
        for sp in &cfg.pets_gacha.extra_wild_pet_spawns {
            if checked_maps.insert(sp.map_name.clone()) {
                assert!(
                    world.ensure_map_populated(&sp.map_name),
                    "failed to populate map {}",
                    sp.map_name
                );
            }
            let map = world.maps.get(&sp.map_name).expect("map exists");
            let spawned: Vec<_> = map
                .npcs
                .iter()
                .filter(|n| n.template.name == sp.pet_name && n.id.starts_with("v3_wild_pet_"))
                .collect();
            assert_eq!(
                spawned.len(),
                sp.count,
                "expected {} copies of {} on {}",
                sp.count,
                sp.pet_name,
                sp.map_name
            );
            let sample = spawned[0];
            assert!(sample.is_alive());
            assert_eq!(
                world.data.items.definition(&sp.pet_name).unwrap().kind.source_id,
                PET_KIND
            );
            assert!(
                world
                    .data
                    .sprites
                    .resolve("enemy", &sp.pet_name, &sample.template.chr_file)
                    .is_some(),
                "missing enemy/supplemental sprite for restored wild pet {} ({})",
                sp.pet_name,
                sample.template.chr_file
            );
        }
    }
}
