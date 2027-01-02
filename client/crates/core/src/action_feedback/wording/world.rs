//! Gathering, appearance actions, revive, pickup, teleport, assistant
//! control, companions and login reasons (the knowledge-quiz reasons were
//! removed with the quiz on 2026-11-19).

pub(super) fn lookup(reason: &str) -> Option<&'static str> {
    Some(match reason {
        // GameServer GameMain.cpp:15956, digging found nothing.
        "nothing-found" => crate::tr!("您什么也没有找到"),
        // GameClient PartnerMenu.cpp:67 / ActionMenu.cpp:78, 83.
        "appearance-action-mounted" => crate::tr!("在坐骑上不能做表情"),
        "appearance-action-transformed" => crate::tr!("变身状态不能做表情"),
        "appearance-action-dead" => crate::tr!("死亡状态不能做表情"),
        // GameServer GameMain.cpp:2912 / 20540, revive failures.
        "not-enough-gold" => crate::tr!("金钱不足"),
        "arena-limit" => crate::tr!("比武时最多原地复活3次"),
        // GameClient GameMain.cpp:380.
        "map-not-loaded" | "unknown-map" => crate::tr!("地图不存在"),
        // GameClient Assistant.cpp:64 / 72.
        "already-running" => crate::tr!("仙侣助手已经启动了！"),
        "not-running" => crate::tr!("仙侣助手已经停止了！"),
        "scripted-region" => crate::tr!("该传送点暂时无法使用"),
        // LoginMain.cpp / GameMain.cpp login refusals (also in xlqy-app).
        "account-invalid" => crate::tr!("你要登录的帐号不合法"),
        "password-invalid" | "Invalid password" | "account-exists" => crate::tr!("你要登录的帐号密码有误"),
        "resource-too-far" => crate::tr!("距离太远，请靠近目标"),
        "resource-depleted" | "resource-changed-or-depleted" => crate::tr!("该资源已被采集"),
        "resource-contract-changed" | "unknown-resource-table" => crate::tr!("该资源暂时无法采集"),
        "invalid-resource-interaction" => crate::tr!("无法采集此目标"),
        "peeling-target-not-dead" => crate::tr!("目标尚未死亡，不能剥取"),
        "appearance-action-throttled" => crate::tr!("表情操作过于频繁"),
        "appearance-action-unknown" => crate::tr!("未知表情动作"),
        "not-dead" => crate::tr!("当前状态不能复活"),
        "missing-pill" => crate::tr!("身上好像没有带还魂丹"),
        "other-player-only" => crate::tr!("只能由其他玩家施放复活"),
        "invalid-method" => crate::tr!("无效的复活方式"),
        // GameServer GameMain.cpp:3062 / 3070.
        "pickup-not-owner" => crate::tr!("不能拾取别人的物品"),
        "unknown-portal" | "provider-unavailable" => crate::tr!("传送点不可用"),
        "wrong-map" => crate::tr!("传送点不在当前地图"),
        "outside-region" => crate::tr!("请走近传送点"),
        "requirement-not-met" => crate::tr!("不满足传送条件"),
        "unsupported-config-version" | "invalid-config" => crate::tr!("仙侣助手设置无效"),
        "legacy-target-filter-requires-review" => crate::tr!("旧的打怪设置需要重新确认"),
        "invalid-source-name-filter" => crate::tr!("怪物名称设置无效"),
        "stale-revision" => crate::tr!("仙侣助手设置已经改变，请重新载入"),
        "stale-run" | "stale-runtime-revision" => crate::tr!("仙侣助手状态已经改变，请重试"),
        "stale-statistics-sequence" | "statistics-sequence-exhausted" | "invalid-statistics" => {
            crate::tr!("仙侣助手统计数据已经过期")
        }
        "navigation-unreachable" => crate::tr!("无法到达目标位置"),
        "movement-disabled" => crate::tr!("当前状态不能移动"),
        "target-lost" => crate::tr!("目标已经消失"),
        "not-navigation-intent" | "not-roam-intent" => crate::tr!("仙侣助手移动请求无效"),
        "assistant-runtime-missing" | "stale-assistant-roam" => crate::tr!("仙侣助手没有运行"),
        "roam-destination-unavailable" => crate::tr!("没有可以前往的挂机地点"),
        "roam-destination-city" => crate::tr!("城市中不能挂机"),
        "map-forbids-afk" => crate::tr!("当前地图禁止挂机"),
        "combat-preparation-rejected" | "action-rejected" => crate::tr!("仙侣助手操作未成功"),
        "invalid-owner-or-map" => crate::tr!("召唤物不在当前地图"),
        "dialogue-active" => crate::tr!("对话时不能指挥召唤物"),
        "invalid-companion-target" => crate::tr!("召唤物目标无效"),
        "invalid-companion-destination" => crate::tr!("召唤物无法移动到该位置"),
        _ => return None,
    })
}
