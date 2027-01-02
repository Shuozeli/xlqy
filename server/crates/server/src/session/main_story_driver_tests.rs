//! In-process main-story and 八仙 checkpoint driver.
//!
//! Each test boots the real authoritative world (selected task IR, objective
//! catalogue, items, drops, maps and NPC placements), seeds one character at a
//! source checkpoint, then drives the real `handle_msg` session path with
//! binary-decoded `TalkToNpc` / `DialogueResponse` frames. Assertions compare
//! task variables, rewards and the next dialogue against the selected scripts
//! quoted next to each test. Kill objectives are credited through the real
//! `task_objectives::record_kill` hook (the same call made by combat) and
//! monster drop items are seeded as fixture setup; neither ever writes a task
//! variable directly.

use super::*;
use crate::world::{SessionVisibility, World};
use std::{path::Path, sync::OnceLock};
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::{AscPath, DialogueNodeKind, DialogueResponseKind, Gender, Profession};

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn task_ir() -> crate::task_ir::TaskIrCatalogue {
    static IR: OnceLock<crate::task_ir::TaskIrCatalogue> = OnceLock::new();
    IR.get_or_init(|| crate::task_ir::TaskIrCatalogue::load(&data_dir()).expect("task IR"))
        .clone()
}

fn production_world() -> World {
    let data = data_dir();
    let templates = crate::world::load_npc_templates(&data).expect("NPC templates");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let passability = crate::passability::PassabilityMap::load(&data);
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = task_ir();
    let task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let mut runtime = World::new(templates, skills, passability, mounts);
    runtime.data_mut().task_ir = Some(task_ir);
    runtime.data_mut().task_objectives = task_objectives;
    runtime.data_mut().source_portals =
        crate::teleport::SourcePortalCatalogue::load(&data).expect("source maps");
    runtime.source_drops = crate::loot::SourceDropCatalogue::load(&data).expect("drops");
    runtime.source_death_scripts =
        crate::death_scripts::SourceDeathScriptCatalogue::load(&data).expect("death scripts");
    runtime.data_mut().pets = crate::pets::PetCatalogue::load(&data, &items).expect("pets");
    runtime.data_mut().items = items;
    crate::world::load_and_spawn_all_maps(&mut runtime, &data).expect("source NPCs");
    runtime.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    runtime.simulation_clock.pause().expect("pause clock");
    runtime
}

fn decoded(bytes: &[u8]) -> Vec<S2cMsg> {
    let mut cursor = 0usize;
    let mut messages = Vec::new();
    while cursor < bytes.len() {
        let size = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        messages.push(decode_s2c(&bytes[cursor..cursor + size + 4]).unwrap());
        cursor += size + 4;
    }
    messages
}

/// One seeded character plus the shared world it plays in.
pub(in crate::session) struct Story {
    pub(in crate::session) storage_url: String,
    pub(in crate::session) account: String,
    revision: i64,
    pub(in crate::session) world: SharedWorld,
    pub(in crate::session) player: PlayerState,
    visibility: SessionVisibility,
    /// Every dialogue line shown so far, as `speaker: text`.
    transcript: Vec<String>,
    /// Presentation language of the session: every outbound buffer passes
    /// through the send-boundary localizer, as the connection's frame transform
    /// (`ws::handle_ws`) does.
    /// Logic (choices, assertions) always reads the Chinese source frames.
    locale: xlqy3_shared::i18n::Locale,
    /// Every frame as the client received it (localized for `locale`).
    shown: Vec<S2cMsg>,
    /// Every outbound buffer: (source bytes, bytes on the wire).
    wire: Vec<(Vec<u8>, Vec<u8>)>,
}

pub(in crate::session) struct Seed<'a> {
    pub(in crate::session) vars: &'a [(&'a str, i32)],
    /// Selected-server `任务记录` values read back by `GetTaskLog`.
    pub(in crate::session) logs: &'a [(&'a str, i32)],
    pub(in crate::session) completed: &'a [&'a str],
    pub(in crate::session) active: &'a [(&'a str, i32)],
    pub(in crate::session) items: &'a [(&'a str, u16)],
    pub(in crate::session) level: u8,
    pub(in crate::session) path: AscPath,
}

impl Default for Seed<'_> {
    fn default() -> Self {
        Self {
            vars: &[],
            logs: &[],
            completed: &[],
            active: &[],
            items: &[],
            level: 45,
            path: AscPath::None,
        }
    }
}

