//! The simulated player: a real session, and the habits of somebody who
//! plays it. It only sends commands a client can send; being put on a map's
//! entrance stands in for the 土地卷轴.
#![cfg(test)]

use super::super::assistant_scenarios::{driver::Session, schema::FreshCharacter, setup};
use super::BagItem;
use crate::equipment::EffectiveItemStats;
use crate::world::SharedWorld;
use anyhow::{ensure, Result};
use std::time::{Duration, Instant};
use xlqy3_shared::models::S2cMsg;
use xlqy3_shared::models::{
    AssistantControlResultKind, C2sMsg, DialogueResponseKind, ItemContainer, PlayerState, Profession, Gender,
    SkillCommandKind, StoredAssistantActivityKind, ASSISTANT_CONFIG_SCHEMA_VERSION,
};

const STEP_MS: u64 = 20;
const FRAME_MS: u64 = 40;
/// How long a dead player looks at the death dialogue.
const REVIVE_AFTER_SECONDS: u32 = 10;
const EXP_PILL: &str = "经验丹";
const FOURTH_PILL: &str = "四次飞升丹";
const ASCENSION_PILLS: [&str; 3] = ["一次飞升丹", "二次飞升丹", "三次飞升丹"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Hero {
    /// A character just created, by profession.
    New(String),
    /// The only character of `<name>.world.json`.
    World(String),
    Trained(Trained),
}

/// A character who took the ordinary way up, at the level cap of his stage,
/// with every point in attack.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trained {
    pub profession: String,
    /// 3 or 4 飞.
    pub stage: u8,
    /// Wears what the character of `<gear>.world.json` wears; nothing: the
    /// starter set.
    #[serde(default)]
    pub gear: Option<String>,
    /// 强化 of every worn piece.
    pub enchant: u8,
}

/// A 雪刃虎 of the highest class at full 忠诚, as strong as its owner made it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pet {
    pub level: u8,
    pub stars: u8,
    /// 宠物资质.
    pub aptitude: u8,
}

impl Hero {
    pub(super) fn label(&self) -> String {
        match self {
            Self::New(label) | Self::World(label) => label.clone(),
            Self::Trained(trained) => format!("{}+{}", trained.profession, trained.enchant),
        }
    }
}

pub(super) struct Sim {
    pub world: SharedWorld,
    pub hero: Session,
    clock: engine_clock::SharedSimulationClock,
    start: Instant,
    ms: u64,
    dead_seconds: u32,
    /// Who plays without the assistant.
    pub by_hand: Option<super::hand::Hand>,
    pub prey: super::prey::Prey,
    pub storage: String,
    dir: std::path::PathBuf,
}

