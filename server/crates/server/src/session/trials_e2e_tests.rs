//! 活动大使 → 灵兽使者 and 灵兽谷/御风台 through the session: exchanges and
//! 资质 from the dialogue, trial entry, the world tick's finish, and the
//! rewards, daily runs, 活跃度 and ledger the session applies.

use super::*;
use crate::pet_mount::trials_tests as fixture;
use crate::world::ActiveCharacterSession;
use std::sync::Arc;
use xlqy3_shared::models::{DialogueChoice, DialogueNodeKind, DialogueResponseKind, NpcTemplate};
use xlqy3_shared::pet_mount::Trial;

const MAP: &str = "杭州城";
const ACCOUNT: &str = "trialaccount";
const NAME: &str = "甲";

fn messages(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

/// (interaction, node id, kind, text, choices) of every dialogue node.
type Node = (
    String,
    String,
    DialogueNodeKind,
    String,
    Vec<DialogueChoice>,
);

fn nodes(messages: &[S2cMsg]) -> Vec<Node> {
    messages
        .iter()
        .filter_map(|message| match message {
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                text,
                choices,
                ..
            } => Some((
                interaction_id.clone(),
                node_id.clone(),
                *kind,
                text.clone(),
                choices.clone(),
            )),
            _ => None,
        })
        .collect()
}

fn choose(interaction_id: &str, node_id: &str, choice_id: &str) -> C2sMsg {
    C2sMsg::DialogueResponse {
        interaction_id: interaction_id.into(),
        node_id: node_id.into(),
        kind: DialogueResponseKind::Choose,
        choice_id: choice_id.into(),
        input_value: String::new(),
    }
}

fn bag_count(player: &PlayerState, name: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

struct Scene {
    world: SharedWorld,
    player: PlayerState,
    inbox: fixture::Inbox,
    ambassador: String,
    revision: i64,
    map_rx: Option<crate::world::MapSubscription>,
    visibility: SessionVisibility,
}

impl Scene {
    async fn new() -> Self {
        let mut world = fixture::world();
        world.simulation_clock = engine_clock::controlled_clock_start_paused(None);
        let template = NpcTemplate {
            template_id: crate::world::template_id_for_name("活动大使"),
            name: "活动大使".into(),
            entity_kind: EntityKind::FriendlyNpc,
            interaction: EntityInteraction::Talk,
            chr_file: "/char/test.chr".into(),
            life_max: 100,
            ..NpcTemplate::default()
        };
        let template_id = template.template_id.clone();
        world
            .data_mut()
            .npc_templates
            .insert(template_id.clone(), Arc::new(template));
        world.spawn_map(MAP, &[(template_id, 1, 1_300, 1_400)]);
        let ambassador = world.maps[MAP].npcs[0].id.clone();
        world.data_mut().items = crate::items::ItemCatalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
        )
        .expect("items");
        let inbox = fixture::join(&mut world, NAME, 0, 0);
        let mut player = world.online[NAME].clone();
        player.x = 1_340;
        player.y = 1_420;
        player.entity_state = EntityState::Stand;
        let today = crate::rewards::session::today(&world);
        player.welfare.day = today;
        player.welfare.week = crate::rewards::week_of(today);
        world.online.insert(NAME.into(), player.clone());
        world.owners.linked.insert(
            NAME.into(),
            engine_session::online::Linked {
                account: ACCOUNT.into(),
                token: "trial-token".into(),
                link: ActiveCharacterSession {
                    screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                    dialogue_selection: 0,
                    takeover: Default::default(),
                    locale: Default::default(),
                },
            },
        );
        let visibility = SessionVisibility::new(&player.name, MAP, player.x, player.y, &[]);
        Self {
            world: crate::world::share(world),
            player,
            inbox,
            ambassador,
            revision: 1,
            map_rx: None,
            visibility,
        }
    }

    fn give(&mut self, name: &str, count: u16) {
        let slot = self
            .player
            .inventory
            .bag
            .iter()
            .position(Option::is_none)
            .expect("free bag slot");
        self.player.inventory.bag[slot] = Some(
            crate::pet_mount::test_items()
                .new_slot(name, count)
                .expect("item"),
        );
    }

    async fn send(&mut self, message: C2sMsg) -> Vec<S2cMsg> {
        crate::session::world_job::publish(&self.world, &self.player).await;
        let mut bytes = crate::session::Out::new();
        handle_msg(
            message,
            &mut self.player,
            &self.world,
            "invalid://no-storage",
            &mut bytes,
            &mut self.map_rx,
            &mut self.visibility,
        )
        .await
        .expect("handled");
        messages(&bytes)
    }

    async fn deliver(&mut self) -> Vec<S2cMsg> {
        let mut bytes = crate::session::Out::new();
        while let Ok(event) = self.inbox.try_recv() {
            let crate::world::RemoteRecallSessionEvent::Dungeon(event) = event else {
                continue;
            };
            instance::deliver_dungeon_event(
                ACCOUNT,
                &mut self.revision,
                &mut self.player,
                &self.world,
                &mut bytes,
                &mut self.map_rx,
                &mut self.visibility,
                event,
            )
            .await
            .expect("dungeon event");
        }
        messages(&bytes)
    }

    /// Talk to the 活动大使 and open `page` from the main menu.
    async fn open(&mut self, page: &str) -> (String, Node) {
        let npc_id = self.ambassador.clone();
        let opened = self.send(C2sMsg::TalkToNpc { npc_id }).await;
        let interaction = nodes(&opened)[0].0.clone();
        let shown = self
            .send(choose(&interaction, "ambassador/main", page))
            .await;
        (interaction, nodes(&shown).remove(0))
    }
}