impl Story {
    pub(in crate::session) async fn new(name: &str, seed: Seed<'_>) -> Self {
        let runtime = production_world();
        let mut player = PlayerState {
            name: name.into(),
            map: "杭州城".into(),
            x: 20_857,
            y: 8_944,
            level: seed.level,
            profession: Profession::Taoist,
            gender: Gender::Female,
            asc_path: seed.path,
            // A chosen 仙/魔 path implies the first ascension (飞升).
            asc_class: if seed.path == AscPath::None {
                xlqy3_shared::models::AscClass::Mortal
            } else {
                xlqy3_shared::models::AscClass::First
            },
            life: 10_000,
            life_max: 10_000,
            entity_state: EntityState::Stand,
            ..PlayerState::default()
        };
        for (name, value) in seed.vars {
            crate::task_state::set_source_var(&mut player, name, *value).unwrap();
        }
        player.task_log = seed.completed.iter().map(|id| id.to_string()).collect();
        for id in seed.completed {
            crate::task_state::offer(&mut player, id, id, false).unwrap();
            let revision = player.task_state.records[*id].revision;
            crate::task_state::apply_command(
                &mut player,
                id,
                xlqy3_shared::models::TaskCommandKind::Accept,
                revision,
            )
            .unwrap();
            let value = player.task_vars.get(*id).copied().unwrap_or(1);
            crate::task_state::set_source_log(&mut player, id, value).unwrap();
            crate::task_state::complete(&mut player, id).unwrap();
        }
        for (id, step) in seed.active {
            crate::task_state::offer(&mut player, id, id, false).unwrap();
            let revision = player.task_state.records[*id].revision;
            crate::task_state::apply_command(
                &mut player,
                id,
                xlqy3_shared::models::TaskCommandKind::Accept,
                revision,
            )
            .unwrap();
            crate::task_state::set_source_log(&mut player, id, *step).unwrap();
        }
        for (id, value) in seed.logs {
            crate::task_state::set_source_log(&mut player, id, *value).unwrap();
        }
        player.exp = i64::from(seed.level).pow(4);
        for (slot, (item, quantity)) in seed.items.iter().enumerate() {
            player.inventory.bag[slot] =
                Some(runtime.data.items.new_slot(item, *quantity).unwrap());
        }
        player.inventory.normalize_source_item_order();
        let world = crate::world::share(runtime);
        let account = format!("acct-{}", uuid::Uuid::new_v4().simple());
        let storage_dir =
            std::env::temp_dir().join(format!("xlqy3-main-story-driver-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&storage_dir).unwrap();
        let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
        crate::db::init_schema(&storage_url).unwrap();
        crate::db::save_player(&storage_url, &account, &player).unwrap();
        crate::session::register_online_player(&world, &account, &player)
            .await
            .expect("register player");
        let visibility = SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);
        Self {
            storage_url,
            account,
            revision: 0,
            world,
            player,
            visibility,
            transcript: Vec::new(),
            locale: xlqy3_shared::i18n::Locale::ZhCn,
            shown: Vec::new(),
            wire: Vec::new(),
        }
    }

    /// Record one outbound buffer as the client would receive it and return
    /// the source frames for the driver's logic.
    fn deliver(&mut self, bytes: Vec<u8>) -> Vec<S2cMsg> {
        let sent = xlqy3_shared::i18n::outbound::localize_frame(self.locale, bytes.clone());
        self.shown.extend(decoded(&sent));
        let frames = decoded(&bytes);
        self.wire.push((bytes, sent));
        frames
    }

    pub(in crate::session) async fn send(&mut self, msg: C2sMsg) -> Vec<S2cMsg> {
        crate::session::world_job::publish(&self.world, &self.player).await;
        let mut bytes = crate::session::Out::new();
        crate::session::handle_authenticated_msg(
            msg,
            &self.account,
            &mut self.revision,
            &mut self.player,
            &self.world,
            &self.storage_url,
            &mut bytes,
            &mut None,
            &mut self.visibility,
        )
        .await
        .unwrap_or_else(|error| panic!("handle main-story command: {error:#}"));
        self.deliver(crate::session::outgoing::wire_bytes(&bytes))
    }

    /// Fire the connection's pending source `Sleep` or acknowledged
    /// screen-fade continuation, exactly as the WebSocket loop does once its
    /// wall-clock deadline passes.
    async fn fire_due_timer(&mut self) -> Option<Vec<S2cMsg>> {
        let sleep =
            crate::session::next_source_sleep_deadline(&self.world, &self.player.name).await;
        let fade = crate::session::next_screen_fade_deadline(&self.world, &self.player.name).await;
        let (deadline, is_sleep) = match (sleep, fade) {
            (Some(sleep), _) => (sleep, true),
            (None, Some(fade)) => (fade, false),
            (None, None) => return None,
        };
        tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await;
        let mut bytes = crate::session::Out::new();
        if is_sleep {
            crate::session::handle_source_sleep_timer(
                &self.account,
                &mut self.revision,
                &mut self.player,
                &self.world,
                &self.storage_url,
                &mut bytes,
                &mut None,
                &mut self.visibility,
            )
            .await
            .expect("source Sleep continuation");
        } else {
            crate::session::handle_screen_fade_timer(
                &self.account,
                &mut self.revision,
                &mut self.player,
                &self.world,
                &self.storage_url,
                &mut bytes,
                &mut None,
                &mut self.visibility,
            )
            .await
            .expect("source screen-fade continuation");
        }
        Some(self.deliver(crate::session::outgoing::wire_bytes(&bytes)))
    }

    /// Place the character next to the named NPC on `map` (as navigation
    /// would) and return its runtime id.
    async fn approach(&mut self, map: &str, npc: &str) -> String {
        let (id, x, y) = {
            let world = self.world.lease().await;
            let instance = world
                .maps
                .get(map)
                .unwrap_or_else(|| panic!("map {map} is not loaded"))
                .npcs
                .iter()
                .find(|candidate| candidate.template.name == npc)
                .unwrap_or_else(|| panic!("{npc} is not placed on {map}"));
            (instance.id.clone(), instance.x, instance.y)
        };
        self.player.map = map.into();
        self.player.x = x.saturating_add(24);
        self.player.y = y.saturating_add(12);
        self.visibility =
            SessionVisibility::new(&self.player.name, map, self.player.x, self.player.y, &[]);
        let mut world = self.world.lease().await;
        world
            .online
            .insert(self.player.name.clone(), self.player.clone());
        id
    }

    /// Talk to `npc` and walk the selected script to its end. Each prompt is
    /// answered with the first label in `choices` it offers (in order of use).
    async fn talk(&mut self, map: &str, npc: &str, choices: &[&str]) -> Vec<String> {
        let npc_id = self.approach(map, npc).await;
        let frames = self.send(C2sMsg::TalkToNpc { npc_id }).await;
        self.walk(frames, choices).await
    }

    /// Use the first bag stack of `item` (its `\Task\物品` script runs) and
    /// walk any dialogue it opens like [`Self::talk`].
    async fn use_item(&mut self, item: &str, choices: &[&str]) -> Vec<String> {
        let slot = self
            .player
            .inventory
            .bag
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|slot| slot.name == item))
            .unwrap_or_else(|| panic!("{item} is not in the bag"));
        let frames = self
            .send(C2sMsg::UseItem {
                container: xlqy3_shared::models::ItemContainer::Bag,
                slot: u16::try_from(slot).unwrap(),
            })
            .await;
        self.walk(frames, choices).await
    }

    /// Walk the issued dialogue to its end, answering each prompt with the
    /// first label in `choices` it offers (in order of use).
    async fn walk(&mut self, mut frames: Vec<S2cMsg>, choices: &[&str]) -> Vec<String> {
        let mut lines = Vec::new();
        let mut choice_index = 0usize;
        for _ in 0..400 {
            let fade = frames.iter().find_map(|frame| match frame {
                S2cMsg::ScreenFade {
                    interaction_id,
                    fade_id,
                    requires_completion: true,
                    ..
                } => Some((interaction_id.clone(), fade_id.clone())),
                _ => None,
            });
            if let Some((interaction_id, fade_id)) = fade {
                frames = self
                    .send(C2sMsg::ScreenFadeComplete {
                        interaction_id,
                        fade_id,
                    })
                    .await;
                continue;
            }
            let node = frames.iter().rev().find_map(|frame| match frame {
                S2cMsg::DialogueNode {
                    interaction_id,
                    node_id,
                    kind,
                    speaker,
                    text,
                    choices,
                    requires_response,
                    ..
                } => Some((
                    interaction_id.clone(),
                    node_id.clone(),
                    *kind,
                    speaker.clone(),
                    text.clone(),
                    choices.clone(),
                    *requires_response,
                )),
                _ => None,
            });
            let Some((interaction_id, node_id, kind, speaker, text, offered, _)) =
                node.clone().filter(|node| node.6)
            else {
                if let Some((.., speaker, text, _, _)) = node {
                    lines.push(format!("{speaker}: {text}"));
                }
                match self.fire_due_timer().await {
                    Some(next) => {
                        frames = next;
                        continue;
                    }
                    None => break,
                }
            };
            lines.push(format!("{speaker}: {text}"));
            let (response, choice_id) = if kind == DialogueNodeKind::Choice || !offered.is_empty() {
                let wanted = choices.get(choice_index).copied().unwrap_or_else(|| {
                    panic!("no scripted answer for prompt {text:?} offering {offered:?}")
                });
                choice_index += 1;
                let choice = offered
                    .iter()
                    .find(|choice| choice.label.contains(wanted))
                    .unwrap_or_else(|| panic!("prompt {text:?} lacks {wanted:?}: {offered:?}"));
                lines.push(format!("> {}", choice.label));
                (DialogueResponseKind::Choose, choice.id.clone())
            } else {
                (DialogueResponseKind::Continue, String::new())
            };
            frames = self
                .send(C2sMsg::DialogueResponse {
                    interaction_id,
                    node_id,
                    kind: response,
                    choice_id,
                    input_value: String::new(),
                })
                .await;
        }
        self.transcript.extend(lines.iter().cloned());
        lines
    }

    fn var(&self, name: &str) -> i32 {
        self.player.task_vars.get(name).copied().unwrap_or(0)
    }

    fn log(&self, name: &str) -> i32 {
        crate::task_state::source_log(&self.player, name)
    }

    fn count(&self, item: &str) -> u32 {
        crate::task_objectives::inventory_count(&self.player, item)
    }

    async fn give(&mut self, item: &str, quantity: u16) {
        let slot = {
            let world = self.world.lease().await;
            world.data.items.new_slot(item, quantity).unwrap()
        };
        let free = self
            .player
            .inventory
            .bag
            .iter()
            .position(Option::is_none)
            .expect("free bag slot");
        self.player.inventory.bag[free] = Some(slot);
        self.player.inventory.normalize_source_item_order();
    }

    /// Credit kills through the same hook combat uses, then refresh the
    /// selected-client kill variables as `advance_combat_reward` does.
    async fn kill(&mut self, npc: &str, times: u32) {
        for _ in 0..times {
            crate::task_objectives::record_kill(npc, &mut self.player).unwrap();
        }
        let mut world = self.world.lease().await;
        synchronize_source_client_variables(&mut world, &self.player);
    }
}

