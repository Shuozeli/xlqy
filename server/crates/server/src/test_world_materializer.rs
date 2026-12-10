//! Test-only bridge from a validated declarative world into production durable
//! models and storage codecs. This module owns no serving endpoint.

use crate::{db, equipment, guild, inventory, items, passability, skills, task_state};
#[path = "test_world_pools/mod.rs"]
mod pools;
#[path = "test_world_scene/mod.rs"]
pub mod scene_checkpoint;
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{AscClass, AscPath, ItemSlot, PlayerState, SkillEntry};
use xlqy3_shared::wu_xing::WuXing;
use xlqy3_test_world::{
    AscensionPathSeed, CharacterSeed, EquipmentSlotSeed, GuildAuthoritySeed, ItemReference,
    PasswordSeed, ProfessionSeed, ReferenceCatalogue, ResolvedWorldReport, SkillReference,
    TestWorld,
};

struct ProductionReferenceCatalogue {
    pub items: items::ItemCatalogue,
    pub skills: skills::SkillCatalogue,
    pub passability: passability::PassabilityMap,
}

impl ProductionReferenceCatalogue {
    fn load(data_root: &Path) -> Result<Self> {
        Ok(Self {
            items: items::ItemCatalogue::load(data_root)?,
            skills: skills::SkillCatalogue::load_required(data_root)?,
            passability: passability::PassabilityMap::load(data_root),
        })
    }
}

impl ReferenceCatalogue for ProductionReferenceCatalogue {
    fn map_exists(&self, map: &str) -> bool {
        self.passability.contains_map(map)
    }

    fn position_is_valid(&self, map: &str, x: u16, y: u16) -> bool {
        self.passability.is_passable(map, x, y, false)
    }

    fn item(&self, item: &str) -> Option<ItemReference> {
        let definition = self.items.definition(item)?;
        let allowed_equipment_slots = match definition.kind.source_id {
            0 => BTreeSet::from([EquipmentSlotSeed::Head]),
            1 => BTreeSet::from([EquipmentSlotSeed::Accessory]),
            2 => BTreeSet::from([EquipmentSlotSeed::RingLeft, EquipmentSlotSeed::RingRight]),
            3 => BTreeSet::from([EquipmentSlotSeed::Wrist]),
            4 => BTreeSet::from([EquipmentSlotSeed::Body]),
            5 => BTreeSet::from([EquipmentSlotSeed::Feet]),
            6 => BTreeSet::from([EquipmentSlotSeed::Weapon]),
            7 => BTreeSet::from([EquipmentSlotSeed::Mount]),
            8 => BTreeSet::from([EquipmentSlotSeed::Pet]),
            _ => BTreeSet::new(),
        };
        Some(ItemReference {
            allowed_equipment_slots,
            max_stack: definition.behavior.stack.limit,
        })
    }

    fn skill(&self, skill: &str) -> Option<SkillReference> {
        let template = self.skills.get_by_id(skill)?;
        let profession = match template.req_profession.as_str() {
            "释家" => Some(ProfessionSeed::Buddhist),
            "道家" => Some(ProfessionSeed::Taoist),
            "儒家" => Some(ProfessionSeed::Scholar),
            "" | "ANY" => None,
            _ if template.profession == "生活" => None,
            _ => return None,
        };
        Some(SkillReference {
            profession,
            max_level: template.max_level,
        })
    }
}

#[derive(Debug, Clone)]
struct MaterializeOptions {
    pub test_default_password: String,
    pub environment: BTreeMap<String, String>,
}

impl MaterializeOptions {
    fn resolve_password(&self, password: &PasswordSeed) -> Result<String> {
        let value = match password {
            PasswordSeed::TestDefault => self.test_default_password.clone(),
            PasswordSeed::Environment { variable } => {
                self.environment.get(variable).cloned().with_context(|| {
                    format!("missing test credential environment value {variable}")
                })?
            }
        };
        if value.is_empty() {
            bail!("resolved test credential must not be empty");
        }
        if let Some(problem) = xlqy3_test_world::source_password_problem(&value) {
            bail!("resolved test credential would be refused at login: {problem}");
        }
        Ok(value)
    }
}

struct MaterializedAccount {
    pub id: String,
    password: String,
    pub characters: Vec<PlayerState>,
}

struct MaterializedTestWorld {
    pub report: ResolvedWorldReport,
    pub accounts: Vec<MaterializedAccount>,
    pub guilds: guild::GuildRegistry,
}

