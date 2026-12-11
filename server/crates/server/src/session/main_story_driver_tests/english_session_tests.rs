//! i18n Phase 2 at session level: the same source scripts played by an
//! English and a Chinese session. Logic (choice ids, task variables, kill
//! credit, rewards) runs on the Chinese source for both; only the frames on
//! the wire differ, and the Chinese wire is byte-identical to the source.

use super::*;
use xlqy3_shared::i18n::{display_name, Locale};

const NO_CJK: fn(&str) -> bool = |text| !xlqy3_shared::i18n::text::contains_cjk(text);

impl Story {
    async fn with_locale(name: &str, seed: Seed<'_>, locale: Locale) -> Self {
        let mut story = Story::new(name, seed).await;
        story.locale = locale;
        story
    }

    /// Every dialogue node the client was shown.
    fn shown_nodes(&self) -> Vec<&S2cMsg> {
        self.shown
            .iter()
            .filter(|msg| matches!(msg, S2cMsg::DialogueNode { .. }))
            .collect()
    }

    /// The last task record of `task` the client was shown.
    fn shown_record(&self, task: &str) -> Option<&xlqy3_shared::models::TaskLifecycleRecord> {
        self.shown.iter().rev().find_map(|msg| match msg {
            S2cMsg::TaskSnapshot { records, .. } => records.iter().find(|r| r.id == task),
            _ => None,
        })
    }

