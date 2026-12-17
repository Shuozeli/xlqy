use crate::assistant::{ACTIVITY_COMBAT, ACTIVITY_GATHER, ACTIVITY_MINE, ACTIVITY_PICKUP};
use std::collections::BTreeSet;

use xlqy_core::assistant::statistics::{NamedCount, Snapshot};
use xlqy_wire::{AssistantConfigState, AssistantSkillSlotState};

/// Original Button15 `m_IniFile.Save`: KmIniFile writes ANSI (GBK) bytes, so
/// the original client can read the exported file. Text that GBK cannot
/// represent fails closed instead of being written as replacement entities.
#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
pub(crate) fn encode_file(
    config: &AssistantConfigState,
    statistics: &Snapshot,
) -> Result<Vec<u8>, String> {
    let source = encode(config, statistics)?;
    let (bytes, _, unmappable) = encoding_rs::GBK.encode(&source);
    if unmappable {
        return Err("设置中含有 GBK 无法表示的字符，原版助手无法读取".into());
    }
    Ok(bytes.into_owned())
}

pub(crate) fn encode(
    config: &AssistantConfigState,
    statistics: &Snapshot,
) -> Result<String, String> {
    let mut out = String::from("; 仙侣奇缘 Web 仙侣助手设置\r\n");
    section(&mut out, "基本设置");
    for (key, value) in [
        ("自动打怪", enabled(config, ACTIVITY_COMBAT)),
        ("自动拾取", enabled(config, ACTIVITY_PICKUP)),
        ("自动吃药", config.medicine.enabled),
        ("自动打坐", config.meditation.enabled),
        ("自动采集", enabled(config, ACTIVITY_GATHER)),
        ("自动挖矿", enabled(config, ACTIVITY_MINE)),
        ("自动剥取", enabled(config, crate::assistant::ACTIVITY_SKIN)),
        ("自动逃跑", config.escape.enabled),
        ("自动聊天", config.chat.enabled),
        ("自动组队", config.auto_team),
        ("自动坐骑", config.auto_mount),
        ("自动开包", config.auto_open_package),
        ("自动修理", config.auto_repair),
        ("自动鉴定", config.auto_identify),
        ("生命显示", config.show_life),
        // Remake-only key; original config.ini files never contain it.
        ("自动捕捉", config.auto_capture),
        ("拾取过滤", filter_enabled(config, ACTIVITY_PICKUP)),
        ("打怪过滤", filter_enabled(config, ACTIVITY_COMBAT)),
        ("采集过滤", filter_enabled(config, ACTIVITY_GATHER)),
        ("挖矿过滤", filter_enabled(config, ACTIVITY_MINE)),
    ] {
        boolean(&mut out, key, value);
    }

    section(&mut out, "技能设置");
    write_skills(&mut out, "攻击", &config.attack_skills, 6, 0, 3);
    write_skills(&mut out, "辅助", &config.support_skills, 4, 6, 30);

    section(&mut out, "自动吃药");
    for (prefix, noun, rule) in [
        ("生命保护", "生命", &config.medicine.life),
        ("体力保护", "体力", &config.medicine.thew),
        ("法力保护", "法力", &config.medicine.mana),
        ("宠物保护", "宠物", &config.medicine.pet_life),
    ] {
        boolean(&mut out, prefix, rule.enabled);
        integer(&mut out, &format!("{prefix}{noun}"), rule.threshold_percent);
        value(&mut out, &format!("{prefix}物品"), &rule.item_name)?;
        integer(&mut out, &format!("{prefix}时间"), rule.interval_seconds);
    }

    section(&mut out, "自动打坐");
    for (prefix, noun, rule) in [
        ("生命打坐", "生命", &config.meditation.life),
        ("体力打坐", "体力", &config.meditation.thew),
        ("法力打坐", "法力", &config.meditation.mana),
        ("宠物打坐", "宠物", &config.meditation.pet_life),
    ] {
        boolean(&mut out, prefix, rule.enabled);
        integer(&mut out, &format!("{prefix}{noun}"), rule.threshold_percent);
    }

    section(&mut out, "自动逃跑");
    for (key, enabled) in [
        ("绿怪逃跑", config.escape.green),
        ("蓝怪逃跑", config.escape.blue),
        ("紫怪逃跑", config.escape.purple),
        ("金怪逃跑", config.escape.gold),
    ] {
        boolean(&mut out, key, enabled);
    }

    section(&mut out, "效率保护");
    boolean(&mut out, "自动随机", config.efficiency.enabled);
    integer(&mut out, "随机间隔", config.efficiency.interval_seconds);

    section(&mut out, "自动聊天");
    integer(&mut out, "发言频道", config.chat.channel);
    integer(&mut out, "发言间隔", config.chat.interval_seconds);
    integer(&mut out, "发言行数", config.chat.lines.len());
    for (index, line) in config.chat.lines.iter().enumerate() {
        value(&mut out, &format!("发言{index}"), line)?;
    }

    for (section_name, kind) in [
        ("拾取过滤", ACTIVITY_PICKUP),
        ("打怪过滤", ACTIVITY_COMBAT),
        ("采集过滤", ACTIVITY_GATHER),
        ("挖矿过滤", ACTIVITY_MINE),
    ] {
        section(&mut out, section_name);
        let lines = filter_lines(config, kind);
        integer(&mut out, "过滤数量", lines.len());
        for (index, line) in lines.iter().enumerate() {
            value(&mut out, &index.to_string(), line)?;
        }
        if kind == ACTIVITY_COMBAT {
            // Remake-only keys; original config.ini files never contain them.
            for (grade, name) in xlqy_core::assistant::filters::MONSTER_GRADES {
                boolean(&mut out, &format!("攻击{name}"), !excluded_grades(config).contains(&grade));
            }
        }
    }

    section(&mut out, "助手统计");
    integer(&mut out, "运行时间", statistics.running_ms / 1000);
    integer(&mut out, "获得经验", statistics.experience);
    integer(&mut out, "获得元神", statistics.numen);
    integer(&mut out, "杀怪数量", statistics.kills);
    integer(&mut out, "拾取数量", statistics.pickup_attempts);
    integer(&mut out, "采集数量", statistics.gather_attempts);
    integer(&mut out, "挖矿数量", statistics.mining_attempts);
    integer(&mut out, "剥取数量", statistics.skinning_attempts);
    write_named_statistics(&mut out, "物品统计", &statistics.named_items)?;
    write_named_statistics(&mut out, "杀怪统计", &statistics.named_kills)?;
    write_named_statistics(&mut out, "使用物品", &statistics.named_uses)?;
    Ok(out)
}

