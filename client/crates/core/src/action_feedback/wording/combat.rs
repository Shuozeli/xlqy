//! Basic attack, skill cast and target validation reasons
//! (server session.rs skill/attack handlers, skills.rs SkillFunction).

pub(super) fn lookup(reason: &str) -> Option<&'static str> {
    Some(match reason {
        // blade2 KmSpc::UseSkill, Skill->m_Timer > 0 (KmSpc.cpp:284).
        "cooldown" => crate::tr!("重复使用该技能需要一定时间间隔"),
        // blade2 KmSpc::UseSkill, m_Cloth >= 256 (KmSpc.cpp:211).
        "transformed" => crate::tr!("该状态不能使用技能"),
        // blade2 KmSpc::UseSkill, FUNC_MOVE beyond 640x480 (KmSpc.cpp:228).
        "teleport-out-of-range" => crate::tr!("距离过远，无法瞬移"),
        // blade2 KmSpc::UseSkill, missing m_ReqItem (KmSpc.cpp:240).
        "cast-item-missing" | "cast-item-missing-at-release" | "skill-cast-item-missing" => {
            crate::tr!("物品不足，无法使用该技能")
        }
        // blade2 KmSpc::UseSkill, m_ObjKind == 1 without target (KmSpc.cpp:317).
        "target-required" => crate::tr!("需要施法目标"),
        // blade2 KmSpc::UseSkill, MOVE_LOCK_REGION distance (KmSpc.cpp:327).
        "out-of-range" => crate::tr!("距离太远"),
        // GameClient Skill.cpp:152, using a passive skill.
        "passive-skill-not-castable" => crate::tr!("被动技能加点后直接起效，不必拿起使用"),
        // GameClient Skill.cpp:142, using a life skill from the quick bar.
        "life-skill-requires-operation" => crate::tr!("此技能无需拿起，在生活技能窗口中可以直接使用"),
        "mounted" => crate::tr!("坐骑状态不能执行此操作"),
        // GameClient GameMain.cpp:2289, UseQuickSkill while m_OnSale.
        "vending" => crate::tr!("摆摊时不能使用技能"),
        "invalid-state" => crate::tr!("当前状态无法执行此操作"),
        "invalid-target-or-range" => crate::tr!("目标无效或距离太远"),
        "invalid-target-or-state" => crate::tr!("目标无效或当前状态无法执行此操作"),
        "invalid-target-state" => crate::tr!("目标当前状态无法使用此技能"),
        "invalid-target" => crate::tr!("目标无效"),
        "not-hostile" => crate::tr!("无法攻击该目标"),
        "blocked-path" => crate::tr!("前方有障碍，无法到达目标"),
        "attack-windup" | "attack-recovery" => crate::tr!("攻击动作尚未结束"),
        "actor-dead" | "dead" => crate::tr!("死亡状态不能执行此操作"),
        "cast-rate-limited" => crate::tr!("施法过于频繁，请稍后再试"),
        "already-casting" => crate::tr!("正在施展其他技能"),
        "preparation-reset" => crate::tr!("技能重新开始准备"),
        "unknown-or-ambiguous-skill" | "unknown-skill-definition" => crate::tr!("无法识别此技能"),
        "unsupported-skill-function" => crate::tr!("此技能暂时无法使用"),
        "skill-not-in-quick-bar" => crate::tr!("请先把技能放到快捷栏"),
        "wrong-profession" => crate::tr!("职业不符合要求"),
        "insufficient-resources" => crate::tr!("法力、体力、生命或怒气不足，无法使用该技能"),
        "interrupted-by-movement" => crate::tr!("移动已中断当前操作"),
        "interrupted-by-action" => crate::tr!("当前操作已取消"),
        "assistant-learning-script-failed" => crate::tr!("仙侣助手学习技能失败"),
        "invalid-assistant-learning-payload" | "invalid-assistant-learning-discipline" => {
            crate::tr!("仙侣助手学习技能请求无效")
        }
        _ => return None,
    })
}
