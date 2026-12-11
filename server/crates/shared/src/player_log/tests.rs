#![cfg(test)]

use super::codec::{append_frame, page_frame, throttled_frame, APPEND_MAX};
use super::*;
use crate::encode::{decode_c2s, encode_c2s, is_world_snapshot_frame};
use crate::models::{AssistantRuntimeStopReason, C2sMsg};
use crate::proto::wrapper::xlqy3::proto as p;

fn log_with(count: u64) -> PlayerEventLog {
    let mut log = PlayerEventLog::default();
    for index in 0..count {
        let entry = if index % 2 == 0 {
            PlayerLogEntry::kill("野猪", "杭州城", 10)
        } else {
            PlayerLogEntry::pickup("金创药", "item-1", 2)
        };
        log.push(entry, 1_000 + index);
    }
    log
}

#[test]
fn ring_buffer_keeps_the_newest_thousand_entries() {
    // Arrange
    let mut log = PlayerEventLog::default();

    // Act
    for index in 0..1_005 {
        log.push(PlayerLogEntry::died("杭州城"), index);
    }

    // Assert
    assert_eq!(log.len(), CAPACITY);
    assert_eq!(log.last_seq(), 1_005);
    assert_eq!(log.entries().next().map(|entry| entry.seq), Some(6));
    assert_eq!(log.entries().last().map(|entry| entry.seq), Some(1_005));
}

#[test]
fn clones_share_entries_until_one_appends() {
    // Arrange
    let mut log = log_with(3);
    let snapshot = log.clone();

    // Act
    log.push(PlayerLogEntry::died("杭州城"), 9);

    // Assert
    assert_eq!(snapshot.len(), 3);
    assert_eq!(log.len(), 4);
}

#[test]
fn page_is_newest_first_with_a_cursor_to_older_entries() {
    // Arrange
    let log = log_with(10);

    // Act
    let first = log.page(0, 4, PlayerLogCategory::All);
    let second = log.page(first.next_before_seq, 4, PlayerLogCategory::All);
    let last = log.page(second.next_before_seq, 4, PlayerLogCategory::All);

    // Assert
    let seqs = |page: &PlayerLogPage<'_>| page.entries.iter().map(|e| e.seq).collect::<Vec<_>>();
    assert_eq!(seqs(&first), [10, 9, 8, 7]);
    assert_eq!(first.next_before_seq, 7);
    assert_eq!(seqs(&second), [6, 5, 4, 3]);
    assert_eq!(seqs(&last), [2, 1]);
    assert_eq!(last.next_before_seq, 0);
}

#[test]
fn category_filter_and_limit_clamp_apply_to_pages() {
    // Arrange
    let log = log_with(200);

    // Act
    let drops = log.page(0, 0, PlayerLogCategory::Drop);
    let large = log.page(0, 500, PlayerLogCategory::All);

    // Assert
    assert_eq!(drops.entries.len(), PAGE_DEFAULT);
    assert!(drops
        .entries
        .iter()
        .all(|entry| entry.cat == PlayerLogCategory::Drop));
    assert_eq!(large.entries.len(), PAGE_MAX);
}

#[test]
fn storage_round_trip_keeps_entries_and_sequence() {
    // Arrange
    let log = log_with(5);

    // Act
    let json = serde_json::to_string(&log).unwrap();
    let restored: PlayerEventLog = serde_json::from_str(&json).unwrap();

    // Assert
    assert_eq!(restored, log);
    assert!(json.contains("\"schema_version\":1"));
    assert_eq!(restored.receipt_watermark(), 0);
}

#[test]
fn unknown_storage_version_fails_closed() {
    // Arrange
    let mut value = serde_json::to_value(log_with(2)).unwrap();
    value["schema_version"] = serde_json::json!(2);

    // Act
    let restored = serde_json::from_value::<PlayerEventLog>(value);

    // Assert
    let error = restored.unwrap_err().to_string();
    assert!(
        error.contains("unsupported player event log version 2"),
        "{error}"
    );
}

