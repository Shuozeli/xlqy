//! The rewards that a character has so many times a day, through the scripts
//! of the items and the people that give them.

use super::couple_rewards_tests::pair;
use super::event_rewards::{
    ARSONIST, DRUGS, FIELD, FIRECRACKER, HOE, INVITATIONS, STRANGER, TOKENS,
};
use super::source_line_repairs_tests::LOOT;
use super::*;
use crate::daily_limits::Daily;
use chrono::TimeZone;
use xlqy3_shared::models::EntityState;

const PACK: &str = "春节小礼包";
/// One firecracker of ten brings a reward, so among this many there is one.
const ALWAYS_ENOUGH: usize = 1_000;

pub(super) struct Street {
    pub(super) ir: TaskIrCatalogue,
    pub(super) items: crate::items::ItemCatalogue,
    skills: crate::skills::SkillCatalogue,
    maps: HashMap<String, crate::world::MapInstance>,
    /// Who else is there, for the scripts that ask.
    pub(super) online: Option<crate::world::SourceConnectionSnapshot>,
}

struct Used {
    /// One of the ten items is gone.
    consumed: bool,
    told: Vec<String>,
    /// Something happened to the beast or the field.
    touched_it: bool,
}

impl Street {
    /// 杭州城 with a 年兽 or a field next to the player.
    pub(super) fn with(npc: &str) -> Self {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs.push(super::tests::task_test_npc(
            npc,
            1_020,
            1_010,
            EntityState::Stand,
        ));
        Self {
            ir: TaskIrCatalogue::load(&data).expect("task IR"),
            items: crate::items::ItemCatalogue::load(&data).expect("items"),
            skills: crate::skills::SkillCatalogue::load(&data),
            maps: HashMap::from([("杭州城".into(), map)]),
            online: None,
        }
    }

    /// Use one of ten items called `name` by its `script`.
    fn using(&self, player: &mut PlayerState, name: &str, script: &str) -> Used {
        let script = self.ir.script(script).expect("item script");
        let held = self.items.new_slot(name, 10).expect("item");
        player.inventory.bag[0] = Some(held);
        player.inventory.normalize_source_item_order();
        let held = player.inventory.bag[0].clone().unwrap();
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item: held,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(script, player, &intent).unwrap();
        let runtime = TaskRuntime {
            items: Some(&self.items),
            skills: Some(&self.skills),
            ir: Some(&self.ir),
            maps: Some(&self.maps),
            ..TaskRuntime::default()
        };
        let advance = session.start_inner(player, runtime).expect("use");
        assert!(advance.complete);
        let left = player.inventory.bag[0].as_ref().unwrap().quantity;
        Used {
            consumed: left == 9,
            told: advance.effects.system_messages,
            touched_it: !advance.world_actions.is_empty(),
        }
    }

    /// Talk to the person next to the player at 15:30, by the server script
    /// `id`. Returns what the player is told, and whether something happened
    /// around him.
    pub(super) fn asking(&self, player: &mut PlayerState, id: &str) -> (Vec<String>, bool) {
        let (told, actions) = self.ask(player, id);
        (told, !actions.is_empty())
    }

    /// The same, with everything that happens around him; messages and
    /// log lines do not count.
    pub(super) fn ask(&self, player: &mut PlayerState, id: &str) -> (Vec<String>, Vec<TaskWorldAction>) {
        let script = self.ir.script(id).expect(id);
        let npc = self.maps["杭州城"].npcs[0].id.clone();
        let mut session = TaskDialogueSession::new(script, npc, player).unwrap();
        let half_past_three = chrono::Local
            .with_ymd_and_hms(2026, 12, 30, 15, 30, 0)
            .unwrap();
        session.apply_source_unix_ms(half_past_three.timestamp_millis() as u64);
        let runtime = TaskRuntime {
            items: Some(&self.items),
            skills: Some(&self.skills),
            ir: Some(&self.ir),
            maps: Some(&self.maps),
            online_players: self.online.as_ref(),
            ..TaskRuntime::default()
        };
        let advance = session.start_inner(player, runtime).expect(id);
        assert!(advance.complete);
        let mut actions = advance.world_actions;
        actions.retain(|action| {
            !matches!(
                action,
                TaskWorldAction::WorldMessage { .. } | TaskWorldAction::AuditLog { .. }
            )
        });
        (advance.effects.system_messages, actions)
    }

    /// Put `quantity` of `name` into the first place of the bag.
    fn hand(&self, player: &mut PlayerState, name: &str, quantity: u16) {
        player.inventory.bag[0] = Some(self.items.new_source_slot(name, quantity).expect(name));
        player.inventory.normalize_source_item_order();
    }

