//! Skill learning, upgrade and quick-bar reasons (server skills.rs and the
//! session SkillCommand handler). Numeric `Need ...` forms live in
//! `numeric.rs`.

pub(super) fn lookup(reason: &str) -> Option<&'static str> {
    Some(match reason {
        // GameClient Skill.cpp:137, an unlearned skill.
        "Skill not learned" | "Quick skill is not learned" => {
            crate::tr!("此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。")
        }
        // GameClient Status.cpp:471, a level-zero skill dropped on the bar.
        "Level-zero skill cannot enter quick bar" => crate::tr!("没有等级的技能不能放到这里"),
        // GameClient Status.cpp:476, a passive (FUNC_BASIC) skill dropped on the bar.
        "Passive skill cannot enter quick bar" => crate::tr!("被动技能不能放到这里"),
        // blade2 KmSpc::UseSkill, Skill->m_Level <= 0 (KmSpc.cpp:249).
        "Skill has no level" => crate::tr!("无法使用没有等级的技能"),
        "Profession requirement not met" => crate::tr!("职业不符合要求"),
        "Already max level" => crate::tr!("技能已达到最高等级"),
        "Already learned" => crate::tr!("已经学会此技能"),
        "Need a life skill point" => crate::tr!("生活技能点不足"),
        "Need a combat skill point" => crate::tr!("战斗技能点不足"),
        "Cannot upgrade while casting" => crate::tr!("施法过程中不能给技能加点"),
        "Skill is not player-learnable" => crate::tr!("此技能无法学习"),
        "Skill has invalid source school" => crate::tr!("此技能的门派资料无效"),
        "Unknown skill identity" | "Unknown quick skill identity" => crate::tr!("未知的技能"),
        "Missing quick skill identity" => crate::tr!("请选择要放入快捷栏的技能"),
        "Quick skill slot outside F1-F10" => crate::tr!("快捷栏位置无效"),
        "Unsupported quick skill function" => crate::tr!("此技能不能放入快捷栏"),
        "Missing current source level" => crate::tr!("技能等级资料缺失"),
        "Invalid skill command" => crate::tr!("无效的技能操作"),
        _ => return None,
    })
}