    fn shown_system_texts(&self) -> Vec<String> {
        self.shown
            .iter()
            .filter_map(|msg| match msg {
                S2cMsg::Chat { channel, text, .. }
                    if *channel == xlqy3_shared::chat_channel::SYSTEM =>
                {
                    Some(text.clone())
                }
                S2cMsg::ItemReceived { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}

fn wilderness_seed() -> Seed<'static> {
    Seed {
        vars: &[("千里江陵", 2), ("悬壶济世", 2), ("绿野仙踪", 5)],
        logs: &[("千里江陵", 2)],
        level: 65,
        path: AscPath::Immortal,
        ..Seed::default()
    }
}

/// 荒原护法 (华大猛.txt:47-94 with 荒原护法.txt) played in English: a
/// multi-page conversation, the quest offer accepted by its source choice
/// id, English quest log texts, kill credit, and the completion reward.
async fn play_wilderness_guard(story: &mut Story) {
    story
        .talk("武陵源", "华大猛", &["好吧，我来给你们当护法"])
        .await;
    story.kill("魔物", 15).await;
    story.talk("武陵源", "华大猛", &[]).await;
    story.kill("马贼", 15).await;
    story
        .talk("武陵源", "华大猛", &["好吧，你们伤得这么重"])
        .await;
}

#[tokio::test]
async fn english_session_plays_wilderness_guard_in_english_with_source_logic() {
    // Arrange
    let mut story = Story::with_locale("英文护法", wilderness_seed(), Locale::En).await;

    // Act
    play_wilderness_guard(&mut story).await;

    // Assert: the source logic ran exactly as in Chinese.
    assert_eq!((story.var("荒原护法"), story.log("荒原护法")), (2, 2));
    assert_eq!(story.var("尽释前嫌"), 1);
    assert_eq!(story.count("武陵图略"), 1);

    // Dialogue: English text, English choice labels, ids untouched, and at
    // least one line laid out over several English pages.
    let nodes = story.shown_nodes();
    assert!(!nodes.is_empty());
    let mut multi_page = false;
    for node in &nodes {
        let S2cMsg::DialogueNode {
            text,
            choices,
            presentation,
            speaker,
            ..
        } = node
        else {
            unreachable!()
        };
        if text.is_empty() {
            continue;
        }
        assert!(NO_CJK(text), "untranslated line: {text}");
        for choice in choices {
            assert!(
                NO_CJK(&choice.label),
                "untranslated choice: {}",
                choice.label
            );
            assert!(!choice.id.is_empty());
        }
        if speaker != "主角" {
            assert!(
                NO_CJK(&presentation.speaker_text),
                "{}",
                presentation.speaker_text
            );
        }
        multi_page |= presentation.pages.len() > 1;
        for page in &presentation.pages {
            assert!(page.glyphs.iter().all(|g| g.advance == 6 && g.line < 4));
        }
    }
    assert!(multi_page, "no English conversation needed a second page");

    // Quest log: English requirement/description, identities stay Chinese
    // (the client shows the title through the login name table).
    let record = story.shown_record("荒原护法").expect("task record shown");
    assert_eq!(record.title, "荒原护法");
    assert!(display_name(Locale::En, &record.title).is_some_and(NO_CJK));
    for text in [
        &record.requirement_text,
        &record.description,
        &record.reward_text,
    ] {
        assert!(NO_CJK(text), "untranslated task text: {text}");
    }
    for monster in ["魔物", "马贼"] {
        assert!(
            display_name(Locale::En, monster).is_some_and(NO_CJK),
            "{monster}"
        );
    }
}

#[tokio::test]
async fn chinese_session_wire_is_byte_identical_to_the_source() {
    // Arrange
    let mut story = Story::with_locale("中文护法", wilderness_seed(), Locale::ZhCn).await;

    // Act
    play_wilderness_guard(&mut story).await;

    // Assert
    assert!(!story.wire.is_empty());
    for (source, sent) in &story.wire {
        assert_eq!(sent, source);
    }
    assert_eq!(story.count("武陵图略"), 1);
    assert!(story.shown_nodes().iter().any(|node| matches!(
        node,
        S2cMsg::DialogueNode { text, .. } if text.contains("护法")
    )));
}

/// A kill whose source death script grants an item (`\Task\宝洞\骷髅战将.txt`
/// gives 魔魄) through the real combat-reward path: the English session gets
/// the tagged `你得到了{}，数量：{}` line with the item name from the glossary.
#[tokio::test]
async fn english_kill_reward_notice_names_the_item_in_english() {
    // Arrange
    let mut story = Story::with_locale(
        "英文战将",
        Seed {
            vars: &[("骷髅战将", 1)],
            level: 90,
            ..Seed::default()
        },
        Locale::En,
    )
    .await;
    story.player.location.map = "花雨洞二层".into();
    story.player.profile.asc_class = xlqy3_shared::models::AscClass::Third;
    let outcome = {
        let mut world = story.world.lease().await;
        let world = &mut *world;
        let mut players =
            std::collections::HashMap::from([(story.player.name.clone(), story.player.clone())]);
        // 骷髅战将 only grants 魔魄 inside its source hour (13:00–14:00), so
        // pin the script clock instead of reading the wall clock.
        let environment = crate::death_scripts::SourceScriptEnvironment {
            online_names: vec![story.player.name.clone()],
            clock: Some(crate::death_scripts::SourceScriptClock {
                weekday: 1,
                seconds_since_midnight: 13 * 3_600 + 30 * 60,
            }),
            ..Default::default()
        };
        let mut rng = <rand::rngs::SmallRng as rand::SeedableRng>::seed_from_u64(39);
        world.source_death_scripts.execute(
            r"\Task\宝洞\骷髅战将.txt",
            "骷髅战将",
            &story.player.name,
            &mut players,
            &environment,
            &world.data.items,
            20_000,
            &mut rng,
        )
    };
    let reward = crate::world::CombatReward {
        target_player: story.player.name.clone(),
        map_id: story.player.location.map.clone(),
        npc_name: "骷髅战将".into(),
        pet_exp_calls: Vec::new(),
        exp: 0,
        numen: 0,
        favor: 0,
        honor: 0,
        kill_credit: true,
        fetch_on_kill: false,
        script_operations: outcome
            .operations
            .get(&story.player.name)
            .cloned()
            .unwrap_or_default(),
        script_messages: outcome
            .direct_messages
            .get(&story.player.name)
            .cloned()
            .unwrap_or_default(),
        message: String::new(),
    };

    // Act
    let messages = crate::session::advance_combat_reward(
        &story.account,
        &mut story.revision,
        &mut story.player,
        &story.world,
        &story.storage_url,
        reward,
    )
    .await
    .unwrap();
    // The granted 魔魄 left a receipt; the session's next drain shows its
    // RecvSpcGetItem line.
    let drained = {
        let mut world = story.world.lease().await;
        crate::session::assistant_statistics::drain_receipts(&mut story.player, &mut world)
    };
    let mut bytes = Vec::new();
    for message in messages.iter().chain(&drained.item_lines) {
        bytes.extend(xlqy3_shared::encode::encode_s2c(message));
    }
    story.deliver(bytes);

    // Assert
    assert_eq!(story.count("魔魄"), 1, "the source logic granted the item");
    let item = display_name(Locale::En, "魔魄").expect("glossary item");
    let texts = story.shown_system_texts();
    assert!(
        texts.iter().any(|text| text.contains(item) && NO_CJK(text)),
        "no English item notice: {texts:?}"
    );
}
