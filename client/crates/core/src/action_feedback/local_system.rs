//! Lines the source client raised through `KmSpc::SendSysMsg`, i.e. Windows
//! `GM_SYS_MSG`. `Main.cpp:230-233` drops exactly this channel while
//! `AutoForm->IsRunning()`; server chat and direct `m_SystemLog.AddLog` lines
//! (item receipts, assistant start/stop notices) are still shown.

/// Fixed `SendSysMsg` texts: blade2 `KmSpc::UseSkill` (KmSpc.cpp:211-327),
/// `KmNpc` jump (KmNpc.cpp:457), `KmSkill::AddLivePoint` (KmSkill.cpp:1593)
/// and GameClient `Equip.cpp:229,706`.
const SOURCE_SYS_MSG: &[&str] = &[
    "该状态不能使用技能",
    "在坐骑上不能使用该技能",
    "距离过远，无法瞬移",
    "物品不足，无法使用该技能",
    "无法使用没有等级的技能",
    "法力不足，无法使用该技能",
    "体力不足，无法使用该技能",
    "生命不足，无法使用该技能",
    "怒气不足，无法使用该技能",
    // Our server reports the four UseSkill resource checks as one reason.
    "法力、体力、生命或怒气不足，无法使用该技能",
    "重复使用该技能需要一定时间间隔",
    "需要施法目标",
    "距离太远",
    "体力不足",
    "熟练度不足，无法加点",
    "只有在站立状态下才能穿礼服",
];

pub(super) fn is_source_sys_msg(text: &str) -> bool {
    SOURCE_SYS_MSG.contains(&text)
        // GameMain.cpp:4357-4359 `sprintf("需要%s才能打开宝箱")`.
        || text
            .strip_prefix("需要")
            .and_then(|rest| rest.strip_suffix("才能打开宝箱"))
            .is_some_and(|item| !item.is_empty())
}
