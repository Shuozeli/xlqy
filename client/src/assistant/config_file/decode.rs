use super::model::ImportedFile;
use super::parser::Ini;
use crate::assistant::{
    ACTIVITY_COMBAT, ACTIVITY_GATHER, ACTIVITY_MINE, ACTIVITY_PICKUP, ACTIVITY_SKIN,
};
use xlqy_core::assistant::{
    chat, escape, medicine, meditation,
    protection::EfficiencyConfig,
    statistics::{NamedCount, Snapshot},
};
use xlqy_wire::{
    AssistantActivityConfigState, AssistantConfigState, AssistantSkillConditionState,
    AssistantSkillSlotState, AssistantTargetFilterState,
};

pub(crate) fn decode(source: &str) -> Result<ImportedFile, String> {
    let ini = Ini::parse(source)?;
    let activity = |kind, name, default, filter| -> Result<_, String> {
        Ok(AssistantActivityConfigState {
            kind,
            enabled: ini.boolean("基本设置", name, default)?,
            filter,
        })
    };
    let source_filter = |section: &str, enabled_key: &str| -> Result<_, String> {
        Ok(AssistantTargetFilterState {
            name_filter_enabled: Some(ini.boolean("基本设置", enabled_key, false)?),
            include_exact_names: ini.lines(section, "过滤数量", "")?,
            ..Default::default()
        })
    };
    let mut combat_filter = source_filter("打怪过滤", "打怪过滤")?;
    for (grade, name) in xlqy_core::assistant::filters::MONSTER_GRADES {
        if !ini.boolean("打怪过滤", &format!("攻击{name}"), true)? {
            combat_filter.excluded_monster_grades.push(grade);
        }
    }
    let activities = vec![
        activity(
            ACTIVITY_PICKUP,
            "自动拾取",
            true,
            source_filter("拾取过滤", "拾取过滤")?,
        )?,
        activity(ACTIVITY_SKIN, "自动剥取", true, Default::default())?,
        activity(
            ACTIVITY_GATHER,
            "自动采集",
            true,
            source_filter("采集过滤", "采集过滤")?,
        )?,
        activity(
            ACTIVITY_MINE,
            "自动挖矿",
            true,
            source_filter("挖矿过滤", "挖矿过滤")?,
        )?,
        activity(
            ACTIVITY_COMBAT,
            "自动打怪",
            true,
            combat_filter,
        )?,
    ];
    let medicine_rule = |prefix: &str, noun: &str| -> Result<medicine::Rule, String> {
        Ok(medicine::Rule {
            enabled: ini.boolean("自动吃药", prefix, false)?,
            threshold_percent: integer_i32(&ini, "自动吃药", &format!("{prefix}{noun}"), 50)?,
            interval_seconds: integer_i32(&ini, "自动吃药", &format!("{prefix}时间"), 2)?,
            item_name: ini.string("自动吃药", &format!("{prefix}物品"), ""),
        })
    };
    let meditation_rule = |prefix: &str, noun: &str| -> Result<meditation::Rule, String> {
        Ok(meditation::Rule {
            enabled: ini.boolean("自动打坐", prefix, true)?,
            threshold_percent: integer_i32(&ini, "自动打坐", &format!("{prefix}{noun}"), 20)?,
        })
    };
    let config = AssistantConfigState {
        activities,
        attack_skills: skill_slots(&ini, false)?,
        support_skills: skill_slots(&ini, true)?,
        medicine: medicine::Config {
            enabled: ini.boolean("基本设置", "自动吃药", true)?,
            life: medicine_rule("生命保护", "生命")?,
            thew: medicine_rule("体力保护", "体力")?,
            mana: medicine_rule("法力保护", "法力")?,
            pet_life: medicine_rule("宠物保护", "宠物")?,
        },
        meditation: meditation::Config {
            enabled: ini.boolean("基本设置", "自动打坐", true)?,
            life: meditation_rule("生命打坐", "生命")?,
            thew: meditation_rule("体力打坐", "体力")?,
            mana: meditation_rule("法力打坐", "法力")?,
            pet_life: meditation_rule("宠物打坐", "宠物")?,
        },
        escape: escape::Config {
            enabled: ini.boolean("基本设置", "自动逃跑", true)?,
            green: ini.boolean("自动逃跑", "绿怪逃跑", true)?,
            blue: ini.boolean("自动逃跑", "蓝怪逃跑", true)?,
            purple: ini.boolean("自动逃跑", "紫怪逃跑", true)?,
            gold: ini.boolean("自动逃跑", "金怪逃跑", true)?,
        },
        auto_mount: ini.boolean("基本设置", "自动坐骑", true)?,
        chat: chat::Config {
            enabled: ini.boolean("基本设置", "自动聊天", true)?,
            channel: integer_u8(&ini, "自动聊天", "发言频道", 0)?,
            interval_seconds: integer_u32(&ini, "自动聊天", "发言间隔", 60)?,
            lines: ini.lines("自动聊天", "发言行数", "发言")?,
        },
        auto_team: ini.boolean("基本设置", "自动组队", true)?,
        auto_repair: ini.boolean("基本设置", "自动修理", true)?,
        auto_open_package: ini.boolean("基本设置", "自动开包", true)?,
        efficiency: EfficiencyConfig {
            enabled: ini.boolean("效率保护", "自动随机", true)?,
            interval_seconds: integer_i32(&ini, "效率保护", "随机间隔", 60)?,
        },
        // Assistant.cpp GetFromIniFile: GetInt("基本设置", "生命显示", 0).
        show_life: ini.boolean("基本设置", "生命显示", false)?,
        // Remake-only 自动捕捉: absent from every original config.ini.
        auto_capture: ini.boolean("基本设置", "自动捕捉", false)?,
        // Remake-only 自动开宝箱: absent from every original config.ini.
        auto_open_treasure: ini.boolean("基本设置", "自动开宝箱", false)?,
    };
    Ok(ImportedFile {
        config,
        statistics: statistics(&ini)?,
    })
}