    fn light(&self, player: &mut PlayerState) -> Used {
        self.using(player, "特制爆竹", FIRECRACKER)
    }

    fn weed(&self, player: &mut PlayerState) -> Used {
        self.using(player, "寻宝锄", HOE)
    }
}

fn beasts() -> i32 {
    Daily::Beast.limit()
}

fn fields() -> i32 {
    Daily::Weeding.limit()
}

/// 五飞, with `had` of `daily` today.
pub(super) fn hero(daily: Daily, had: i32) -> PlayerState {
    let mut player = somebody(100, daily.key(), had);
    player.asc_class = xlqy3_shared::models::AscClass::Fifth;
    player
}

/// 三飞 of `level`, with `had` rewards under `count` today.
fn somebody(level: u8, count: &str, had: i32) -> PlayerState {
    let mut player = PlayerState {
        name: "领奖者".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        level,
        asc_class: xlqy3_shared::models::AscClass::Third,
        ..PlayerState::default()
    };
    crate::task_state::set_source_value(&mut player, "Day", count, had).unwrap();
    player
}

fn held(player: &PlayerState, name: &str) -> u32 {
    let bag = player.inventory.bag.iter().flatten();
    bag.filter(|slot| slot.name == name)
        .map(|slot| u32::from(slot.quantity))
        .sum()
}

#[test]
fn whoever_had_todays_rewards_is_told_and_keeps_the_firecracker() {
    // Arrange
    let street = Street::with("年兽");
    let mut player = somebody(75, "年兽", beasts());
    let before = player.exp;

    // Act
    let used = street.light(&mut player);

    // Assert
    assert!(!used.consumed && !used.touched_it);
    assert_eq!((player.exp, held(&player, PACK)), (before, 0));
    assert_eq!(used.told.len(), 1);
    assert!(
        used.told[0].contains(&format!("{}次", beasts())),
        "{:?}",
        used.told
    );
}

#[test]
fn the_last_reward_of_the_day_is_paid_and_the_next_use_is_refused() {
    // Arrange
    let street = Street::with("年兽");
    let mut player = somebody(75, "年兽", beasts() - 1);

    // Act
    let paid = (0..ALWAYS_ENOUGH).find(|_| {
        let used = street.light(&mut player);
        assert!(used.consumed, "{:?}", used.told);
        held(&player, PACK) > 0
    });
    let next = street.light(&mut player);

    // Assert
    assert!(paid.is_some());
    assert_eq!((player.exp, player.numen), (50_000, 500));
    assert_eq!(
        crate::task_state::source_value(&player, "Day", "年兽"),
        beasts()
    );
    assert!(!next.consumed);
}

#[test]
fn a_new_day_pays_again() {
    // Arrange
    let street = Street::with("年兽");
    let mut player = somebody(75, "年兽", beasts());
    player.task_state.source_day = 1;
    crate::task_state::reset_daily_values(&mut player, 2).unwrap();

    // Act
    let used = street.light(&mut player);

    // Assert
    assert!(used.consumed);
}

#[test]
fn a_low_level_is_refused_for_the_level() {
    // Arrange
    let street = Street::with("年兽");
    let mut player = somebody(29, "年兽", beasts());

    // Act
    let used = street.light(&mut player);

    // Assert
    assert!(!used.consumed);
    assert_eq!(used.told, ["您的等级不足30级，不能参与此活动。"]);
}

#[test]
fn whoever_weeded_enough_today_is_told_and_the_field_stays() {
    // Arrange
    let street = Street::with("未锄草的田地");
    let mut player = somebody(75, "锄草活动", fields());
    let before = player.exp;

    // Act
    let used = street.weed(&mut player);

    // Assert
    assert!(!used.consumed && !used.touched_it);
    assert_eq!(player.exp, before);
    assert_eq!(used.told.len(), 1);
    assert!(
        used.told[0].contains(&format!("{}次", fields())),
        "{:?}",
        used.told
    );
}

#[test]
fn the_last_field_of_the_day_pays_and_the_hoe_stays() {
    // Arrange
    let street = Street::with("未锄草的田地");
    let mut player = somebody(75, "锄草活动", fields() - 1);

    // Act
    let used = street.weed(&mut player);

    // Assert
    assert!(!used.consumed && used.touched_it);
    assert_eq!(player.exp, 12_000);
    let today = crate::task_state::source_value(&player, "Day", "锄草活动");
    assert_eq!(today, fields());
}

