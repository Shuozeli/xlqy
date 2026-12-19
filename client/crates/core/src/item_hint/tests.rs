use super::*;
use crate::item_catalogue::ScaledRestore;
use crate::ItemKind;

fn line(text: &str, tone: HintTone) -> HintLine {
    HintLine::new(text, tone)
}

fn texts(lines: &[HintLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn requirements_are_white_when_met_and_red_when_unmet() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "布帽".into(),
        kind: ItemKind::Hat,
        req_gender: 2,
        req_gender_met: true,
        req_profession: 3,
        req_profession_met: false,
        req_level: 10,
        req_base_level: 10,
        req_level_met: true,
        req_strength: 20,
        req_strength_met: false,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines,
        vec![
            line("布帽[帽子]", HintTone::Class(0)),
            line("需要性别 女", HintTone::White),
            line("需要职业 道家", HintTone::Red),
            line("需要等级 10", HintTone::White),
            line("需要力量 20", HintTone::Red),
            line("品质类别 下品凡器", HintTone::White),
        ]
    );
}

#[test]
fn non_equipment_shows_only_the_level_requirement() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "符".into(),
        kind: ItemKind::Charm,
        req_level: 5,
        req_base_level: 5,
        req_soul: 9,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines,
        vec![
            line("符[符纸]", HintTone::Class(0)),
            line("需要等级 5", HintTone::Red),
        ]
    );
}

#[test]
fn weapon_lists_enchant_durability_gems_and_stats() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "青锋剑".into(),
        kind: ItemKind::Weapon,
        item_class: 2,
        quality: 3,
        enchant: 12,
        qty: 2,
        sale_price: 100,
        wear: 0,
        wear_max: 50,
        gem_count: 1,
        gem_max: 3,
        wu_xing: 4,
        accuracy: 7,
        attack: [30, 0, 5, 0, 0, 0],
        speed: 2,
        luck: 1,
        enhance: [3, 0, 0, 0],
        restore: [0, 4, 0, 0],
        fetch: [0, 0, 6, 0],
        life: 40,
        appearance_flags: (1 << 0) | (1 << 5) | (1 << 10) | (1 << 12) | (1 << 20),
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines,
        vec![
            line("青锋剑[武器]", HintTone::Class(2)),
            line("●★★★★★★★★★★", HintTone::Class(6)),
            line("数量 2", HintTone::White),
            line("摆摊标价 100×2", HintTone::Yellow),
            line("耐久度 0/50", HintTone::Red),
            line("品质类别 精品宝器", HintTone::White),
            line("五行属性 火", HintTone::White),
            line("增加命中 7", HintTone::White),
            line("增加物攻 30", HintTone::White),
            line("提高速度 2", HintTone::Yellow),
            line("增加幸运 1", HintTone::Yellow),
            line("增加生命 40点", HintTone::Blue),
            line("增加力量 3点", HintTone::Blue),
            line("回复体力 4点每秒", HintTone::Green),
            line("摄取法力 6点每人", HintTone::Green),
            line("火系攻击 +5点", HintTone::Purple),
        ]
    );
}

#[test]
fn low_enchant_uses_the_halved_class_tone() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "戒".into(),
        kind: ItemKind::Ring,
        enchant: 5,
        sale_price: 8,
        qty: 1,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(lines[1], line("★★★★★☆☆☆☆☆☆", HintTone::Class(2)));
    assert_eq!(lines[2], line("摆摊标价 8", HintTone::Yellow));
}

#[test]
fn unidentified_item_stops_after_the_marker() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "鞋".into(),
        kind: ItemKind::Shoes,
        unidentified: true,
        wear_max: 10,
        description: "不会出现".into(),
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines,
        vec![
            line("鞋[鞋子]", HintTone::Class(0)),
            line("物品未鉴定", HintTone::Red),
        ]
    );
}

#[test]
fn description_is_chunked_by_ten_characters_after_flags() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "石".into(),
        kind: ItemKind::Material,
        cannot_drop: true,
        cannot_trade: true,
        cannot_player_sell: true,
        bound: true,
        description: "一二三四五六七八九十甲乙丙".into(),
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines[2..],
        [
            line("不可丢弃", HintTone::Cyan),
            line("不可交易", HintTone::Cyan),
            line("不可出售", HintTone::Cyan),
            line("已经绑定", HintTone::Yellow),
            line("一二三四五六七八九十", HintTone::Description),
            line("甲乙丙", HintTone::Description),
        ]
    );
}

#[test]
fn food_lines_follow_the_header() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "金创药".into(),
        kind: ItemKind::Food,
        life: 60,
        duration_seconds: 5,
        food_restore: [
            ScaledRestore {
                flat: 60,
                pct_bp: 400,
                amount: 344,
            },
            ScaledRestore::default(),
            ScaledRestore::default(),
        ],
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        texts(&lines),
        vec![
            "金创药[食物]",
            "每秒恢复生命 12",
            "持续恢复时间 5秒",
            "回复生命 max(60, 4%)",
            "当前约 344 点 / 5 秒",
        ]
    );
}

