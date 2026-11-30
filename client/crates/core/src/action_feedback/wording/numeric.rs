//! Reasons the server builds with `format!` (skills.rs upgrade checks and
//! life-skill gating). Malformed numbers are not guessed.

pub(super) fn format(reason: &str) -> Option<String> {
    // blade2 KmSkill::AddLivePoint: "熟练度不足，无法加点" (KmSkill.cpp:1593).
    if let Some(value) = between(reason, "Need ", " proficiency") {
        return value
            .parse::<u32>()
            .ok()
            .map(|_| crate::tr!("熟练度不足，无法加点").into());
    }
    // GameClient Skill.cpp:436 hint "加点需要点数 %d".
    if let Some(value) = between(reason, "Need ", " school points") {
        return number(value).map(|n| crate::tr!(fmt "加点需要点数 {n}"));
    }
    // GameClient Skill.cpp:447 hint "需要元神 %d".
    if let Some(value) = between(reason, "Need ", " numen") {
        return number(value).map(|n| crate::tr!(fmt "需要元神 {n}"));
    }
    if let Some(rest) = reason.strip_prefix("Need level ") {
        // GameClient Skill.cpp:425 hint "加点需要等级 %d".
        if let Some(n) = number(rest) {
            return Some(crate::tr!(fmt "加点需要等级 {n}"));
        }
        // GameClient Skill.cpp:458 hint "需要%d级%s" (prerequisite skill).
        let (level, skill) = rest.split_once(' ')?;
        // The skill is an identity name: shown through the name table.
        let skill = crate::i18n::display_name(skill.trim());
        return match (number(level), skill.is_empty()) {
            (Some(n), false) => Some(crate::tr!(fmt "需要{n}级{skill}")),
            _ => None,
        };
    }
    // GameServer SendSpcExploreItem: "在这里采集挖矿需要角色达到%d级".
    if let Some(level) = reason.strip_prefix("player-level-too-low:") {
        return number(level).map(|n| crate::tr!(fmt "在这里采集挖矿需要角色达到{n}级"));
    }
    // GameServer GameMain.cpp:15408-15411 / 15507-15510 (炼化 / 升华 level).
    if let Some(level) = reason.strip_prefix("refine-player-level-too-low:") {
        return number(level).map(|n| crate::tr!(fmt "炼化此物品需要角色达到{n}级"));
    }
    if let Some(level) = reason.strip_prefix("sublime-player-level-too-low:") {
        return number(level).map(|n| crate::tr!(fmt "升华此物品需要角色达到{n}级"));
    }
    // GameClient Combined.cpp:586 / 642 (制造, 炼药) and 717 / 874 (合成,
    // 镶嵌). The material is an item identity name.
    if let Some(name) = reason.strip_prefix("missing-material:") {
        let name = crate::i18n::display_name(name.trim());
        return (!name.is_empty()).then(|| crate::tr!(fmt "缺少材料{name}或数量不正确"));
    }
    if let Some(name) = reason.strip_prefix("missing-item:") {
        let name = crate::i18n::display_name(name.trim());
        return (!name.is_empty()).then(|| crate::tr!(fmt "没有{name}或数量不正确"));
    }
    if let Some(name) = reason
        .strip_prefix("Unknown learned skill identity '")
        .and_then(|rest| rest.strip_suffix('\''))
    {
        let name = crate::i18n::display_name(name);
        return Some(crate::tr!(fmt "未知的技能：{name}"));
    }
    None
}

fn between<'a>(reason: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    reason.strip_prefix(prefix)?.strip_suffix(suffix)
}

fn number(value: &str) -> Option<u32> {
    value.parse::<u32>().ok()
}
