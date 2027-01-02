use super::*;

#[test]
fn source_dialog_contract_matches_assistant_dfm_cfg_filter() {
    // Arrange / Act / Assert
    assert_eq!(SOURCE_FILE_ACCEPT, ".cfg,text/plain");
    assert!(SOURCE_FILE_NAME.ends_with(".cfg"));
    assert!(!SOURCE_FILE_NAME.ends_with(".ini"));
}

#[test]
fn source_defaults_match_assistant_cpp_when_keys_are_absent() {
    // Arrange
    let source = "; empty original-compatible file\n";

    // Act
    let imported = decode(source).unwrap();

    // Assert
    assert_eq!(imported.config.activities.len(), 5);
    assert!(imported
        .config
        .activities
        .iter()
        .all(|activity| activity.enabled));
    assert!(imported.config.medicine.enabled);
    assert!(imported.config.meditation.enabled);
    assert!(imported.config.escape.enabled);
    assert!(imported.config.auto_team);
    assert!(imported.config.auto_mount);
    assert_eq!(imported.config.attack_skills.len(), 6);
    assert_eq!(imported.config.support_skills.len(), 4);
    assert_eq!(imported.config.attack_skills[5].quick_slot, Some(5));
    assert_eq!(imported.config.support_skills[3].quick_slot, Some(9));
    assert!(!imported.config.show_life);
}

#[test]
fn original_chinese_sections_round_trip_without_losing_blank_or_duplicate_lines() {
    // Arrange
    let source = "[基本设置]\n生命显示=1\n打怪过滤=1\n自动打怪=0\n\
                  [自动聊天]\n发言频道=2\n发言间隔=15\n发言行数=3\n发言0=你好\n发言1=\n发言2=你好\n\
                  [打怪过滤]\n过滤数量=3\n0=山鸡\n1=\n2=山鸡\n\
                  [助手统计]\n运行时间=12\n杀怪数量=7\n";

    // Act
    let imported = decode(source).unwrap();
    let encoded = encode(&imported.config, &imported.statistics).unwrap();
    let again = decode(&encoded).unwrap();

    // Assert
    assert_eq!(again.config, imported.config);
    assert!(again.config.show_life);
    assert_eq!(again.statistics.running_ms, 12_000);
    assert_eq!(again.statistics.kills, 7);
    assert_eq!(again.config.chat.lines, ["你好", "", "你好"]);
    let combat = again
        .config
        .activities
        .iter()
        .find(|entry| entry.kind == crate::assistant::ACTIVITY_COMBAT)
        .unwrap();
    assert!(!combat.enabled);
    assert_eq!(combat.filter.name_filter_enabled, Some(true));
    assert_eq!(combat.filter.include_exact_names, ["山鸡", "", "山鸡"]);
}

#[test]
fn source_named_statistics_sections_round_trip_without_being_dropped() {
    // Arrange
    let source = "[物品统计]\n铁矿石=12\n并蒂莲=3\n\
                  [杀怪统计]\n山贼=7\n\
                  [使用物品]\n试炼幻境卷轴=2\n";

    // Act
    let imported = decode(source).unwrap();
    let encoded = encode(&imported.config, &imported.statistics).unwrap();
    let again = decode(&encoded).unwrap();

    // Assert
    assert_eq!(
        again.statistics.named_items,
        imported.statistics.named_items
    );
    assert_eq!(
        again.statistics.named_kills,
        imported.statistics.named_kills
    );
    assert_eq!(again.statistics.named_uses, imported.statistics.named_uses);
    assert_eq!(again.statistics.named_items.len(), 2);
    assert!(encoded.contains("[物品统计]\r\n"));
    assert!(encoded.contains("铁矿石=12\r\n"));
    assert!(encoded.contains("[杀怪统计]\r\n山贼=7\r\n"));
    assert!(encoded.contains("[使用物品]\r\n试炼幻境卷轴=2\r\n"));
}