impl Drop for Sim {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `runtime::run_server`'s world without its storage: every public map with
/// its own monsters, the shops, the equipment lines and the 3.0 service.
fn full_world() -> Result<crate::world::World> {
    let data = setup::data_dir();
    let mut world = setup::build_world(&[])?;
    crate::world::load_maps_lazy(&mut world, &data)?;
    let items = &world.data.items;
    let rules = crate::pet_mount::PetMountRules::load(&data, items)?;
    let mut lines = crate::equipment_lines::EquipmentLineCatalogue::load(&data, items)?;
    lines.install_mount_lines(&rules, items)?;
    let gear = crate::v3_service::GearTable::new(items, &lines);
    let shops = crate::shop::ShopCatalogue::load(&data, items)?;
    let shared = world.data_mut();
    shared
        .items
        .attach_pet_mount_rules(std::sync::Arc::new(rules));
    shared.equipment_lines = lines;
    shared.shops = shops;
    world.v3 = crate::v3_service::V3RuntimeService::without_storage().with_gear(gear);
    let (templates, items) = (&world.data.npc_templates, &world.data.items);
    let tower = crate::dungeon::TowerCatalogue::load(&data, templates, items)?;
    world.dungeons.tower = Some(tower);
    let trials = crate::pet_mount::TrialCatalogue::load(&data, templates, items)?;
    world.dungeons.trials = Some(trials);
    crate::afk::load(&mut world, &data)?;
    Ok(world)
}

fn declared_character(name: &str) -> Result<PlayerState> {
    let path = super::fixtures().join(format!("{name}.world.json"));
    let declared = xlqy3_test_world::parse(&std::fs::read_to_string(path)?)
        .map_err(|error| anyhow::anyhow!("{name}: {error}"))?;
    setup::materialize(&declared, &declared.accounts[0].characters[0].id)
}

impl Sim {
    pub(super) async fn new(hero: &Hero) -> Result<Self> {
        let mut world = full_world()?;
        let player = match hero {
            Hero::New(profession) | Hero::Trained(Trained { profession, .. }) => {
                // Some equipment is for one sex only.
                let gear = match hero {
                    Hero::Trained(Trained { gear, .. }) => gear.as_deref(),
                    _ => None,
                };
                let female = match gear {
                    Some(gear) => declared_character(gear)?.gender == Gender::Female,
                    None => false,
                };
                let fresh = FreshCharacter {
                    profession: profession.clone(),
                    female,
                    trained_to_level: None,
                    change_class_to: None,
                };
                setup::fresh_character(&mut world, &fresh, "模拟玩家")?
            }
            Hero::World(name) => declared_character(name)?,
        };
        let clock = world.simulation_clock.clone();
        let world = crate::world::share(world);
        let id = uuid::Uuid::new_v4().simple();
        let dir = std::env::temp_dir().join(format!("xlqy3-play-{id}"));
        std::fs::create_dir_all(&dir)?;
        let storage = format!("sqlite://{}", dir.join("save.sqlite3").display());
        crate::db::init_schema(&storage)?;
        let mut hero = Session::admit(&world, &storage, "play".into(), player).await?;
        hero.enter_map(&world).await;
        // The books count every piece that drops and what recycling would pay.
        let mut shared = world.lease().await;
        let record = shared.v3.ensure_player_record(&hero.player);
        record.filter_rule.auto_recycle_enabled = false;
        drop(shared);
        Ok(Self {
            start: clock.now(),
            world,
            hero,
            clock,
            ms: 0,
            dead_seconds: 0,
            by_hand: None,
            prey: Default::default(),
            storage,
            dir,
        })
    }

    pub(super) fn elapsed_ms(&self) -> u64 {
        self.ms
    }

    /// One line on what is going on, for `XLQY_PLAY_DIARY=1`.
    pub(super) async fn diary(&self) -> String {
        use xlqy3_shared::models::EntityInteraction::{ActiveAttack, PassiveAttack};
        const NEAR: i32 = 1_000;
        let player = &self.hero.player;
        if let Some(hand) = &self.by_hand {
            return format!(
                "at {},{} life {}/{} mana {} thew {}, {}",
                player.x, player.y, player.life, player.life_max, player.mana, player.thew, hand.last
            );
        }
        let world = self.world.lease().await;
        let runtime = &world.assistant_runtimes[&player.name];
        let far = |x: u16, y: u16| {
            let (x, y) = (
                i32::from(x) - i32::from(player.x),
                i32::from(y) - i32::from(player.y),
            );
            x.abs().max(y.abs())
        };
        let map = &world.maps[&player.map];
        let alive = map
            .npcs
            .iter()
            .filter(|npc| npc.hp > 0 && matches!(npc.interaction, PassiveAttack | ActiveAttack));
        let near: Vec<_> = alive.filter(|npc| far(npc.x, npc.y) < NEAR).collect();
        let target = runtime.target.as_ref().map(|target| {
            let npc = map.npcs.iter().find(|npc| npc.id == target.entity_id);
            npc.map(|npc| {
                (
                    npc.template.name.clone(),
                    npc.template.level,
                    npc.hp,
                    npc.template.life_max,
                    far(npc.x, npc.y),
                )
            })
        });
        format!(
            "{}飞{} str {} cel {} body {} soul {} left {} worn {} at {},{} life {}/{} mana {} thew {} kills {} {:?} skill {} near {:?} target {target:?}",
            player.asc_class as u8, player.level, player.strength, player.celerity, player.body,
            player.soul, player.base_pts, player.inventory.equip.iter().flatten().count(),
            player.x, player.y, player.life, player.life_max, player.mana, player.thew,
            runtime.export_statistics().kills, runtime.phase, runtime.current_skill_id,
            near.iter().map(|npc| format!("{}{}", npc.template.name, npc.template.level)).collect::<Vec<_>>(),
        )
    }

