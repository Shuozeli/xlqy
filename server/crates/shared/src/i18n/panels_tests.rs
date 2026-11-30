//! Panel frames (日志, 福利, 挂机, equipment windows) at the English send
//! boundary; Chinese sessions keep their bytes.

use super::outbound::localize_frame;
use super::*;
use crate::afk::{AfkStatus, CommissionView};
use crate::player_log::{
    codec as log_codec, PlayerEventLog, PlayerLogCategory, PlayerLogEntry, CURRENCY_GOLD,
};
use crate::welfare::{ChestStatus, PointSource, WelfareStatus};

fn log_with(entries: Vec<PlayerLogEntry>) -> PlayerEventLog {
    let mut log = PlayerEventLog::default();
    for (n, entry) in entries.into_iter().enumerate() {
        log.push(entry, 1_000 + n as u64);
    }
    log
}

fn page_texts(frame: &[u8]) -> Vec<String> {
    let wrapper =
        flatbuffers::size_prefixed_root::<crate::proto::wrapper::xlqy3::proto::S2cWrapper>(frame)
            .unwrap();
    let entries = match wrapper.msg_as_s2c_player_log_page() {
        Some(page) => page.entries(),
        None => wrapper.msg_as_s2c_player_log_append().unwrap().entries(),
    };
    entries
        .unwrap()
        .iter()
        .map(|e| e.text().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn english_log_page_lines_are_translated_with_item_names() {
    // Arrange
    let salve = display_name(Locale::En, "金创药").expect("glossary item");
    let log = log_with(vec![
        PlayerLogEntry::pickup("金创药", "", 3),
        PlayerLogEntry::pickup("金创药", "", 1),
        PlayerLogEntry::shop(true, "金创药", 2, 40, CURRENCY_GOLD),
    ]);
    let frame = log_codec::page_frame(&log, 0, 30, PlayerLogCategory::All);

    // Act
    let texts = page_texts(&localize_frame(Locale::En, frame));

    // Assert
    for text in &texts {
        assert!(!text::contains_cjk(text), "{text}");
        assert!(text.contains(salve), "{text}");
    }
    assert!(
        texts.iter().any(|t| t.ends_with(&format!("{salve} x3."))),
        "{texts:?}"
    );
}

#[test]
fn chinese_log_frames_are_sent_byte_for_byte() {
    // Arrange
    let log = log_with(vec![PlayerLogEntry::pickup("金创药", "", 3)]);
    let frame = log_codec::append_frame(&log, 0).unwrap();

    // Act
    let sent = localize_frame(Locale::ZhCn, frame.clone());

    // Assert
    assert_eq!(sent, frame);
    assert_eq!(page_texts(&sent), vec!["拾取了金创药×3".to_owned()]);
}

#[test]
fn english_log_append_keeps_every_typed_field() {
    // Arrange
    let log = log_with(vec![PlayerLogEntry::pickup("金创药", "tpl-1", 3)]);
    let frame = log_codec::append_frame(&log, 0).unwrap();

    // Act
    let sent = localize_frame(Locale::En, frame);

    // Assert
    let wrapper =
        flatbuffers::size_prefixed_root::<crate::proto::wrapper::xlqy3::proto::S2cWrapper>(&sent)
            .unwrap();
    let entry = wrapper
        .msg_as_s2c_player_log_append()
        .unwrap()
        .entries()
        .unwrap()
        .get(0);
    assert_eq!(
        entry.subject(),
        Some("金创药"),
        "the subject stays an identity"
    );
    assert_eq!(entry.subject_id(), Some("tpl-1"));
    assert_eq!(entry.quantity(), 3);
    assert_eq!(entry.seq(), 1);
}

#[test]
fn english_welfare_status_translates_labels_and_reward_lists() {
    // Arrange
    let status = WelfareStatus {
        sources: vec![PointSource {
            label: "循环任务".into(),
            points: 1,
            max_points: 10,
        }],
        chests: vec![ChestStatus {
            tier: 0,
            contents: "金创药×3、仙币×100".into(),
            ..ChestStatus::default()
        }],
        sign_daily_contents: "仙币×100".into(),
        ..WelfareStatus::default()
    };
    let frame = crate::welfare::codec::status_frame(&status);

    // Act
    let sent =
        crate::welfare::codec::decode_status_frame(&localize_frame(Locale::En, frame)).unwrap();

    // Assert
    let salve = display_name(Locale::En, "金创药").unwrap();
    assert!(
        !text::contains_cjk(&sent.sources[0].label),
        "{}",
        sent.sources[0].label
    );
    assert!(
        sent.chests[0]
            .contents
            .starts_with(&format!("{salve} x3, ")),
        "{}",
        sent.chests[0].contents
    );
    assert!(
        !text::contains_cjk(&sent.chests[0].contents),
        "{}",
        sent.chests[0].contents
    );
    assert!(
        !text::contains_cjk(&sent.sign_daily_contents),
        "{}",
        sent.sign_daily_contents
    );
    assert_eq!(sent.sources[0].points, 1);
}

#[test]
fn chinese_welfare_status_is_sent_byte_for_byte() {
    // Arrange
    let status = WelfareStatus {
        chests: vec![ChestStatus {
            contents: "金创药×3、仙币×100".into(),
            ..ChestStatus::default()
        }],
        ..WelfareStatus::default()
    };
    let frame = crate::welfare::codec::status_frame(&status);

    // Act
    let sent = localize_frame(Locale::ZhCn, frame.clone());

    // Assert
    assert_eq!(sent, frame);
}

#[test]
fn english_afk_status_shows_names_and_rewards_in_english() {
    // Arrange
    let status = AfkStatus {
        commissions: vec![CommissionView {
            map: "杭州城".into(),
            reward: "仙币×100".into(),
            ..CommissionView::default()
        }],
        ..AfkStatus::default()
    };
    let frame = crate::afk::codec::status_frame(&status);

    // Act
    let sent = crate::afk::codec::decode_status_frame(&localize_frame(Locale::En, frame)).unwrap();

    // Assert
    let hangzhou = display_name(Locale::En, "杭州城").expect("glossary map");
    assert_eq!(sent.commissions[0].map, hangzhou);
    assert!(
        !text::contains_cjk(&sent.commissions[0].reward),
        "{}",
        sent.commissions[0].reward
    );
}

#[test]
fn every_player_log_template_has_an_english_entry() {
    // Arrange: one entry per kind and variant the 日志 page can show.
    let entries = vec![
        PlayerLogEntry::pickup("金创药", "", 1),
        PlayerLogEntry::pickup("金创药", "", 2),
        PlayerLogEntry::item_gained("金创药", 1),
        PlayerLogEntry::item_gained("金创药", 4),
        PlayerLogEntry::shop(true, "金创药", 1, 10, CURRENCY_GOLD),
        PlayerLogEntry::shop(false, "金创药", 5, 10, CURRENCY_GOLD),
        PlayerLogEntry::shop(true, "金创药", 2, 10, crate::player_log::CURRENCY_ITEM_GOLD),
    ];

    // Act
    let untranslated: Vec<String> = entries
        .iter()
        .map(PlayerLogEntry::text)
        .filter(|line| {
            super::panels::panel_text(Locale::En, line).is_none_or(|t| text::contains_cjk(&t))
        })
        .collect();

    // Assert
    assert!(untranslated.is_empty(), "{untranslated:?}");
}

/// A `S2cStateUpdate` with one buff whose hover hint is `hint`.
pub(super) fn state_update(hint: Vec<String>) -> crate::models::S2cMsg {
    use crate::models::*;
    S2cMsg::StateUpdate {
        life: 55,
        life_max: 55,
        mana: 30,
        mana_max: 30,
        thew: 40,
        thew_max: 40,
        dander: 0,
        dander_max: 80,
        level: 1,
        exp: 0,
        speed: 5,
        mounted: false,
        mount_id: 0,
        dead: false,
        item_locked: false,
        on_sale: true,
        sale_ad: "物美价廉".into(),
        asc_class: AscClass::default(),
        asc_path: AscPath::default(),
        profession: Profession::Scholar,
        recover_life: 0,
        recover_thew: 0,
        recover_mana: 0,
        recover_dander: 0,
        manage_time_seconds: 0,
        status_effects: vec![ActiveStatusEffect {
            kind: StatusEffectKind::SelfSkill,
            effect_id: "释家/密宗/001".into(),
            level: 3,
            remaining_seconds: 42,
            hint,
        }],
        control: ControlTimers::default(),
    }
}

#[test]
fn english_buff_hints_are_translated_and_the_rest_is_kept() {
    // Arrange
    let frame = crate::encode::encode_s2c(&state_update(vec![
        "一念穿云".into(),
        "等级 3/10".into(),
        "增加命中 5".into(),
        "减速 2".into(),
    ]));

    // Act
    let sent = crate::encode::decode_s2c(&localize_frame(Locale::En, frame)).unwrap();

    // Assert
    let crate::models::S2cMsg::StateUpdate {
        status_effects,
        sale_ad,
        ..
    } = sent
    else {
        panic!("not a state update")
    };
    let skill = display_name(Locale::En, "一念穿云").unwrap();
    assert_eq!(
        status_effects[0].hint,
        vec![
            skill.to_owned(),
            "Level 3/10".into(),
            "Increase Accuracy 5".into(),
            "Slow 2".into()
        ]
    );
    assert_eq!(
        status_effects[0].effect_id, "释家/密宗/001",
        "the effect id is an identity"
    );
    assert_eq!(
        sale_ad, "物美价廉",
        "a stall advertisement is player content"
    );
}