fn write_named_statistics(
    out: &mut String,
    section_name: &str,
    rows: &[NamedCount],
) -> Result<(), String> {
    if rows.len() > 1024 {
        return Err(format!("[{section_name}] 条目数量超过 1024"));
    }
    section(out, section_name);
    let mut seen = BTreeSet::new();
    for row in rows {
        let name = row.name.as_str();
        if name.is_empty() || name.trim() != name || name.contains(['=', '\r', '\n', '\0']) {
            return Err(format!("[{section_name}] 统计名称无效"));
        }
        if !seen.insert(name) {
            return Err(format!("[{section_name}] 统计名称重复：{name}"));
        }
        integer(out, name, row.amount);
    }
    Ok(())
}

fn write_skills(
    out: &mut String,
    kind: &str,
    slots: &[AssistantSkillSlotState],
    count: usize,
    quick_start: usize,
    default_seconds: u32,
) {
    for index in 0..count {
        let ordinal = index + 1;
        let slot = slots.get(index);
        boolean(
            out,
            &format!("{kind}{ordinal}"),
            slot.is_some_and(|slot| !slot.disabled),
        );
        integer(
            out,
            &format!("{kind}技能{ordinal}"),
            slot.and_then(|slot| slot.quick_slot)
                .map(usize::from)
                .unwrap_or(quick_start + index),
        );
        integer(
            out,
            &format!("{kind}间隔{ordinal}"),
            slot.map(|slot| slot.min_interval_ms / 1000)
                .unwrap_or(default_seconds),
        );
    }
}

fn activity(
    config: &AssistantConfigState,
    kind: u8,
) -> Option<&xlqy_wire::AssistantActivityConfigState> {
    config
        .activities
        .iter()
        .find(|activity| activity.kind == kind)
}
fn enabled(config: &AssistantConfigState, kind: u8) -> bool {
    activity(config, kind).is_some_and(|value| value.enabled)
}
fn filter_enabled(config: &AssistantConfigState, kind: u8) -> bool {
    activity(config, kind)
        .and_then(|value| value.filter.name_filter_enabled)
        .unwrap_or(false)
}
fn filter_lines(config: &AssistantConfigState, kind: u8) -> &[String] {
    activity(config, kind)
        .map(|value| value.filter.include_exact_names.as_slice())
        .unwrap_or(&[])
}
fn excluded_grades(config: &AssistantConfigState) -> &[u8] {
    activity(config, ACTIVITY_COMBAT)
        .map(|value| value.filter.excluded_monster_grades.as_slice())
        .unwrap_or(&[])
}
fn section(out: &mut String, name: &str) {
    out.push_str("\r\n[");
    out.push_str(name);
    out.push_str("]\r\n");
}
fn boolean(out: &mut String, key: &str, value: bool) {
    integer(out, key, u8::from(value));
}
fn integer(out: &mut String, key: &str, value: impl std::fmt::Display) {
    out.push_str(key);
    out.push('=');
    out.push_str(&value.to_string());
    out.push_str("\r\n");
}
fn value(out: &mut String, key: &str, value: &str) -> Result<(), String> {
    if value.contains(['\r', '\n', '\0']) {
        return Err(format!("{key} 包含不能写入 INI 的控制字符"));
    }
    out.push_str(key);
    out.push('=');
    out.push_str(value);
    out.push_str("\r\n");
    Ok(())
}