#[test]
fn pet_food_lists_life_per_second_and_duration() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "兽粮".into(),
        kind: ItemKind::PetFood,
        life: 90,
        duration_seconds: 3,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        texts(&lines),
        vec!["兽粮[宠粮]", "每秒恢复生命 30", "持续恢复时间 3秒"]
    );
}

#[test]
fn pet_shows_its_name_class_and_combat_stats() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "宠物蛋".into(),
        pet_name: "小白".into(),
        kind: ItemKind::Pet,
        item_class: 1,
        pet_level: 2,
        pet_exp: 3,
        pet_life: 0,
        life: 100,
        pet_faith: 80,
        accuracy: 4,
        dodge: 5,
        attack: [6, 7, 8, 0, 0, 0],
        defend: [9, 10, 0, 0, 11, 0],
        bound: true,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines,
        vec![
            line("小白[宠物]", HintTone::Class(1)),
            line("品质类别 下品瑞兽", HintTone::White),
            line("等级 2", HintTone::White),
            line("经验 3/16", HintTone::White),
            line("生命值 0/100", HintTone::Red),
            line("忠诚度 80/100", HintTone::Class(1)),
            line("命中闪避 4/5", HintTone::Class(1)),
            line("物攻物防 6/9", HintTone::Class(1)),
            line("法攻法防 7/10", HintTone::Class(1)),
            line("火系攻防 8/0", HintTone::Purple),
            line("冰系攻防 0/11", HintTone::Purple),
            line("已经认主", HintTone::Yellow),
        ]
    );
}

#[test]
fn inlay_stacks_and_refine_lines_show_on_tooltip() {
    // Arrange
    use crate::equipment_progression::{InlayStack, InlayStat, RefineLine, RefineStat, RefineTier};
    let tooltip = ItemTooltip {
        name: "霜冥刃".into(),
        kind: ItemKind::Weapon,
        inlay_stacks: vec![InlayStack {
            stat: InlayStat::LightningAttack,
            count: 3,
            bonus: 24,
        }],
        refine_lines: vec![RefineLine {
            stat: RefineStat::PhysicalAttackPercent,
            tier: RefineTier::Purple,
            value: 6,
        }],
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("宝石镶嵌 共3次", HintTone::Cyan)));
    assert!(lines.contains(&line("镶嵌：电系攻击 +24（镶嵌×3）", HintTone::Cyan)));
    assert!(lines.contains(&line("洗练：物攻 +6%（稀有）", HintTone::Purple)));
}

#[test]
fn a_progressed_pet_shows_its_aptitude_and_timed_spring() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "雪刃虎".into(),
        kind: ItemKind::Pet,
        pet_level: 30,
        pet_life: 500,
        life: 900,
        pet_spring_expires_day: 20_783,
        pet_spring_heal: 500,
        pet_spring_interval_secs: 5,
        pet_aptitude: 4,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("宠物资质 4级", HintTone::Purple)));
    let spring = lines
        .iter()
        .position(|hint| hint.text == "灵泉回血：每5秒回复500点")
        .expect("spring line");
    assert_eq!(lines[spring].tone, HintTone::Blue);
    assert_eq!(lines[spring + 1], line("有效期至 2026-11-26", HintTone::Yellow));
    assert!(!texts(&lines).iter().any(|text| text.contains("剩余")));
}

#[test]
fn a_pet_without_a_spring_buff_has_no_spring_lines() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "雪刃虎".into(),
        kind: ItemKind::Pet,
        pet_level: 30,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(!texts(&lines)
        .iter()
        .any(|text| text.starts_with("灵泉") || text.starts_with("有效期至")));
}

#[test]
fn a_divine_pet_shows_its_per_second_regen_and_lower_classes_do_not() {
    // Arrange
    let divine = ItemTooltip {
        name: "雪刃虎".into(),
        kind: ItemKind::Pet,
        item_class: 4,
        pet_level: 80,
        pet_life: 5000,
        life: 5000,
        ..ItemTooltip::default()
    };
    let immortal = ItemTooltip {
        item_class: 3,
        ..divine.clone()
    };

    // Act
    let divine_lines = hint_lines(&divine);
    let immortal_lines = hint_lines(&immortal);

    // Assert
    assert!(divine_lines.contains(&line("神兽回血：每秒回复200点", HintTone::Green)));
    assert!(!texts(&immortal_lines)
        .iter()
        .any(|text| text.contains("神兽回血")));
}

#[test]
fn a_dated_item_shows_the_source_valid_until_line_after_binding() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "石".into(),
        kind: ItemKind::Material,
        bound: true,
        expires_at_day: 20_458,
        description: "甲乙".into(),
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert_eq!(
        lines[2..],
        [
            line("已经绑定", HintTone::Yellow),
            line("有效期至 2026-1-5", HintTone::Yellow),
            line("甲乙", HintTone::Description),
        ]
    );
}