fn materialize(
    world: &TestWorld,
    catalogue: &ProductionReferenceCatalogue,
    options: &MaterializeOptions,
) -> Result<MaterializedTestWorld> {
    let report = world
        .resolve(catalogue)
        .map_err(|error| anyhow!(error.to_string()))?;

    let mut character_levels = HashMap::new();
    let mut character_guilds = HashMap::new();
    for guild_seed in &world.guilds {
        for member in &guild_seed.members {
            character_guilds.insert(
                member.character.as_str(),
                (guild_seed.name.as_str(), member.position.as_str()),
            );
        }
    }

    let mut accounts = Vec::with_capacity(world.accounts.len());
    for account_seed in &world.accounts {
        let password = options.resolve_password(&account_seed.password)?;
        let mut characters = Vec::with_capacity(account_seed.characters.len());
        for character_seed in &account_seed.characters {
            let mut player = materialize_character(character_seed, catalogue)?;
            if let Some((guild_name, guild_place)) =
                character_guilds.get(character_seed.id.as_str())
            {
                player.relations.guild_name = (*guild_name).to_string();
                player.conn.guild_place = (*guild_place).to_string();
            }
            character_levels.insert(character_seed.id.as_str(), player.progress.level);
            characters.push(player);
        }
        accounts.push(MaterializedAccount {
            id: account_seed.id.clone(),
            password,
            characters,
        });
    }

    let mut registry = guild::GuildRegistry::new();
    for guild_seed in &world.guilds {
        let master = guild_seed
            .members
            .iter()
            .find(|member| member.authority == GuildAuthoritySeed::Master)
            .expect("validated guild has exactly one master");
        let master_name = character_name(world, &master.character)
            .expect("validated guild member reference disappeared")
            .to_string();
        let mut members = HashMap::with_capacity(guild_seed.members.len());
        let mut member_order = Vec::with_capacity(guild_seed.members.len());
        for member_seed in &guild_seed.members {
            let name = character_name(world, &member_seed.character)
                .expect("validated guild member reference disappeared")
                .to_string();
            let level = *character_levels
                .get(member_seed.character.as_str())
                .expect("validated guild member level disappeared");
            member_order.push(name.clone());
            members.insert(
                name.clone(),
                guild::GuildMember {
                    name,
                    rank: member_seed.position.clone(),
                    title: member_seed.title.clone(),
                    level,
                    online: false,
                    contribution: member_seed.contribution,
                    online_client: Default::default(),
                },
            );
        }
        let notices = guild_seed
            .notices
            .iter()
            .map(|notice| {
                Ok(guild::GuildNotice {
                    id: notice.id,
                    author: character_name(world, &notice.author)
                        .with_context(|| {
                            format!("validated notice author {} disappeared", notice.author)
                        })?
                        .to_string(),
                    text: notice.text.clone(),
                    created_at_unix_ms: notice.created_at_unix_ms,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        registry.guilds.insert(
            guild_seed.name.clone(),
            guild::Guild {
                name: guild_seed.name.clone(),
                master: master_name,
                level: i32::from(guild_seed.level),
                exp: guild_seed.experience,
                fame: guild_seed.fame,
                money: guild_seed.treasury,
                members,
                member_order,
                notices,
            },
        );
    }
    registry
        .validate_durable()
        .map_err(|reason| anyhow!("materialized guild registry is invalid: {reason}"))?;

    Ok(MaterializedTestWorld {
        report,
        accounts,
        guilds: registry,
    })
}

/// Test-only: validate a declarative world against the production catalogues
/// and materialize one of its characters without storage. The in-process
/// assistant scenario runner uses this so scenario worlds go through exactly
/// the same `resolve` + `materialize_character` path as seeded browser worlds.
#[cfg(test)]
pub(crate) fn materialize_scenario_character(
    world: &TestWorld,
    data_root: &Path,
    character_id: &str,
) -> Result<PlayerState> {
    let catalogue = ProductionReferenceCatalogue::load(data_root)?;
    world
        .resolve(&catalogue)
        .map_err(|error| anyhow!("test world {} is invalid: {error}", world.id))?;
    let seed = world
        .accounts
        .iter()
        .flat_map(|account| &account.characters)
        .find(|character| character.id == character_id)
        .with_context(|| format!("test world {} has no character {character_id}", world.id))?;
    materialize_character(seed, &catalogue)
}

fn character_name<'a>(world: &'a TestWorld, handle: &str) -> Option<&'a str> {
    world
        .accounts
        .iter()
        .flat_map(|account| &account.characters)
        .find(|character| character.id == handle)
        .map(|character| character.name.as_str())
}

fn materialize_character(
    seed: &CharacterSeed,
    catalogue: &ProductionReferenceCatalogue,
) -> Result<PlayerState> {
    let source_profession = match seed.profession {
        ProfessionSeed::Buddhist => 0,
        ProfessionSeed::Scholar => 1,
        ProfessionSeed::Taoist => 2,
    };
    let source_gender = match seed.gender {
        xlqy3_test_world::GenderSeed::Male => 0,
        xlqy3_test_world::GenderSeed::Female => 1,
    };
    let mut player = db::build_source_character(&db::SourceCharacterCreationSpec {
        name: seed.name.clone(),
        source_gender,
        source_portrait: u16::from(seed.portrait),
        source_profession,
        spawn_index: 0,
    })?;
    player.progress.level = seed.level;
    player.progress.exp = seed.experience;
    player.progress.numen = seed.numen;
    player.profile.asc_class = ascension(seed.ascension);
    player.profile.asc_path = match seed.ascension_path {
        AscensionPathSeed::None => AscPath::None,
        AscensionPathSeed::Immortal => AscPath::Immortal,
        AscensionPathSeed::Demon => AscPath::Demon,
    };
    player.progress.base_pts = seed
        .attributes
        .base_points
        .unwrap_or(player.progress.base_pts);
    player.progress.fight_pts = seed
        .attributes
        .fight_points
        .unwrap_or(player.progress.fight_pts);
    player.progress.live_pts = seed
        .attributes
        .life_skill_points
        .unwrap_or(player.progress.live_pts);
    player.progress.strength = seed.attributes.strength.unwrap_or(player.progress.strength);
    player.progress.celerity = seed.attributes.celerity.unwrap_or(player.progress.celerity);
    player.progress.body = seed.attributes.body.unwrap_or(player.progress.body);
    player.progress.soul = seed.attributes.soul.unwrap_or(player.progress.soul);
    player.wallet.gold = seed.currencies.gold.unwrap_or(player.wallet.gold);
    player.wallet.store_gold = seed
        .currencies
        .stored_gold
        .unwrap_or(player.wallet.store_gold);
    player.wallet.item_gold = seed.currencies.item_gold.unwrap_or(player.wallet.item_gold);
    player.wallet.treasure_points = seed
        .currencies
        .treasure_points
        .unwrap_or(player.wallet.treasure_points);
    player.wallet.quest_points = seed
        .currencies
        .quest_points
        .unwrap_or(player.wallet.quest_points);
    player.standing.fame = seed.fame;
    player.location.map = seed.location.map.clone();
    player.location.x = seed.location.x;
    player.location.y = seed.location.y;
    let return_location = seed.return_location.as_ref().unwrap_or(&seed.location);
    player.location.return_map = return_location.map.clone();
    player.location.return_x = return_location.x;
    player.location.return_y = return_location.y;
    player.quests.task_vars = seed.tasks.variables.clone().into_iter().collect();
    player.quests.task_strings = seed.tasks.strings.clone().into_iter().collect();
    player.quests.task_state.source_values = seed.tasks.source_values.clone();
    player.quests.task_log = seed.tasks.completed.clone();
    for task_id in &seed.tasks.completed {
        task_state::offer(&mut player, task_id, task_id, false)?;
        let offered_revision = player
            .quests
            .task_state
            .records
            .get(task_id)
            .context("materialized completed task disappeared after offer")?
            .revision;
        task_state::apply_command(
            &mut player,
            task_id,
            xlqy3_shared::models::TaskCommandKind::Accept,
            offered_revision,
        )?;
        task_state::set_source_log(
            &mut player,
            task_id,
            seed.tasks.variables.get(task_id).copied().unwrap_or(1),
        )?;
        task_state::complete(&mut player, task_id)?;
    }
    player.relations.friends = seed
        .friends
        .iter()
        .map(|friend| friend.name.clone())
        .collect();
    if !seed.friends.is_empty() {
        player.quests.task_state.source_values.insert(
            "好友列表".into(),
            seed.friends
                .iter()
                .map(|friend| (friend.name.clone(), friend.favor))
                .collect(),
        );
    }
    for task in &seed.tasks.active {
        task_state::offer(
            &mut player,
            &task.id,
            if task.title.is_empty() {
                &task.id
            } else {
                &task.title
            },
            task.repeatable,
        )?;
        let offered_revision = player
            .quests
            .task_state
            .records
            .get(&task.id)
            .context("materialized offered task disappeared")?
            .revision;
        task_state::apply_command(
            &mut player,
            &task.id,
            xlqy3_shared::models::TaskCommandKind::Accept,
            offered_revision,
        )?;
        task_state::set_source_log(&mut player, &task.id, task.step)?;
        for objective in &task.kill_objectives {
            crate::task_objectives::register_kill(
                &mut player,
                &task.id,
                &objective.id,
                &objective.target,
                objective.required,
                objective.initial,
            )?;
        }
    }

    for equipment_seed in &seed.equipment {
        let slot_index = equipment_slot_index(equipment_seed.slot);
        let mut item = materialize_item(
            &catalogue.items,
            &equipment_seed.item,
            equipment_seed.quantity,
            equipment_seed.enchant,
            equipment_seed.bound,
            equipment_seed.quality,
            equipment_seed.item_class,
            equipment_seed.appearance_flags,
            equipment_seed.identified,
            equipment_seed.wu_xing,
            equipment_seed.gem_count,
        )?;
        let has_pet_seed = equipment_seed.pet_name.is_some()
            || equipment_seed.pet_level.is_some()
            || equipment_seed.pet_experience.is_some()
            || equipment_seed.pet_faith.is_some()
            || equipment_seed.pet_full_life;
        anyhow::ensure!(
            !has_pet_seed || item.kind == 8,
            "pet instance fields require pet equipment: {}",
            equipment_seed.item
        );
        if item.kind == 8 {
            if let Some(name) = &equipment_seed.pet_name {
                item.pet_name.clone_from(name);
            }
            if let Some(level) = equipment_seed.pet_level {
                item.pet_level = level;
            }
            if let Some(experience) = equipment_seed.pet_experience {
                item.pet_exp = experience;
            }
            if let Some(faith) = equipment_seed.pet_faith {
                item.pet_faith = faith;
            }
            if equipment_seed.pet_full_life {
                let definition = catalogue
                    .items
                    .definition(&item.name)
                    .context("materialized pet definition disappeared")?;
                item.pet_life = equipment::EffectiveItemStats::from_source(
                    &item,
                    definition,
                    catalogue.items.pet_mount_rules(),
                )
                .life;
            }
        }
        equipment::validate_equippable(
            &player,
            &catalogue.items,
            &item,
            slot_index,
            inventory::source_local_day(),
        )
        .map_err(|error| anyhow!("cannot equip {}: {}", equipment_seed.item, error.0))?;
        // A checkpoint can contain gear broken AFTER it was equipped. Validate
        // normal equip requirements first; then restore declared durability.
        // This does not let live players equip an already broken item.
        apply_seed_wear(&mut item, equipment_seed.wear)?;
        player.inventory.prepare_source_item_for_insert(&mut item);
        player.inventory.equip[usize::from(slot_index)] = Some(item);
    }
    for range_seed in &seed.bag_ranges {
        for slot in range_seed.first_slot..=range_seed.last_slot {
            let mut item = materialize_item(
                &catalogue.items,
                &range_seed.item,
                range_seed.quantity,
                range_seed.enchant,
                range_seed.bound,
                range_seed.quality,
                range_seed.item_class,
                range_seed.appearance_flags,
                range_seed.identified,
                range_seed.wu_xing,
                range_seed.gem_count,
            )?;
            apply_seed_wear(&mut item, range_seed.wear)?;
            player.inventory.prepare_source_item_for_insert(&mut item);
            let source_id = item.source_instance_id;
            player.inventory.bag[usize::from(slot)] = Some(item);
            player
                .inventory
                .note_source_item_appended(xlqy3_shared::models::ItemContainer::Bag, source_id);
        }
    }
    for bag_seed in &seed.bag {
        let mut item = materialize_item(
            &catalogue.items,
            &bag_seed.item,
            bag_seed.quantity,
            bag_seed.enchant,
            bag_seed.bound,
            bag_seed.quality,
            bag_seed.item_class,
            bag_seed.appearance_flags,
            bag_seed.identified,
            bag_seed.wu_xing,
            bag_seed.gem_count,
        )?;
        apply_seed_wear(&mut item, bag_seed.wear)?;
        player.inventory.prepare_source_item_for_insert(&mut item);
        let source_id = item.source_instance_id;
        player.inventory.bag[usize::from(bag_seed.slot)] = Some(item);
        player
            .inventory
            .note_source_item_appended(xlqy3_shared::models::ItemContainer::Bag, source_id);
    }
    for quick_seed in &seed.quick_items {
        let mut item = materialize_item(
            &catalogue.items,
            &quick_seed.item,
            quick_seed.quantity,
            quick_seed.enchant,
            quick_seed.bound,
            quick_seed.quality,
            quick_seed.item_class,
            quick_seed.appearance_flags,
            quick_seed.identified,
            quick_seed.wu_xing,
            quick_seed.gem_count,
        )?;
        apply_seed_wear(&mut item, quick_seed.wear)?;
        player.inventory.prepare_source_item_for_insert(&mut item);
        let source_id = item.source_instance_id;
        player.inventory.quick[usize::from(quick_seed.slot)] = Some(item);
        player
            .inventory
            .note_source_item_appended(xlqy3_shared::models::ItemContainer::Quick, source_id);
    }
    for store_seed in &seed.store {
        let mut item = materialize_item(
            &catalogue.items,
            &store_seed.item,
            store_seed.quantity,
            store_seed.enchant,
            store_seed.bound,
            store_seed.quality,
            0,
            0,
            true,
            0,
            0,
        )?;
        apply_seed_wear(&mut item, store_seed.wear)?;
        player.inventory.prepare_source_item_for_insert(&mut item);
        let source_id = item.source_instance_id;
        player.inventory.store[usize::from(store_seed.slot)] = Some(item);
        player
            .inventory
            .note_source_item_appended(xlqy3_shared::models::ItemContainer::Store, source_id);
    }
    player.inventory.normalize_source_item_order();

    for skill_seed in &seed.skills {
        let template = catalogue
            .skills
            .get_by_id(&skill_seed.skill)
            .with_context(|| format!("unknown skill {} after validation", skill_seed.skill))?;
        player.skills.push(SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: skill_seed.level,
            exp: skill_seed.experience,
            cooldown_ticks: 0,
        });
    }
    catalogue.skills.normalize_player_skills(&mut player)?;
    // A declarative world states the exact skill ranks. Record the current
    // stage's free rank-1 grant as done so the login backfill for older saves
    // (starter_pack::skills::backfill_on_login) does not rewrite them.
    player.profile.stage_skill_grant = Some(player.profile.asc_class);
    for quick in &seed.quick_skills {
        player.quick_skill_ids[usize::from(quick.slot)] = quick.skill.clone();
    }
    catalogue
        .skills
        .normalize_player_quick_skills(&mut player)?;

    equipment::recalculate_player(&mut player, &catalogue.items, inventory::source_local_day());
    player.pools.life = player.derived.life_max;
    player.pools.thew = player.derived.thew_max;
    player.pools.mana = player.derived.mana_max;
    player.pools.dander = 0;
    pools::apply(&mut player, &seed.pools, &catalogue.items)?;
    Ok(player)
}

fn materialize_item(
    catalogue: &items::ItemCatalogue,
    name: &str,
    quantity: u16,
    enchant: u8,
    bound: bool,
    quality: i32,
    item_class: i32,
    appearance_flags: u32,
    identified: bool,
    wu_xing: u8,
    gem_count: u8,
) -> Result<ItemSlot> {
    if !(0..=4).contains(&item_class) || !(0..=4).contains(&quality) {
        bail!("item {name} class/quality must both be in 0..=4");
    }
    if wu_xing > 5 {
        bail!("item {name} Wu Xing must be in 0..=5");
    }
    let definition = catalogue
        .definition(name)
        .with_context(|| format!("unknown source item {name}"))?;
    let mut item = if definition.kind.equipment && quantity == 1 {
        catalogue.new_task_reward_slot(
            name,
            item_class,
            quality,
            appearance_flags,
            bound,
            enchant,
        )?
    } else {
        let mut item = catalogue.new_slot(name, quantity)?;
        item.enchant = enchant;
        item.bound = bound;
        item.quality = quality;
        item
    };
    item.bound = bound;
    item.identified = identified;
    item.wu_xing = WuXing::from_u8(wu_xing.saturating_add(1));
    item.gem_count = gem_count;
    Ok(item)
}

/// Offline fixture override only: preserve the catalogue maximum and reject
/// impossible state before the materialized world is published to storage.
fn apply_seed_wear(item: &mut ItemSlot, wear: Option<i32>) -> Result<()> {
    if let Some(wear) = wear {
        anyhow::ensure!(
            item.wear_max > 0 && (0..=item.wear_max).contains(&wear),
            "invalid fixture durability {wear} for {} (source maximum {})",
            item.name,
            item.wear_max
        );
        item.wear = wear;
    }
    Ok(())
}

fn equipment_slot_index(slot: EquipmentSlotSeed) -> u8 {
    match slot {
        EquipmentSlotSeed::Head => 0,
        EquipmentSlotSeed::Accessory => 1,
        EquipmentSlotSeed::RingLeft => 2,
        EquipmentSlotSeed::RingRight => 3,
        EquipmentSlotSeed::Wrist => 4,
        EquipmentSlotSeed::Body => 5,
        EquipmentSlotSeed::Feet => 6,
        EquipmentSlotSeed::Weapon => 7,
        EquipmentSlotSeed::Mount => 8,
        EquipmentSlotSeed::Pet => 9,
    }
}

fn ascension(value: u8) -> AscClass {
    match value {
        1 => AscClass::First,
        2 => AscClass::Second,
        3 => AscClass::Third,
        4 => AscClass::Fourth,
        5 => AscClass::Fifth,
        _ => AscClass::Mortal,
    }
}

#[derive(Debug)]
struct StorageSeedReceipt {
    pub storage_url: String,
    pub player_revisions: BTreeMap<(String, String), i64>,
    pub guild_revision: i64,
    pub report: ResolvedWorldReport,
}

fn seed_isolated_storage(
    storage_url: &str,
    world: &MaterializedTestWorld,
) -> Result<StorageSeedReceipt> {
    seed_isolated_storage_inner(storage_url, world, None)
}

fn seed_isolated_storage_inner(
    storage_url: &str,
    world: &MaterializedTestWorld,
    fail_after_player: Option<usize>,
) -> Result<StorageSeedReceipt> {
    ensure_isolated_storage_url(storage_url)?;
    ensure_namespace_empty(storage_url)?;
    let result = (|| {
        db::init_schema(storage_url)?;
        let mut player_revisions = BTreeMap::new();
        let mut written_players = 0;
        for account in &world.accounts {
            db::verify_account(storage_url, &account.id, &account.password)?;
            for player in &account.characters {
                db::save_player(storage_url, &account.id, player)?;
                let loaded = db::load_player_record(storage_url, &account.id, &player.name)?
                    .with_context(|| {
                        format!(
                            "seeded player {}/{} did not load back",
                            account.id, player.name
                        )
                    })?;
                ensure_same_durable_player(player, &loaded.player)?;
                player_revisions.insert((account.id.clone(), player.name.clone()), loaded.revision);
                written_players += 1;
                if fail_after_player == Some(written_players) {
                    bail!("injected storage seed failure after player {written_players}");
                }
            }
        }
        let guild_revision = db::mirror_guild_registry_snapshot(storage_url, 0, &world.guilds)?;
        let loaded_guilds = db::load_guild_registry(storage_url)?;
        if serde_json::to_value(&loaded_guilds.registry)? != serde_json::to_value(&world.guilds)? {
            bail!("seeded guild registry failed production-codec read-back equality");
        }
        if loaded_guilds.revision != guild_revision {
            bail!(
                "seeded guild revision {} read back as {}",
                guild_revision,
                loaded_guilds.revision
            );
        }
        Ok(StorageSeedReceipt {
            storage_url: storage_url.to_string(),
            player_revisions,
            guild_revision,
            report: world.report.clone(),
        })
    })();
    if result.is_err() {
        clear_namespace(storage_url)?;
    }
    result
}

fn ensure_same_durable_player(expected: &PlayerState, actual: &PlayerState) -> Result<()> {
    if serde_json::to_value(expected)? != serde_json::to_value(actual)? {
        bail!(
            "seeded player {} failed production-codec read-back equality",
            expected.name
        );
    }
    Ok(())
}

/// A test world owns its whole storage: one SQLite file with an absolute path
/// and a distinctive file name (its namespace, recorded in the provenance).
fn isolated_storage_path(storage_url: &str) -> Result<PathBuf> {
    let raw = storage_url
        .strip_prefix("sqlite://")
        .or_else(|| storage_url.strip_prefix("sqlite:"))
        .context("test-world storage must be its own local SQLite file (sqlite:/absolute/path)")?;
    let path = PathBuf::from(raw);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    if !path.is_absolute()
        || stem.len() < 8
        || !stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        bail!("unsafe test-world storage file {stem:?}: needs an absolute path and a name of at least 8 letters, digits, '-' or '_'");
    }
    Ok(path)
}