fn ids(node: &Node) -> Vec<String> {
    node.4.iter().map(|choice| choice.id.clone()).collect()
}

#[tokio::test]
async fn the_spirit_page_exchanges_dew_into_spring_on_the_equipped_pet() {
    // Arrange
    let mut scene = Scene::new().await;
    scene.give("灵泉露", 2);
    let (interaction, page) = scene.open("spirit").await;

    // Act
    let answer = scene
        .send(choose(&interaction, "ambassador/spirit", "spring:dew"))
        .await;

    // Assert
    assert_eq!(page.1, "ambassador/spirit");
    assert_eq!(
        ids(&page),
        [
            "spring:dew",
            "spring:single_dew",
            "spring:numen",
            "spring:knot",
            "aptitude",
            "mount_tier",
            "back"
        ]
    );
    let answer = nodes(&answer);
    assert_eq!(answer[0].2, DialogueNodeKind::Line);
    assert!(answer[0].3.contains("灵泉+7天"), "{}", answer[0].3);
    let pet = scene.player.inventory.equip[crate::pet_mount::PET_SLOT]
        .as_ref()
        .unwrap();
    assert_eq!(pet.pet_spring, 0);
    assert!(pet.pet_spring_expires_day > 0);
    assert_eq!(bag_count(&scene.player, "灵泉露"), 1);
}

#[tokio::test]
async fn the_spirit_page_raises_pet_aptitude() {
    // Arrange
    let mut scene = Scene::new().await;
    scene.give("兽魂石", 1);
    let (interaction, _) = scene.open("spirit").await;

    // Act
    let answer = scene
        .send(choose(&interaction, "ambassador/spirit", "aptitude"))
        .await;

    // Assert
    assert!(nodes(&answer)[0].3.contains("资质提升到1级"));
    let pet = scene.player.inventory.equip[crate::pet_mount::PET_SLOT]
        .as_ref()
        .unwrap();
    assert_eq!(pet.pet_aptitude, 1);
    assert_eq!(bag_count(&scene.player, "兽魂石"), 0);
}

#[tokio::test]
async fn a_short_exchange_answers_with_the_reason_and_returns_to_the_page() {
    // Arrange
    let mut scene = Scene::new().await;
    let (interaction, _) = scene.open("spirit").await;
    let answer = scene
        .send(choose(&interaction, "ambassador/spirit", "spring:knot"))
        .await;

    // Act
    let back = scene
        .send(C2sMsg::DialogueResponse {
            interaction_id: interaction.clone(),
            node_id: "ambassador/info".into(),
            kind: DialogueResponseKind::Continue,
            choice_id: String::new(),
            input_value: String::new(),
        })
        .await;

    // Assert
    assert_eq!(nodes(&answer)[0].3, "仙侣结不足5个");
    assert_eq!(nodes(&back)[0].1, "ambassador/spirit");
}