/// One of three when nothing better came: about 30 in 100.
#[test]
fn a_field_gives_a_stone_now_and_then() {
    // Arrange
    let street = Street::with("未锄草的田地");
    let uses = 2_000;

    // Act
    let stones: u32 = (0..uses)
        .map(|_| {
            let mut player = somebody(75, "锄草活动", 0);
            street.weed(&mut player);
            held(&player, "强化宝石")
        })
        .sum();

    // Assert
    assert!((uses / 5..uses * 2 / 5).contains(&stones), "{stones}");
}

#[test]
fn the_last_exchange_of_tokens_is_paid_and_counted() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = hero(Daily::Tokens, Daily::Tokens.limit() - 1);
    street.hand(&mut player, "幽冥令", 25);

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert!(player.exp >= 500_000 && player.numen >= 1_000);
    assert_eq!(held(&player, "幽冥令"), 15);
    assert_eq!(Daily::Tokens.had(&player), Daily::Tokens.limit());
}

#[test]
fn whoever_exchanged_enough_today_is_told_and_keeps_the_tokens() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = hero(Daily::Tokens, Daily::Tokens.limit());
    street.hand(&mut player, "幽冥令", 25);
    let before = (player.exp, player.numen);

    // Act
    let (told, _) = street.asking(&mut player, TOKENS);

    // Assert
    assert_eq!((player.exp, player.numen), before);
    assert_eq!(held(&player, "幽冥令"), 25);
    assert_eq!(told.len(), 1);
    let limit = format!("{}次", Daily::Tokens.limit());
    assert!(told[0].contains(&limit), "{told:?}");
}

#[test]
fn too_few_tokens_cost_no_exchange() {
    // Arrange
    let street = Street::with("杭州城守将");
    let mut player = hero(Daily::Tokens, 0);
    street.hand(&mut player, "幽冥令", 9);

    // Act
    street.asking(&mut player, TOKENS);

    // Assert
    assert_eq!(held(&player, "幽冥令"), 9);
    assert_eq!(Daily::Tokens.had(&player), 0);
}

/// One exchange of ten gives a 仙侣结, and the rewards behind that draw come
/// too: about 3 魔魄 for each exchange.
#[test]
fn tokens_give_every_kind_of_reward() {
    // Arrange
    let street = Street::with("杭州城守将");
    let times = 2_000;
    let mut given = HashMap::new();

    // Act
    for _ in 0..times {
        let mut player = hero(Daily::Tokens, 0);
        street.hand(&mut player, "幽冥令", 10);
        street.asking(&mut player, TOKENS);
        for name in ["仙侣结", "魔魄"] {
            *given.entry(name).or_insert(0) += held(&player, name);
        }
    }

    // Assert
    assert!(
        (times / 25..times / 6).contains(&given["仙侣结"]),
        "{given:?}"
    );
    assert!((times * 2..times * 4).contains(&given["魔魄"]), "{given:?}");
}

/// Who hides a monster, what calls it out, and what is counted then and at its
/// death.
const HIDDEN: [(&str, &str, &str, Daily, Daily); 2] = [
    (
        "可疑的放火人",
        ARSONIST,
        "天眼灵符",
        Daily::ArsonCall,
        Daily::Arson,
    ),
    (
        "荒废的农田",
        FIELD,
        "五行显形符",
        Daily::FarmCall,
        Daily::Farm,
    ),
];

#[test]
fn the_last_charm_of_the_day_calls_a_monster_out_and_is_counted() {
    for (npc, script, charm, call, _) in HIDDEN {
        // Arrange
        let street = Street::with(npc);
        let mut player = hero(call, call.limit() - 1);
        street.hand(&mut player, charm, 3);

        // Act
        let (_, touched) = street.asking(&mut player, script);

        // Assert
        assert!(touched, "{npc}");
        assert_eq!(held(&player, charm), 2);
        assert_eq!(call.had(&player), call.limit());
    }
}

/// Enough charms used, or enough rewards had from other people's monsters.
#[test]
fn no_charm_is_used_up_for_nothing() {
    for (npc, script, charm, call, reward) in HIDDEN {
        for full in [call, reward] {
            // Arrange
            let street = Street::with(npc);
            let mut player = hero(full, full.limit());
            street.hand(&mut player, charm, 3);

            // Act
            let (told, touched) = street.asking(&mut player, script);

            // Assert
            assert!(!touched, "{npc}");
            assert_eq!(held(&player, charm), 3);
            assert_eq!(told.len(), 1);
            assert!(told[0].contains(&format!("{}次", full.limit())), "{told:?}");
        }
    }
}

#[test]
fn whoever_had_enough_from_the_strangers_lets_no_monster_out() {
    // Arrange
    let street = Street::with("杭州城怪人");
    let mut player = hero(Daily::Stranger, Daily::Stranger.limit());

    // Act
    let (told, touched) = street.asking(&mut player, STRANGER);

    // Assert
    assert!(!touched);
    assert_eq!(told.len(), 1);
    let limit = format!("{}次", Daily::Stranger.limit());
    assert!(told[0].contains(&limit), "{told:?}");
}