#[test]
fn source_named_statistics_reject_negative_or_unbounded_counts() {
    // Arrange / Act / Assert
    assert!(decode("[物品统计]\n铁矿石=-1\n")
        .unwrap_err()
        .contains("不能为负数"));
    assert!(decode("[杀怪统计]\n山贼=not-a-number\n")
        .unwrap_err()
        .contains("不是整数"));
}

#[test]
fn malformed_and_unbounded_files_fail_closed() {
    // Arrange / Act / Assert
    assert!(decode("key=value\n").unwrap_err().contains("键名无效"));
    assert!(decode("[自动聊天]\n发言行数=-1\n")
        .unwrap_err()
        .contains("不能为负数"));
    assert!(decode(&"x".repeat(256 * 1024 + 1))
        .unwrap_err()
        .contains("256 KiB"));
}

#[test]
fn exported_file_is_gbk_like_the_original_kminifile() {
    // Arrange
    let imported =
        decode("[基本设置]\n生命显示=1\n[自动聊天]\n发言行数=1\n发言0=仙侣奇缘\n").unwrap();

    // Act
    let bytes = encode_file(&imported.config, &imported.statistics).unwrap();

    // Assert
    assert!(std::str::from_utf8(&bytes).is_err());
    let (text, _, malformed) = encoding_rs::GBK.decode(&bytes);
    assert!(!malformed);
    assert!(text.contains("[基本设置]\r\n"));
    assert!(text.contains("\r\n生命显示=1\r\n"));
    assert!(text.contains("发言0=仙侣奇缘\r\n"));
    let again = decode(&text).unwrap();
    assert_eq!(again.config, imported.config);
}

#[test]
fn export_fails_closed_when_text_has_no_gbk_representation() {
    // Arrange
    let mut imported = decode("").unwrap();
    imported.config.chat.lines = vec!["你好🙂".into()];

    // Act
    let result = encode_file(&imported.config, &imported.statistics);

    // Assert
    assert!(result.unwrap_err().contains("GBK"));
}

#[test]
fn remake_auto_capture_key_round_trips_and_defaults_off_for_original_files() {
    // Arrange: original config.ini files never contain 自动捕捉.
    let original = decode("[基本设置]\n生命显示=1\n").unwrap();
    let mut config = original.config.clone();
    config.auto_capture = true;

    // Act
    let encoded = encode(&config, &original.statistics).unwrap();
    let again = decode(&encoded).unwrap();

    // Assert
    assert!(!original.config.auto_capture);
    assert!(encoded.contains("\r\n自动捕捉=1\r\n"));
    assert!(again.config.auto_capture);
}

#[test]
fn remake_auto_open_treasure_key_round_trips_and_defaults_off_for_original_files() {
    let original = decode("[基本设置]\n生命显示=1\n").unwrap();
    let mut config = original.config.clone();
    config.auto_open_treasure = true;

    let encoded = encode(&config, &original.statistics).unwrap();
    let again = decode(&encoded).unwrap();

    assert!(!original.config.auto_open_treasure);
    assert!(encoded.contains("\r\n自动开宝箱=1\r\n"));
    assert!(again.config.auto_open_treasure);
}

#[test]
fn monster_grades_round_trip_and_original_files_attack_every_grade() {
    // Arrange
    let original = decode("[基本设置]\n生命显示=1\n").unwrap();
    let mut config = original.config.clone();
    let combat = |config: &xlqy_wire::AssistantConfigState| {
        let found = config.activities.iter().position(|a| a.kind == 4);
        found.unwrap()
    };
    let index = combat(&config);
    config.activities[index].filter.excluded_monster_grades = vec![1, 5];

    // Act
    let encoded = encode(&config, &original.statistics).unwrap();
    let again = decode(&encoded).unwrap();

    // Assert
    assert!(original.config.activities[index]
        .filter
        .excluded_monster_grades
        .is_empty());
    assert!(encoded.contains("攻击白怪=0"));
    assert_eq!(
        again.config.activities[index].filter.excluded_monster_grades,
        [1, 5]
    );
}