#[tokio::test]
async fn a_beast_valley_floor_from_the_ambassador_mails_the_daily_and_first_clear_rewards() {
    // Arrange
    let mut scene = Scene::new().await;
    let (interaction, page) = scene.open("trials").await;
    assert!(ids(&page).contains(&"trial:beast_valley:0".to_owned()));
    let answer = scene
        .send(choose(
            &interaction,
            "ambassador/trials",
            "trial:beast_valley:0",
        ))
        .await;
    assert_eq!(nodes(&answer)[0].2, DialogueNodeKind::End);
    assert!(answer
        .iter()
        .any(|message| matches!(message, S2cMsg::Inventory { gold: 960_000, .. })));
    scene.deliver().await;
    let key = scene.player.map.clone();
    assert!(xlqy3_shared::map_key::is_instance_key(&key));

    // Act: every stage falls.
    {
        let mut world = scene.world.lease().await;
        world.online.insert(NAME.into(), scene.player.clone());
        let now = world.simulation_clock.now();
        for second in 1..=3 {
            crate::pet_mount::trials::kill_stage(&mut world, &key);
            crate::pet_mount::trials::tick(
                &mut world,
                now + std::time::Duration::from_secs(second),
            );
        }
    }
    let cleared = scene.deliver().await;
    let in_bag_before_claim = bag_count(&scene.player, "灵泉露");
    scene
        .send(C2sMsg::MailboxRequest {
            action: xlqy3_shared::mailbox::MailboxAction::ClaimAll,
            mail_id: 0,
        })
        .await;
    crate::rewards::session::flush_pending_grants(&mut scene.player, &scene.world).await;

    // Assert: mailed (not straight into the bag), then claimed.
    assert!(!cleared.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("评分")
    )));
    assert!(cleared.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("灵兽谷第1层首次通关奖励已发到邮箱")
    )));
    assert!(cleared.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("灵兽谷（第1层）通关奖励已发到邮箱")
    )));
    assert_eq!(in_bag_before_claim, 0);
    assert_eq!(bag_count(&scene.player, "灵泉露"), 3);
    let today = crate::rewards::session::today(&*scene.world.lease().await);
    assert_eq!(bag_count(&scene.player, "兽魂石"), 1, "the floor's first clear");
    assert_eq!(scene.player.trials.runs_on(Trial::BeastValley, today), 1);
    assert_eq!(scene.player.trials.beast_valley_best, 1);
    assert_eq!(scene.player.welfare.trial_points, 10);
    let world = scene.world.lease().await;
    assert!(world.reward_ledger_recent.iter().any(|row| {
        row.account == ACCOUNT
            && row.source == "mail:beast_valley.clear:floor=1"
            && row.numen == 300
    }));
}

/// The scroll used to take the fee and leave the player on 天乾, 地兑 or
/// 小比武场, where nothing happens.
#[tokio::test]
async fn the_secret_realm_scroll_opens_a_dungeons_page_and_takes_no_money() {
    // Arrange
    let mut scene = Scene::new().await;
    let gold = scene.player.gold;
    let mut pages = Vec::new();

    // Act
    for destination in ["beast_valley", "wind_terrace"] {
        let mut out = crate::session::Out::new();
        v3::handle_v3_action(
            &mut scene.player,
            &scene.world,
            &mut out,
            &mut Vec::new(),
            &mut Vec::new(),
            xlqy3_shared::v3::codec::V3ActionKind::SecretRealmTravel,
            destination.into(),
            0,
            0,
            0,
            0,
            Default::default(),
        )
        .await
        .expect("handled");
        pages.push(nodes(&messages(&out))[0].1.clone());
    }

    // Assert
    assert_eq!(pages, ["ambassador/trials", "ambassador/trials"]);
    assert_eq!(scene.player.gold, gold);
    assert_eq!(scene.player.map, MAP);
}