#[test]
fn dates_match_the_calendar_without_zero_padding() {
    // Arrange
    let days = [0, 20_458, 20_783, 11_016, -1];

    // Act
    let dates = days.map(super::date_text);

    // Assert
    assert_eq!(dates, ["1970-1-1", "2026-1-5", "2026-11-26", "2000-2-29", "1969-12-31"]);
}

#[test]
fn a_raised_mount_shows_its_tier() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "灵风".into(),
        kind: ItemKind::Mount,
        mount_tier: 7,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("坐骑升阶 7阶", HintTone::Purple)));
    assert!(!texts(&lines).iter().any(|text| text.starts_with("灵泉")));
}

#[test]
fn npc_shelf_item_shows_white_buy_price() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "玄铁刀".into(),
        kind: ItemKind::Weapon,
        shop_price: 8_000,
        shop_currency: crate::ShopCurrency::Gold,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("买入价格 8000", HintTone::White)));
    assert!(!texts(&lines).iter().any(|text| text.starts_with("卖出价格")));
}

#[test]
fn cash_shelf_item_shows_white_buy_price_in_ingots() {
    // Arrange
    let tooltip = ItemTooltip {
        name: "元神丹".into(),
        kind: ItemKind::Obj,
        shop_price: 100,
        shop_currency: crate::ShopCurrency::ItemGold,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("买入价格 100元宝", HintTone::White)));
}

/// An owned item: `(m_Cost / 2) << m_Class` (B/KmItem.cpp:455).
fn owned(sell_cost: i64, item_class: i64, qty: i64, unidentified: bool) -> ItemTooltip {
    ItemTooltip {
        name: "玄铁刀".into(),
        kind: ItemKind::Weapon,
        sell_cost,
        item_class,
        qty,
        unidentified,
        ..ItemTooltip::default()
    }
}

#[test]
fn owned_item_shows_half_cost_shifted_by_class() {
    // Arrange
    let tooltip = owned(8_001, 2, 1, false);

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("卖出价格 16000", HintTone::White)));
}

#[test]
fn owned_stack_shows_unit_sell_price_times_quantity() {
    // Arrange
    let tooltip = owned(30, 0, 7, false);

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("卖出价格 15×7", HintTone::White)));
}

#[test]
fn unidentified_item_shows_quarter_cost_without_quantity() {
    // Arrange
    let tooltip = owned(8_000, 1, 3, true);

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.contains(&line("卖出价格 4000", HintTone::White)));
}

#[test]
fn item_without_cost_shows_no_price_line() {
    // Arrange
    let tooltip = owned(0, 0, 1, false);

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(!texts(&lines).iter().any(|text| text.contains("价格")));
}

#[test]
fn sell_price_follows_stall_price_and_precedes_requirements() {
    // Arrange
    let tooltip = ItemTooltip {
        sale_price: 500,
        req_level: 10,
        req_base_level: 10,
        req_level_met: true,
        ..owned(100, 0, 1, false)
    };

    // Act
    let hint = hint_lines(&tooltip);
    let lines = texts(&hint);

    // Assert
    let position = |text: &str| lines.iter().position(|line| *line == text).unwrap();
    assert!(position("摆摊标价 500") < position("卖出价格 50"));
    assert!(position("卖出价格 50") < position("需要等级 10"));
}

#[test]
fn a_level_zero_item_with_stars_hides_the_level_requirement() {
    // Arrange: `KmItem.cpp:496` gates the line on `m_Level`, not the star sum.
    let tooltip = ItemTooltip {
        name: "布帽".into(),
        kind: ItemKind::Hat,
        req_level: 6,
        req_base_level: 0,
        ..ItemTooltip::default()
    };

    // Act
    let lines = hint_lines(&tooltip);

    // Assert
    assert!(lines.iter().all(|line| !line.text.starts_with("需要等级")));
}

#[test]
fn v3_stall_tooltip_renders_chinese_money_innate_affixes_and_enchant_countdown() {
    let tooltip = ItemTooltip {
        name: "青锋剑".into(),
        kind: ItemKind::Weapon,
        item_class: 4,
        quality: 4,
        sale_price: 150_000_000,
        v3_innate_affixes: vec![
            "★ 天生：攻击百分比 +12%".into(),
            "• 天生：气血百分比 +5%".into(),
        ],
        v3_enchant_label: "破军（攻/暴） +16%".into(),
        v3_enchant_remaining_secs: 82_800,
        ..ItemTooltip::default()
    };
    let lines = hint_lines(&tooltip);
    let rendered = texts(&lines);
    assert!(rendered.iter().any(|t| t.contains("折合 1亿5000万 钱")));
    assert!(rendered.iter().any(|t| t.contains("★ 天生：攻击百分比 +12%")));
    assert!(rendered.iter().any(|t| t.contains("◆ 24h附魔：破军")));
    assert!(rendered.iter().any(|t| t.contains("23小时")));
}