fn ensure_isolated_storage_url(storage_url: &str) -> Result<()> {
    isolated_storage_path(storage_url).map(|_| ())
}

fn storage_namespace(storage_url: &str) -> Result<String> {
    let path = isolated_storage_path(storage_url)?;
    Ok(path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_string())
}

fn ensure_namespace_empty(storage_url: &str) -> Result<()> {
    let path = isolated_storage_path(storage_url)?;
    if path.exists() && db::stored_row_count(storage_url)? != 0 {
        bail!(
            "refusing to overwrite nonempty test-world storage {:?}",
            storage_namespace(storage_url)?
        );
    }
    Ok(())
}

/// Delete the world's storage file and its SQLite side files.
fn clear_namespace(storage_url: &str) -> Result<()> {
    let path = isolated_storage_path(storage_url)?;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| {
                    format!("remove test-world storage {}", Path::new(&file).display())
                })
            }
        }
    }
    Ok(())
}

/// Secret-bearing login identity retained only by the test-process harness.
/// Its debug representation deliberately excludes the password.
#[derive(Clone)]
pub struct TestWorldLogin {
    pub account: String,
    pub character: String,
    password: String,
}

impl TestWorldLogin {
    pub fn password(&self) -> &str {
        &self.password
    }
}

impl fmt::Debug for TestWorldLogin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TestWorldLogin")
            .field("account", &self.account)
            .field("character", &self.character)
            .field("password", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InitialPlayerRevision {
    pub account: String,
    pub character: String,
    pub revision: i64,
}

/// Reproducible, secret-free identity of one materialized test world.
#[derive(Debug, Clone, Serialize)]
pub struct TestWorldProvenance {
    pub world_id: String,
    pub declaration_sha256: String,
    pub catalogue_sha256: BTreeMap<String, String>,
    pub build_identity: String,
    pub random_seed: u64,
    pub clock: xlqy3_test_world::ClockSeed,
    pub storage_namespace: String,
    pub initial_player_revisions: Vec<InitialPlayerRevision>,
    pub initial_guild_revision: i64,
    pub resolved: ResolvedWorldReport,
}

/// Seed result consumed by `ProductionServer`; credentials never enter the
/// serializable provenance report.
pub struct SeededTestWorld {
    pub provenance: TestWorldProvenance,
    logins: BTreeMap<String, TestWorldLogin>,
}

impl SeededTestWorld {
    pub fn login(&self, character_handle: &str) -> Option<&TestWorldLogin> {
        self.logins.get(character_handle)
    }

    pub fn handles(&self) -> impl Iterator<Item = &str> {
        self.logins.keys().map(String::as_str)
    }
}

#[derive(Debug, Clone)]
pub struct SeedTestWorldOptions {
    pub test_default_password: String,
    pub environment: BTreeMap<String, String>,
    pub build_identity: String,
}

/// Parse, validate, materialize, publish and read back one declaration before
/// any production listener is started.
pub fn seed_world_source(
    storage_url: &str,
    data_root: &Path,
    source: &str,
    options: &SeedTestWorldOptions,
) -> Result<SeededTestWorld> {
    let declaration_sha256 = sha256_bytes(source.as_bytes());
    let world = xlqy3_test_world::parse(source)?;
    let catalogue = ProductionReferenceCatalogue::load(data_root)?;
    let materialized = materialize(
        &world,
        &catalogue,
        &MaterializeOptions {
            test_default_password: options.test_default_password.clone(),
            environment: options.environment.clone(),
        },
    )?;

    let mut logins = BTreeMap::new();
    for (account_seed, account) in world.accounts.iter().zip(&materialized.accounts) {
        for character in &account_seed.characters {
            if logins
                .insert(
                    character.id.clone(),
                    TestWorldLogin {
                        account: account.id.clone(),
                        character: character.name.clone(),
                        password: account.password.clone(),
                    },
                )
                .is_some()
            {
                bail!("duplicate validated character handle {}", character.id);
            }
        }
    }

    let catalogue_sha256 = catalogue_hashes(data_root)?;
    let receipt = seed_isolated_storage(storage_url, &materialized)?;
    let storage_namespace = storage_namespace(&receipt.storage_url)?;
    let initial_player_revisions = receipt
        .player_revisions
        .into_iter()
        .map(|((account, character), revision)| InitialPlayerRevision {
            account,
            character,
            revision,
        })
        .collect();
    Ok(SeededTestWorld {
        provenance: TestWorldProvenance {
            world_id: world.id,
            declaration_sha256,
            catalogue_sha256,
            build_identity: options.build_identity.clone(),
            random_seed: world.random_seed,
            clock: world.clock,
            storage_namespace,
            initial_player_revisions,
            initial_guild_revision: receipt.guild_revision,
            resolved: receipt.report,
        },
        logins,
    })
}

/// Exact-namespace cleanup used by the server lifetime guard.
pub fn clear_seeded_world(storage_url: &str) -> Result<()> {
    ensure_isolated_storage_url(storage_url)?;
    clear_namespace(storage_url)
}

fn catalogue_hashes(data_root: &Path) -> Result<BTreeMap<String, String>> {
    Ok(BTreeMap::from([
        (
            "items/catalogue.fbs".to_string(),
            sha256_file(&data_root.join("items/catalogue.fbs"))?,
        ),
        (
            "skills/catalogue.fbs".to_string(),
            sha256_file(&data_root.join("skills/catalogue.fbs"))?,
        ),
        (
            "maps/obstacles".to_string(),
            sha256_directory(&data_root.join("maps/obstacles"))?,
        ),
    ]))
}

fn sha256_file(path: &Path) -> Result<String> {
    Ok(sha256_bytes(&fs::read(path).with_context(|| {
        format!("read catalogue hash input {}", path.display())
    })?))
}

fn sha256_directory(path: &Path) -> Result<String> {
    let mut entries = fs::read_dir(path)
        .with_context(|| format!("read catalogue hash directory {}", path.display()))?
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    let mut hasher = Sha256::new();
    for entry in entries {
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let bytes = fs::read(entry.path())?;
        hasher.update((name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    const WORLD: &str =
        include_str!("../../test-world/tests/fixtures/guild-four-authorities.world.json");
    const TASK_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/task-hud-active.world.json");
    const TRADE_NEGATIVE_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/trade-negative.world.json");
    const ASSISTANT_SUSTAINED_MIXED_MEDICINE_WORLD: &str = include_str!(
        "../../test-world/tests/fixtures/assistant-sustained-mixed-medicine.world.json"
    );
    const ASSISTANT_PROTECTION_PRIORITY_WORLD: &str =
        include_str!("../../test-world/tests/fixtures/assistant-protection-priority.world.json");

    fn data_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../data")
            .canonicalize()
            .expect("production data root")
    }

    fn options() -> MaterializeOptions {
        MaterializeOptions {
            test_default_password: "world-core-password".to_string(),
            environment: BTreeMap::from([(
                "XLQY_E2E_PASSWORD".to_string(),
                "world-env-password".to_string(),
            )]),
        }
    }

    fn isolated_storage_url(label: &str) -> String {
        let file = std::env::temp_dir().join(format!(
            "xlqy_tw_{label}_{}.sqlite3",
            Uuid::new_v4().simple()
        ));
        format!("sqlite://{}", file.display())
    }

    fn materialized() -> Result<MaterializedTestWorld> {
        let world = xlqy3_test_world::parse(WORLD)?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        materialize(&world, &catalogue, &options())
    }

    #[test]
    fn durability_fixture_retains_source_maximum_and_unidentified_state() -> Result<()> {
        // Arrange
        let mut declaration = xlqy3_test_world::parse(WORLD)?;
        let seed = &mut declaration.accounts[0].characters[0];
        seed.bag = serde_json::from_value(serde_json::json!([
            {"slot": 7, "item": "金鳞刀", "wear": 0, "identified": false}
        ]))?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        let original = catalogue.items.new_slot("金鳞刀", 1)?;
        // Act
        let world = materialize(&declaration, &catalogue, &options())?;
        // Assert
        let item = world.accounts[0].characters[0].inventory.bag[7]
            .as_ref()
            .unwrap();
        assert_eq!(item.wear, 0);
        assert_eq!(item.wear_max, original.wear_max);
        assert!(item.wear_max > 0);
        assert!(!item.identified);
        assert_ne!(item.source_instance_id, 0);
        Ok(())
    }

    #[test]
    fn durability_fixture_can_restore_already_equipped_broken_weapon() -> Result<()> {
        // Arrange
        let mut declaration = xlqy3_test_world::parse(WORLD)?;
        declaration.accounts[0].characters[0].equipment[0].wear = Some(0);
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        // Act
        let world = materialize(&declaration, &catalogue, &options())?;
        // Assert
        let weapon = world.accounts[0].characters[0].inventory.equip[7]
            .as_ref()
            .unwrap();
        assert_eq!(weapon.name, "金鳞刀");
        assert_eq!(weapon.wear, 0);
        assert_eq!(weapon.wear_max, 100);
        Ok(())
    }

    #[test]
    fn durability_fixture_rejects_invalid_values_without_mutating_item() -> Result<()> {
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        for name in ["金鳞刀", "馒头"] {
            for wear in [-1, i32::MAX] {
                // Arrange
                let mut item = catalogue.items.new_slot(name, 1)?;
                let before = item.clone();
                // Act
                let result = apply_seed_wear(&mut item, Some(wear));
                // Assert
                assert!(result.is_err());
                assert_eq!(item.wear, before.wear);
                assert_eq!(item.wear_max, before.wear_max);
            }
        }
        Ok(())
    }

    #[test]
    fn explicit_return_location_is_distinct_from_checkpoint_spawn() -> Result<()> {
        let mut declaration = xlqy3_test_world::parse(WORLD)?;
        let seed = &mut declaration.accounts[0].characters[0];
        seed.return_location = Some(xlqy3_test_world::LocationSeed {
            map: "杭州城".to_string(),
            x: 27_232,
            y: 3_249,
        });
        let spawn_map = seed.location.map.clone();
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        let world = materialize(&declaration, &catalogue, &options())?;
        let player = &world.accounts[0].characters[0];

        assert_eq!(player.location.map, spawn_map);
        assert_eq!(player.location.return_map, "杭州城");
        assert_eq!(
            (player.location.return_x, player.location.return_y),
            (27_232, 3_249)
        );
        Ok(())
    }

    #[test]
    fn declared_skill_ranks_survive_the_login_stage_backfill() -> Result<()> {
        // Arrange: the declaration states the exact skill ranks.
        let declaration = xlqy3_test_world::parse(WORLD)?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        let mut world = materialize(&declaration, &catalogue, &options())?;
        let player = &mut world.accounts[0].characters[0];
        let declared = player.skills.clone();

        // Act
        let changed = crate::starter_pack::skills::backfill_on_login(player, &catalogue.skills);

        // Assert
        assert!(!changed);
        assert_eq!(player.skills, declared);
        Ok(())
    }

    #[test]
    fn explicit_pools_are_applied_after_equipment_and_skill_recalculation() -> Result<()> {
        // Arrange
        let mut declaration = xlqy3_test_world::parse(WORLD)?;
        declaration.accounts[0].characters[0].pools = xlqy3_test_world::PoolSeed {
            life: Some(1),
            thew: Some(0),
            mana: Some(2),
            pet_life: None,
        };
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        // Act
        let world = materialize(&declaration, &catalogue, &options())?;
        // Assert
        let player = &world.accounts[0].characters[0];
        assert_eq!(
            (player.pools.life, player.pools.thew, player.pools.mana),
            (1, 0, 2)
        );
        assert!(
            player.derived.life_max > 1
                && player.derived.thew_max > 0
                && player.derived.mana_max > 2
        );
        Ok(())
    }

    #[test]
    fn sustained_mixed_medicine_world_preserves_one_medicine_thresholds() -> Result<()> {
        // Arrange
        let declaration = xlqy3_test_world::parse(ASSISTANT_SUSTAINED_MIXED_MEDICINE_WORLD)?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;

        // Act
        let world = materialize(&declaration, &catalogue, &options())?;

        // Assert
        let player = &world.accounts[0].characters[0];
        assert_eq!(
            (
                player.derived.life_max,
                player.derived.thew_max,
                player.derived.mana_max
            ),
            (7020, 2110, 5660)
        );
        assert_eq!(
            (player.pools.life, player.pools.thew, player.pools.mana),
            (3271, 996, 3201)
        );
        let pet = player.inventory.equip[9]
            .as_ref()
            .context("sustained mixed medicine world has no equipped pet")?;
        assert_eq!(pet.name, "雪刃虎");
        assert_eq!(pet.pet_life, 2826);
        assert_eq!(
            crate::crafting::source_pet_life_max(
                pet,
                catalogue
                    .items
                    .definition(&pet.name)
                    .context("sustained mixed medicine pet definition missing")?,
                Some(crate::pet_mount::test_rules_shared()),
            ),
            5850
        );
        for (slot, name) in [
            (0, "尺素仙笺"),
            (1, "七星符"),
            (2, "试炼卷轴"),
            (3, "土地卷轴"),
            (20, "小还丹"),
            (21, "馒头"),
            (22, "二锅头"),
            (23, "低级饲料"),
        ] {
            assert_eq!(
                player.inventory.bag[slot]
                    .as_ref()
                    .map(|item| item.name.as_str()),
                Some(name),
                "unexpected item in bag slot {slot}"
            );
        }
        assert_eq!(player.inventory.equip.iter().flatten().count(), 10);
        assert_eq!(player.skills.len(), 5);
        assert_eq!(
            &player.quick_skill_ids[..2],
            &["道家/符术/001".to_string(), "道家/咒术/001".to_string()]
        );
        Ok(())
    }

    #[test]
    fn protection_priority_world_materializes_below_the_default_life_threshold() -> Result<()> {
        // Arrange
        let declaration = xlqy3_test_world::parse(ASSISTANT_PROTECTION_PRIORITY_WORLD)?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;

        // Act
        let world = materialize(&declaration, &catalogue, &options())?;

        // Assert
        let player = &world.accounts[0].characters[0];
        assert_eq!(player.location.map, "试炼幻境");
        assert_eq!(player.pools.life, 1000);
        assert_eq!(player.derived.life_max, 7020);
        assert!(i64::from(player.pools.life) < i64::from(player.derived.life_max) * 20 / 100);
        assert_eq!(player.inventory.equip.iter().flatten().count(), 10);
        assert!(player.inventory.bag.iter().all(Option::is_none));
        Ok(())
    }

    #[test]
    fn invalid_pet_pool_does_not_partially_change_player_pools() -> Result<()> {
        // Arrange
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        let mut player = PlayerState::default();
        player.pools.life = 50;
        player.derived.life_max = 100;
        let seed = xlqy3_test_world::PoolSeed {
            life: Some(1),
            pet_life: Some(1),
            ..Default::default()
        };
        // Act
        let result = pools::apply(&mut player, &seed, &catalogue.items);
        // Assert
        assert!(result.is_err());
        assert_eq!(player.pools.life, 50);
        Ok(())
    }

    #[test]
    fn active_task_seed_uses_production_lifecycle_state() -> Result<()> {
        let declaration = xlqy3_test_world::parse(TASK_WORLD)?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        let world = materialize(&declaration, &catalogue, &options())?;
        let player = &world.accounts[0].characters[0];
        let task = &player.quests.task_state.records["【启缘篇】消灭害虫"];

        assert_eq!(
            task.status,
            xlqy3_shared::models::TaskLifecycleStatus::Active
        );
        assert_eq!(task.step, 0);
        assert_eq!(task_state::source_log(player, &task.id), 0);
        assert_eq!(player.quests.task_vars.get("消灭害虫"), Some(&1));
        assert!(task.revision > 0);
        Ok(())
    }

    #[test]
    fn compact_bag_range_materializes_a_real_full_source_inventory() -> Result<()> {
        let declaration = xlqy3_test_world::parse(TRADE_NEGATIVE_WORLD)?;
        let catalogue = ProductionReferenceCatalogue::load(&data_root())?;
        let world = materialize(&declaration, &catalogue, &options())?;
        let receiver = &world.accounts[1].characters[0];

        assert_eq!(receiver.inventory.bag.len(), 200);
        assert!(receiver.inventory.bag.iter().all(Option::is_some));
        assert!(receiver
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|item| item.name == "馒头" && item.source_instance_id != 0));
        Ok(())
    }

    #[test]
    fn production_catalogues_materialize_complete_players_and_guild() -> Result<()> {
        let world = materialized()?;
        assert_eq!(world.accounts.len(), 4);
        let master = &world.accounts[0].characters[0];
        assert_eq!(
            master.profile.profession,
            xlqy3_shared::models::Profession::Buddhist
        );
        assert_eq!(master.progress.level, 90);
        assert_eq!(master.profile.asc_class, AscClass::Third);
        assert_eq!(master.inventory.equip[7].as_ref().unwrap().name, "金鳞刀");
        assert!(
            master.skills.is_empty(),
            "fixture declares no learned skills"
        );
        assert!(master.quick_skill_ids.iter().all(String::is_empty));
        assert_eq!(master.relations.guild_name, "测试帮派");
        assert!(master.derived.life_max > 0 && master.pools.life == master.derived.life_max);

        let guild = &world.guilds.guilds["测试帮派"];
        assert_eq!(guild.master, "测试掌门");
        assert_eq!(guild.members["测试副手"].contribution, 10);
        assert!(!guild.members["测试副手"].online);
        assert_eq!(guild.notices[0].author, "测试掌门");
        Ok(())
    }

    #[test]
    fn isolated_seed_round_trips_through_production_storage_codecs() -> Result<()> {
        let world = materialized()?;
        let storage_url = isolated_storage_url("roundtrip");
        let receipt = seed_isolated_storage(&storage_url, &world)?;
        assert_eq!(receipt.storage_url, storage_url);
        assert_eq!(receipt.player_revisions.len(), 4);
        assert!(receipt
            .player_revisions
            .values()
            .all(|revision| *revision == 0));
        assert_eq!(receipt.guild_revision, 1);
        assert_eq!(receipt.report.character_count, 4);

        let loaded = db::load_player_record(&storage_url, "founder-account", "测试掌门")?
            .expect("seeded master");
        assert_eq!(loaded.player.progress.level, 90);
        assert_eq!(
            loaded.player.inventory.equip[7].as_ref().unwrap().name,
            "金鳞刀"
        );
        let guilds = db::load_guild_registry(&storage_url)?;
        assert_eq!(guilds.registry.guilds["测试帮派"].notices.len(), 1);
        assert_eq!(
            guilds.registry.guilds["测试帮派"].members["测试副手"].contribution,
            10
        );
        clear_namespace(&storage_url)?;
        ensure_namespace_empty(&storage_url)?;
        Ok(())
    }

    #[test]
    fn partial_seed_failure_removes_only_the_new_namespace() -> Result<()> {
        let world = materialized()?;
        let storage_url = isolated_storage_url("rollback");
        let error = seed_isolated_storage_inner(&storage_url, &world, Some(1))
            .expect_err("injected failure must abort");
        assert!(error.to_string().contains("injected storage seed failure"));
        ensure_namespace_empty(&storage_url)?;
        Ok(())
    }

    #[test]
    fn nonempty_namespace_is_refused_without_deleting_existing_data() -> Result<()> {
        // Arrange: the storage file already holds an account.
        let world = materialized()?;
        let storage_url = isolated_storage_url("occupied");
        db::init_schema(&storage_url)?;
        db::register_account(&storage_url, "sentinel-account", "keep-me")?
            .expect("sentinel account");

        // Act
        let error = seed_isolated_storage(&storage_url, &world)
            .expect_err("occupied storage must be rejected");

        // Assert
        assert!(error.to_string().contains("refusing to overwrite"));
        assert!(db::account_exists(&storage_url, "sentinel-account")?);
        clear_namespace(&storage_url)?;
        Ok(())
    }

    #[test]
    fn test_default_password_longer_than_the_source_limit_is_refused() {
        // Arrange
        let options = MaterializeOptions {
            test_default_password: "x".repeat(crate::db::PASSWORD_MAX_CHARS + 1),
            environment: BTreeMap::new(),
        };

        // Act
        let error = options
            .resolve_password(&PasswordSeed::TestDefault)
            .expect_err("a password the login would refuse must not be seeded");

        // Assert
        assert!(error.to_string().contains("30-character"), "{error:#}");
    }

    #[test]
    fn test_world_account_rule_matches_the_production_login_rule() {
        // Arrange
        let cases = [
            "a".repeat(crate::db::ACCOUNT_MAX_CHARS),
            "a".repeat(crate::db::ACCOUNT_MAX_CHARS + 1),
            "trade-account.a@b#c_d".to_string(),
            "has space".to_string(),
            "名字".to_string(),
            String::new(),
        ];

        // Act
        let mismatches: Vec<_> = cases
            .iter()
            .filter(|account| {
                xlqy3_test_world::source_account_id_problem(account).is_none()
                    != crate::db::valid_account_name(account)
            })
            .collect();

        // Assert
        assert!(mismatches.is_empty(), "rules disagree for {mismatches:?}");
        assert_eq!(
            xlqy3_test_world::SOURCE_ACCOUNT_MAX_BYTES,
            crate::db::ACCOUNT_MAX_CHARS
        );
        assert_eq!(
            xlqy3_test_world::SOURCE_PASSWORD_MAX_CHARS,
            crate::db::PASSWORD_MAX_CHARS
        );
    }
}