    pub(super) async fn send(&mut self, message: C2sMsg) -> Result<Vec<S2cMsg>> {
        self.hero.send(&self.world, &self.storage, message).await
    }

    /// The world's frames and everything due for the player, for a second.
    pub(super) async fn second(&mut self) -> Result<()> {
        for _ in 0..1_000 / STEP_MS {
            if self.ms % FRAME_MS == 0 {
                crate::world::tick_npc_movement(&self.world).await;
            }
            if self.ms % 1_000 == 0 {
                crate::world::tick_once(&self.world).await;
                self.world.lease().await.tick_v3_world();
            }
            let now = self.start + Duration::from_millis(self.ms);
            self.hero.pump(&self.world, &self.storage, now).await?;
            if let Some(mut hand) = self.by_hand.take() {
                self.hand(&mut hand, self.ms, STEP_MS).await?;
                self.by_hand = Some(hand);
            }
            if self.ms % super::prey::EVERY_MS == 0 {
                self.count_the_dead().await;
            }
            self.ms += STEP_MS;
            self.clock.advance(Duration::from_millis(STEP_MS))?;
        }
        Ok(())
    }

    /// A second on `map`; who dies revives in town and comes back. Returns
    /// the deaths.
    pub(super) async fn one_second(&mut self, map: &str) -> Result<u32> {
        self.second().await?;
        if !self.hero.player.dead {
            self.dead_seconds = 0;
            return Ok(0);
        }
        self.dead_seconds += 1;
        if self.dead_seconds == REVIVE_AFTER_SECONDS {
            let method = crate::death::REVIVE_RETURN_CITY;
            self.send(C2sMsg::Revive { method }).await?;
            ensure!(!self.hero.player.dead, "the player could not revive");
            self.travel(map).await?;
            if self.by_hand.is_none() {
                self.start_assistant().await?;
            }
        }
        Ok(u32::from(self.dead_seconds == 1))
    }

    /// Open the 新手大礼包, take its pills up to 三飞, dress, spend the points;
    /// a trained character goes on to his stage and his own equipment.
    pub(super) async fn get_ready(&mut self, hero: &Hero) -> Result<()> {
        if self.slot(crate::starter_pack::PACK_ITEM).is_none() {
            return Ok(());
        }
        self.use_item(crate::starter_pack::PACK_ITEM).await?;
        for pill in ASCENSION_PILLS {
            self.use_item(EXP_PILL).await?;
            self.use_item(pill).await?;
        }
        if let Hero::Trained(trained) = hero {
            self.train(trained).await?;
        }
        self.dress().await?;
        self.spend_points().await?;
        self.second().await
    }

    async fn train(&mut self, trained: &Trained) -> Result<()> {
        ensure!(matches!(trained.stage, 3 | 4), "3 or 4 飞");
        // 3.0.8 forbids `经验丹` at 三飞及以上 (`exp_pill::refusal`), so level the
        // test fixture directly to the stage cap before/after 四次飞升丹.
        let level_to = |player: &mut PlayerState, target: u8| {
            while player.level < target {
                let (before_lv, before_exp) = (player.level, player.exp);
                let _ = xlqy3_shared::formulas::add_exp(
                    player,
                    crate::task_ir::exp_pill::EXP_PILL_EXP,
                );
                if (player.level, player.exp) == (before_lv, before_exp) {
                    break;
                }
            }
        };
        let third_cap = xlqy3_shared::formulas::source_top_level(self.hero.player.asc_class);
        level_to(&mut self.hero.player, third_cap);
        {
            let world = self.world.lease().await;
            crate::equipment::recalculate_player(
                &mut self.hero.player,
                &world.data.items,
                crate::inventory::source_local_day(),
            );
            crate::effects::clamp_player_resources(&mut self.hero.player, &world.data.skills);
        }
        if trained.stage == 4 {
            let pills = [BagItem {
                item: FOURTH_PILL.into(),
                quantity: 1,
            }];
            self.pack(&pills).await?;
            self.publish().await;
            self.use_item(FOURTH_PILL).await?;
            level_to(&mut self.hero.player, 120);
            let world = self.world.lease().await;
            crate::equipment::recalculate_player(
                &mut self.hero.player,
                &world.data.items,
                crate::inventory::source_local_day(),
            );
            crate::effects::clamp_player_resources(&mut self.hero.player, &world.data.skills);
        }
        let bag = &mut self.hero.player.inventory.bag;
        if let Some(gear) = &trained.gear {
            bag.fill(None);
            let worn = declared_character(gear)?.inventory.equip;
            for (slot, piece) in bag.iter_mut().zip(worn.iter().flatten()) {
                *slot = Some(piece.clone());
            }
        }
        // The mount and the pet keep theirs.
        for piece in bag.iter_mut().flatten().filter(|piece| piece.item_class > 0) {
            piece.enchant = trained.enchant;
        }
        self.publish().await;
        Ok(())
    }