fn said(lines: &[String], needle: &str) -> bool {
    lines.iter().any(|line| line.contains(needle))
}

#[tokio::test]
async fn harness_smoke_miaoshan_greeting() {
    // Arrange
    let mut story = Story::new("主线驱动烟测", Seed::default()).await;

    // Act
    let lines = story.talk("天台山", "妙善", &[]).await;

    // Assert
    assert!(said(&lines, "天台山上风景真的是很好啊"), "{lines:?}");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Purse {
    exp: i64,
    gold: u64,
    numen: i32,
    fame: i32,
}

impl Story {
    fn purse(&self) -> Purse {
        Purse {
            exp: self.player.exp,
            gold: self.player.gold,
            numen: self.player.numen,
            fame: self.player.fame,
        }
    }

    fn gained(&self, before: Purse) -> Purse {
        let now = self.purse();
        Purse {
            exp: now.exp - before.exp,
            gold: now.gold - before.gold,
            numen: now.numen - before.numen,
            fame: now.fame - before.fame,
        }
    }
}

/// State after 文丑丑奖励 closes the three 十步一杀 branches (十步一杀=4) and
/// 八仙元神 has reached 2, the gate 妙善 checks on line 18.
const AFTER_THREE_BRANCHES_VARS: &[(&str, i32)] = &[
    ("弦真之虑", 3),
    ("洗心先贤", 3),
    ("血图天月", 2),
    ("仁心之祸", 0),
    ("元元师太", 3),
    ("红叶剑客", 1),
    ("奇人丑丑", 1),
    ("十步一杀", 4),
    ("八仙元神", 2),
];
const AFTER_THREE_BRANCHES_LOGS: &[(&str, i32)] = &[
    ("仁心之祸", 3),
    ("元元师太", 3),
    ("红叶剑客", 2),
    ("奇人丑丑", 2),
    ("血图天月", 1),
];

/// 十步一杀 4 -> 6: 释武尊 Proc D (病失三魂), 华陀 Proc C (捕捉草精), 释武尊
/// Proc E (慈航普渡), then 妙善 lines 12-58 with 慈航普渡奖励.txt.
#[tokio::test]
async fn main_story_shibu_yisha_soul_loss_to_cihang_reward_follows_source_scripts() {
    // Arrange
    let mut story = Story::new(
        "十步一杀驱动",
        Seed {
            vars: AFTER_THREE_BRANCHES_VARS,
            logs: AFTER_THREE_BRANCHES_LOGS,
            items: &[("元元师太的信物", 1)],
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 释武尊.txt:55-57 -> Proc D lines 152-159.
    let lines = story.talk("杭州城", "释武尊", &["我这就去"]).await;
    assert!(said(&lines, "柳夫人三魂七魄少了三魂"), "{lines:?}");
    assert_eq!(story.var("病失三魂"), 1);
    // 仁心之祸奖励.txt:9-11 with 元元师太 log 3 consumes the token only.
    assert_eq!(story.count("元元师太的信物"), 0);
    assert_eq!(story.var("十步一杀"), 4);

    // 华陀.txt:5-6 (未飞升) -> Proc C lines 31-49.
    let lines = story.talk("太湖湖底", "华陀", &["要不我帮你去捉吧"]).await;
    assert!(said(&lines, "我需要十只万年草精"), "{lines:?}");
    assert_eq!(story.var("捕捉草精"), 1);
    let lines = story.talk("太湖湖底", "华陀", &[]).await;
    assert!(said(&lines, "我需要10个万年草精"), "{lines:?}");
    story.give("万年草精", 10).await;
    let lines = story.talk("太湖湖底", "华陀", &[]).await;
    assert!(said(&lines, "这么难捉的万年草精都被你捉到了"), "{lines:?}");
    // 捕捉草精奖励.txt:7-11.
    assert_eq!(story.var("捕捉草精"), 2);
    assert_eq!(story.var("十步一杀"), 5);
    assert_eq!(story.count("万年草精"), 0);
    assert_eq!(story.log("捕捉草精"), 1);
    assert_eq!(story.log("病失三魂"), 1);

    // 释武尊.txt:63-66 -> Proc E lines 173-178.
    let lines = story
        .talk("杭州城", "释武尊", &["那我这就跑一趟天台山"])
        .await;
    assert!(said(&lines, "妙善仙子"), "{lines:?}");
    assert_eq!(story.var("慈航普渡"), 1);

    // 妙善.txt:18-26 -> 慈航普渡奖励.txt:3-6.
    let lines = story.talk("天台山", "妙善", &["居士是世外高人"]).await;
    assert!(said(&lines, "武夷山密道"), "{lines:?}");
    assert_eq!(story.var("慈航普渡"), 2);
    assert_eq!(story.log("慈航普渡"), 1);
    let lines = story.talk("天台山", "妙善", &[]).await;
    assert!(said(&lines, "百草鉴</color>还未找到"), "{lines:?}");

    // 妙善.txt:34-57 -> 慈航普渡奖励.txt:8-38 (Taoist female: 平静手镯).
    for item in ["百草鉴", "龙云撅", "吞云谱"] {
        story.give(item, 1).await;
    }
    let before = story.purse();
    let lines = story.talk("天台山", "妙善", &[]).await;

    assert!(
        said(&lines, "百草仙</color>、<color=255,128,0>赵老爵爷"),
        "{lines:?}"
    );
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 2_210_000,
            gold: 1_800,
            numen: 1_800,
            fame: 10,
        }
    );
    assert_eq!(story.count("平静手镯"), 1);
    for item in ["百草鉴", "龙云撅", "吞云谱"] {
        assert_eq!(story.count(item), 0, "{item} must be taken");
    }
    assert_eq!(story.var("慈航普渡"), 3);
    assert_eq!(story.log("慈航普渡"), 2);
    assert_eq!(story.var("病失三魂"), 2);
    assert_eq!(story.log("病失三魂"), 2);
    assert_eq!(story.var("十步一杀"), 6);
    assert_eq!(story.var("十方之墓"), 1);
}

/// 十方之墓 and its three sibling gates: 妙善 Proc lines 66-112, 人厨子,
/// 赵老爵爷, 百草仙, 乩童 and the reward script 妙善的奖励2.txt.
#[tokio::test]
async fn main_story_ten_tombs_siblings_and_reward_follow_source_scripts() {
    // Arrange: 慈航普渡奖励.txt:29-33 plus 妙善.txt:55-56 have just run.
    let vars: Vec<(&str, i32)> = AFTER_THREE_BRANCHES_VARS
        .iter()
        .copied()
        .filter(|(name, _)| *name != "十步一杀")
        .chain([
            ("十步一杀", 6),
            ("捕捉草精", 2),
            ("病失三魂", 2),
            ("慈航普渡", 3),
            ("十方之墓", 1),
        ])
        .collect();
    let logs: Vec<(&str, i32)> = AFTER_THREE_BRANCHES_LOGS
        .iter()
        .copied()
        .chain([("捕捉草精", 1), ("病失三魂", 2), ("慈航普渡", 2)])
        .collect();
    let mut story = Story::new(
        "十方之墓驱动",
        Seed {
            vars: &vars,
            logs: &logs,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 妙善.txt:76-80 names the first missing sibling.
    let lines = story.talk("天台山", "妙善", &[]).await;
    assert!(said(&lines, "你去找过人厨子了吗"), "{lines:?}");

    // 人厨子.txt:6-23 (剥取 < 3) then 38-46 -> 天香毛囊.txt:11-21.
    let lines = story.talk("雁荡山", "人厨子", &["好啊，我倒想看看"]).await;
    assert!(said(&lines, "仙霞岭密道"), "{lines:?}");
    assert_eq!(story.var("天香毛囊"), 1);
    story.give("天香囊", 20).await;
    let lines = story.talk("雁荡山", "人厨子", &[]).await;
    assert!(said(&lines, "这下可以开工"), "{lines:?}");
    assert_eq!(story.var("天香毛囊"), 2);
    assert_eq!(story.log("天香毛囊"), 1);
    assert_eq!(story.count("天香囊"), 0);

    // 赵老爵爷.txt:6-24 (挖矿 < 3) -> 断龙之石.txt:12-15, then 42-49 -> 17-25.
    let lines = story
        .talk("天目山", "赵老爵爷", &["那好吧，我去给你找来"])
        .await;
    assert!(said(&lines, "1个断龙石</color>就够"), "{lines:?}");
    assert_eq!((story.var("断龙之石"), story.log("断龙之石")), (1, 1));
    story.give("断龙石", 1).await;
    let lines = story.talk("天目山", "赵老爵爷", &[]).await;
    assert!(said(&lines, "断龙石终于找到了"), "{lines:?}");
    assert_eq!((story.var("断龙之石"), story.log("断龙之石")), (2, 2));
    assert_eq!(story.count("断龙石"), 0);

    // 百草仙.txt:6-24 (采集 < 3) -> 采集仙芝.txt:7-10, then 42-49 -> 12-21.
    let lines = story.talk("奇石洞", "百草仙", &["好吧!我去找就是了"]).await;
    assert!(said(&lines, "找到之后就来找我"), "{lines:?}");
    assert_eq!((story.var("采集仙芝"), story.log("采集仙芝")), (1, 1));
    story.give("洛羽仙芝", 1).await;
    let lines = story.talk("奇石洞", "百草仙", &[]).await;
    assert!(said(&lines, "找到了洛羽仙芝"), "{lines:?}");
    assert_eq!((story.var("采集仙芝"), story.log("采集仙芝")), (2, 2));

    // 妙善.txt:89-95 -> 十方之墓.txt:6-9.
    let lines = story.talk("天台山", "妙善", &[]).await;
    assert!(said(&lines, "慧清现在在天台山拜天台"), "{lines:?}");
    assert_eq!((story.var("十方之墓"), story.log("十方之墓")), (2, 1));

    // 乩童.txt:2-11 -> 十方之墓.txt:11-31 summons 变异的慧清 at (11056,740).
    let lines = story.talk("天台山", "乩童", &[]).await;
    assert!(said(&lines, "只见乩童一阵灵动"), "{lines:?}");
    {
        let world = story.world.lease().await;
        let summoned = world.maps["天台山"]
            .npcs
            .iter()
            .find(|npc| npc.template.name == "变异的慧清")
            .expect("十方之墓.txt:29 AddPosNpc(\"变异的慧清\",11056,740)");
        assert_eq!((summoned.x, summoned.y), (11_056, 740));
    }
    let lines = story.talk("天台山", "妙善", &[]).await;
    assert!(said(&lines, "把封印的元神夺回来"), "{lines:?}");

    // 妙善.txt:99-110 -> 妙善的奖励2.txt:11-34 once the seal drops.
    story.give("封印的元神", 1).await;
    let before = story.purse();
    let lines = story.talk("天台山", "妙善", &[]).await;

    assert!(said(&lines, "不妨找华陀神医试试"), "{lines:?}");
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 2_400_000,
            gold: 2_400,
            numen: 2_400,
            fame: 10,
        }
    );
    assert_eq!(story.count("朝霞映日靴"), 1);
    assert_eq!((story.var("十方之墓"), story.log("十方之墓")), (3, 2));
    // The seal stays in the bag for 千里江陵.txt / 曲径通幽.txt.
    assert_eq!(story.count("封印的元神"), 1);
}

/// Chapter one closed: 十方之墓 completed and the seal still carried.
const CHAPTER_ONE_DONE_VARS: &[(&str, i32)] = &[
    ("十步一杀", 6),
    ("慈航普渡", 3),
    ("十方之墓", 3),
    ("天香毛囊", 2),
    ("断龙之石", 2),
    ("采集仙芝", 2),
];
const CHAPTER_ONE_DONE_LOGS: &[(&str, i32)] = &[
    ("慈航普渡", 2),
    ("十方之墓", 2),
    ("天香毛囊", 1),
    ("断龙之石", 2),
    ("采集仙芝", 2),
];

/// 第二章 immortal entry: 华陀.txt:14-16 -> Proc A lines 93-108 ->
/// 千里江陵.txt:4-11 exchanges the seal for 内昭千金方.
#[tokio::test]
async fn main_story_chapter_two_immortal_entry_follows_huatuo_proc_a() {
    // Arrange
    let mut story = Story::new(
        "第二章仙入口",
        Seed {
            vars: CHAPTER_ONE_DONE_VARS,
            logs: CHAPTER_ONE_DONE_LOGS,
            items: &[("封印的元神", 1)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act
    let lines = story.talk("太湖湖底", "华陀", &["先生尽管吩咐"]).await;

    // Assert
    assert!(said(&lines, "去江陵府，如何"), "{lines:?}");
    assert_eq!((story.var("千里江陵"), story.log("千里江陵")), (1, 1));
    assert_eq!(story.count("封印的元神"), 0);
    assert_eq!(story.count("内昭千金方"), 1);
    assert!(story.player.task_state.records.contains_key("序言二"));
    assert!(story.player.task_state.records.contains_key("千里江陵"));
    let lines = story.talk("太湖湖底", "华陀", &[]).await;
    assert!(said(&lines, "老夫也要前往柳府走一遭了"), "{lines:?}");
}

/// 第二章 demon entry: 华陀.txt:18-21 `If(ct==2)` (sic, no `$`) -> Proc B
/// lines 125-149 -> 曲径通幽.txt:11-18 trades the seal for 金算盘. The shipped
/// client's GetIfOpr reads on to line 27's `<<40`, so line 19 is `2 < 40`
/// (task_ir/source_if.rs).
#[tokio::test]
async fn main_story_chapter_two_demon_entry_follows_huatuo_proc_b() {
    // Arrange
    let mut story = Story::new(
        "第二章魔入口",
        Seed {
            vars: CHAPTER_ONE_DONE_VARS,
            logs: CHAPTER_ONE_DONE_LOGS,
            items: &[("封印的元神", 1)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act
    let lines = story
        .talk("太湖湖底", "华陀", &["先生似乎对我不太放心"])
        .await;

    // Assert
    assert!(said(&lines, "你从何时堕入魔道的"), "{lines:?}");
    assert_eq!((story.var("曲径通幽"), story.log("曲径通幽")), (1, 1));
    assert_eq!(story.var("爱财如命"), 1);
    assert_eq!(story.count("封印的元神"), 0);
    assert_eq!(story.count("金算盘"), 1);
}

/// 【错落江湖－魔】 爱财如命 end to end after Proc B handed over 金算盘:
/// 黑炎子.txt Proc B, the four 公告栏, 城门守卫 and 爱财如命.txt / 爱财如命一.txt,
/// then 五损魔君.txt:10-37 opens 魔途献艺.
#[tokio::test]
async fn main_story_demon_money_lover_reaches_wusun_through_source_scripts() {
    // Arrange: 曲径通幽.txt:20-24 (no seal carried) has just run.
    let vars: Vec<(&str, i32)> = CHAPTER_ONE_DONE_VARS
        .iter()
        .copied()
        .chain([("曲径通幽", 1), ("爱财如命", 1)])
        .collect();
    let logs: Vec<(&str, i32)> = CHAPTER_ONE_DONE_LOGS
        .iter()
        .copied()
        .chain([("曲径通幽", 1)])
        .collect();
    let mut story = Story::new(
        "爱财如命驱动",
        Seed {
            vars: &vars,
            logs: &logs,
            items: &[("金算盘", 1)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;
    const HERBS: [&str; 6] = ["乌蔹莓", "芍药", "薄荷", "五倍子", "天麻", "防风"];

    // Act / Assert: 黑炎子.txt:123-150 -> 爱财如命.txt:11-21.
    let lines = story.talk("江陵府", "黑炎子", &["很好！是什么买卖"]).await;
    assert!(said(&lines, "无奸不商"), "{lines:?}");
    assert_eq!((story.var("爱财如命"), story.log("爱财如命")), (2, 1));
    assert_eq!(story.log("曲径通幽"), 2);
    assert_eq!(story.count("金算盘"), 0);

    // 黑炎子.txt:155-185 -> 爱财如命.txt:23-63.
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(said(&lines, "乌蔹莓</color>还不够"), "{lines:?}");
    for herb in HERBS {
        story.give(herb, 7).await;
    }
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(said(&lines, "把小广告拿来"), "{lines:?}");
    assert_eq!((story.var("爱财如命"), story.log("爱财如命")), (3, 2));
    assert_eq!(story.count("造谣公告"), 4);
    for herb in HERBS {
        assert_eq!(story.count(herb), 0, "{herb} must be taken");
    }

    // 西门公告栏.txt:3-10 -> 爱财如命.txt:65-74. Line 67 is the malformed
    // `If("造谣公告"<<4)`: KsScript compares 4 == 0 and falls through.
    let lines = story.talk("江陵府", "西门公告栏", &[]).await;
    assert!(said(&lines, "有人张贴非法宣传品"), "{lines:?}");
    assert_eq!((story.var("爱财如命"), story.log("爱财如命")), (4, 3));
    assert_eq!(story.count("造谣公告"), 0);

    // 黑炎子.txt:192-198 -> 爱财如命.txt:76-81.
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(said(&lines, "我给你一包蒙汗药"), "{lines:?}");
    assert_eq!((story.var("爱财如命"), story.log("爱财如命")), (5, 4));
    assert_eq!((story.count("造谣公告"), story.count("蒙汗药")), (4, 1));

    // 城门守卫.txt:8-17 with 迷魂酒 -> 爱财如命.txt:83-97.
    story.give("迷魂酒", 1).await;
    let lines = story.talk("江陵府", "城门守卫", &[]).await;
    assert!(said(&lines, "好困啊"), "{lines:?}");
    assert_eq!((story.var("爱财如命"), story.log("爱财如命")), (6, 5));
    assert_eq!(story.count("迷魂酒"), 0);

    // Each 公告栏.txt:13-26 -> 爱财如命.txt:100-131 posts one notice.
    for (board, posted) in [
        ("西门公告栏", 3),
        ("东门公告栏", 2),
        ("南门公告栏", 1),
        ("北门公告栏", 0),
    ] {
        let lines = story.talk("江陵府", board, &[]).await;
        assert!(said(&lines, "这样就贴好了"), "{board}: {lines:?}");
        assert_eq!(story.var(board), 1, "{board}");
        assert_eq!(story.count("造谣公告"), posted, "{board}");
    }

    // 黑炎子.txt:205-222 -> 爱财如命一.txt:10-12 (`SetTaskVar($爱财如命==7)`
    // writes 7) -> RunScript 黑炎子.txt:225-235 -> 爱财如命.txt:136-140.
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(said(&lines, "五损魔君"), "{lines:?}");
    assert_eq!((story.var("爱财如命"), story.log("爱财如命")), (8, 7));
    assert_eq!(story.var("魔途献艺"), 1);

    // 五损魔君.txt:10-37 opens 【错落江湖－魔】's last task.
    let lines = story
        .talk("江陵府", "五损魔君", &["有什么任务尽管吩咐"])
        .await;
    assert!(said(&lines, "你的第一个任务就是洗劫药材车"), "{lines:?}");
    assert!(story.player.task_state.records.contains_key("魔途献艺"));
    // 魔途献艺.txt:6-14 reads the 爱财如命 log (7 > 6).
    assert_eq!((story.var("魔途献艺"), story.log("魔途献艺")), (2, 1));
}

const BAXIAN_SPIRITS: [&str; 8] = [
    "铁拐李元神",
    "汉钟离元神",
    "张果老元神",
    "吕洞宾元神",
    "何仙姑元神",
    "蓝采和元神",
    "韩湘子元神",
    "曹国舅元神",
];

/// 【八仙】 entry: 启缘使者.txt:2-5 -> Proc A lines 111-125.
#[tokio::test]
async fn baxian_entry_accepts_eight_spirits_from_qiyuan_envoy() {
    // Arrange
    let mut story = Story::new("八仙入口", Seed::default()).await;

    // Act
    let lines = story
        .talk("杭州城", "启缘使者", &["八仙任务", "答应帮忙"])
        .await;

    // Assert
    assert!(said(&lines, "八个在世元神"), "{lines:?}");
    assert_eq!(story.var("八仙元神"), 1);
    assert!(story
        .player
        .task_state
        .records
        .contains_key("【八仙】八仙元神"));
    let lines = story.talk("杭州城", "启缘使者", &["八仙任务"]).await;
    assert!(
        said(&lines, "你还没有找到<color=255,128,0>铁拐李元神"),
        "{lines:?}"
    );
}

/// 【八仙】 铁拐李 branch after the 手足情深 first slice: 蓝迦.txt:13-58 with
/// 寻找蓝迦.txt:11-19 and 蓝迦的奖励.txt:7-24.
#[tokio::test]
async fn baxian_lanjia_branch_yields_tieguaili_spirit_and_opens_next_three() {
    // Arrange: 莫再提.txt:85-90 -> 寻找蓝迦.txt:4-8 handed over the token.
    let mut story = Story::new(
        "八仙蓝迦",
        Seed {
            vars: &[("八仙元神", 1), ("手足情深", 8)],
            logs: &[("【八仙】寻找蓝迦", 1)],
            active: &[("【八仙】八仙元神", 0), ("【八仙】寻找蓝迦", 1)],
            items: &[("莫再提的信物", 1)],
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: hand over the token and accept 罪魁木魈.
    let lines = story.talk("武夷山", "蓝迦", &[]).await;
    assert!(
        said(&lines, "那妖怪就在这<color=255,128,64>武夷山"),
        "{lines:?}"
    );
    assert_eq!(story.count("莫再提的信物"), 0);
    assert_eq!(
        (story.var("手足情深"), story.log("【八仙】寻找蓝迦")),
        (9, 2)
    );
    assert_eq!(
        (story.var("为蓝迦报仇"), story.log("【八仙】罪魁木魈")),
        (1, 1)
    );
    let lines = story.talk("武夷山", "蓝迦", &[]).await;
    assert!(said(&lines, "它是个很厉害的怪物"), "{lines:?}");

    // The 木魈 kill drops its head (seeded); 蓝迦.txt:40-56 turns it in.
    story.give("木魈头颅", 1).await;
    let lines = story.talk("武夷山", "蓝迦", &[]).await;

    assert!(said(&lines, "<color=255,128,64>钟兴</color>"), "{lines:?}");
    assert_eq!(story.count("木魈头颅"), 0);
    assert_eq!(story.count("铁拐李元神"), 1);
    assert_eq!(
        (story.var("为蓝迦报仇"), story.log("【八仙】罪魁木魈")),
        (2, 2)
    );
    for opened in ["【八仙】寻找钟兴", "【八仙】杀死猪精", "【八仙】拜访无师通"]
    {
        assert!(
            story.player.task_state.records.contains_key(opened),
            "{opened} must be opened by 蓝迦.txt:53-55"
        );
    }
}

/// 【八仙】 completion: 启缘使者.txt:138-183 -> 启缘使者的奖励.txt:9-80, with
/// the ring of `task_ir/eight_immortals.rs`.
#[tokio::test]
async fn baxian_eight_spirits_exchange_pays_source_reward_and_unlocks_miaoshan_gate() {
    // Arrange
    let spirits: Vec<(&str, u16)> = BAXIAN_SPIRITS.iter().map(|name| (*name, 1)).collect();
    let mut story = Story::new(
        "八仙完成",
        Seed {
            vars: &[("八仙元神", 1)],
            logs: &crate::task_ir::eight_immortals::SPIRITS.map(|(_, log, found)| (log, found)),
            active: &[("【八仙】八仙元神", 0)],
            items: &spirits,
            ..Seed::default()
        },
    )
    .await;
    let before = story.purse();

    // Act
    let lines = story.talk("杭州城", "启缘使者", &["八仙任务"]).await;

    // Assert
    assert!(said(&lines, "真不敢相信你居然找全"), "{lines:?}");
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 233_400,
            gold: 3_000,
            numen: 0,
            fame: 10,
        }
    );
    for spirit in BAXIAN_SPIRITS {
        assert_eq!(story.count(spirit), 0, "{spirit} must be taken");
    }
    // GetSex 1 (female) -> line 73.
    assert_eq!(story.count("缘启之戒"), 1);
    assert_eq!(story.count("启缘之戒"), 0);
    assert_eq!(
        (story.var("八仙元神"), story.log("【八仙】八仙元神")),
        (2, 1)
    );
    let lines = story.talk("杭州城", "启缘使者", &["八仙任务"]).await;
    assert!(said(&lines, "每到星期一"), "{lines:?}");
}

/// 【错落江湖－仙】 closing pair: 荒原护法 (华大猛.txt:38-79, 荒原护法.txt) and
/// 尽释前嫌 (华大猛.txt:85-94 -> 华大官人.txt:143-156 -> 飞飞仙女.txt:59-92 ->
/// 尽释前嫌.txt), including the 尸刀鬼魅 summon and the arc reward.
#[tokio::test]
async fn main_story_immortal_wilderness_guard_and_reconciliation_follow_source_scripts() {
    // Arrange: 绿野仙踪 is finished (>= 5) after the 飞飞仙女 apology.
    let mut story = Story::new(
        "错落江湖仙",
        Seed {
            vars: &[("千里江陵", 2), ("悬壶济世", 2), ("绿野仙踪", 5)],
            logs: &[("千里江陵", 2)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 华大猛.txt:47-55 -> 荒原护法.txt:4-9.
    let lines = story
        .talk("武陵源", "华大猛", &["好吧，我来给你们当护法"])
        .await;
    assert!(said(&lines, "消灭15个魔物和15个马贼"), "{lines:?}");
    assert_eq!((story.var("荒原护法"), story.log("荒原护法")), (1, 1));
    story.kill("魔物", 15).await;
    let lines = story.talk("武陵源", "华大猛", &[]).await;
    assert!(said(&lines, "马贼就要走到我们身边了"), "{lines:?}");
    story.kill("马贼", 15).await;

    // 华大猛.txt:77-79 -> 荒原护法.txt:14-26 -> RunScript 华大猛.txt:85-94.
    let lines = story
        .talk("武陵源", "华大猛", &["好吧，你们伤得这么重"])
        .await;
    assert!(said(&lines, "壮士好厉害啊"), "{lines:?}");
    assert_eq!((story.var("荒原护法"), story.log("荒原护法")), (2, 2));
    assert_eq!(story.var("尽释前嫌"), 1);
    assert_eq!(story.count("武陵图略"), 1);

    // 华大官人.txt:143-156 -> 尽释前嫌.txt:5-14.
    let lines = story.talk("江陵府", "华大官人", &[]).await;
    assert!(said(&lines, "大猛他们还活着"), "{lines:?}");
    assert_eq!((story.var("尽释前嫌"), story.log("尽释前嫌")), (2, 1));
    assert_eq!((story.count("武陵图略"), story.count("千金元侯散")), (0, 1));

    // 飞飞仙女.txt:59-66 -> 尽释前嫌.txt:17-27 summons 尸刀鬼魅.
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(said(&lines, "小心！你的身后"), "{lines:?}");
    assert_eq!((story.var("尽释前嫌"), story.log("尽释前嫌")), (3, 2));
    assert!(story.world.lease().await.maps["武陵源"]
        .npcs
        .iter()
        .any(|npc| npc.template.name == "尸刀鬼魅"));

    // 飞飞仙女.txt:69-92 -> 尽释前嫌.txt:30-46 after the kill.
    story.kill("尸刀鬼魅", 1).await;
    let before = story.purse();
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;

    assert!(said(&lines, "三座飞仙台"), "{lines:?}");
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 290_000,
            gold: 5_200,
            numen: 5_200,
            fame: 10,
        }
    );
    assert_eq!(story.count("千金元侯散"), 0);
    assert_eq!((story.var("尽释前嫌"), story.log("尽释前嫌")), (4, 3));
}

/// 【天外飞仙－仙】 entry after 霹雳黄雷: 兰溪子.txt:31-47 and 白坤子.txt:30-63
/// through 鹤发顽童奖励.txt, then 白坤子.txt:67-85 accepts 其人之道.
#[tokio::test]
async fn main_story_immortal_prank_box_opens_qirenzhidao_through_source_scripts() {
    // Arrange
    let mut story = Story::new(
        "天外飞仙仙",
        Seed {
            vars: &[("尽释前嫌", 4), ("霹雳黄雷", 2)],
            logs: &[("尽释前嫌", 3)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 兰溪子 hands over the prank box.
    let lines = story
        .talk("江陵府", "兰溪子", &["好吧，不过我是来找你借东西的"])
        .await;
    assert!(said(&lines, "好的 ，我这就找他"), "{lines:?}");
    assert_eq!((story.var("鹤发顽童"), story.log("鹤发顽童")), (1, 1));
    assert_eq!(story.count("兰溪子的盒子"), 1);

    // 白坤子 opens it: 鹤发顽童奖励.txt:11-20 swaps it for 铜雀台.
    let lines = story.talk("江陵府", "白坤子", &[]).await;
    assert!(said(&lines, "面条都吃到鼻子里去了"), "{lines:?}");
    assert_eq!((story.var("鹤发顽童"), story.log("鹤发顽童")), (2, 2));
    assert_eq!((story.count("兰溪子的盒子"), story.count("铜雀台")), (0, 1));

    // 白坤子.txt:67-85: the next arc task.
    let lines = story
        .talk("江陵府", "白坤子", &["老小子兰溪子是混球"])
        .await;
    assert!(said(&lines, "8颗蝎子丹"), "{lines:?}");
    assert_eq!(story.var("其人之道"), 1);
    assert!(story.player.task_state.records.contains_key("其人之道"));
    let lines = story.talk("江陵府", "白坤子", &[]).await;
    assert!(said(&lines, "蜈蚣丹的数量还不够啊"), "{lines:?}");
}

/// 【纵横天下】 血图天月 and the 十步一杀 hand-off: 慧明方丈.txt:74-82 (Proc L/M)
/// with 血图天月.txt, then 释武尊.txt:36-38 -> Proc C -> 仁心之祸奖励.txt:5-7.
#[tokio::test]
async fn main_story_blood_map_reward_hands_off_to_shibu_yisha() {
    // Arrange: 秋风鸿雁 returned (14); 灵隐妖僧 through 太湖妖怪 are closed.
    let mut story = Story::new(
        "血图天月驱动",
        Seed {
            vars: &[
                ("弦真之虑", 3),
                ("洗心先贤", 3),
                ("灵隐妖僧", 4),
                ("风波无定", 2),
                ("南湘之戒", 3),
                ("黄金玲珑", 4),
                ("太湖妖怪", 2),
                ("秋风鸿雁", 14),
            ],
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: Proc L accepts.
    let lines = story
        .talk("杭州城", "慧明方丈", &["好吧，我就帮大师跑一趟太湖"])
        .await;
    assert!(said(&lines, "如此多谢施主了"), "{lines:?}");
    assert_eq!(story.var("血图天月"), 1);
    let lines = story.talk("杭州城", "慧明方丈", &[]).await;
    assert!(said(&lines, "天月血图残片</color>数目不够"), "{lines:?}");
    // 血图天月1.txt:3 only advances once the log is 1.
    assert_eq!(story.var("血图天月"), 1);

    // Proc M -> 血图天月.txt:3-17 (Taoist female: 莹星簪).
    story.give("天月血图残片", 20).await;
    let before = story.purse();
    let lines = story.talk("杭州城", "慧明方丈", &[]).await;
    assert!(said(&lines, "天月血图终于重回灵隐寺了"), "{lines:?}");
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 1_400_000,
            gold: 1_500,
            numen: 1_500,
            fame: 10,
        }
    );
    assert_eq!(story.count("天月血图残片"), 0);
    assert_eq!(story.count("莹星簪"), 1);
    assert_eq!((story.var("血图天月"), story.log("血图天月")), (2, 1));
    assert_eq!(story.log("黄金玲珑"), 5);

    // 释武尊.txt:32-38 now opens 十步一杀 through Proc C.
    let lines = story
        .talk("杭州城", "释武尊", &["好，晚辈这就前往通知几位前辈"])
        .await;

    assert!(said(&lines, "元元"), "{lines:?}");
    assert_eq!(story.var("十步一杀"), 1);
    assert!(story.player.task_state.records.contains_key("仁心之祸"));
}

/// The objective of a quest accepted through dialogue is made after the
/// dialogue handler has staged its player. Publishing that staged copy used
/// to drop it again, and a disconnect within the same second then saved the
/// quest without its objective.
#[tokio::test]
async fn an_accepted_quest_keeps_its_objective_once_the_command_ends() {
    // Arrange
    let mut story = Story::new(
        "任务目标驱动",
        Seed {
            vars: &[
                ("弦真之虑", 3),
                ("洗心先贤", 3),
                ("灵隐妖僧", 4),
                ("风波无定", 2),
                ("南湘之戒", 3),
                ("黄金玲珑", 4),
                ("太湖妖怪", 2),
                ("秋风鸿雁", 14),
            ],
            ..Seed::default()
        },
    )
    .await;

    // Act
    story
        .talk("杭州城", "慧明方丈", &["好吧，我就帮大师跑一趟太湖"])
        .await;

    // Assert: the session and the world both hold the committed objective.
    let world = story.world.lease().await;
    for player in [&story.player, &world.online[&story.player.name]] {
        assert!(
            player
                .task_state
                .objectives
                .values()
                .any(|objective| objective.task_id == "血图天月"
                    && objective.target == "天月血图残片"),
            "{:?}",
            player.task_state
        );
    }
}

mod item_costs;
mod jiangling_quests;
mod level_quest_rewards;
mod quest_restarts;
mod second_chapter_arcs;
mod travel_scrolls;
mod weekly_eight_immortals;
mod english_session_tests;
mod vows_tests;