fn skill_slots(ini: &Ini, support: bool) -> Result<Vec<AssistantSkillSlotState>, String> {
    let (kind, count, quick_start, interval) = if support {
        ("辅助", 4, 6, 30)
    } else {
        ("攻击", 6, 0, 3)
    };
    (0..count)
        .map(|index| {
            let ordinal = index + 1;
            let enabled = ini.boolean("技能设置", &format!("{kind}{ordinal}"), true)?;
            let quick = ini.integer(
                "技能设置",
                &format!("{kind}技能{ordinal}"),
                quick_start + index,
            )?;
            let seconds = integer_u32(ini, "技能设置", &format!("{kind}间隔{ordinal}"), interval)?;
            Ok(AssistantSkillSlotState {
                disabled: !enabled,
                quick_slot: u8::try_from(quick).ok().filter(|value| *value < 10),
                skill_id: String::new(),
                min_interval_ms: seconds.checked_mul(1000).ok_or("技能间隔过大")?,
                condition: AssistantSkillConditionState::default(),
            })
        })
        .collect()
}

fn statistics(ini: &Ini) -> Result<Snapshot, String> {
    Ok(Snapshot {
        running_ms: integer_u64(ini, "助手统计", "运行时间", 0)?.saturating_mul(1000),
        experience: ini.integer("助手统计", "获得经验", 0)?,
        numen: ini.integer("助手统计", "获得元神", 0)?,
        kills: integer_u64(ini, "助手统计", "杀怪数量", 0)?,
        pickup_attempts: integer_u64(ini, "助手统计", "拾取数量", 0)?,
        gather_attempts: integer_u64(ini, "助手统计", "采集数量", 0)?,
        mining_attempts: integer_u64(ini, "助手统计", "挖矿数量", 0)?,
        skinning_attempts: integer_u64(ini, "助手统计", "剥取数量", 0)?,
        named_items: named_counts(ini, "物品统计")?,
        named_kills: named_counts(ini, "杀怪统计")?,
        named_uses: named_counts(ini, "使用物品")?,
        ..Default::default()
    })
}

fn named_counts(ini: &Ini, section: &str) -> Result<Vec<NamedCount>, String> {
    let entries = ini.entries(section);
    if entries.len() > 1024 {
        return Err(format!("[{section}] 条目数量超过 1024"));
    }
    entries
        .into_iter()
        .map(|(name, value)| {
            let parsed = value
                .parse::<i128>()
                .map_err(|_| format!("[{section}] {name} 不是整数"))?;
            let amount = u64::try_from(parsed).map_err(|_| {
                if parsed < 0 {
                    format!("[{section}] {name} 不能为负数")
                } else {
                    format!("[{section}] {name} 超出范围")
                }
            })?;
            Ok(NamedCount { name, amount })
        })
        .collect()
}

fn integer_i32(ini: &Ini, section: &str, key: &str, default: i32) -> Result<i32, String> {
    i32::try_from(ini.integer(section, key, i64::from(default))?)
        .map_err(|_| format!("[{section}] {key} 超出范围"))
}
fn integer_u64(ini: &Ini, section: &str, key: &str, default: u64) -> Result<u64, String> {
    u64::try_from(ini.integer(section, key, default as i64)?)
        .map_err(|_| format!("[{section}] {key} 不能为负数"))
}
fn integer_u32(ini: &Ini, section: &str, key: &str, default: u32) -> Result<u32, String> {
    u32::try_from(ini.integer(section, key, i64::from(default))?)
        .map_err(|_| format!("[{section}] {key} 超出范围"))
}
fn integer_u8(ini: &Ini, section: &str, key: &str, default: u8) -> Result<u8, String> {
    u8::try_from(ini.integer(section, key, i64::from(default))?)
        .map_err(|_| format!("[{section}] {key} 超出范围"))
}