#[test]
fn malformed_storage_fails_closed() {
    // Arrange
    let mut duplicate = serde_json::to_value(log_with(2)).unwrap();
    duplicate["entries"][1]["seq"] = serde_json::json!(1);
    let mut unknown_kind = serde_json::to_value(log_with(1)).unwrap();
    unknown_kind["entries"][0]["kind"] = serde_json::json!("Teleported");
    let mut extra = serde_json::to_value(log_with(1)).unwrap();
    extra["entries"][0]["extra"] = serde_json::json!(1);

    // Act
    let results = [duplicate, unknown_kind, extra]
        .map(|value| serde_json::from_value::<PlayerEventLog>(value).is_err());

    // Assert
    assert_eq!(results, [true; 3]);
}

#[test]
fn gold_since_sums_the_explained_gold_after_a_sequence() {
    // Arrange
    let mut log = PlayerEventLog::default();
    log.push(
        PlayerLogEntry::shop(true, "金创药", 5, 100, CURRENCY_GOLD),
        1,
    );
    log.push(PlayerLogEntry::upgrade("青铜剑", true, 1, 2, 30), 2);
    log.push(
        PlayerLogEntry::shop(true, "灵石", 1, 9, CURRENCY_ITEM_GOLD),
        3,
    );

    // Act
    let explained = log.gold_since(1);

    // Assert
    assert_eq!(explained, -30);
}

#[test]
fn texts_are_built_from_typed_fields() {
    // Arrange
    let entries = [
        PlayerLogEntry::kill("野猪", "杭州城", 120),
        PlayerLogEntry::pickup("金创药", "", 3),
        PlayerLogEntry::shop(true, "金创药", 5, 100, CURRENCY_GOLD),
        PlayerLogEntry::upgrade("青铜剑", false, 3, 2, 500),
        PlayerLogEntry::trade_item(true, "灵石", "", 1, "张三"),
        PlayerLogEntry::quest(false, "初入江湖"),
        PlayerLogEntry::player_level(9, 10),
        PlayerLogEntry::gold_changed(-200, 800),
    ];

    // Act
    let texts = entries.map(|entry| entry.text());

    // Assert
    assert_eq!(
        texts,
        [
            "击败了野猪，经验+120",
            "拾取了金创药×3",
            "购买了金创药×5，花费100金钱",
            "强化青铜剑失败：3星→2星，花费500金钱",
            "从张三处交易获得灵石",
            "完成了任务「初入江湖」",
            "等级提升到10级",
            "金钱-200，现有800",
        ]
    );
}

#[test]
fn handover_killer_and_stop_reason_texts_are_built_from_typed_fields() {
    // Arrange
    let entries = [
        PlayerLogEntry::item_handed_over("柳府腰牌", "", 1),
        PlayerLogEntry::item_handed_over("狼皮", "", 5),
        PlayerLogEntry::died_by("杭州城", "野猪王", KILLER_MONSTER),
        PlayerLogEntry::died_by("苏州城", "李四", KILLER_PLAYER),
        PlayerLogEntry::died_by("", "毒蛇", KILLER_MONSTER),
        PlayerLogEntry::died("杭州城"),
        PlayerLogEntry::assistant_stopped(AssistantRuntimeStopReason::Dead),
        PlayerLogEntry::assistant_stopped(AssistantRuntimeStopReason::None),
    ];

    // Act
    let texts = entries.map(|entry| entry.text());

    // Assert
    assert_eq!(
        texts,
        [
            "交出了柳府腰牌",
            "交出了狼皮×5",
            "在杭州城被野猪王击败",
            "在苏州城被玩家李四击败",
            "被毒蛇击败",
            "在杭州城死亡",
            "停止挂机（仙侣助手）：角色死亡",
            "停止挂机（仙侣助手）",
        ]
    );
}