    /// Take `pet` along in place of the one he has.
    pub(super) async fn bring(&mut self, pet: Option<&Pet>) -> Result<()> {
        let Some(pet) = pet else { return Ok(()) };
        let mut world = self.world.lease().await;
        let items = &world.data.items;
        let mut item = crate::starter_pack::open::starter_pet(items)?;
        (item.pet_level, item.enchant, item.pet_aptitude) = (pet.level, pet.stars, pet.aptitude);
        let definition = items.definition(&item.name).expect("the starter pet");
        let rules = items.pet_mount_rules();
        item.pet_life = EffectiveItemStats::from_source(&item, definition, rules).life;
        self.hero.player.inventory.equip[crate::pet_mount::PET_SLOT] = Some(item);
        world.sync_owned_pet(&self.hero.player);
        drop(world);
        self.publish().await;
        Ok(())
    }

    /// The world keeps its own copy of who is online.
    pub(super) async fn publish(&mut self) {
        let player = &self.hero.player;
        let mut world = self.world.lease().await;
        world.online.insert(player.name.clone(), player.clone());
    }

    pub(super) fn slot(&self, item: &str) -> Option<u16> {
        let bag = &self.hero.player.inventory.bag;
        bag.iter()
            .position(|slot| slot.as_ref().is_some_and(|slot| slot.name == item))
            .and_then(|slot| u16::try_from(slot).ok())
    }

    async fn use_item(&mut self, item: &str) -> Result<()> {
        let slot = self.slot(item);
        ensure!(slot.is_some(), "{item} is not in the bag");
        let container = ItemContainer::Bag;
        let slot = slot.unwrap_or_default();
        let mut replies = self.send(C2sMsg::UseItem { container, slot }).await?;
        // Go through its dialogue, always with the first choice.
        for _ in 0..20 {
            let Some(answer) = replies.iter().find_map(first_choice) else {
                break;
            };
            replies = self.send(answer).await?;
        }
        self.second().await?;
        self.second().await
    }

    /// Wear what is in the bag; points go where a piece asks for them.
    async fn dress(&mut self) -> Result<()> {
        for bag_slot in 0..u16::try_from(self.hero.player.inventory.bag.len()).unwrap_or(u16::MAX) {
            while self.hero.player.inventory.bag[usize::from(bag_slot)].is_some() {
                let replies = self.send(C2sMsg::Equip { bag_slot }).await?;
                let reason = replies.iter().find_map(|reply| match reply {
                    S2cMsg::ActionResult { reason, .. } if !reason.is_empty() => Some(reason),
                    _ => None,
                });
                let Some(stat) = reason.and_then(|reason| reason.strip_suffix("-requirement"))
                else {
                    break;
                };
                if matches!(stat, "level" | "sex") || self.hero.player.base_pts == 0 {
                    break;
                }
                let before = self.hero.player.base_pts;
                let command = C2sMsg::AllocStat {
                    stat: stat.to_string(),
                    points: 1,
                };
                self.send(command).await?;
                ensure!(self.hero.player.base_pts < before, "no point into {stat}");
            }
        }
        Ok(())
    }

    /// The remaining points into attack, the skill points into the F keys.
    async fn spend_points(&mut self) -> Result<()> {
        let points = self.hero.player.base_pts;
        let stat = match self.hero.player.profession {
            Profession::Scholar => "soul",
            _ => "strength",
        };
        if points > 0 {
            let stat = stat.to_string();
            self.send(C2sMsg::AllocStat { stat, points }).await?;
        }
        for skill_id in self.hero.player.quick_skill_ids.clone() {
            let mut before = i32::MIN;
            while !skill_id.is_empty() && self.hero.player.fight_pts != before {
                before = self.hero.player.fight_pts;
                self.send(C2sMsg::SkillCommand {
                    kind: SkillCommandKind::Upgrade,
                    skill_id: skill_id.clone(),
                    slot: 0,
                })
                .await?;
            }
        }
        Ok(())
    }