#[tokio::test]
async fn a_wind_terrace_run_on_foot_passes_every_checkpoint_and_mails_the_reward() {
    // Arrange: the owner's 2026-11-30 report — riders are knocked off by
    // hits, and the run used to stop after the guards fell. Enter on foot.
    let mut scene = Scene::new().await;
    scene.player.mount_active = false;
    let (interaction, _) = scene.open("trials").await;
    scene
        .send(choose(&interaction, "ambassador/trials", "trial:wind_terrace:0"))
        .await;
    scene.deliver().await;
    let key = scene.player.map.clone();
    assert!(xlqy3_shared::map_key::is_instance_key(&key), "entered on foot");

    // Act: every checkpoint's guards fall while nobody rides.
    let mut stages = Vec::new();
    {
        let mut world = scene.world.lease().await;
        world.online.insert(NAME.into(), scene.player.clone());
        let now = world.simulation_clock.now();
        for second in 1..=2 {
            crate::pet_mount::trials::kill_stage(&mut world, &key);
            crate::pet_mount::trials::tick(&mut world, now + std::time::Duration::from_secs(second));
            stages.push(world.dungeons.instances[&key].trial.as_ref().map(|run| run.stage));
        }
    }
    let cleared = scene.deliver().await;
    let feathers_before_claim = bag_count(&scene.player, "坐骑灵羽");
    scene
        .send(C2sMsg::MailboxRequest {
            action: xlqy3_shared::mailbox::MailboxAction::ClaimAll,
            mail_id: 0,
        })
        .await;

    // Assert
    let text = |messages: &[S2cMsg], needle: &str| {
        messages.iter().any(|message| matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains(needle)))
    };
    assert_eq!(stages[0], Some(1), "the first checkpoint passed on foot");
    assert!(text(&cleared, "御风台（普通）通关奖励已发到邮箱"), "{cleared:?}");
    assert_eq!(feathers_before_claim, 0, "mailed, not dropped into the bag");
    assert_eq!(bag_count(&scene.player, "坐骑灵羽"), 4);
    assert_eq!(scene.player.mailbox.unclaimed(), 0);
}

#[tokio::test]
async fn a_known_floor_after_the_daily_runs_grants_nothing() {
    // Arrange
    let mut scene = Scene::new().await;
    let today = crate::rewards::session::today(&*scene.world.lease().await);
    scene.player.map = "天乾@beast_valley:9".into();
    scene.player.trials.record_run(Trial::BeastValley, today);
    scene.player.trials.record_run(Trial::BeastValley, today);
    scene.player.trials.beast_valley_best = 5;
    let clear = crate::pet_mount::trials::TrialClear {
        key: scene.player.map.clone(),
        trial: Trial::BeastValley,
        difficulty: 0,
        floor: 5,
        grade: None,
        secs: 90,
    };

    crate::session::world_job::publish(&scene.world, &scene.player).await;

    // Act
    let messages = trials::apply_trial_clear(
        ACCOUNT,
        &mut scene.revision,
        &mut scene.player,
        &scene.world,
        &clear,
    )
    .await
    .expect("applied");

    // Assert
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("奖励次数已用完")
    )));
    assert_eq!(bag_count(&scene.player, "灵泉露"), 0);
    assert_eq!(scene.player.welfare.trial_points, 0);
}

#[tokio::test]
async fn a_refused_trial_entry_is_answered_on_the_trials_page() {
    // Arrange
    let mut scene = Scene::new().await;
    let (interaction, _) = scene.open("trials").await;

    // Act: 御风台 困难 needs 坐骑 3阶.
    let answer = scene
        .send(choose(
            &interaction,
            "ambassador/trials",
            "trial:wind_terrace:1",
        ))
        .await;

    // Assert
    let answer = nodes(&answer);
    assert_eq!(answer[0].2, DialogueNodeKind::Line);
    assert_eq!(answer[0].3, "御风台困难需要坐骑达到3阶");
    assert!(!xlqy3_shared::map_key::is_instance_key(&scene.player.map));
}