#[test]
fn new_entry_shapes_use_existing_storage_keys() {
    // Arrange
    let mut log = PlayerEventLog::default();
    log.push(PlayerLogEntry::died_by("杭州城", "李四", KILLER_PLAYER), 1);
    log.push(PlayerLogEntry::item_handed_over("狼皮", "", 2), 2);
    log.push(
        PlayerLogEntry::assistant_stopped(AssistantRuntimeStopReason::UserRequested),
        3,
    );

    // Act
    let json = serde_json::to_string(&log).unwrap();
    let restored: PlayerEventLog = serde_json::from_str(&json).unwrap();

    // Assert
    assert_eq!(restored, log);
    assert!(json.contains("\"schema_version\":1"));
    assert!(json.contains("\"who\":\"李四\",\"map\":\"杭州城\""));
    assert!(json.contains("\"from\":2"));
}

#[test]
fn stop_reason_codes_match_the_wire_enum() {
    // Arrange
    use AssistantRuntimeStopReason as R;
    let pairs = [
        (R::None, p::AssistantStopReason::None),
        (R::UserRequested, p::AssistantStopReason::UserRequested),
        (R::ManualOverride, p::AssistantStopReason::ManualOverride),
        (R::Dead, p::AssistantStopReason::Dead),
        (R::MapChanged, p::AssistantStopReason::MapChanged),
        (
            R::ExclusiveActivity,
            p::AssistantStopReason::ExclusiveActivity,
        ),
        (
            R::NoControllerPresent,
            p::AssistantStopReason::NoControllerPresent,
        ),
        (R::NoUsableSkill, p::AssistantStopReason::NoUsableSkill),
        (R::ProtocolDesync, p::AssistantStopReason::ProtocolDesync),
        (R::ServerRestart, p::AssistantStopReason::ServerRestart),
    ];

    // Act
    let codes: Vec<(u8, u8)> = pairs
        .iter()
        .map(|(model, wire)| (stop_reason_code(*model), wire.0))
        .collect();

    // Assert
    assert!(codes.iter().all(|(model, wire)| model == wire));
}

#[test]
fn request_round_trips_through_the_c2s_wrapper() {
    // Arrange
    let request = C2sMsg::PlayerLogRequest {
        before_seq: 77,
        limit: 20,
        category: PlayerLogCategory::Upgrade,
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&request)).unwrap();

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::PlayerLogRequest {
            before_seq: 77,
            limit: 20,
            category: PlayerLogCategory::Upgrade
        }
    ));
}

#[test]
fn page_frame_carries_text_typed_fields_and_cursor() {
    // Arrange
    let log = log_with(6);

    // Act
    let frame = page_frame(&log, 0, 2, PlayerLogCategory::All);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap();
    let page = wrapper.msg_as_s2c_player_log_page().unwrap();
    let entries = page.entries().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries.get(0).seq(), 6);
    assert_eq!(entries.get(0).text(), Some("拾取了金创药×2"));
    assert_eq!(entries.get(1).subject(), Some("野猪"));
    assert_eq!(entries.get(1).category(), p::PlayerLogCategory::Combat);
    assert_eq!(page.next_before_seq(), 5);
    assert_eq!(page.retained(), 6);
    assert!(is_world_snapshot_frame(&frame));
}

#[test]
fn throttled_frame_has_no_entries() {
    // Arrange
    let before = 12;

    // Act
    let frame = throttled_frame(before, PlayerLogCategory::Gold);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap();
    let page = wrapper.msg_as_s2c_player_log_page().unwrap();
    assert!(page.throttled());
    assert_eq!(page.request_before_seq(), 12);
    assert_eq!(page.entries().map_or(0, |entries| entries.len()), 0);
}

#[test]
fn append_frame_sends_only_new_entries_oldest_first_and_caps_the_batch() {
    // Arrange
    let log = log_with(80);

    // Act
    let nothing = append_frame(&log, 80);
    let frame = append_frame(&log, 10).unwrap();

    // Assert
    assert!(nothing.is_none());
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap();
    let entries = wrapper
        .msg_as_s2c_player_log_append()
        .unwrap()
        .entries()
        .unwrap();
    assert_eq!(entries.len(), APPEND_MAX);
    assert_eq!(entries.get(0).seq(), 31);
    assert_eq!(entries.get(APPEND_MAX - 1).seq(), 80);
}