    pub(super) async fn pack(&mut self, bag: &[BagItem]) -> Result<()> {
        let world = self.world.lease().await;
        let player = &mut self.hero.player;
        for BagItem { item, quantity } in bag {
            let mut left = *quantity;
            while left > 0 {
                let mut slot = world.data.items.new_slot(item, 1)?;
                slot.quantity = left.min(100);
                left -= slot.quantity;
                crate::inventory::add_to_bag(&mut player.inventory, &world.data.items, slot)
                    .map_err(|error| anyhow::anyhow!("{item}: {}", error.0))?;
            }
        }
        player.inventory.normalize_source_item_order();
        Ok(())
    }

    /// The mount bosses would let him wait for hours.
    pub(super) async fn call_the_mount_bosses(&self) {
        let mut world = self.world.lease().await;
        world.tick_v3_world();
        world.v3.mount_bosses_are_due();
        world.tick_v3_world();
    }

    pub(super) async fn travel(&mut self, map: &str) -> Result<()> {
        let [x, y] = crate::v3_config::current().policy_for_map(map).entrance;
        let player = &mut self.hero.player;
        player.map = map.into();
        (player.x, player.y) = (u16::try_from(x)?, u16::try_from(y)?);
        self.publish().await;
        self.hero.enter_map(&self.world).await;
        Ok(())
    }

    async fn runtime_revision(&self) -> u64 {
        let world = self.world.lease().await;
        let runtime = world.assistant_runtimes.get(&self.hero.player.name);
        runtime.map_or(0, |runtime| runtime.revision)
    }

    /// The character's own settings, but fighting and picking up only.
    pub(super) async fn fight_only(
        &mut self,
        medicine: Option<xlqy3_shared::assistant_medicine::Config>,
    ) -> Result<()> {
        use StoredAssistantActivityKind::{Combat, Pickup};
        let profile = &self.hero.player.assistant_profile;
        let (expected_config_revision, mut config) =
            (profile.config_revision, profile.config.clone());
        for activity in &mut config.activities {
            activity.enabled = matches!(activity.kind, Combat | Pickup);
        }
        if let Some(medicine) = medicine {
            config.medicine = medicine;
        }
        let message = C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: self.runtime_revision().await,
            expected_config_revision,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config,
        };
        accepted(&self.send(message).await?)
    }

    pub(super) async fn start_assistant(&mut self) -> Result<()> {
        let message = C2sMsg::AssistantStart {
            client_request_id: 2,
            expected_runtime_revision: self.runtime_revision().await,
            expected_config_revision: self.hero.player.assistant_profile.config_revision,
        };
        accepted(&self.send(message).await?)
    }
}

fn accepted(replies: &[S2cMsg]) -> Result<()> {
    let refused = replies.iter().find_map(|reply| match reply {
        S2cMsg::AssistantControlResult { kind, reason, .. }
            // After a revival it goes on by itself.
            if *kind != AssistantControlResultKind::Accepted && reason != "already-running" =>
        {
            Some(reason)
        }
        _ => None,
    });
    ensure!(refused.is_none(), "the assistant refused: {refused:?}");
    Ok(())
}

pub(super) fn first_choice(reply: &S2cMsg) -> Option<C2sMsg> {
    use xlqy3_shared::models::DialogueNodeKind::{Choice, Line};
    let S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        kind: kind @ (Choice | Line),
        choices,
        ..
    } = reply
    else {
        return None;
    };
    Some(C2sMsg::DialogueResponse {
        interaction_id: interaction_id.clone(),
        node_id: node_id.clone(),
        kind: match kind {
            Line => DialogueResponseKind::Continue,
            _ => DialogueResponseKind::Choose,
        },
        choice_id: choices
            .first()
            .map(|choice| choice.id.clone())
            .unwrap_or_default(),
        input_value: String::new(),
    })
}