#[test]
fn a_stranger_lets_a_monster_out_and_only_its_death_counts() {
    // Arrange
    let street = Street::with("杭州城怪人");
    let had = Daily::Stranger.limit() - 1;
    let mut player = hero(Daily::Stranger, had);

    // Act
    let (told, touched) = street.asking(&mut player, STRANGER);

    // Assert
    assert!(touched, "{told:?}");
    assert_eq!(Daily::Stranger.had(&player), had);
}

/// 惩恶缉毒 at one of its two last steps.
fn at_the_end_of_the_drug_task(street: &Street, stage: i32, had: i32) -> PlayerState {
    let mut player = hero(Daily::Drugs, had);
    player.gold = 5_000;
    crate::task_state::set_source_log(&mut player, "惩恶缉毒", stage).unwrap();
    for (slot, name) in ["缉毒令", "戒毒药"].into_iter().enumerate() {
        player.inventory.bag[slot] = Some(street.items.new_source_slot(name, 1).expect(name));
    }
    player.inventory.normalize_source_item_order();
    player
}

#[test]
fn both_ends_of_the_drug_task_give_the_loot_and_are_counted() {
    for stage in [25, 34] {
        // Arrange
        let street = Street::with("府衙执事");
        let mut player = at_the_end_of_the_drug_task(&street, stage, 0);

        // Act
        street.asking(&mut player, DRUGS);

        // Assert
        assert_eq!(held(&player, "赃物"), 10, "{stage}");
        assert_eq!(Daily::Drugs.had(&player), 1, "{stage}");
    }
}

#[test]
fn the_drug_task_does_not_begin_again_on_the_same_day() {
    // Arrange
    let street = Street::with("府衙执事");
    let mut player = at_the_end_of_the_drug_task(&street, 0, Daily::Drugs.limit());

    // Act
    let (told, _) = street.asking(&mut player, DRUGS);

    // Assert
    let stage = crate::task_state::source_log(&player, "惩恶缉毒");
    assert_eq!(stage, 0);
    assert_eq!(held(&player, "缉毒令"), 1);
    assert_eq!(told.len(), 1);
    let limit = format!("{}次", Daily::Drugs.limit());
    assert!(told[0].contains(&limit), "{told:?}");
}

/// Four maps, and one of them each time.
#[test]
fn the_loot_sends_the_corrupt_prefect_to_one_map() {
    // Arrange
    let street = Street::with("府衙执事");
    let mut seen = std::collections::BTreeSet::new();

    for _ in 0..200 {
        let mut player = hero(Daily::Drugs, 1);
        street.hand(&mut player, "赃物", 10);

        // Act
        let (_, actions) = street.ask(&mut player, LOOT);

        // Assert
        let [TaskWorldAction::Spawn(prefect)] = actions.as_slice() else {
            panic!("{actions:?}");
        };
        let crate::death_scripts::SourceSpawnLocation::FixedMap { map_id, .. } = &prefect.location
        else {
            panic!("{prefect:?}");
        };
        assert_eq!((prefect.npc_name.as_str(), prefect.count), ("楮太守", 1));
        assert_eq!(held(&player, "赃物"), 0);
        seen.insert(map_id.clone());
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
}

/// The second one is refused at either island, and costs nothing.
#[test]
fn a_couple_invites_everybody_once_a_day() {
    for (first, second) in [(0, 0), (0, 1), (1, 0)] {
        // Arrange
        let mut street = Street::with("路人");
        let mut player = hero(Daily::Invitations, 0);
        player.gold = 25_000;
        player.favor = 30_000;
        pair(&mut street, &mut player, "甲", "路人");
        let online = street.online.as_mut().unwrap();
        online.player_list.players[0].favor = 30_000;

        // Act
        let (told, sent) = street.asking(&mut player, INVITATIONS[first]);
        let (refused, sent_again) = street.asking(&mut player, INVITATIONS[second]);

        // Assert
        assert!(sent && !sent_again, "{told:?}");
        assert_eq!(player.gold, 15_000);
        assert_eq!(Daily::Invitations.had(&player), 1);
        assert_eq!(refused.len(), 1);
        assert!(refused[0].contains("没有收您的钱"), "{refused:?}");
    }
}

/// Two rewards under one name would share their count.
#[test]
fn every_reward_has_a_count_of_its_own() {
    for daily in Daily::ALL {
        assert_eq!(Daily::of(daily.key()), Some(*daily));
        assert!(daily.limit() > 0, "{daily:?}");
    }
}
